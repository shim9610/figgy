//! The builders [`Plot`](crate::Plot) and
//! [`MonotonicPlot`](crate::MonotonicPlot) share, named as egui_plot names
//! them where a figgy feature matches.

use std::hash::{Hash, Hasher};

use crate::FiggyStyle;

/// Where the legend sits in the plot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Corner {
    /// The top left corner.
    LeftTop,
    /// The top right corner.
    #[default]
    RightTop,
    /// The bottom left corner.
    LeftBottom,
    /// The bottom right corner.
    RightBottom,
}

/// The plot's legend: one entry per item. Click an entry to hide or show
/// its item; drag the legend to move it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Legend {
    pub(crate) position: Corner,
}

impl Legend {
    /// The legend in `corner`.
    pub fn position(mut self, corner: Corner) -> Self {
        self.position = corner;
        self
    }
}

/// When a plot with automatic bounds asks the renderer to fit them again
/// after its data changed.
///
/// The renderer always chooses the bounds, from the columns' statistics.
/// This only decides when the plot asks. A fit rewrites the axes, so the
/// grid and the axis labels are drawn again; asking on every data revision
/// makes every changed frame pay for that and lets the axes jitter with
/// the data. Bounds the host fixed with `default_x_bounds` and
/// `default_y_bounds`, and bounds the user chose with a pan or zoom, are
/// never fitted, whatever the policy. Every policy fits on the first data,
/// on a double click, and when the plot's items change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AutoFit {
    /// Fit when the data's extent changes, growing or shrinking: the axes
    /// follow the data. A revision whose extent is the same asks nothing.
    Always,
    /// Fit only when the data leaves the bounds shown. The bounds grow and
    /// shrink again only on a reset (a double click), so the axes hold
    /// still while the data moves inside them. The default.
    #[default]
    Grow,
    /// Fit on the first data and on a reset (a double click) only. Later
    /// data that leaves the bounds is not followed: the bounds stay and the
    /// data outside them is clipped at the plot's edge.
    Once,
}

/// The builders' values.
#[derive(Clone, Debug)]
pub(crate) struct Options {
    pub(crate) title: Option<String>,
    pub(crate) x_label: Option<String>,
    pub(crate) y_label: Option<String>,
    pub(crate) legend: Option<Legend>,
    pub(crate) include_x: Option<[f64; 2]>,
    pub(crate) include_y: Option<[f64; 2]>,
    pub(crate) default_x: Option<[f64; 2]>,
    pub(crate) default_y: Option<[f64; 2]>,
    pub(crate) allow_zoom: egui::Vec2b,
    pub(crate) allow_drag: egui::Vec2b,
    pub(crate) allow_scroll: egui::Vec2b,
    /// What a primary drag on the plot does, until a tool is chosen.
    pub(crate) primary_drag: crate::DragAction,
    /// What a secondary drag on the plot does.
    pub(crate) secondary_drag: crate::DragAction,
    /// The widget's own zoom modifiers; `None` follows egui's.
    pub(crate) zoom_modifiers: Option<crate::ZoomModifiers>,
    /// Which inputs the widget consumes.
    pub(crate) input: crate::InputPolicy,
    pub(crate) allow_double_click_reset: bool,
    /// A primary drag on an axis's tick labels zooms that axis.
    pub(crate) allow_axis_zoom_drag: egui::Vec2b,
    pub(crate) allow_plot_area_edit: bool,
    pub(crate) show_grid: bool,
    pub(crate) show_tooltip: bool,
    pub(crate) link_axis: Option<(egui::Id, [bool; 2])>,
    pub(crate) link_cursor: Option<(egui::Id, [bool; 2])>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) view_aspect: Option<f32>,
    pub(crate) style: Option<FiggyStyle>,
    /// The plot is on polar axes: navigation acts on the radius only.
    pub(crate) polar: bool,
    /// The plot is a 3D box: a drag orbits, a zoom moves the camera.
    pub(crate) three_d: bool,
    /// A live plot starts following its newest samples.
    pub(crate) follow: bool,
    /// When automatic bounds are fitted again after a data change.
    pub(crate) auto_fit: AutoFit,
    /// The user may select, move and resize the plot's typesetting.
    pub(crate) edit_decorations: bool,
    /// The tool row in the plot's corner.
    pub(crate) toolbox: bool,
    /// The pointer over the plot asks a hover pick.
    pub(crate) hover: bool,
    /// A click selects data; the arrow keys and Escape step and clear it.
    pub(crate) select: bool,
    /// A frame's error is drawn in the plot's rectangle.
    pub(crate) show_errors: bool,
    /// Never evicted to make room for another plot's data.
    pub(crate) keep_alive: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: None,
            x_label: None,
            y_label: None,
            legend: None,
            include_x: None,
            include_y: None,
            default_x: None,
            default_y: None,
            allow_zoom: egui::Vec2b::TRUE,
            allow_drag: egui::Vec2b::TRUE,
            allow_scroll: egui::Vec2b::TRUE,
            primary_drag: crate::DragAction::Pan,
            secondary_drag: crate::DragAction::BoxZoom,
            zoom_modifiers: None,
            input: crate::InputPolicy::default(),
            allow_double_click_reset: true,
            allow_axis_zoom_drag: egui::Vec2b::TRUE,
            allow_plot_area_edit: false,
            show_grid: true,
            show_tooltip: true,
            link_axis: None,
            link_cursor: None,
            width: None,
            height: None,
            view_aspect: None,
            style: None,
            polar: false,
            three_d: false,
            follow: true,
            auto_fit: AutoFit::default(),
            edit_decorations: false,
            toolbox: false,
            hover: true,
            select: true,
            show_errors: true,
            keep_alive: false,
        }
    }
}

impl Options {
    /// The fingerprint of what the options write into the document.
    pub(crate) fn hash_document(&self, hasher: &mut impl Hasher) {
        self.title.hash(hasher);
        self.x_label.hash(hasher);
        self.y_label.hash(hasher);
        self.legend.hash(hasher);
        self.show_grid.hash(hasher);
    }

    /// `range` widened to hold `value`.
    pub(crate) fn include(range: Option<[f64; 2]>, value: f64) -> Option<[f64; 2]> {
        if !value.is_finite() {
            return range;
        }
        Some(match range {
            Some([min, max]) => [min.min(value), max.max(value)],
            None => [value, value],
        })
    }
}

/// A widget's id: its id source, resolved at `show` in the parent `Ui`'s
/// id scope as egui's own widgets are (`Ui::make_persistent_id`), or the
/// id the host set with `.id(..)`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WidgetId {
    id_source: egui::Id,
    explicit: Option<egui::Id>,
}

impl WidgetId {
    pub(crate) fn new(id_source: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_source: egui::Id::unique(id_source),
            explicit: None,
        }
    }

    pub(crate) fn with(self, id: egui::Id) -> Self {
        Self {
            explicit: Some(id),
            ..self
        }
    }

    /// The id in `ui`: two widgets with one id source in different windows,
    /// loops or scopes get different ids.
    pub(crate) fn resolve(&self, ui: &egui::Ui) -> egui::Id {
        self.explicit
            .unwrap_or_else(|| ui.make_persistent_id(self.id_source))
    }
}

/// The builder methods of a plot type, generated for every plot: what
/// the plot writes into its document, then how it takes input.
macro_rules! plot_builders {
    ($plot:ty) => {
        $crate::options::document_builders!($plot);
        $crate::options::interaction_builders!($plot);
    };
}

/// The builders of what a plot writes into its own document (text,
/// legend, grid, style, bounds and their fit): not on a [`Figure`](crate::Figure),
/// whose builder writes its document.
macro_rules! document_builders {
    ($plot:ty) => {
        impl $plot {
            /// A title above the plot.
            pub fn title(mut self, title: impl Into<String>) -> Self {
                self.options.title = Some(title.into());
                self
            }
            /// The x axis' label.
            pub fn x_axis_label(mut self, label: impl Into<String>) -> Self {
                self.options.x_label = Some(label.into());
                self
            }
            /// The y axis' label.
            pub fn y_axis_label(mut self, label: impl Into<String>) -> Self {
                self.options.y_label = Some(label.into());
                self
            }
            /// Shows a legend.
            pub fn legend(mut self, legend: $crate::Legend) -> Self {
                self.options.legend = Some(legend);
                self
            }
            /// Keeps `x` in the automatic bounds.
            pub fn include_x(mut self, x: impl Into<f64>) -> Self {
                self.options.include_x =
                    $crate::options::Options::include(self.options.include_x, x.into());
                self
            }
            /// Keeps `y` in the automatic bounds.
            pub fn include_y(mut self, y: impl Into<f64>) -> Self {
                self.options.include_y =
                    $crate::options::Options::include(self.options.include_y, y.into());
                self
            }
            /// The x bounds the plot starts at and resets to, instead of
            /// fitting the data.
            pub fn default_x_bounds(mut self, min: f64, max: f64) -> Self {
                self.options.default_x = Some([min, max]);
                self
            }
            /// The y bounds the plot starts at and resets to, instead of
            /// fitting the data.
            pub fn default_y_bounds(mut self, min: f64, max: f64) -> Self {
                self.options.default_y = Some([min, max]);
                self
            }
            /// When the automatic bounds are fitted again after the data
            /// changed (default: [`AutoFit::Grow`](crate::AutoFit::Grow),
            /// only when the data leaves the bounds shown).
            pub fn auto_fit(mut self, policy: $crate::AutoFit) -> Self {
                self.options.auto_fit = policy;
                self
            }
            /// Shows the grid (default: on).
            pub fn show_grid(mut self, on: bool) -> Self {
                self.options.show_grid = on;
                self
            }
            /// The style: egui's visuals
            /// ([`FiggyStyle::from_visuals`](crate::FiggyStyle::from_visuals))
            /// or a figgy theme family.
            pub fn style(mut self, style: $crate::FiggyStyle) -> Self {
                self.options.style = Some(style);
                self
            }
        }
    };
}

/// The builders of how a widget takes input, its size and its errors:
/// on every plot and on a [`Figure`](crate::Figure).
macro_rules! interaction_builders {
    ($plot:ty) => {
        impl $plot {
            /// Zoom with Ctrl + scroll or a pinch (default: on), per axis:
            /// a `bool` sets both, `[x, y]` each. Over an axis's tick
            /// labels the zoom moves only that axis; inside the plot,
            /// Ctrl + Shift + scroll zooms only x and Ctrl + Alt + scroll
            /// only y (egui's horizontal and vertical scroll modifiers).
            pub fn allow_zoom(mut self, on: impl Into<egui::Vec2b>) -> Self {
                self.options.allow_zoom = on.into();
                self
            }
            /// Pan by dragging the plot (default: on), per axis as
            /// [`Self::allow_zoom`].
            pub fn allow_drag(mut self, on: impl Into<egui::Vec2b>) -> Self {
                self.options.allow_drag = on.into();
                self
            }
            /// Pan by scrolling (default: on), per axis as
            /// [`Self::allow_zoom`].
            pub fn allow_scroll(mut self, on: impl Into<egui::Vec2b>) -> Self {
                self.options.allow_scroll = on.into();
                self
            }
            /// The modifiers this widget zooms with, in place of egui's
            /// `InputOptions` ([`ZoomModifiers`](crate::ZoomModifiers)).
            pub fn zoom_modifiers(mut self, modifiers: $crate::ZoomModifiers) -> Self {
                self.options.zoom_modifiers = Some(modifiers);
                self
            }
            /// Which inputs the widget consumes and which it leaves to its
            /// parent ([`InputPolicy`](crate::InputPolicy)).
            pub fn input_policy(mut self, policy: $crate::InputPolicy) -> Self {
                self.options.input = policy;
                self
            }
            /// Whether the widget takes the scroll that pans
            /// ([`InputPolicy::scroll`](crate::InputPolicy::scroll)).
            pub fn scroll_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.scroll = propagation;
                self
            }
            /// Whether the widget takes a zoom
            /// ([`InputPolicy::zoom`](crate::InputPolicy::zoom)).
            pub fn zoom_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.zoom = propagation;
                self
            }
            /// Whether the widget takes a primary drag
            /// ([`InputPolicy::primary_drag`](crate::InputPolicy::primary_drag)).
            pub fn primary_drag_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.primary_drag = propagation;
                self
            }
            /// Whether the widget takes a secondary drag
            /// ([`InputPolicy::secondary_drag`](crate::InputPolicy::secondary_drag)).
            pub fn secondary_drag_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.secondary_drag = propagation;
                self
            }
            /// Whether the widget takes a click
            /// ([`InputPolicy::click`](crate::InputPolicy::click)).
            pub fn click_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.click = propagation;
                self
            }
            /// Whether the widget takes a double click
            /// ([`InputPolicy::double_click`](crate::InputPolicy::double_click)).
            pub fn double_click_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.double_click = propagation;
                self
            }
            /// Whether the widget takes the arrow keys and Escape
            /// ([`InputPolicy::keys`](crate::InputPolicy::keys)).
            pub fn key_propagation(mut self, propagation: $crate::Propagation) -> Self {
                self.options.input.keys = propagation;
                self
            }
            /// Let the user select, move and resize the plot's typesetting
            /// with the pointer: the title, the legend, the axes with their
            /// tick labels and titles, the colour bar, the plot area and the
            /// annotations (default: off).
            ///
            /// A plot is locked by default: none of these takes the pointer
            /// or shows a selection box, so a click or drag on an axis
            /// moves nothing. A drag that starts on one pans the plot where
            /// panning applies. Panning, zooming, the reset, hover, the
            /// data selection, the arrow keys and a legend click to hide an
            /// item work either way.
            pub fn edit_decorations(mut self, on: bool) -> Self {
                self.options.edit_decorations = on;
                self
            }
            /// Return to the automatic bounds on a double click (default: on).
            pub fn allow_double_click_reset(mut self, on: bool) -> Self {
                self.options.allow_double_click_reset = on;
                self
            }
            /// Let a drag on the plot move the plot area, and its edges
            /// resize it, instead of panning (default: off).
            pub fn allow_plot_area_edit(mut self, on: bool) -> Self {
                self.options.allow_plot_area_edit = on;
                self
            }
            /// Shows the hover tooltip (default: on).
            pub fn show_tooltip(mut self, on: bool) -> Self {
                self.options.show_tooltip = on;
                self
            }
            /// Pick the datum under the pointer (default: on): the tooltip
            /// and [`PlotResponse::hovered_data`](crate::PlotResponse::hovered_data).
            /// Off, the pointer asks the renderer for nothing.
            ///
            /// With [`Self::select`] off too the plot never asks a pick.
            /// Under the renderer's on-demand ink masks ([#569](https://github.com/shim9610/figgy/issues/569)) it then draws
            /// none either; on figgy-renderer 0.19 the chart's prepare still
            /// draws them.
            pub fn hover(mut self, on: bool) -> Self {
                self.options.hover = on;
                self
            }
            /// Select data with a click, and step and clear the selection
            /// with the arrow keys and Escape (default: on). Off, a press
            /// asks no pick: a click selects nothing and, with the
            /// typesetting unlocked, value labels are not dragged.
            pub fn select(mut self, on: bool) -> Self {
                self.options.select = on;
                self
            }
            /// Keep the plot's GPU data while it is not shown (default:
            /// off). A plot not shown stays resident either way, so a tab
            /// switch is fast; when another plot's upload would not fit,
            /// the context frees the plots not shown, least recently shown
            /// first. A plot kept alive is never freed that way;
            /// [`FiggyContext::clear_unused`](crate::FiggyContext::clear_unused)
            /// frees it all the same.
            pub fn keep_alive(mut self, on: bool) -> Self {
                self.options.keep_alive = on;
                self
            }
            /// Draw a frame's error in the plot's rectangle, in egui's
            /// error colour (default: on). While an upload is refused, or
            /// the plot has no chart, the rectangle shows only the message.
            /// The error is reported in
            /// [`PlotResponse::error`](crate::PlotResponse::error) either
            /// way.
            pub fn show_errors(mut self, on: bool) -> Self {
                self.options.show_errors = on;
                self
            }
            /// The plot's width, in points (default: the space left).
            pub fn width(mut self, width: f32) -> Self {
                self.options.width = Some(width);
                self
            }
            /// The plot's height, in points (default: the space left).
            pub fn height(mut self, height: f32) -> Self {
                self.options.height = Some(height);
                self
            }
            /// The plot's width over its height, for a height that follows
            /// the width.
            pub fn view_aspect(mut self, aspect: f32) -> Self {
                self.options.view_aspect = Some(aspect);
                self
            }
        }
    };
}

macro_rules! rectangular_builders {
    ($plot:ty) => {
        impl $plot {
            /// A small row of tools in the plot's top right corner (default:
            /// off): Pan, Box (a primary drag zooms to its box), X and Y (a
            /// primary drag zooms that axis to its span), Sx and Sy (a
            /// primary drag scales that axis while it moves) and Fit (back
            /// to the automatic bounds). The chosen tool decides what a primary
            /// drag does; the secondary drag's box zoom stays. The tools sit
            /// in a 22 pt band above the chart; a plot under 102 pt tall
            /// shows none, so its data area is never squeezed out. Rectangular
            /// plots only: a polar plot, a radar chart or a 3D plot shows
            /// none.
            pub fn toolbox(mut self, on: bool) -> Self {
                self.options.toolbox = on;
                self
            }

            /// A primary drag on an axis's tick labels zooms that axis
            /// (default: on, as in egui_plot): right or down zooms in,
            /// about the point the drag started at. `bool` or `[x, y]`.
            /// The typesetting unlocked (`edit_decorations`), the drag
            /// moves the labels instead. With both drags off
            /// (`primary_drag(DragAction::None)` and
            /// `secondary_drag(DragAction::None)`) the plot senses no drag
            /// at all, so this one is off too and every drag reaches the
            /// parent.
            pub fn allow_axis_zoom_drag(mut self, on: impl Into<egui::Vec2b>) -> Self {
                self.options.allow_axis_zoom_drag = on.into();
                self
            }

            /// Zoom to a box dragged with the secondary button (default: on):
            /// an alias of `.secondary_drag(DragAction::BoxZoom)` when on and
            /// `.secondary_drag(DragAction::None)` when off.
            pub fn allow_boxed_zoom(mut self, on: bool) -> Self {
                self.options.secondary_drag = if on {
                    $crate::DragAction::BoxZoom
                } else {
                    $crate::DragAction::None
                };
                self
            }

            /// What a drag with the primary button does on a rectangular
            /// plot (default [`DragAction::Pan`](crate::DragAction::Pan)).
            /// With this and the secondary drag both
            /// [`DragAction::None`](crate::DragAction::None), the plot
            /// senses no drag: the tick-label drag zoom is off too, and
            /// every drag reaches the parent.
            /// A tool chosen at run time (the toolbox or
            /// `set_primary_drag`) takes its place until reset.
            pub fn primary_drag(mut self, action: $crate::DragAction) -> Self {
                self.options.primary_drag = action;
                self
            }

            /// What a drag with the secondary button does on a rectangular
            /// plot (default [`DragAction::BoxZoom`](crate::DragAction::BoxZoom)).
            pub fn secondary_drag(mut self, action: $crate::DragAction) -> Self {
                self.options.secondary_drag = action;
                self
            }

            /// Sets the primary drag action of the plot `id` from code: an
            /// app's own toolbar, or the built-in toolbox, which shares this
            /// state. It holds until set again or reset; read it back from
            /// [`PlotResponse::primary_drag`](crate::PlotResponse::primary_drag).
            /// The state is the id's, whatever the widget: the example
            /// calls `Plot`'s, and this widget's sets the same.
            ///
            /// ```no_run
            /// # fn ui(ui: &mut egui::Ui) {
            /// use egui_figure::{DragAction, Plot};
            ///
            /// // An id set on the plot, so the toolbar knows it before `show`.
            /// let id = egui::Id::unique("chart");
            /// if ui.button("Zoom X").clicked() {
            ///     Plot::set_primary_drag(ui.ctx(), id, DragAction::ZoomX);
            /// }
            /// Plot::new("chart").id(id).show(ui, |plot| {
            ///     // items
            /// });
            /// # }
            /// ```
            pub fn set_primary_drag(ctx: &egui::Context, id: egui::Id, action: $crate::DragAction) {
                $crate::shell::request_primary_drag(ctx, id, Some(action));
            }

            /// Returns the plot `id`'s primary drag to the builder's
            /// `.primary_drag(..)`.
            pub fn reset_primary_drag(ctx: &egui::Context, id: egui::Id) {
                $crate::shell::request_primary_drag(ctx, id, None);
            }

            /// Links the bounds of the plots in group `group` on the axes
            /// `axes` names (`[x, y]`): panning or zooming one moves the
            /// others.
            pub fn link_axis(
                mut self,
                group: impl std::hash::Hash + std::fmt::Debug,
                axes: [bool; 2],
            ) -> Self {
                self.options.link_axis = Some((egui::Id::unique(group), axes));
                self
            }

            /// Links the cursor of the plots in group `group` on the axes
            /// `axes` names: the pointer over one draws a line in the others.
            pub fn link_cursor(
                mut self,
                group: impl std::hash::Hash + std::fmt::Debug,
                axes: [bool; 2],
            ) -> Self {
                self.options.link_cursor = Some((egui::Id::unique(group), axes));
                self
            }
        }
    };
}

pub(crate) use document_builders;
pub(crate) use interaction_builders;
pub(crate) use plot_builders;
pub(crate) use rectangular_builders;

/// A host's edit of a document the widget built ([`PlotUi::configure`](crate::PlotUi::configure)
/// and the items' `configure`): run once, on the frame the widget writes
/// the document, after the widget's own writes. Held for the frame only;
/// the widget keeps its `revision`, in the document's fingerprint, and
/// nothing of what it writes.
pub(crate) struct Edit<'a, T: ?Sized> {
    pub(crate) revision: u64,
    pub(crate) edit: Box<dyn FnOnce(&mut T) + 'a>,
}

impl<'a, T: ?Sized> Edit<'a, T> {
    pub(crate) fn new(revision: u64, edit: impl FnOnce(&mut T) + 'a) -> Self {
        Self {
            revision,
            edit: Box::new(edit),
        }
    }

    /// Runs the edit on `target`.
    pub(crate) fn apply(self, target: &mut T) {
        (self.edit)(target);
    }
}

/// A widget's `configure`: the door to its whole document in the renderer
/// (`$doc`), for what the widget's builders do not set.
macro_rules! ui_configure {
    ($ui:ident, $doc:ty, $what:literal) => {
        impl<'a> $ui<'a> {
            #[doc = concat!("Edits the ", $what, " the widget builds, after the widget has")]
            /// written it: a setting of the renderer's document the builders
            /// do not offer (a broken axis, a fill pattern, whole markers at
            /// the plot's edge). `edit` runs on the frame the widget writes
            /// its document (the first show, a change of its builders, items
            /// or style, an egui theme switch, or of `revision`) and not
            /// otherwise: change `revision` when what it writes changes.
            /// Nothing of it is kept: it writes into the one document the
            /// renderer holds, and is the widget's again on the next write.
            ///
            /// The widget owns where it is drawn (the chart area), the
            /// series list, the axes' ranges and categories and, without a
            /// host style, the chrome's colours: an edit of the chart area is
            /// undone, the ranges follow the fit and the user's navigation
            /// (set them with `default_x_bounds` and `include_x`), and a
            /// later style or theme write replaces colours, after which the
            /// edit runs again. An edit the renderer refuses is the widget's
            /// error ([`Error::Renderer`](crate::Error::Renderer)), shown in
            /// its rectangle, and the widget draws without it.
            pub fn configure(&mut self, revision: u64, edit: impl FnOnce(&mut $doc) + 'a) {
                self.edit = Some($crate::options::Edit::new(revision, edit));
            }
        }
    };
}
pub(crate) use ui_configure;
