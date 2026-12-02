//! Vector drawings and typed text: SVG read with usvg and rendered with resvg.
//!
//! Text uses only the font files the shell passes in, never the system's, so the app, the
//! command line and the MCP server lay it out the same way. Links in the SVG to other files
//! are ignored: only images embedded in the drawing itself are read.
//!
//! A drawing made only of filled squares on one grid is pixel art, and
//! [`Drawing::pixel_art`] gives it to tile mode as a picture with one pixel per square.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use resvg::tiny_skia;
use usvg::tiny_skia_path::{PathSegment, Point};
use usvg::{Group, ImageHrefResolver, Node, Paint, fontdb};

use crate::Error;
use crate::colour::Rgb;
use crate::layout::MAX_TILES;
use crate::source::Image;
use crate::text::thousands;

/// SVG user units (CSS pixels) per millimetre.
const PX_PER_MM: f64 = 96.0 / 25.4;

/// Space between lines of text, in multiples of the font size.
const LINE_SPACING: f64 = 1.2;

/// The finest pixel grid looked for in a drawing, in squares along its longer side; finer
/// ones are reported as too many tiles.
const FINEST_GRID: f64 = 5000.0;

/// How far an edge may stray from its grid line and still lie on it: this fraction of a
/// square, and never more than [`GRID_NOISE`]. Enough for coordinates an editor rounded.
const GRID_TOLERANCE: f64 = 1.0 / 64.0;

/// The most an edge may stray from its grid line, as a fraction of the drawing's longer
/// side, so that small shapes in large squares are not taken for rounding.
const GRID_NOISE: f64 = 1e-3;

/// Most divisions of the distance between two edges tried as the grid's square.
const MAX_DIVISIONS: u32 = 64;

/// Each square of pixel art is drawn this many cells a side and takes its middle cell, so
/// that anti-aliasing a drawing asks for, in a shape or a clip, cannot reach the centre.
const SQUARE_SAMPLES: u32 = 3;

/// A parsed drawing and the part of it that is the artwork, in user units.
pub struct Drawing {
    tree: usvg::Tree,
    origin: (f32, f32),
    size: (f32, f32),
}

impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawing").field("origin", &self.origin).field("size", &self.size).finish_non_exhaustive()
    }
}

impl Drawing {
    /// Width and height in millimetres.
    pub fn size_mm(&self) -> (f64, f64) {
        (f64::from(self.size.0) / PX_PER_MM, f64::from(self.size.1) / PX_PER_MM)
    }

    /// The colours the drawing paints with, when every fill and stroke is one solid,
    /// opaque colour; `None` when anything mixes colours (gradients, patterns, embedded
    /// images, transparency, masks or filters). Clipping only cuts, so it is allowed.
    pub fn solid_paints(&self) -> Option<Vec<Rgb>> {
        let mut paints = BTreeSet::new();
        solid(self.tree.root(), &mut paints).then(|| paints.into_iter().collect())
    }

    /// The drawing rendered onto `width` by `height` cells: straight RGBA, rows from the
    /// top, transparent where nothing is drawn. Edges are not anti-aliased.
    ///
    /// # Errors
    ///
    /// [`Error::Image`] when there is nothing to render onto.
    pub fn render(&self, width: u32, height: u32) -> Result<Image, Error> {
        self.render_area(self.origin, self.size, width, height)
    }

    /// The drawing as pixel art: one pixel for each square of the grid it is drawn on, in
    /// the paint at the square's centre, and transparent where nothing is drawn.
    ///
    /// A drawing is pixel art when every shape is filled with one solid, opaque colour,
    /// has no outline, and has only straight edges along one square grid. The grid's
    /// square is the largest that every edge lies a whole number of squares from every
    /// other, so a drawing's pixels can be any size and start anywhere. The grid covers
    /// the drawing's canvas, a square belonging to it when its centre is on the canvas.
    /// Clipping only cuts shapes, so it is allowed and its own edges are not counted.
    ///
    /// # Errors
    ///
    /// [`Error::Image`] saying why the drawing is not pixel art, or when its grid would make
    /// more than [`MAX_TILES`] tiles.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "the grid is checked against MAX_TILES before it is drawn"
    )]
    pub fn pixel_art(&self) -> Result<Image, Error> {
        let not = |reason: &str| {
            Error::Image(format!("This drawing is not pixel art: {reason}. Tiles need filled squares on one grid."))
        };
        let (left, top) = (f64::from(self.origin.0), f64::from(self.origin.1));
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        let finest = width.max(height) / FINEST_GRID;
        let mut edges = Edges { xs: Vec::new(), ys: Vec::new(), tolerance: finest * GRID_TOLERANCE };
        let noise = width.max(height) * GRID_NOISE;
        edges.group(self.tree.root()).map_err(not)?;
        let paints = self.solid_paints().ok_or_else(|| not("it has gradients, transparency, pictures or filters"))?;
        if edges.xs.is_empty() || paints.is_empty() {
            return Err(not("there is nothing drawn in it"));
        }
        let cell = edges.grid(finest, noise).ok_or_else(|| not("its edges do not line up on one grid"))?;
        // The squares whose centres are on the canvas, counted from one edge on the grid.
        let span = |reference: f64, start: f64, length: f64| {
            let first = ((start - reference) / cell - 0.5).ceil();
            let last = ((start + length - reference) / cell - 0.5).floor();
            (reference + first * cell, (last - first + 1.0).max(0.0))
        };
        let (x0, cols) = span(edges.xs[0], left, width);
        let (y0, rows) = span(edges.ys[0], top, height);
        if cols < 1.0 || rows < 1.0 {
            return Err(not("there is nothing drawn on its canvas"));
        }
        if cols * rows > MAX_TILES as f64 {
            return Err(Error::Image(format!(
                "The drawing's grid is {cols} by {rows} squares, which makes {} tiles; the limit is {}.",
                thousands((cols * rows) as u64),
                thousands(MAX_TILES)
            )));
        }
        let (cols, rows) = (cols as u32, rows as u32);
        let size = ((f64::from(cols) * cell) as f32, (f64::from(rows) * cell) as f32);
        let samples = SQUARE_SAMPLES;
        let drawn = self.render_area((x0 as f32, y0 as f32), size, cols * samples, rows * samples)?;
        // Each square is the middle cell of its samples. An edge slightly off its line can
        // still blend paints there, so each square takes the paint it is closest to, whole
        // or not at all; most squares are exactly a paint and skip the search.
        let mut blends = BTreeMap::new();
        let mut paint_of = |colour: Rgb| match paints.binary_search(&colour) {
            Ok(_) => colour,
            Err(_) => *blends.entry(colour).or_insert_with(|| nearest(&paints, colour)),
        };
        let mut rgba = Vec::with_capacity(cols as usize * rows as usize * 4);
        for y in 0..rows {
            for x in 0..cols {
                let [r, g, b, a] = drawn.pixel(x * samples + samples / 2, y * samples + samples / 2);
                let [r, g, b] = paint_of([r, g, b]);
                rgba.extend_from_slice(&if a < 128 { [0; 4] } else { [r, g, b, 255] });
            }
        }
        if rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            return Err(not("there is nothing drawn on its canvas"));
        }
        Ok(Image { width: cols, height: rows, rgba })
    }

    /// The part of the drawing at `origin` of `size`, in user units, rendered onto `width`
    /// by `height` cells.
    #[allow(clippy::cast_precision_loss, reason = "at most 16 million cells a side, exact in f32")]
    fn render_area(&self, origin: (f32, f32), size: (f32, f32), width: u32, height: u32) -> Result<Image, Error> {
        let mut pixmap = tiny_skia::Pixmap::new(width, height)
            .ok_or_else(|| Error::Image("The drawing is too large to draw.".to_owned()))?;
        let (sx, sy) = (width as f32 / size.0, height as f32 / size.1);
        let transform = tiny_skia::Transform::from_row(sx, 0.0, 0.0, sy, -origin.0 * sx, -origin.1 * sy);
        resvg::render(&self.tree, transform, &mut pixmap.as_mut());
        let mut rgba = pixmap.take();
        // tiny-skia keeps colours premultiplied by alpha; the engine works in straight RGBA.
        for p in rgba.as_chunks_mut::<4>().0 {
            let alpha = u32::from(p[3]);
            if alpha != 0 && alpha != 255 {
                for c in &mut p[..3] {
                    *c = u8::try_from(((u32::from(*c) * 255 + alpha / 2) / alpha).min(255)).unwrap_or(u8::MAX);
                }
            }
        }
        Ok(Image { width, height, rgba })
    }
}

/// The paint nearest to `colour`, the first of equally near ones.
fn nearest(paints: &[Rgb], colour: Rgb) -> Rgb {
    let distance =
        |paint: &Rgb| paint.iter().zip(colour).map(|(&a, b)| (i32::from(a) - i32::from(b)).pow(2)).sum::<i32>();
    paints.iter().copied().min_by_key(distance).unwrap_or(colour)
}

/// Where the edges of a drawing's shapes lie across and down, in user units.
struct Edges {
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Positions closer than this are one edge.
    tolerance: f64,
}

const SLANTED: &str = "it has curves or slanted edges";

impl Edges {
    fn group(&mut self, group: &Group) -> Result<(), &'static str> {
        for node in group.children() {
            match node {
                Node::Group(child) => self.group(child)?,
                Node::Text(_) => return Err("it has text"),
                Node::Image(_) => return Err("it has pictures in it"),
                Node::Path(path) => self.path(path)?,
            }
        }
        Ok(())
    }

    fn path(&mut self, path: &usvg::Path) -> Result<(), &'static str> {
        if !path.is_visible() || path.fill().is_none() && path.stroke().is_none() {
            return Ok(());
        }
        if path.stroke().is_some() {
            return Err("it has outlines");
        }
        let t = path.abs_transform();
        let [sx, kx, ky, sy, tx, ty] = [t.sx, t.kx, t.ky, t.sy, t.tx, t.ty].map(f64::from);
        let place = |p: Point| {
            let (x, y) = (f64::from(p.x), f64::from(p.y));
            (sx * x + kx * y + tx, ky * x + sy * y + ty)
        };
        let tolerance = self.tolerance;
        let straight = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0).abs() <= tolerance || (b.1 - a.1).abs() <= tolerance;
        // A fill closes every outline, written or not, so the closing edge counts too.
        let (mut start, mut last) = ((0.0, 0.0), (0.0, 0.0));
        for segment in path.data().segments() {
            let next = match segment {
                PathSegment::MoveTo(p) => {
                    if !straight(last, start) {
                        return Err(SLANTED);
                    }
                    start = place(p);
                    last = start;
                    self.xs.push(start.0);
                    self.ys.push(start.1);
                    continue;
                }
                PathSegment::LineTo(p) => place(p),
                PathSegment::Close => start,
                PathSegment::QuadTo(..) | PathSegment::CubicTo(..) => return Err(SLANTED),
            };
            if !straight(last, next) {
                return Err(SLANTED);
            }
            self.xs.push(next.0);
            self.ys.push(next.1);
            last = next;
        }
        if straight(last, start) { Ok(()) } else { Err(SLANTED) }
    }

    /// The side of the largest square, at least `finest`, that every edge lies a whole
    /// number of from every other, give or take [`GRID_TOLERANCE`] of a square or `noise`,
    /// whichever is less. Sorts the edges and merges any closer than the tolerance.
    fn grid(&mut self, finest: f64, noise: f64) -> Option<f64> {
        let tolerance = self.tolerance;
        for values in [&mut self.xs, &mut self.ys] {
            values.sort_by(f64::total_cmp);
            values.dedup_by(|next, kept| *next - *kept <= tolerance);
        }
        let (xs, ys) = (&self.xs, &self.ys);
        let widest = (xs[xs.len() - 1] - xs[0]).max(ys[ys.len() - 1] - ys[0]);
        // The square divides the distance between any two neighbouring edges, so each
        // such distance divided a few times is a candidate, largest first.
        let mut candidates: Vec<f64> = xs
            .windows(2)
            .chain(ys.windows(2))
            .flat_map(|p| (1..=MAX_DIVISIONS).map(move |k| (p[1] - p[0]) / f64::from(k)))
            .filter(|&cell| cell >= finest)
            .collect();
        candidates.sort_by(|a, b| b.total_cmp(a));
        candidates.dedup_by(|next, kept| *kept - *next <= *kept * 1e-9);
        let on_grid = |values: &[f64], cell: f64| {
            let allowed = (cell * GRID_TOLERANCE).min(noise);
            values.iter().all(|&v| {
                let squares = (v - values[0]) / cell;
                (squares - squares.round()).abs() * cell <= allowed
            })
        };
        candidates.into_iter().find_map(|rough| {
            // Measured again across the widest span, where rounding in the file matters least.
            let cell = widest / (widest / rough).round().max(1.0);
            (on_grid(xs, cell) && on_grid(ys, cell)).then_some(cell)
        })
    }
}

fn solid(group: &Group, paints: &mut BTreeSet<Rgb>) -> bool {
    if group.opacity().get() < 1.0 || group.mask().is_some() || !group.filters().is_empty() {
        return false;
    }
    group.children().iter().all(|node| match node {
        Node::Group(child) => solid(child, paints),
        Node::Text(text) => solid(text.flattened(), paints),
        Node::Image(_) => false,
        Node::Path(path) => {
            if !path.is_visible() {
                return true;
            }
            let fill = path.fill().map(|f| (f.paint(), f.opacity()));
            let stroke = path.stroke().map(|s| (s.paint(), s.opacity()));
            [fill, stroke].into_iter().flatten().all(|(paint, opacity)| match paint {
                Paint::Color(c) if opacity.get() >= 1.0 => {
                    paints.insert([c.red, c.green, c.blue]);
                    true
                }
                _ => false,
            })
        }
    })
}

/// Options that read nothing but the drawing and the given fonts.
pub(crate) fn options(fonts: &[&[u8]]) -> Result<usvg::Options<'static>, Error> {
    let mut db = fontdb::Database::new();
    for font in fonts {
        let before = db.len();
        db.load_font_data(font.to_vec());
        if db.len() == before {
            return Err(Error::Image("The font could not be read. Use a TrueType or OpenType file.".to_owned()));
        }
    }
    let mut options = usvg::Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        // Without anti-aliasing each cell is the paint at its centre, so edges between
        // paints make no blends of the two.
        shape_rendering: usvg::ShapeRendering::CrispEdges,
        text_rendering: usvg::TextRendering::OptimizeSpeed,
        ..usvg::Options::default()
    };
    // Every generic family, and text that names a font the drawing does not have, uses the
    // first font given.
    let first = db.faces().next().and_then(|face| face.families.first()).map(|(name, _)| name.clone());
    if let Some(family) = first {
        db.set_serif_family(family.clone());
        db.set_sans_serif_family(family.clone());
        db.set_monospace_family(family.clone());
        db.set_cursive_family(family.clone());
        db.set_fantasy_family(family.clone());
        options.font_family = family;
    }
    options.fontdb = Arc::new(db);
    Ok(options)
}

/// Reads an SVG file. Its own width and height, in any unit, give its size. Text in it is
/// set in the given fonts, the first standing in for any it names; with no fonts, text is
/// left out.
///
/// # Errors
///
/// [`Error::Image`] when it is not an SVG that can be read, or a font cannot be read.
pub fn parse_svg(svg: &[u8], fonts: &[&[u8]]) -> Result<Drawing, Error> {
    let tree = usvg::Tree::from_data(svg, &options(fonts)?)
        .map_err(|e| Error::Image(format!("The SVG could not be read: {e}.")))?;
    let size = tree.size();
    Ok(Drawing { origin: (0.0, 0.0), size: (size.width(), size.height()), tree })
}

/// Lays out `text` as a drawing in one colour, centred line by line, `font_size_mm` being
/// the size of the font (the height of its em, a little more than a capital letter). The
/// drawing is as large as the text, with nothing around it.
///
/// # Errors
///
/// [`Error::Image`] when there is no text, no font or the font has none of the letters.
pub fn text_drawing(text: &str, fonts: &[&[u8]], font_size_mm: f64, colour: Rgb) -> Result<Drawing, Error> {
    if text.trim().is_empty() {
        return Err(Error::Image("There is no text to cut.".to_owned()));
    }
    if fonts.is_empty() {
        return Err(Error::Image("Text needs a font.".to_owned()));
    }
    if !(1.0..=1000.0).contains(&font_size_mm) {
        return Err(Error::Settings("The text size must be between 1 and 1000 mm.".to_owned()));
    }
    let [r, g, b] = colour;
    let size = font_size_mm * PX_PER_MM;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text font-size="{size}" fill="#{r:02x}{g:02x}{b:02x}" text-anchor="middle">"##
    );
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end();
        // An empty line still takes up its height.
        let line = if line.is_empty() { "\u{a0}".to_owned() } else { escape(line) };
        let dy = if i == 0 { 0.0 } else { LINE_SPACING };
        let _ = write!(svg, r#"<tspan x="0" dy="{dy}em">{line}</tspan>"#);
    }
    svg.push_str("</text></svg>");
    let tree = usvg::Tree::from_str(&svg, &options(fonts)?)
        .map_err(|e| Error::Image(format!("The text could not be laid out: {e}.")))?;
    // The bounds of the letters themselves: a text element's own box includes the space
    // above and below them that the font reserves.
    let bounds = tree
        .root()
        .children()
        .iter()
        .find_map(|node| match node {
            Node::Text(text) => text.flattened().abs_bounding_box(),
            _ => None,
        })
        .filter(|b| b.width() > 0.0 && b.height() > 0.0)
        .ok_or_else(|| Error::Image("The font has none of these letters.".to_owned()))?;
    Ok(Drawing { origin: (bounds.x(), bounds.y()), size: (bounds.width(), bounds.height()), tree })
}

fn escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            other => other.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &[u8] = include_bytes!("../../../fonts/NotoSans-Bold.ttf");
    const BADGE: &[u8] = include_bytes!("../../../fixtures/svg/badge.svg");
    const MIXED: &[u8] = include_bytes!("../../../fixtures/svg/clip-mask-text.svg");

    #[test]
    fn a_drawing_in_flat_colours_names_its_paints() {
        let badge = parse_svg(BADGE, &[FONT]).unwrap();
        let (w, h) = badge.size_mm();
        assert!((w - 70.0).abs() < 1e-4 && (h - 70.0).abs() < 1e-4, "{w} {h}");
        assert_eq!(badge.solid_paints(), Some(vec![[0x1d, 0x2f, 0x5c], [0xef, 0x7d, 0x2d]]));
        let image = badge.render(70, 70).unwrap();
        // The centre is orange, a corner is empty.
        assert_eq!(image.pixel(35, 30), [0xef, 0x7d, 0x2d, 255]);
        assert_eq!(image.pixel(0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn masks_and_gradients_mix_colours() {
        assert_eq!(parse_svg(MIXED, &[FONT]).unwrap().solid_paints(), None);
    }

    #[test]
    fn text_is_as_large_as_its_letters() {
        let text = text_drawing("HO", &[FONT], 20.0, [0, 0, 0]).unwrap();
        let (w, h) = text.size_mm();
        // In Noto Sans Bold, H reaches 714 thousandths of an em up and O runs from 10 below
        // the baseline to 725 above (read with fontTools); each is about 0.75 em wide.
        assert!((h - 0.735 * 20.0).abs() < 0.01, "{h}");
        assert!((25.0..32.0).contains(&w), "{w}");
        assert_eq!(text.solid_paints(), Some(vec![[0, 0, 0]]));
        // The second line sits 1.2 em lower.
        let two = text_drawing("HO\nHO", &[FONT], 20.0, [0, 0, 0]).unwrap();
        assert!((two.size_mm().1 - (0.735 + 1.2) * 20.0).abs() < 0.01, "{:?}", two.size_mm());
    }

    fn has_image(group: &Group) -> bool {
        group.children().iter().any(|node| match node {
            Node::Image(_) => true,
            Node::Group(child) => has_image(child),
            _ => false,
        })
    }

    #[test]
    fn nothing_is_read_from_elsewhere() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/pixel-art/fox.png");
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <image href="{path}" width="10" height="10"/><rect width="5" height="5" fill="red"/></svg>"#
        );
        // usvg on its own reads the file...
        assert!(has_image(usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap().root()));
        // ...the engine does not.
        assert_eq!(parse_svg(svg.as_bytes(), &[]).unwrap().solid_paints(), Some(vec![[255, 0, 0]]));
    }

    #[test]
    fn images_inside_the_drawing_are_drawn() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image width="4" height="4"
            href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAD0lEQVR4nGNgaGAAIQgFAA4OAgFhGn2EAAAAAElFTkSuQmCC"/></svg>"#;
        let drawing = parse_svg(svg, &[]).unwrap();
        assert_eq!(drawing.solid_paints(), None);
        assert_eq!(drawing.render(4, 4).unwrap().pixel(1, 2), [0, 128, 0, 255]);
    }

    const FOX_SVG: &[u8] = include_bytes!("../../../fixtures/pixel-art/fox.svg");
    const FOX_PNG: &[u8] = include_bytes!("../../../fixtures/pixel-art/fox.png");

    fn pixel_art(svg: &str) -> Result<Image, Error> {
        parse_svg(svg.as_bytes(), &[FONT])?.pixel_art()
    }

    fn reason(svg: &str) -> String {
        pixel_art(svg).unwrap_err().to_string()
    }

    #[test]
    fn a_pixel_art_drawing_is_the_picture_it_was_drawn_as() {
        // fox.png is the same fox drawn 20 pixels to a square.
        let drawn = parse_svg(FOX_SVG, &[]).unwrap().pixel_art().unwrap();
        let picture = crate::source::decode(FOX_PNG).unwrap();
        assert_eq!((drawn.width, drawn.height), (22, 22));
        for (x, y) in (0..22).flat_map(|y| (0..22).map(move |x| (x, y))) {
            assert_eq!(drawn.pixel(x, y), picture.pixel(x * 20 + 10, y * 20 + 10), "{x} {y}");
        }
    }

    #[test]
    fn pixels_can_be_any_size_and_start_anywhere() {
        // Squares of 1.5 units, rows starting half a unit down: the top row's square would
        // be mostly above the canvas, so the grid starts at the next one.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 30 20">
            <g transform="translate(1.5 0.5) scale(1.5)">
              <rect width="1" height="1" fill="#ff0000"/>
              <rect x="2" width="2" height="1" fill="#00ff00"/>
              <path d="M1 2h2v1h-1v1h-1z" fill="#0000ff"/>
            </g></svg>"##;
        let image = pixel_art(svg).unwrap();
        assert_eq!((image.width, image.height), (20, 13));
        assert_eq!(image.pixel(1, 0), [255, 0, 0, 255]);
        assert_eq!([image.pixel(3, 0), image.pixel(4, 0)], [[0, 255, 0, 255]; 2]);
        assert_eq!([image.pixel(2, 2), image.pixel(3, 2), image.pixel(2, 3)], [[0, 0, 255, 255]; 3]);
        assert_eq!([image.pixel(0, 0), image.pixel(3, 3), image.pixel(19, 12)], [[0; 4]; 3]);
    }

    #[test]
    fn quarter_turns_clips_and_rounding_keep_pixel_art() {
        // Turned a quarter, clipped to its canvas as some editors export it, with edges a
        // little off their lines and anti-aliasing asked for: still exactly two paints.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" shape-rendering="geometricPrecision">
            <clipPath id="canvas"><rect width="8" height="8"/></clipPath>
            <g clip-path="url(#canvas)"><g transform="rotate(90 4 4)">
              <rect x="0.005" y="0" width="4" height="2.005" fill="#123456"/>
              <rect x="4" y="2" width="3.995" height="2" fill="#abcdef"/>
            </g></g></svg>"##;
        let image = pixel_art(svg).unwrap();
        assert_eq!((image.width, image.height), (4, 4));
        // The quarter turn takes the top left of the drawing to its top right.
        assert_eq!([image.pixel(3, 0), image.pixel(3, 1)], [[0x12, 0x34, 0x56, 255]; 2]);
        assert_eq!([image.pixel(2, 2), image.pixel(2, 3)], [[0xab, 0xcd, 0xef, 255]; 2]);
        let colours: BTreeSet<[u8; 4]> = image.rgba.as_chunks::<4>().0.iter().copied().collect();
        assert_eq!(colours.len(), 3, "{colours:?}");
    }

    #[test]
    fn an_open_outline_is_closed_by_its_fill() {
        let svg = |d: &str| {
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">
                <rect width="4" height="4" fill="#0000ff"/><path d="{d}" fill="#ff0000"/></svg>"##
            )
        };
        // Closing back to the start is a diagonal: the red is a triangle.
        assert_eq!(
            reason(&svg("M0 0H4V4")),
            "This drawing is not pixel art: it has curves or slanted edges. Tiles need filled squares on one grid."
        );
        // Closing back to the start is upright: the red is a rectangle.
        let image = pixel_art(&svg("M0 0H4V2H0")).unwrap();
        assert_eq!([image.pixel(0, 0), image.pixel(0, 1)], [[255, 0, 0, 255], [0, 0, 255, 255]]);
    }

    #[test]
    fn an_anti_aliased_clip_is_sampled_at_the_centre_of_each_square() {
        // The clip's own edges are not on the grid of 4-unit squares, but the centre of
        // the one square is inside it, so the square is red.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">
            <clipPath id="c"><rect x="1" y="1" width="2" height="2" shape-rendering="geometricPrecision"/></clipPath>
            <rect width="4" height="4" fill="#ff0000" clip-path="url(#c)"/></svg>"##;
        let image = pixel_art(svg).unwrap();
        assert_eq!((image.width, image.height), (1, 1));
        assert_eq!(image.pixel(0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn drawings_that_are_not_pixel_art_say_why() {
        let svg =
            |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#);
        let cases = [
            (svg(r#"<circle cx="5" cy="5" r="3"/>"#), "it has curves or slanted edges"),
            (svg(r#"<rect width="4" height="4" rx="1"/>"#), "it has curves or slanted edges"),
            (svg(r#"<rect width="4" height="4" transform="rotate(30)"/>"#), "it has curves or slanted edges"),
            (svg(r#"<rect width="4" height="4" stroke="red"/>"#), "it has outlines"),
            (
                svg(r#"<rect width="4" height="4" opacity="0.5"/>"#),
                "it has gradients, transparency, pictures or filters",
            ),
            (
                svg(
                    r#"<rect width="1" height="1"/><rect x="1.3716" width="1" height="1"/><rect x="2.90319" width="1" height="1"/>"#,
                ),
                "its edges do not line up on one grid",
            ),
            (svg(r#"<text x="1" y="8" font-size="6">A</text>"#), "it has text"),
            (svg(""), "there is nothing drawn in it"),
            (svg(r#"<rect x="20" width="2" height="2"/>"#), "there is nothing drawn on its canvas"),
        ];
        for (svg, why) in cases {
            assert_eq!(
                reason(&svg),
                format!("This drawing is not pixel art: {why}. Tiles need filled squares on one grid."),
                "{svg}"
            );
        }
        assert!(parse_svg(BADGE, &[FONT]).unwrap().pixel_art().is_err());
        // Squares too small for tiles are on a grid all the same.
        let fine = r#"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="600">
            <rect width="1" height="1"/><rect x="599" y="599" width="1" height="1"/></svg>"#;
        assert_eq!(
            reason(fine),
            "The drawing's grid is 600 by 600 squares, which makes 360,000 tiles; the limit is 250,000."
        );
    }

    #[test]
    fn mistakes_are_explained() {
        assert_eq!(
            parse_svg(b"<nope", &[]).unwrap_err().to_string().split(':').next(),
            Some("The SVG could not be read")
        );
        assert_eq!(text_drawing("  ", &[FONT], 20.0, [0; 3]).unwrap_err().to_string(), "There is no text to cut.");
        assert_eq!(text_drawing("A", &[], 20.0, [0; 3]).unwrap_err().to_string(), "Text needs a font.");
        assert_eq!(
            text_drawing("A", &[b"not a font"], 20.0, [0; 3]).unwrap_err().to_string(),
            "The font could not be read. Use a TrueType or OpenType file."
        );
        assert_eq!(text_drawing("&<>", &[FONT], 20.0, [0; 3]).map(|d| d.size_mm().0 > 0.0).ok(), Some(true));
    }
}
