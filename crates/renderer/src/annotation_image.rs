//! Picture annotations (#830): the PNG file an `AnnotationKind::Image`
//! keeps in the document, decoded where it is drawn.
//!
//! The document holds the encoded file once (the SSOT). A painting sink
//! decodes it when it draws: the GPU annotation layer once per atlas build
//! into its atlas (`annotation_marks`), the canvas and vector sinks per
//! export into a transient pixmap. Nothing decoded is kept on the CPU.
//!
//! A picture shown smaller than its pixels is drawn from a level of its
//! box-filtered chain (each level half the previous one's size, rounded
//! down, at least one pixel), the level whose pixels are closest to the
//! screen's without being fewer, and sampled bilinearly there: the same
//! choice on the GPU and in the exports, so a minified picture does not
//! alias. A file that does not decode draws nothing.

use tiny_skia::Pixmap;

use crate::layout::RectF;
use crate::raster::Canvas;

/// The file decoded into premultiplied RGBA, or `None` when it does not
/// decode. The picture's size is not limited here (rule 10): the decoder's
/// own allocation cap is lifted, and only what the device or memory cannot
/// hold fails.
pub(crate) fn decode(png: &[u8]) -> Option<Pixmap> {
    let mut decoder =
        png::Decoder::new_with_limits(std::io::Cursor::new(png), png::Limits { bytes: usize::MAX });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let mut pixmap = Pixmap::new(info.width, info.height)?;
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        // Expanded by `normalize_to_color8`.
        png::ColorType::Indexed => return None,
    };
    for (y, row) in buf
        .chunks(info.line_size)
        .take(info.height as usize)
        .enumerate()
    {
        for x in 0..info.width as usize {
            let p = &row[x * channels..(x + 1) * channels];
            let [r, g, b, a] = match channels {
                1 => [p[0], p[0], p[0], 255],
                2 => [p[0], p[0], p[0], p[1]],
                3 => [p[0], p[1], p[2], 255],
                _ => [p[0], p[1], p[2], p[3]],
            };
            let premultiply = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            let i = (y * info.width as usize + x) * 4;
            pixmap.data_mut()[i..i + 4].copy_from_slice(&[
                premultiply(r),
                premultiply(g),
                premultiply(b),
                a,
            ]);
        }
    }
    Some(pixmap)
}

/// The size of level `level` of a chain whose first level is `size`.
pub(crate) fn level_size(size: [u32; 2], level: u32) -> [u32; 2] {
    [
        size[0].checked_shr(level).unwrap_or(0).max(1),
        size[1].checked_shr(level).unwrap_or(0).max(1),
    ]
}

/// The number of levels of a chain whose first level is `size`: down to a
/// level one pixel on its longer side.
pub(crate) fn level_count(size: [u32; 2]) -> u32 {
    32 - size[0].max(size[1]).max(1).leading_zeros()
}

/// The level of a chain whose first level is `size` that a picture shown
/// `shown` device pixels large is drawn from: the largest `k` with the
/// level still at least as large as the screen, `floor(log2(texels per
/// pixel))` on the axis with the most.
pub(crate) fn level_for(size: [u32; 2], shown: [f32; 2]) -> u32 {
    let ratio = (size[0] as f32 / shown[0].max(1e-6)).max(size[1] as f32 / shown[1].max(1e-6));
    if !(ratio >= 2.0) {
        return 0;
    }
    (ratio.log2().floor() as u32).min(level_count(size) - 1)
}

/// The next level of a chain: each pixel the mean of the 2 × 2
/// premultiplied pixels at twice its place (an odd size's last row or
/// column is left out; a side of one pixel repeats it).
pub(crate) fn halve(from: &Pixmap) -> Option<Pixmap> {
    let (w, h) = (from.width(), from.height());
    let [nw, nh] = level_size([w, h], 1);
    let mut out = Pixmap::new(nw, nh)?;
    let src = from.data();
    for y in 0..nh {
        let ys = [(2 * y).min(h - 1), (2 * y + 1).min(h - 1)];
        for x in 0..nw {
            let xs = [(2 * x).min(w - 1), (2 * x + 1).min(w - 1)];
            let mut sum = [0u32; 4];
            for sy in ys {
                for sx in xs {
                    let i = ((sy * w + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += u32::from(src[i + c]);
                    }
                }
            }
            let i = ((y * nw + x) * 4) as usize;
            for c in 0..4 {
                out.data_mut()[i + c] = ((sum[c] + 2) / 4) as u8;
            }
        }
    }
    Some(out)
}

/// Paint the file `png` stretched over `rect` (the canvas's coordinates)
/// into `canvas`, inside `clip` only, from the level of its chain that
/// [`level_for`] picks for the size it is shown at.
pub(crate) fn paint(canvas: &mut Canvas, png: &[u8], rect: RectF, clip: RectF) {
    if !(rect.width > 0.0 && rect.height > 0.0) {
        return;
    }
    let Some(mut level) = decode(png) else {
        return;
    };
    let size = [level.width(), level.height()];
    for _ in 0..level_for(size, [rect.width, rect.height]) {
        match halve(&level) {
            Some(next) => level = next,
            None => return,
        }
    }
    canvas.draw_image(&level, rect, clip);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_halve_down_to_one_pixel() {
        assert_eq!(level_count([1, 1]), 1);
        assert_eq!(level_count([5, 3]), 3);
        assert_eq!(level_size([5, 3], 1), [2, 1]);
        assert_eq!(level_size([5, 3], 2), [1, 1]);
        assert_eq!(level_for([400, 200], [400.0, 200.0]), 0);
        assert_eq!(level_for([400, 200], [199.0, 100.0]), 1);
        assert_eq!(level_for([400, 200], [1.0, 1.0]), 8);
    }

    #[test]
    fn halving_averages_premultiplied_pixels() {
        let mut p = Pixmap::new(3, 1).unwrap();
        p.data_mut()
            .copy_from_slice(&[255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255]);
        let h = halve(&p).unwrap();
        assert_eq!((h.width(), h.height()), (1, 1));
        assert_eq!(h.data(), &[128, 0, 0, 128]);
    }
}
