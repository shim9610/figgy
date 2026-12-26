//! How a widget takes its input: what each drag does, which modifiers
//! zoom, and which inputs it consumes or leaves to its parent ([#596](https://github.com/shim9610/figgy/issues/596)).

/// What a drag on the plot does. Set per button with `.primary_drag(..)`
/// and `.secondary_drag(..)` on the rectangular widgets (`Plot`,
/// `MonotonicPlot`); polar, radar and 3D plots keep their own drags.
///
/// ```
/// # fn ui(ui: &mut egui::Ui) {
/// use egui_figure::{DragAction, Plot};
///
/// // The left button zooms to a box, the right button pans.
/// Plot::new("drags")
///     .primary_drag(DragAction::BoxZoom)
///     .secondary_drag(DragAction::Pan)
///     .show(ui, |_plot_ui| {});
/// # }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DragAction {
    /// Pans the view (the primary button's default).
    #[default]
    Pan,
    /// Zooms to the dragged box (the secondary button's default).
    BoxZoom,
    /// Zooms x to the dragged span; y stays.
    ZoomX,
    /// Zooms y to the dragged span; x stays.
    ZoomY,
    /// Scales x while dragging, about the point the drag started at: right
    /// zooms in, left out, as a drag on the x tick labels does.
    ScaleX,
    /// Scales y while dragging, about the point the drag started at: down
    /// zooms in, up out, as a drag on the y tick labels does.
    ScaleY,
    /// Does nothing: the drag is not the widget's.
    None,
    /// Draws a free lasso; on release the plot selects the rows of its
    /// point and line series drawn inside it (#684), and highlights them.
    /// Shift adds to the selection, Alt subtracts from it, both keep only
    /// the rows in both; Escape clears it. Read the rows with
    /// [`FiggyContext::region_selection`](crate::FiggyContext::region_selection).
    Lasso,
    /// Draws a box and selects the rows inside it, as
    /// [`Self::Lasso`] does.
    BoxSelect,
}

impl DragAction {
    /// The axes a box dragged with this action zooms; `None` for a pan or
    /// no action.
    pub(crate) fn box_axes(self) -> Option<[bool; 2]> {
        match self {
            Self::BoxZoom => Some([true, true]),
            Self::ZoomX => Some([true, false]),
            Self::ZoomY => Some([false, true]),
            Self::Pan
            | Self::None
            | Self::ScaleX
            | Self::ScaleY
            | Self::Lasso
            | Self::BoxSelect => None,
        }
    }

    /// Whether a drag with this action selects rows: `Some(true)` for a
    /// lasso, `Some(false)` for a box.
    pub(crate) fn region_lasso(self) -> Option<bool> {
        match self {
            Self::Lasso => Some(true),
            Self::BoxSelect => Some(false),
            _ => None,
        }
    }

    /// The axis a continuous scale drags, for `ScaleX` and `ScaleY`.
    pub(crate) fn scale_axis(self) -> Option<usize> {
        match self {
            Self::ScaleX => Some(0),
            Self::ScaleY => Some(1),
            _ => None,
        }
    }
}

/// The modifiers a widget zooms with, in place of egui's
/// [`InputOptions`](egui::InputOptions) (`zoom_modifier`,
/// `horizontal_scroll_modifier`, `vertical_scroll_modifier`), which decide
/// when this is unset.
///
/// With these set, the widget reads the wheel itself (`InputState::events`,
/// scaled by egui's `scroll_zoom_speed`): `zoom` held zooms both axes,
/// `zoom` and `x_only` x alone, `zoom` and `y_only` y alone. A pinch still
/// zooms both axes.
///
/// ```
/// # fn ui(ui: &mut egui::Ui) {
/// use egui_figure::{Plot, ZoomModifiers};
///
/// // Alt + wheel zooms; Alt + Shift + wheel zooms x only.
/// let modifiers = ZoomModifiers::new(egui::Modifiers::ALT)
///     .x_only(egui::Modifiers::SHIFT)
///     .y_only(egui::Modifiers::CTRL);
/// Plot::new("zoom").zoom_modifiers(modifiers).show(ui, |_plot_ui| {});
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ZoomModifiers {
    /// Held with the wheel, zooms.
    pub zoom: egui::Modifiers,
    /// Held with `zoom`, zooms only x.
    pub x_only: egui::Modifiers,
    /// Held with `zoom`, zooms only y.
    pub y_only: egui::Modifiers,
}

impl ZoomModifiers {
    /// `zoom` zooms both axes. Until set, Shift picks x alone and Alt y
    /// alone (egui's horizontal and vertical scroll modifiers); where
    /// `zoom` holds Alt itself, Ctrl picks y alone.
    pub fn new(zoom: egui::Modifiers) -> Self {
        Self {
            zoom,
            x_only: egui::Modifiers::SHIFT,
            y_only: if zoom.alt {
                egui::Modifiers::CTRL
            } else {
                egui::Modifiers::ALT
            },
        }
    }

    /// The modifier that, held with `zoom`, zooms only x.
    pub fn x_only(mut self, modifiers: egui::Modifiers) -> Self {
        self.x_only = modifiers;
        self
    }

    /// The modifier that, held with `zoom`, zooms only y.
    pub fn y_only(mut self, modifiers: egui::Modifiers) -> Self {
        self.y_only = modifiers;
        self
    }

    /// The axes `held` zooms, or `None` when it is not a zoom.
    pub(crate) fn axes(self, held: egui::Modifiers) -> Option<[bool; 2]> {
        if !held.contains(self.zoom) {
            return None;
        }
        // The modifiers beyond the zoom's pick an axis.
        let extra = egui::Modifiers {
            alt: held.alt && !self.zoom.alt,
            ctrl: held.ctrl && !self.zoom.ctrl,
            shift: held.shift && !self.zoom.shift,
            mac_cmd: held.mac_cmd && !self.zoom.mac_cmd,
            command: held.command && !self.zoom.command,
        };
        let x = !self.x_only.is_none() && extra.contains(self.x_only);
        let y = !self.y_only.is_none() && extra.contains(self.y_only);
        Some(match (x, y) {
            (true, false) => [true, false],
            (false, true) => [false, true],
            _ => [true, true],
        })
    }
}

/// Whether a widget takes an input or leaves it to its parent.
///
/// ```
/// # fn ui(ui: &mut egui::Ui) {
/// use egui_figure::{Plot, Propagation};
///
/// // Inside a ScrollArea: the wheel always scrolls the page.
/// egui::ScrollArea::vertical().show(ui, |ui| {
///     Plot::new("in a page")
///         .height(240.0)
///         .scroll_propagation(Propagation::PassThrough)
///         .show(ui, |_plot_ui| {});
/// });
/// # }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Propagation {
    /// The widget acts on the input and takes it only when it used it: a
    /// scroll on an axis it cannot move, or one a limit stopped, is left to
    /// the parent. The default for every input.
    #[default]
    ConsumeWhenUsed,
    /// The widget ignores the input; the parent sees it.
    PassThrough,
    /// The widget takes the input whenever the pointer is over it, used or
    /// not.
    AlwaysConsume,
}

impl Propagation {
    /// Whether the widget acts on the input at all.
    pub(crate) fn acts(self) -> bool {
        self != Self::PassThrough
    }
}

/// Which inputs a widget consumes, per kind. Every kind defaults to
/// [`Propagation::ConsumeWhenUsed`].
///
/// egui decides some of these per widget rather than per input: drags and
/// clicks through the response's `Sense`, so a drag kind passes through
/// only when its action is [`DragAction::None`] or its policy is
/// [`Propagation::PassThrough`], and the other button's drag passes through
/// too. A pinch or Ctrl + scroll zoom cannot be hidden from a parent that
/// reads `zoom_delta()` (egui keeps that factor private); with egui's
/// modifiers it never reaches a `ScrollArea`'s scroll either way.
///
/// ```
/// # fn ui(ui: &mut egui::Ui) {
/// use egui_figure::{InputPolicy, Plot, Propagation};
///
/// let policy = InputPolicy::default()
///     .scroll(Propagation::PassThrough)
///     .keys(Propagation::PassThrough);
/// Plot::new("policy").input_policy(policy).show(ui, |_plot_ui| {});
/// # }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct InputPolicy {
    /// The wheel or a two-finger scroll that pans.
    pub scroll: Propagation,
    /// Ctrl + scroll or a pinch (or the widget's own zoom modifiers).
    pub zoom: Propagation,
    /// A drag with the primary button.
    pub primary_drag: Propagation,
    /// A drag with the secondary button.
    pub secondary_drag: Propagation,
    /// A click: data selection and the legend's hide and show.
    pub click: Propagation,
    /// A double click: the reset to the automatic bounds.
    pub double_click: Propagation,
    /// The arrow keys and Escape, while the widget has focus.
    pub keys: Propagation,
}

impl InputPolicy {
    /// Sets [`Self::scroll`].
    pub fn scroll(mut self, propagation: Propagation) -> Self {
        self.scroll = propagation;
        self
    }

    /// Sets [`Self::zoom`].
    pub fn zoom(mut self, propagation: Propagation) -> Self {
        self.zoom = propagation;
        self
    }

    /// Sets [`Self::primary_drag`].
    pub fn primary_drag(mut self, propagation: Propagation) -> Self {
        self.primary_drag = propagation;
        self
    }

    /// Sets [`Self::secondary_drag`].
    pub fn secondary_drag(mut self, propagation: Propagation) -> Self {
        self.secondary_drag = propagation;
        self
    }

    /// Sets [`Self::click`].
    pub fn click(mut self, propagation: Propagation) -> Self {
        self.click = propagation;
        self
    }

    /// Sets [`Self::double_click`].
    pub fn double_click(mut self, propagation: Propagation) -> Self {
        self.double_click = propagation;
        self
    }

    /// Sets [`Self::keys`].
    pub fn keys(mut self, propagation: Propagation) -> Self {
        self.keys = propagation;
        self
    }
}

/// The inputs a widget took this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Consumed {
    /// The scroll taken on x and on y: zeroed in egui's
    /// `smooth_scroll_delta`, so a parent `ScrollArea` does not see it.
    pub scroll: [bool; 2],
    /// A zoom the widget used.
    pub zoom: bool,
    /// The primary button's drag.
    pub primary_drag: bool,
    /// The secondary button's drag.
    pub secondary_drag: bool,
    /// A click.
    pub click: bool,
    /// A double click.
    pub double_click: bool,
    /// The arrow keys or Escape, taken with `InputState::consume_key`.
    pub keys: bool,
}

/// What a widget did with its input this frame, so its parent can react.
///
/// ```
/// # fn ui(ui: &mut egui::Ui) {
/// use egui_figure::Plot;
///
/// let response = Plot::new("report").show(ui, |_plot_ui| {});
/// if response.interaction.view_changed {
///     // Save the bounds the user chose, sync another view, …
/// }
/// # }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Interaction {
    /// The user moved the view: a pan, zoom, box zoom or reset.
    pub view_changed: bool,
    /// The primary drag action changed (the toolbox or
    /// `set_primary_drag`).
    pub tool_changed: bool,
    /// The data selection changed.
    pub picked: bool,
    /// A lasso or box selection was made or cleared this frame (Escape,
    /// or the plot's data uploaded again): read the rows with
    /// [`FiggyContext::region_selection`](crate::FiggyContext::region_selection).
    pub region_selected: bool,
    /// The inputs the widget took.
    pub consumed: Consumed,
}
