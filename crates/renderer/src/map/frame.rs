//! The prepared map frame: its GPU records and its draws.

use std::sync::Arc;

use crate::gpu_memory::TrackedBuffer;
use crate::layout::Rect;

use super::create::{MapPickSet, MapPipelineSet};

/// The frame's globals (`MapGlobals` in `map_tile.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct GlobalsGpu {
    pub(crate) size: [f32; 2],
    /// The selected feature's layer plus one (0: none) and id.
    pub(crate) selected: [u32; 2],
    /// Premultiplied, in the target's encoding.
    pub(crate) background: [f32; 4],
    /// The highlight, premultiplied, in the target's encoding.
    pub(crate) highlight: [f32; 4],
    /// x: the highlight's widening, y: the pick's, in physical pixels; z:
    /// the stretch of y against x (1 unless a link stretches the map, #699
    /// phase 4).
    pub(crate) widen: [f32; 4],
    /// The colour bar's z range as hi/lo pairs (lower, then upper), log10
    /// on a log bar (#1041).
    pub(crate) ramp_range: [f32; 4],
    /// x: the colour bar's stop count; y: `RAMP_LOG` | `TARGET_SRGB`; z:
    /// the word of the value buffer where its stops start.
    pub(crate) ramp_info: [u32; 4],
    /// The colour bar's `nan_color`, premultiplied, in the target's
    /// encoding.
    pub(crate) nan_color: [f32; 4],
}

/// `MapGlobals::ramp_info.y`: the colour bar's scale is logarithmic.
pub(crate) const RAMP_LOG: u32 = 1;
/// `MapGlobals::ramp_info.y`: the target is sRGB-encoded, so mapped colours
/// convert to linear before blending.
pub(crate) const TARGET_SRGB: u32 = 2;

/// How a style colours one kind of geometry (`MAP_BY_*` in `map.wgsl`).
pub(crate) const BY_SINGLE: u32 = 0;
pub(crate) const BY_VALUE: u32 = 1;
pub(crate) const BY_CATEGORY: u32 = 2;

/// One style's value mappings (`MapValueStyle` in `map.wgsl`, #1041).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ValueStyleGpu {
    /// Lane bases of the fill, line and point colour columns and the size
    /// column.
    pub(crate) bases: [u32; 4],
    /// The rows each of those columns holds.
    pub(crate) rows: [u32; 4],
    /// The fill, line and point colourings (`BY_*`) and the size map's
    /// scale (`PointSizeScale` as the scatter's `SIZE_MAP_*`).
    pub(crate) modes: [u32; 4],
    /// The word of the value buffer where each colouring's category
    /// colours start.
    pub(crate) tables: [u32; 4],
    /// How many category colours each colouring has.
    pub(crate) counts: [u32; 4],
    /// The size map's domain as hi/lo pairs.
    pub(crate) size_domain: [f32; 4],
    /// The radii at the domain's ends, physical pixels.
    pub(crate) size_px: [f32; 4],
}

/// One draw record (`MapDraw` in `map_tile.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct DrawGpu {
    pub(crate) origin: [f32; 2],
    pub(crate) size: f32,
    pub(crate) buffer: f32,
    /// The section's streams as arena words (`MapDraw` in `map_tile.wgsl`),
    /// read from its table entry on the CPU so no vertex reads it.
    pub(crate) vertices: u32,
    /// A fill outline's edge flags instead, when `widths` byte 3 is 1.
    pub(crate) indices: u32,
    pub(crate) items: u32,
    pub(crate) starts: u32,
    /// Kind, index width and item width in bytes 0, 1 and 2; byte 3 is 1
    /// when `indices` holds a fill outline's edge flags.
    pub(crate) widths: u32,
    pub(crate) vertex_count: u32,
    pub(crate) style: u32,
    /// The section's item features as an arena word.
    pub(crate) features: u32,
    pub(crate) clip: [f32; 4],
}

/// One layer style (`MapStyle` in `map_tile.wgsl`): colours premultiplied,
/// in the target's encoding.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct StyleGpu {
    pub(crate) fill: [f32; 4],
    pub(crate) line: [f32; 4],
    pub(crate) point: [f32; 4],
    pub(crate) sizes: [f32; 4],
}

const _: () = assert!(
    std::mem::size_of::<GlobalsGpu>() == 112
        && std::mem::size_of::<DrawGpu>() == 64
        && std::mem::size_of::<StyleGpu>() == 64
        && std::mem::size_of::<ValueStyleGpu>() == 112
);

/// The pipeline a draw uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawKind {
    Fill,
    /// An opaque line (or outline).
    Line,
    /// A translucent line, whose joins blend once (`fs_line_joined`).
    LineJoined,
    Point,
    /// The selected feature's lines and fill outlines, over every layer.
    LineHighlight,
    /// The selected feature's points.
    PointHighlight,
}

/// One draw call: `vertices` vertices of record `record`, scissored to
/// `clip` (frame-local physical pixels).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawCall {
    pub(crate) kind: DrawKind,
    pub(crate) vertices: u32,
    pub(crate) record: u32,
    pub(crate) clip: Rect,
}

/// The decoration raster of a frame (title, legend, scale bar and the
/// selected decoration's selection box) with the fullscreen textured
/// pipelines that draw it over the tiles.
pub(crate) struct Overlay {
    pub(crate) layer: crate::annotation::LayerTexture,
    /// The single-sample pipeline: exports, and a single-sample host target.
    pub(crate) pipeline: wgpu::RenderPipeline,
    /// The host target's pipeline when it is multisampled.
    pub(crate) target: Option<wgpu::RenderPipeline>,
}

/// A prepared map chart (#699): an immutable snapshot of the visible tiles
/// at one camera, size and scale. Draw it with [`Self::draw`],
/// [`Self::draw_in`] or [`Self::draw_to`]. The tiles it draws stay in the
/// tile arena while the frame lives.
pub struct MapFrame {
    pub(crate) gpu: crate::RendererDevice,
    pub(crate) size: (u32, u32),
    /// The frame's size in logical pixels.
    pub(crate) logical: (u32, u32),
    /// Physical pixels per logical pixel.
    pub(crate) scale: f32,
    /// The decorations: the data area, the title, the legend and the scale
    /// bar.
    pub(crate) decorations: crate::HitMap<super::MapConfig>,
    /// The canvas and the data area, logical pixels: the annotation layer's
    /// anchor space (ratio anchors only).
    pub(crate) space: model::annotation::PixelSpace,
    pub(crate) overlay: Option<Overlay>,
    pub(crate) target: MapPipelineSet,
    pub(crate) export: MapPipelineSet,
    pub(crate) pick: MapPickSet,
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) calls: Vec<DrawCall>,
    /// The kept labels (#699 phase 5), drawn after every tile draw.
    pub(crate) labels: Option<super::labels::LabelDraw>,
    /// The visible tiles the source answered `Pending` for, each once.
    pub(crate) pending: Vec<super::TileId>,
    pub(crate) _globals: TrackedBuffer,
    pub(crate) _draws: TrackedBuffer,
    pub(crate) _styles: TrackedBuffer,
    /// The value mappings and their colours, one buffer (#1041).
    pub(crate) _values: TrackedBuffer,
    pub(crate) _arena: Arc<TrackedBuffer>,
    /// The tile arena keeps a `Weak` of this: while the frame lives, the
    /// tiles it draws are not evicted.
    pub(crate) _live: Arc<()>,
    /// The frame drawn offscreen at its prepare, on a browser that refuses
    /// viewports past the attachment (#987): [`Self::draw_to`] pastes the
    /// part on the target. `None` where frames draw directly.
    pub(crate) offscreen: Option<crate::renderer::DrawnOffscreen>,
}

impl std::fmt::Debug for MapFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapFrame")
            .field("size", &self.size)
            .field("draws", &self.calls.len())
            .field("pending", &self.pending.len())
            .finish_non_exhaustive()
    }
}

impl MapFrame {
    /// The frame's size in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// How many visible tiles the source answered
    /// [`super::TileReply::Pending`] for. Their places show the nearest
    /// ancestor the source had; prepare again once the tiles arrive.
    pub fn pending_tiles(&self) -> usize {
        self.pending.len()
    }

    /// The visible tiles the source answered
    /// [`super::TileReply::Pending`] for, each once, in the order the frame
    /// asked for them: a host that fetches tiles (over HTTP range requests,
    /// for example) fetches these, then prepares again. Sized by the tiles
    /// in view.
    pub fn pending_tile_ids(&self) -> &[super::TileId] {
        &self.pending
    }

    /// Draw the frame at the top-left corner of the pass's attachment, a
    /// target of the renderer's format and target sample count that is at
    /// least the frame's size.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let area = self.area_at([0, 0]);
        let target = crate::PaintTarget::new(self.size);
        self.record(pass, false, target, area);
        self.record_overlay(pass, false, target, area);
    }

    /// Draw the frame into `area` of the pass's attachment, a target of
    /// `target_size` physical pixels, as [`crate::RadialFrame::draw_in`]
    /// does: the viewport is `area`, which may reach past the target, and
    /// nothing outside it is touched. `area` has the frame's
    /// [`Self::size`]; another size records nothing and returns
    /// [`crate::FiggyError::StalePreparedFrame`].
    pub fn draw_in(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target_size: (u32, u32),
        area: Rect,
    ) -> crate::Result<()> {
        self.draw_to(pass, crate::PaintTarget::new(target_size), area)
    }

    /// [`Self::draw_in`] into a [`crate::PaintTarget`]: the target's size
    /// with the host's clip and a signed offset. The map keeps its place and
    /// size and is cut by the target and the clip (rule 11).
    pub fn draw_to(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: crate::PaintTarget,
        area: Rect,
    ) -> crate::Result<()> {
        if (area.width, area.height) != self.size {
            return Err(crate::FiggyError::StalePreparedFrame {
                reason: format!(
                    "map frame of {}x{} px drawn into an area of {}x{} px",
                    self.size.0, self.size.1, area.width, area.height
                ),
            });
        }
        if let Some(offscreen) = &self.offscreen {
            offscreen.paint(pass, target, area);
            return Ok(());
        }
        self.record(pass, false, target, area);
        self.record_overlay(pass, false, target, area);
        Ok(())
    }

    /// The frame drawn as [`Self::draw`] draws it, into a texture of its
    /// size with `blit`'s format, through `blit`'s samples (#987): what
    /// [`Self::draw_to`] pastes on a browser that refuses viewports past
    /// the attachment.
    pub(crate) fn draw_offscreen(
        &self,
        blit: &crate::renderer::OffscreenBlit,
    ) -> crate::Result<crate::renderer::DrawnOffscreen> {
        crate::renderer::DrawnOffscreen::draw(&self.gpu, blit, self.size, true, |pass| {
            let area = self.area_at([0, 0]);
            let target = crate::PaintTarget::new(self.size);
            self.record(pass, false, target, area);
            self.record_overlay(pass, false, target, area);
        })
    }

    /// Whether the frame was drawn offscreen at its prepare (#987). Test
    /// support.
    #[cfg(feature = "test-internals")]
    pub fn drawn_offscreen(&self) -> bool {
        self.offscreen.is_some()
    }

    /// The export's draw into its own multisampled target of the frame's
    /// size: the tiles, without the decorations.
    pub(crate) fn draw_export(&self, pass: &mut wgpu::RenderPass<'_>) {
        let area = self.area_at([0, 0]);
        self.record(pass, true, crate::PaintTarget::new(self.size), area);
    }

    /// The export's decorations, into its resolved single-sample target.
    pub(crate) fn draw_export_overlay(&self, pass: &mut wgpu::RenderPass<'_>) {
        let area = self.area_at([0, 0]);
        self.record_overlay(pass, true, crate::PaintTarget::new(self.size), area);
    }

    /// `true` when the frame draws decorations over its tiles.
    pub(crate) fn has_overlay(&self) -> bool {
        self.overlay.is_some()
    }

    /// Record the decoration raster into `area` of `target`, cut by the
    /// target and its clip, with the single-sample pipeline (`single`) or
    /// the host target's.
    fn record_overlay(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        single: bool,
        target: crate::PaintTarget,
        area: Rect,
    ) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let Some(clip) = target.clamp(area) else {
            return;
        };
        let pipeline = match (&overlay.target, single) {
            (Some(target), false) => target,
            _ => &overlay.pipeline,
        };
        target.set_viewport(pass, area);
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &overlay.layer.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    pub(crate) fn area_at(&self, [x, y]: [u32; 2]) -> Rect {
        Rect {
            x,
            y,
            width: self.size.0,
            height: self.size.1,
        }
    }

    /// Record every pickable draw into `area` of `target` with the pick
    /// pipelines: the layers without the background or the highlight.
    pub(crate) fn record_pick(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: crate::PaintTarget,
        area: Rect,
    ) {
        if target.clamp(area).is_none() {
            return;
        }
        target.set_viewport(pass, area);
        pass.set_bind_group(0, &self.bind_group, &[]);
        let mut bound = None;
        // Record 0 is the background.
        for call in self.calls.iter().filter(|c| c.record != 0) {
            let Some(pipeline) = self.pick.get(call.kind) else {
                continue;
            };
            let tile = Rect {
                x: area.x.saturating_add(call.clip.x),
                y: area.y.saturating_add(call.clip.y),
                width: call.clip.width,
                height: call.clip.height,
            };
            let Some(scissor) = target.clamp(tile) else {
                continue;
            };
            if bound != Some(call.kind) {
                pass.set_pipeline(pipeline);
                bound = Some(call.kind);
            }
            pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
            pass.draw(0..call.vertices, call.record..call.record + 1);
        }
        if let Some(labels) = &self.labels {
            self.record_labels(pass, &labels.pipelines.pick, target, area);
        }
    }

    /// Record the kept labels with `pipeline` into `area` of `target`,
    /// scissored to the data area cut by the target and its clip.
    fn record_labels(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        target: crate::PaintTarget,
        area: Rect,
    ) {
        let Some(labels) = &self.labels else {
            return;
        };
        let data = Rect {
            x: area.x.saturating_add(labels.area.x),
            y: area.y.saturating_add(labels.area.y),
            ..labels.area
        };
        let Some(scissor) = target.clamp(data) else {
            return;
        };
        pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
        labels.record(pass, pipeline);
    }

    /// Record every draw into `area` of `target`, each scissored to its
    /// tile's rectangle cut by the area, the target and its clip.
    fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        export: bool,
        target: crate::PaintTarget,
        area: Rect,
    ) {
        let pipelines = if export { &self.export } else { &self.target };
        if target.clamp(area).is_none() {
            return;
        }
        target.set_viewport(pass, area);
        pass.set_bind_group(0, &self.bind_group, &[]);
        let mut bound = None;
        for call in &self.calls {
            let tile = Rect {
                x: area.x.saturating_add(call.clip.x),
                y: area.y.saturating_add(call.clip.y),
                width: call.clip.width,
                height: call.clip.height,
            };
            let Some(scissor) = target.clamp(tile) else {
                continue;
            };
            if bound != Some(call.kind) {
                pass.set_pipeline(pipelines.get(call.kind));
                bound = Some(call.kind);
            }
            pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
            pass.draw(0..call.vertices, call.record..call.record + 1);
        }
        if let Some(labels) = &self.labels {
            let pipeline = if export {
                labels.pipelines.export_pipeline()
            } else {
                &labels.pipelines.target
            };
            self.record_labels(pass, pipeline, target, area);
        }
    }
}
