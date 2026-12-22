//! The GPU tile arena (G3): one storage buffer per renderer holding the
//! payloads of the resident tiles, allocated first-fit with the column
//! pool's allocator. A payload is copied once, from the bytes the source
//! lends into the arena (`queue.write_buffer`). On the CPU the arena keeps,
//! per resident tile, only its id, offset, length and last use.
//!
//! Eviction never touches a tile a live frame may draw: every prepare takes
//! an epoch and its frame holds a marker the arena keeps a `Weak` of
//! (allocation identity); a tile is evictable once its last use is older
//! than the oldest live frame bound to the current buffer. When nothing is
//! evictable the arena grows (a new buffer, the old contents copied on the
//! GPU); frames bound to the old buffer keep it. A removed chart's tiles
//! are never used again and age out the same way.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};

use crate::RendererDevice;
use crate::data_render::column_pool::{
    AllocError, FreeRegion, map_alloc_region, map_coalesce_regions,
};
use crate::gpu_memory::{GpuResourceKind, TrackedBuffer};
use crate::renderer::ChartId;

use super::{MapError, TileId};

/// The arena's first size.
const INITIAL_BYTES: u64 = 4 << 20;
/// Every payload starts on this boundary (FGM's own stream alignment).
const ALIGN: u64 = 16;

#[derive(Clone, Copy, Debug)]
struct Resident {
    offset: u64,
    len: u64,
    last_used: u64,
}

/// The tile arena of one renderer.
pub(crate) struct MapArena {
    gpu: RendererDevice,
    buffer: Arc<TrackedBuffer>,
    capacity: u64,
    free: Vec<FreeRegion>,
    tiles: HashMap<(ChartId, TileId), Resident>,
    epoch: u64,
    /// The epochs of the frames bound to the current buffer, oldest first,
    /// each with a `Weak` of its frame's marker.
    live: VecDeque<(u64, Weak<()>)>,
    /// How many payloads were copied in, for the SSOT tests.
    #[cfg(test)]
    pub(crate) copies: u64,
}

impl std::fmt::Debug for MapArena {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapArena")
            .field("capacity", &self.capacity)
            .field("tiles", &self.tiles.len())
            .finish_non_exhaustive()
    }
}

impl MapArena {
    /// An arena of [`INITIAL_BYTES`] on `gpu`.
    pub(crate) fn new(gpu: RendererDevice) -> crate::Result<Self> {
        let capacity = INITIAL_BYTES.min(Self::limit(&gpu));
        let buffer = Arc::new(Self::create(&gpu, capacity)?);
        Ok(Self {
            gpu,
            buffer,
            capacity,
            free: vec![FreeRegion {
                offset: 0,
                size: capacity,
            }],
            tiles: HashMap::new(),
            epoch: 0,
            live: VecDeque::new(),
            #[cfg(test)]
            copies: 0,
        })
    }

    /// The largest arena the device can bind.
    fn limit(gpu: &RendererDevice) -> u64 {
        let limits = gpu.device().limits();
        (limits.max_storage_buffer_binding_size as u64).min(limits.max_buffer_size) / ALIGN * ALIGN
    }

    fn create(gpu: &RendererDevice, size: u64) -> crate::Result<TrackedBuffer> {
        let ledger = gpu.ledger();
        let needed = ledger.total_bytes().saturating_add(size);
        let limit = ledger.budget_limit();
        if needed > limit {
            return Err(MapError::Budget { needed, limit }.into());
        }
        let device = gpu.device();
        // gpu-alloc: MapTiles
        let buffer = crate::renderer::gpu_checked(device, "map tile arena", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("map tile arena"),
                size,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        })?;
        Ok(TrackedBuffer::new(
            ledger,
            GpuResourceKind::MapTiles,
            buffer,
        ))
    }

    /// Start a prepare: its epoch, and the marker its frame holds.
    pub(crate) fn begin(&mut self) -> crate::Result<(u64, Arc<()>)> {
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or(crate::FiggyError::CounterExhausted {
                counter: "map frame epoch",
            })?;
        let marker = Arc::new(());
        while self
            .live
            .front()
            .is_some_and(|(_, frame)| frame.strong_count() == 0)
        {
            self.live.pop_front();
        }
        self.live.push_back((self.epoch, Arc::downgrade(&marker)));
        Ok((self.epoch, marker))
    }

    /// The buffer the frame of this prepare binds.
    pub(crate) fn buffer(&self) -> Arc<TrackedBuffer> {
        Arc::clone(&self.buffer)
    }

    /// The word offset of tile `id` of `chart` in the arena, copying
    /// `payload` in first when the tile is not resident. `epoch` is the
    /// prepare's.
    pub(crate) fn ensure(
        &mut self,
        chart: ChartId,
        id: TileId,
        payload: &[u8],
        epoch: u64,
    ) -> crate::Result<u32> {
        if let Some(resident) = self.tiles.get_mut(&(chart, id)) {
            resident.last_used = epoch;
            return word(resident.offset);
        }
        let len = payload.len() as u64;
        if len % wgpu::COPY_BUFFER_ALIGNMENT != 0 {
            return Err(MapError::Tile {
                id,
                error: model::map::FgmError::Field("payload length"),
            }
            .into());
        }
        let size = len.div_ceil(ALIGN) * ALIGN;
        let offset = self.allocate(size, epoch)?;
        self.gpu.queue().write_buffer(&self.buffer, offset, payload);
        #[cfg(test)]
        {
            self.copies += 1;
        }
        self.tiles.insert(
            (chart, id),
            Resident {
                offset,
                len: size,
                last_used: epoch,
            },
        );
        word(offset)
    }

    /// A region of `size` bytes: first fit, else after evicting the least
    /// recently used evictable tiles, else after growing.
    fn allocate(&mut self, size: u64, epoch: u64) -> crate::Result<u64> {
        loop {
            match map_alloc_region(&mut self.free, size) {
                Ok(offset) => return Ok(offset),
                Err(AllocError::OutOfSpace { total_free, .. }) if total_free >= size => {
                    map_coalesce_regions(&mut self.free);
                    if let Ok(offset) = map_alloc_region(&mut self.free, size) {
                        return Ok(offset);
                    }
                }
                Err(_) => {}
            }
            if !self.evict_oldest(epoch) {
                self.grow(size)?;
            }
        }
    }

    /// Evict the tiles of the oldest last use that no live frame may draw.
    /// False when there is none.
    fn evict_oldest(&mut self, epoch: u64) -> bool {
        while self
            .live
            .front()
            .is_some_and(|(_, frame)| frame.strong_count() == 0)
        {
            self.live.pop_front();
        }
        let floor = self.live.front().map_or(epoch, |(oldest, _)| *oldest);
        let Some(oldest) = self
            .tiles
            .values()
            .map(|r| r.last_used)
            .filter(|&used| used < floor)
            .min()
        else {
            return false;
        };
        let free = &mut self.free;
        self.tiles.retain(|_, r| {
            if r.last_used == oldest {
                free.push(FreeRegion {
                    offset: r.offset,
                    size: r.len,
                });
                false
            } else {
                true
            }
        });
        map_coalesce_regions(&mut self.free);
        true
    }

    /// Grow so that a region of `size` bytes fits: at least double, the old
    /// contents copied on the GPU before any later write. Frames bound to
    /// the old buffer keep it; they no longer hold tiles of the new one.
    fn grow(&mut self, size: u64) -> crate::Result<()> {
        let limit = Self::limit(&self.gpu);
        let needed = self.capacity.saturating_add(size);
        if needed > limit {
            return Err(MapError::ArenaLimit { needed, limit }.into());
        }
        let capacity = self.capacity.saturating_mul(2).max(needed).min(limit);
        let buffer = Self::create(&self.gpu, capacity)?;
        let mut encoder =
            self.gpu
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("map tile arena growth"),
                });
        encoder.copy_buffer_to_buffer(&self.buffer, 0, &buffer, 0, self.capacity);
        // Submitted now: tile writes already queued for the old buffer land
        // before the copy, and writes into the new one after it.
        self.gpu.queue().submit([encoder.finish()]);
        self.free.push(FreeRegion {
            offset: self.capacity,
            size: capacity - self.capacity,
        });
        map_coalesce_regions(&mut self.free);
        self.capacity = capacity;
        self.buffer = Arc::new(buffer);
        self.live.clear();
        Ok(())
    }

    /// The arena's size in bytes and its resident tile count.
    #[cfg(test)]
    pub(crate) fn stats(&self) -> (u64, usize) {
        (self.capacity, self.tiles.len())
    }

    /// Shrink the next growth's starting point: tests use a small arena.
    #[cfg(test)]
    pub(crate) fn with_capacity(gpu: RendererDevice, capacity: u64) -> crate::Result<Self> {
        let mut arena = Self::new(gpu)?;
        let buffer = Arc::new(Self::create(&arena.gpu, capacity)?);
        arena.buffer = buffer;
        arena.capacity = capacity;
        arena.free = vec![FreeRegion {
            offset: 0,
            size: capacity,
        }];
        Ok(arena)
    }
}

/// A byte offset as the word offset the shader reads.
fn word(offset: u64) -> crate::Result<u32> {
    u32::try_from(offset / 4).map_err(|_| crate::FiggyError::internal("map arena word offset"))
}
