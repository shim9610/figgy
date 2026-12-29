//! Map picks (#699): the frame's draws again into a one-pixel target of
//! feature ids at the pointer, read back. Nothing is indexed on the CPU: the
//! pick reads each vertex's feature from the tile arena (G3).

use std::sync::Arc;

use model::map::MapFeature;

use crate::gpu_memory::{GpuResourceKind, TrackedBuffer, TrackedTexture};
use crate::gpu_readback::GpuReadback;

use super::MapFrame;
use super::create::PICK_FORMAT;
use super::render::readback_error;

/// What a map pick hit: a feature, and whether the pointer is on its
/// label's text (#699 phase 5) rather than its geometry or marker. A host
/// drags a label it hit with [`MapFrame::drag_label`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapPick {
    pub feature: MapFeature,
    pub label: bool,
}

/// The pick target's part word for a label's text (`MAP_PICK_LABEL`).
const PICK_LABEL: u32 = 1;

/// A copy row's alignment: one texel of the pick target, padded.
const PICK_ROW_BYTES: u64 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64;

/// An asynchronous map pick, from [`MapFrame::pick`]: the request is
/// submitted, and [`Self::resolve`] reads the GPU's answer back. The ticket
/// keeps its frame, and so the tiles it draws, alive until it resolves or
/// is dropped.
pub struct MapPickTicket {
    pending: Option<PendingMapPick>,
}

impl std::fmt::Debug for MapPickTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapPickTicket")
            .field("pending", &self.pending.is_some())
            .finish()
    }
}

struct PendingMapPick {
    _frame: Arc<MapFrame>,
    readback: GpuReadback,
    _readback: TrackedBuffer,
    _target: TrackedTexture,
}

impl MapFrame {
    /// Request the feature drawn under `position` (chart-local logical
    /// pixels): the one on top, where a later layer style draws over an
    /// earlier one. Lines and points are taken up to 3 logical pixels past
    /// their drawn edge. Resolve the ticket with [`MapPickTicket::resolve`];
    /// a position outside the frame, or not finite, resolves to `None` at
    /// once. The highlight takes no picks.
    pub fn pick(self: &Arc<Self>, position: [f32; 2]) -> crate::Result<MapPickTicket> {
        if position.iter().any(|v| !v.is_finite()) {
            return Ok(MapPickTicket { pending: None });
        }
        let pixel = [position[0] * self.scale, position[1] * self.scale];
        if pixel[0] < 0.0
            || pixel[1] < 0.0
            || pixel[0] >= self.size.0 as f32
            || pixel[1] >= self.size.1 as f32
        {
            return Ok(MapPickTicket { pending: None });
        }
        self.gpu.health().check()?;
        let device = self.gpu.device();
        let ledger = self.gpu.ledger();
        // On a browser that refuses viewports past the attachment, where
        // the frame was drawn offscreen (#987), the pick draws the frame
        // into a target of its size, cut by a scissor to the pointer's
        // pixel. Elsewhere it draws into one pixel, the frame placed so
        // the pointer's pixel is the target's, and its viewport reaches past.
        let at = [pixel[0].floor() as u32, pixel[1].floor() as u32];
        let whole = self.offscreen.is_some();
        let (width, height) = if whole { self.size } else { (1, 1) };
        // gpu-alloc: PickScratch
        let target = crate::renderer::create_texture_checked(
            device,
            &wgpu::TextureDescriptor {
                label: Some("map pick"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: PICK_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
            "map pick",
        )?;
        let target = TrackedTexture::new(ledger, GpuResourceKind::PickScratch, target);
        // gpu-alloc: Readback
        let buffer = crate::renderer::gpu_checked(device, "map pick readback", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("map pick readback"),
                size: PICK_ROW_BYTES,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        let buffer = TrackedBuffer::new(ledger, GpuResourceKind::Readback, buffer);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("map pick"),
        });
        {
            let view = target.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("map pick"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if whole {
                let pointer = crate::layout::Rect {
                    x: at[0],
                    y: at[1],
                    width: 1,
                    height: 1,
                };
                let paint = crate::PaintTarget::new(self.size).with_clip(pointer);
                self.record_pick(&mut pass, paint, self.area_at([0, 0]));
            } else {
                // The frame placed so the pointer's pixel is the target's one.
                let corner = [-(at[0] as i32), -(at[1] as i32)];
                let (area, paint) = crate::PaintTarget::new((1, 1)).place(corner, self.size);
                self.record_pick(&mut pass, paint, area);
            }
        }
        let origin = if whole {
            wgpu::Origin3d {
                x: at[0],
                y: at[1],
                z: 0,
            }
        } else {
            wgpu::Origin3d::ZERO
        };
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(PICK_ROW_BYTES as u32),
                    rows_per_image: Some(1),
                },
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue().submit([encoder.finish()]);
        Ok(MapPickTicket {
            pending: Some(PendingMapPick {
                _frame: Arc::clone(self),
                readback: GpuReadback::map(device, self.gpu.health(), &buffer, Some(12)),
                _readback: buffer,
                _target: target,
            }),
        })
    }
}

impl MapPickTicket {
    /// What the GPU picked, or `None` where no feature is drawn. The
    /// bundle's poll thread completes the wait on native.
    pub async fn resolve(mut self) -> crate::Result<Option<MapPick>> {
        if let Some(pending) = &mut self.pending {
            pending.readback.wait().await.map_err(readback_error)?;
        }
        self.finish()
    }

    /// [`Self::resolve`], polling the device on this thread until the pick
    /// completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(mut self) -> crate::Result<Option<MapPick>> {
        if let Some(pending) = &mut self.pending {
            pending.readback.wait_blocking().map_err(readback_error)?;
        }
        self.finish()
    }

    /// The pick if it has completed, or the ticket back, without blocking.
    pub fn try_resolve(mut self) -> crate::Result<crate::TryResolve<Option<MapPick>, Self>> {
        if let Some(pending) = &mut self.pending
            && !pending.readback.poll_ready().map_err(readback_error)?
        {
            return Ok(crate::TryResolve::Pending(self));
        }
        self.finish().map(crate::TryResolve::Ready)
    }

    fn finish(&mut self) -> crate::Result<Option<MapPick>> {
        let Some(mut pending) = self.pending.take() else {
            return Ok(None);
        };
        let [layer, feature, part] = pending
            .readback
            .finish(|mapped| {
                [0, 4, 8].map(|i| {
                    u32::from_le_bytes([mapped[i], mapped[i + 1], mapped[i + 2], mapped[i + 3]])
                })
            })
            .map_err(readback_error)?;
        Ok(layer.checked_sub(1).map(|layer| MapPick {
            feature: MapFeature { layer, feature },
            label: part == PICK_LABEL,
        }))
    }
}
