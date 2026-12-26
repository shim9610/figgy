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

#[derive(Clone, Debug)]
struct Resident {
    offset: u64,
    len: u64,
    last_used: u64,
    /// What its label slots were baked against (`ResidentTile`).
    label_stamp: Option<(u64, u64)>,
    /// The payload's section table and tile buffer, read once when it was
    /// copied in: what a frame places the tile's draws with, so a resident
    /// tile draws without its payload (#722). Sized by the tile's
    /// sections, never by its geometry.
    table: TileTable,
}

/// A resident tile's section table (#722): the counts and stream offsets of
/// each section, and the tile's buffer. Shared with the frames that draw it.
#[derive(Clone, Debug)]
pub(crate) struct TileTable {
    pub(crate) sections: Arc<[model::map::fgm::SectionView]>,
    pub(crate) buffer: u32,
    /// The tile's label slots (#699 phase 5): one `u32` per label of its
    /// label sections, in section order, after the payload in the arena,
    /// as a word offset from the tile's base. 0 when it has no labels.
    pub(crate) slots: u32,
    /// How many labels its label sections hold.
    pub(crate) labels: u32,
}

impl TileTable {
    /// The table of a parsed payload. A section the parser refuses is left
    /// out, as a frame skipped it before.
    pub(crate) fn of(view: &model::map::TileView<'_>) -> Self {
        let sections: Arc<[model::map::fgm::SectionView]> = (0..view.section_count())
            .filter_map(|i| view.section(i))
            .collect();
        let labels = sections
            .iter()
            .filter(|s| s.kind == model::map::SectionKind::Label)
            .map(|s| s.item_count)
            .fold(0u32, u32::saturating_add);
        let gpu_len = (view.gpu_len() as u64).div_ceil(ALIGN) * ALIGN;
        Self {
            sections,
            buffer: view.buffer(),
            slots: if labels == 0 { 0 } else { (gpu_len / 4) as u32 },
            labels,
        }
    }
}

/// A tile placed by a prepare: its first word in the arena and its table.
pub(crate) struct ResidentTile {
    pub(crate) base: u32,
    pub(crate) table: TileTable,
    /// What its label slots were baked against: the atlas generation and
    /// the hash of the layers' font families; `None` until baked.
    pub(crate) label_stamp: Option<(u64, u64)>,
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
    /// The label atlas: the tiles' label slots point into it.
    pub(crate) labels: super::labels::LabelAtlas,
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
        let labels = super::labels::LabelAtlas::new(gpu.clone())?;
        Ok(Self {
            labels,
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

    /// Tile `id` of `chart` when it is resident, marked used by the
    /// prepare of `epoch`: a resident tile is drawn without asking the
    /// source (#722).
    pub(crate) fn resident(
        &mut self,
        chart: ChartId,
        id: TileId,
        epoch: u64,
    ) -> crate::Result<Option<ResidentTile>> {
        let Some(resident) = self.tiles.get_mut(&(chart, id)) else {
            return Ok(None);
        };
        resident.last_used = epoch;
        Ok(Some(ResidentTile {
            base: word(resident.offset)?,
            table: resident.table.clone(),
            label_stamp: resident.label_stamp,
        }))
    }

    /// Writes tile `id`'s label slots (one cell per label, in section
    /// order) and records what they were baked against.
    pub(crate) fn write_slots(
        &mut self,
        chart: ChartId,
        id: TileId,
        cells: &[u32],
        stamp: (u64, u64),
    ) -> crate::Result<()> {
        let Some(resident) = self.tiles.get_mut(&(chart, id)) else {
            return Ok(());
        };
        if cells.len() != resident.table.labels as usize || cells.is_empty() {
            return Err(crate::FiggyError::internal("map label slot count"));
        }
        let offset = resident.offset + u64::from(resident.table.slots) * 4;
        self.gpu
            .queue()
            .write_buffer(&self.buffer, offset, bytemuck::cast_slice(cells));
        resident.label_stamp = Some(stamp);
        Ok(())
    }

    /// Tile `id` of `chart`, copying `payload` (parsed as `view`) in first
    /// when the tile is not resident. `epoch` is the prepare's.
    pub(crate) fn ensure(
        &mut self,
        chart: ChartId,
        id: TileId,
        payload: &[u8],
        view: &model::map::TileView<'_>,
        epoch: u64,
    ) -> crate::Result<ResidentTile> {
        if let Some(tile) = self.resident(chart, id, epoch)? {
            return Ok(tile);
        }
        // Only the bytes before the string tables: the GPU never reads text
        // (#699 phase 5), and the label baker reads it from the lent payload.
        let payload = &payload[..view.gpu_len().min(payload.len())];
        let len = payload.len() as u64;
        if len % wgpu::COPY_BUFFER_ALIGNMENT != 0 {
            return Err(MapError::Tile {
                id,
                error: model::map::FgmError::Field("payload length"),
            }
            .into());
        }
        let table = TileTable::of(view);
        // The label slots follow the payload, one word per label, unbaked.
        let slots = u64::from(table.labels) * 4;
        let size = (len.div_ceil(ALIGN) * ALIGN + slots).div_ceil(ALIGN) * ALIGN;
        let offset = self.allocate(size, epoch)?;
        self.gpu.queue().write_buffer(&self.buffer, offset, payload);
        if slots > 0 {
            let unbaked = vec![0xffu8; slots as usize];
            self.gpu.queue().write_buffer(
                &self.buffer,
                offset + u64::from(table.slots) * 4,
                &unbaked,
            );
        }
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
                label_stamp: None,
                table: table.clone(),
            },
        );
        Ok(ResidentTile {
            base: word(offset)?,
            table,
            label_stamp: None,
        })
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
