//! A picture of one plate as a PNG: the plate, what may not print well, and the supports
//! with their numbers, on a millimetre grid.
//!
//! The picture is drawn from [`plate_drawing`], the same shapes the web app shows, so what
//! a script sees is what a person sees. It is built as SVG text and rasterised with the
//! font the shell passes in; the same plate and options give the same bytes.

use std::fmt::Write as _;
use std::ops::RangeInclusive;

use resvg::tiny_skia;

use super::{PlateProblems, SupportDrawing, plate_drawing};
use crate::Error;
use crate::drawing::options as font_options;
use crate::plate::Plate;

mod mesh;
pub use mesh::{MeshPreviewOptions, mesh_preview_png};

/// Accepted lengths of the picture's longest side, in pixels.
pub const PREVIEW_PX: RangeInclusive<u32> = 256..=1600;

/// Room around the plate for the millimetre labels, in pixels.
const MARGIN_LEFT: f64 = 40.0;
const MARGIN_BOTTOM: f64 = 24.0;
const MARGIN_TOP: f64 = 12.0;
const MARGIN_RIGHT: f64 = 16.0;

/// Grid spacings in millimetres, the smallest that leaves room for the labels being used.
const GRID_MM: [f64; 7] = [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0];
const GRID_MIN_PX: f64 = 36.0;

const ISLAND: &str = "#d97706";
const THIN_WEB: &str = "#dc2626";
const WEAKLY_HELD: &str = "#c026d3";
const NARROW_OPENING: &str = "#2563eb";
const BRIDGE: &str = "#2563eb";
const BRIDGE_EDGE: &str = "#1e3a8a";
const UNPLACED: &str = "#f59e0b";
const INK: &str = "#111827";
const LABEL: &str = "#4b5563";

/// What the picture shows besides the plate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one switch for each layer")]
pub struct PreviewLayers {
    /// Pieces cut off from the rim.
    pub islands: bool,
    /// Plate material too narrow to print well.
    pub thin_webs: bool,
    /// Pieces that only such material holds.
    pub weakly_held: bool,
    /// Openings too narrow to print well.
    pub narrow_openings: bool,
    /// The supports, numbered as in the report.
    pub bridges: bool,
}

impl Default for PreviewLayers {
    fn default() -> Self {
        Self { islands: true, thin_webs: true, weakly_held: true, narrow_openings: true, bridges: true }
    }
}

/// How large the picture is and what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewOptions {
    /// Length of the picture's longest side, in pixels: [`PREVIEW_PX`].
    pub size_px: u32,
    /// What to draw on the plate.
    pub layers: PreviewLayers,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self { size_px: 800, layers: PreviewLayers::default() }
    }
}

/// A plate's picture.
#[derive(Debug, Clone, PartialEq)]
pub struct PlatePreview {
    /// The PNG file.
    pub png: Vec<u8>,
    /// Width of the picture in pixels.
    pub width_px: u32,
    /// Height of the picture in pixels.
    pub height_px: u32,
    /// Pixels to a millimetre of the plate.
    pub px_per_mm: f64,
}

fn check_size(size_px: u32) -> Result<(), Error> {
    if PREVIEW_PX.contains(&size_px) {
        return Ok(());
    }
    Err(Error::Settings(format!(
        "The preview size must be between {} and {} pixels.",
        PREVIEW_PX.start(),
        PREVIEW_PX.end()
    )))
}

/// `plate` and its `problems` as a PNG with `font` for the labels.
///
/// The plate's bottom-left corner, which the support coordinates are measured from, is
/// marked 0; labels run every 10 mm or more along the left and bottom edges, with y up.
///
/// # Errors
///
/// [`Error::Settings`] when the size is out of range, and [`Error::Image`] when the font
/// cannot be read or the picture cannot be drawn.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "sizes are checked to be a few thousand")]
pub fn plate_preview_png(
    plate: &Plate,
    problems: &PlateProblems,
    options: &PreviewOptions,
    font: &[u8],
) -> Result<PlatePreview, Error> {
    check_size(options.size_px)?;
    let drawing = plate_drawing(plate, problems);
    let longest = f64::from(options.size_px);
    let (width_mm, height_mm) = (drawing.width_mm, drawing.height_mm);
    let scale =
        ((longest - MARGIN_LEFT - MARGIN_RIGHT) / width_mm).min((longest - MARGIN_TOP - MARGIN_BOTTOM) / height_mm);
    let side = |margins: f64, mm: f64| ((margins + mm * scale).ceil().min(longest) as u32).max(1);
    let (width_px, height_px) =
        (side(MARGIN_LEFT + MARGIN_RIGHT, width_mm), side(MARGIN_TOP + MARGIN_BOTTOM, height_mm));

    let mut svg = String::new();
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width_px}" height="{height_px}" viewBox="0 0 {width_px} {height_px}"><rect width="{width_px}" height="{height_px}" fill="#ffffff"/>"##
    );
    let _ = write!(svg, r#"<g transform="translate({MARGIN_LEFT} {MARGIN_TOP}) scale({scale})">"#);
    let step = GRID_MM.iter().copied().find(|step| step * scale >= GRID_MIN_PX).unwrap_or(GRID_MM[GRID_MM.len() - 1]);
    let hair = 1.0 / scale;
    let mut grid = String::new();
    let mut at = 0.0;
    while at <= width_mm {
        let _ = write!(grid, "M{at} 0V{height_mm}");
        at += step;
    }
    let mut at = 0.0;
    while at <= height_mm {
        let y = height_mm - at;
        let _ = write!(grid, "M0 {y}H{width_mm}");
        at += step;
    }
    let _ = write!(svg, r##"<path d="{grid}" fill="none" stroke="#e5e7eb" stroke-width="{hair}"/>"##);
    let _ = write!(
        svg,
        r##"<path d="{}" fill="#9ca3af" fill-rule="evenodd" stroke="#4b5563" stroke-width="{}" stroke-linejoin="round"/>"##,
        drawing.plate,
        0.8 * hair
    );
    let layers = options.layers;
    for (shown, path, colour) in [
        (layers.islands, &drawing.islands, ISLAND),
        (layers.weakly_held, &drawing.weakly_held, WEAKLY_HELD),
        (layers.thin_webs, &drawing.thin_webs, THIN_WEB),
        (layers.narrow_openings, &drawing.narrow_openings, NARROW_OPENING),
    ] {
        if shown && !path.is_empty() {
            let _ = write!(
                svg,
                r#"<path d="{path}" fill="{colour}" fill-rule="evenodd" stroke="{colour}" stroke-width="{}" stroke-linejoin="round"/>"#,
                1.5 * hair
            );
        }
    }
    if layers.bridges {
        for support in &drawing.supports {
            for path in [&support.path, &support.feet_path].into_iter().filter(|path| !path.is_empty()) {
                let _ = write!(
                    svg,
                    r#"<path d="{path}" fill="{BRIDGE}" fill-opacity="0.6" fill-rule="evenodd" stroke="{BRIDGE_EDGE}" stroke-width="{hair}"/>"#
                );
            }
            if support.path.is_empty() {
                let [[x0, y0], [x1, y1]] = support.ends.map(|end| end.map(|v| f64::from(v) / 1000.0));
                let _ = write!(
                    svg,
                    r#"<line x1="{x0}" y1="{}" x2="{x1}" y2="{}" stroke="{UNPLACED}" stroke-width="{}" stroke-dasharray="{} {}" stroke-linecap="round"/>"#,
                    height_mm - y0,
                    height_mm - y1,
                    2.5 * hair,
                    7.0 * hair,
                    5.0 * hair
                );
            }
        }
    }
    svg.push_str("</g>");

    if layers.bridges {
        for (index, support) in drawing.supports.iter().enumerate() {
            number(&mut svg, index + 1, support, scale, height_mm);
        }
    }
    axes(&mut svg, scale, step, width_mm, height_mm);
    svg.push_str("</svg>");

    let mut parsing = font_options(&[font])?;
    parsing.shape_rendering = usvg::ShapeRendering::GeometricPrecision;
    parsing.text_rendering = usvg::TextRendering::GeometricPrecision;
    let tree = usvg::Tree::from_str(&svg, &parsing)
        .map_err(|error| Error::Image(format!("The preview could not be drawn: {error}.")))?;
    let mut pixmap = tiny_skia::Pixmap::new(width_px, height_px)
        .ok_or_else(|| Error::Image("The preview is too large to draw.".to_owned()))?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    // The white background makes every pixel opaque, so premultiplication changes nothing.
    let rgb: Vec<u8> = pixmap.data().as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    Ok(PlatePreview { png: encode(width_px, height_px, &rgb)?, width_px, height_px, px_per_mm: scale })
}

/// The support's number in a white circle at the middle of its ends.
fn number(svg: &mut String, id: usize, support: &SupportDrawing, scale: f64, height_mm: f64) {
    let [[x0, y0], [x1, y1]] = support.ends.map(|end| end.map(|v| f64::from(v) / 1000.0));
    let x = MARGIN_LEFT + f64::midpoint(x0, x1) * scale;
    let y = MARGIN_TOP + (height_mm - f64::midpoint(y0, y1)) * scale;
    let digits = id.to_string().len();
    #[allow(clippy::cast_precision_loss, reason = "a few digits")]
    let radius = 6.0 + 3.0 * digits as f64;
    let _ = write!(
        svg,
        r##"<circle cx="{x}" cy="{y}" r="{radius}" fill="#ffffff" stroke="{INK}" stroke-width="1"/><text x="{x}" y="{}" font-size="10" font-weight="bold" text-anchor="middle" fill="{INK}">{id}</text>"##,
        y + 3.5
    );
}

/// Millimetre labels down the left edge and along the bottom, and 0 at the corner.
fn axes(svg: &mut String, scale: f64, step: f64, width_mm: f64, height_mm: f64) {
    let bottom = MARGIN_TOP + height_mm * scale;
    let text = |svg: &mut String, x: f64, y: f64, anchor: &str, label: &str| {
        let _ = write!(
            svg,
            r#"<text x="{x}" y="{y}" font-size="11" font-weight="bold" text-anchor="{anchor}" fill="{LABEL}">{label}</text>"#
        );
    };
    text(svg, MARGIN_LEFT - 5.0, bottom + 14.0, "end", "0");
    let mut at = step;
    while at <= width_mm {
        text(svg, MARGIN_LEFT + at * scale, bottom + 14.0, "middle", &format!("{at}"));
        at += step;
    }
    let mut at = step;
    while at <= height_mm {
        text(svg, MARGIN_LEFT - 5.0, bottom - at * scale + 3.5, "end", &format!("{at}"));
        at += step;
    }
}

fn encode(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, Error> {
    let failed = |e: png::EncodingError| Error::Export(format!("The PNG could not be written: {e}."));
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(rgb).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artwork::{ArtworkSettings, Size, label_drawing};
    use crate::drawing::text_drawing;
    use crate::plate::{PlateSettings, RaisedSettings, build_plates, inspect_plate};

    const FONT: &[u8] = include_bytes!("../../../../fonts/NotoSans-Bold.ttf");

    fn plate() -> (Plate, PlateProblems) {
        let drawing = text_drawing("O", &[FONT], 30.0, [0; 3]).unwrap();
        let art =
            label_drawing(&drawing, &ArtworkSettings { size: Size::Natural, ..ArtworkSettings::default() }).unwrap();
        let settings = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..PlateSettings::default() };
        let plate = build_plates(&art, &settings, &[[255; 3]]).unwrap().remove(0);
        let (_, problems) = inspect_plate(&plate, &settings).unwrap();
        (plate, problems)
    }

    fn header(png: &[u8]) -> (u32, u32) {
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let reader = decoder.read_info().unwrap();
        let info = reader.info();
        (info.width, info.height)
    }

    #[test]
    fn the_longest_side_is_the_requested_size_and_the_bytes_are_repeatable() {
        let (plate, problems) = plate();
        assert!(plate.support_drawings().len() > 1);
        for size_px in [256, 800, 1600] {
            let options = PreviewOptions { size_px, ..PreviewOptions::default() };
            let first = plate_preview_png(&plate, &problems, &options, FONT).unwrap();
            let again = plate_preview_png(&plate, &problems, &options, FONT).unwrap();
            assert_eq!(first, again);
            let (width, height) = header(&first.png);
            assert_eq!((width, height), (first.width_px, first.height_px));
            assert_eq!(width.max(height), size_px);
            assert!(first.px_per_mm > 0.0);
        }
    }

    #[test]
    fn the_layers_change_the_picture_and_the_size_is_checked() {
        let (plate, problems) = plate();
        let with = plate_preview_png(&plate, &problems, &PreviewOptions::default(), FONT).unwrap();
        let layers = PreviewLayers { bridges: false, ..PreviewLayers::default() };
        let without =
            plate_preview_png(&plate, &problems, &PreviewOptions { layers, ..PreviewOptions::default() }, FONT)
                .unwrap();
        assert_ne!(with.png, without.png);
        let small = PreviewOptions { size_px: 100, ..PreviewOptions::default() };
        let error = plate_preview_png(&plate, &problems, &small, FONT).unwrap_err();
        assert_eq!(error.to_string(), "The preview size must be between 256 and 1600 pixels.");
        assert!(plate_preview_png(&plate, &problems, &PreviewOptions::default(), b"not a font").is_err());
    }
}
