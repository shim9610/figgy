//! PNG export at 1x and 2x.

/// The scale of a PNG export, relative to the widget's size in egui
/// points.
///
/// The widget draws its document in the display's physical pixels, so an
/// export at `X1` renders it at `1 / pixels_per_point` (an image the size
/// of the widget in points) and `X2` at `2 / pixels_per_point`. On a 2x
/// display `X2` is the image on screen, pixel for pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExportScale {
    /// The widget's size in points.
    #[default]
    X1,
    /// Twice the widget's size in points.
    X2,
}

impl ExportScale {
    /// The renderer's export scale for a document drawn at
    /// `pixels_per_point`.
    pub(crate) fn renderer_scale(self, pixels_per_point: f32) -> f32 {
        let factor = match self {
            Self::X1 => 1.0,
            Self::X2 => 2.0,
        };
        if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            factor / pixels_per_point
        } else {
            factor
        }
    }
}
