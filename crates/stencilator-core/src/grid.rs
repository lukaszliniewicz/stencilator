//! Finding pixel art's own grid: the cells it was drawn in, however it was enlarged.
//!
//! Pixel art enlarged by a whole factor is made of blocks of one colour, found exactly by
//! [`pixel_scale`]. Pixel art that went through a resampler, such as an export at a size
//! that is not a whole multiple, JPEG or lossy WebP, a crop through its cells, a thin
//! border or a stray row, is read within tolerances:
//!
//! 1. **Edges.** For each boundary between two columns, the rows that change colour across
//!    it by more than [`EDGE`] in some channel; the same for rows. A run of neighbouring
//!    boundaries counts as one edge at its centre.
//! 2. **Crispness.** Nearly all of the edges must be at most [`CRISP_PX`] pixels wide.
//!    Photos and smoothly scaled pictures stop here.
//! 3. **Cell side.** The commonest small gaps between edges suggest it. Around each, the
//!    side and offset on which the edges of both axes line up best ([`ALIGNED`]): the
//!    magnitude and phase of a periodogram, which allows sides that are not whole pixels.
//! 4. **Verification.** The middle half of every cell must be one colour within [`CELL`],
//!    in all but [`MIXED_CELLS`] of them. A cell cut by the picture's edge counts when
//!    nearly half of it is inside; thinner slivers are borders and are left out.
//!
//! The largest side that passes is used when it makes fewer cells than the exact reading.
//! Smoothly enlarged (bilinear) pixel art has no flat cells and is not read: it can be
//! resampled to a canvas instead.

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::ops::Range;

use crate::colour::Rgb;
use crate::resample::flatten;
use crate::source::{INVISIBLE_ALPHA, Image, pixel_scale};

/// Largest difference in any channel between neighbouring pixels of one colour: above
/// compression noise, below the step between two paints.
const EDGE: u8 = 40;
/// Largest difference in any channel from a cell's median inside the middle of the cell.
const CELL: u8 = 24;
/// Widest run of neighbouring boundaries still counted as one crisp edge, in pixels.
const CRISP_PX: usize = 3;
/// Share of the edges, by weight, that must be crisp.
const CRISP_SHARE: f64 = 0.9;
/// How tightly the edges must line up on the grid, as a share of the most they can: a
/// periodogram magnitude of 1 when every edge lies on a line of the grid, but edges fall
/// on whole pixels, so on lines a fractional distance `p` apart they scatter by up to
/// half a pixel, which caps it at `sin(π/p) / (π/p)`.
const ALIGNED: f64 = 0.85;
/// Share of cells whose middle may be more than one colour, such as a stray pixel's.
const MIXED_CELLS: f64 = 0.01;
/// Smallest cell side read within tolerance, in pixels.
const MIN_PITCH: f64 = 2.0;
/// Share of a cell that must be inside the picture for a cut cell to count.
const KEEP_SHARE: f64 = 0.45;
/// In a noisy picture, colours of cells closer than this in every channel are one colour.
/// Free-form artwork uses it too: a paint this close to the canvas colour is the canvas.
pub(crate) const NOISE: u8 = 8;
/// Most candidate cell sides suggested by the gaps between edges.
const SEEDS: usize = 3;

/// A picture's own grid: the cells it was drawn in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelGrid {
    /// Columns and rows of cells.
    pub cells: (u32, u32),
    /// Side of a cell, in the picture's pixels; not always a whole number.
    pub pitch: f64,
    /// Where the first column and row of cells start, in pixels: below 0 when the
    /// picture's edge cuts them, above 0 when a border is left out.
    pub origin: (f64, f64),
    /// Whether the cells are whole blocks of pixels from the corner, which sample exactly.
    pub exact: bool,
}

impl PixelGrid {
    /// Every pixel of a `width` by `height` picture a cell of its own.
    #[must_use]
    pub fn each_pixel(width: u32, height: u32) -> PixelGrid {
        PixelGrid { cells: (width, height), pitch: 1.0, origin: (0.0, 0.0), exact: true }
    }

    /// The pixel spans of each cell's middle half along both axes.
    fn middles(&self, image: &Image) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
        (
            axis_middles(image.width, self.pitch, self.origin.0, self.cells.0),
            axis_middles(image.height, self.pitch, self.origin.1, self.cells.1),
        )
    }
}

/// Reads a picture's own grid: exactly for whole blocks of pixels from the corner (see
/// [`pixel_scale`]), and within tolerance when that finds fewer, larger cells.
pub fn read_grid(image: &Image) -> PixelGrid {
    let scale = pixel_scale(image).max(1);
    let exact = PixelGrid {
        cells: (image.width / scale, image.height / scale),
        pitch: f64::from(scale),
        origin: (0.0, 0.0),
        exact: true,
    };
    let count = |grid: &PixelGrid| u64::from(grid.cells.0) * u64::from(grid.cells.1);
    match tolerant_grid(image) {
        Some(grid) if count(&grid) < count(&exact) => grid,
        _ => exact,
    }
}

/// One colour per cell of a grid read within tolerance, rows from the top: the median of
/// each cell's middle half, laid on the background colour. Cells whose alpha comes to no
/// more than [`INVISIBLE_ALPHA`] take the background exactly. When the middles were not
/// clean, as in a JPEG, colours closer than [`NOISE`] in every channel become the
/// commonest of them, the background colour first.
pub(crate) fn sample_grid(image: &Image, grid: &PixelGrid, background: Rgb) -> Vec<Rgb> {
    let (columns, rows) = grid.middles(image);
    let mut rgba = Vec::with_capacity(columns.len() * rows.len() * 4);
    let mut noisy = false;
    for rows in &rows {
        for columns in &columns {
            let (mut median, deviation) = cell_colour(image, columns, rows);
            noisy |= deviation > 0;
            if median[3] <= INVISIBLE_ALPHA {
                median = [0; 4];
            }
            rgba.extend(median);
        }
    }
    let cells = Image { width: grid.cells.0, height: grid.cells.1, rgba };
    let mut rgb = flatten(&cells, background);
    if noisy {
        merge_noise(&mut rgb, background);
    }
    rgb
}

/// A pixel as compared: transparent ones, up to [`INVISIBLE_ALPHA`], all alike.
fn seen(pixel: [u8; 4]) -> [u8; 4] {
    if pixel[3] <= INVISIBLE_ALPHA { [0; 4] } else { pixel }
}

fn differs(a: [u8; 4], b: [u8; 4]) -> bool {
    let (a, b) = (seen(a), seen(b));
    a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > EDGE)
}

/// For each boundary, how many lines of pixels change colour across it: `columns[x]`
/// between pixel columns `x - 1` and `x`, `rows[y]` likewise. Index 0 stays 0.
fn edge_counts(image: &Image) -> (Vec<u32>, Vec<u32>) {
    let (width, height) = (image.width as usize, image.height as usize);
    let pixels = image.rgba.as_chunks::<4>().0;
    let mut columns = vec![0_u32; width];
    let mut rows = vec![0_u32; height];
    for y in 0..height {
        let row = &pixels[y * width..(y + 1) * width];
        for (x, pair) in (1..).zip(row.windows(2)) {
            if differs(pair[0], pair[1]) {
                columns[x] += 1;
            }
        }
        if y > 0 {
            let above = &pixels[(y - 1) * width..y * width];
            rows[y] = above.iter().zip(row).map(|(a, b)| u32::from(differs(*a, *b))).sum();
        }
    }
    (columns, rows)
}

/// A run of neighbouring boundaries with changes, taken as one edge.
struct Edge {
    /// Where it lies, in pixels from the start of the axis.
    at: f64,
    /// How many changes it gathers.
    weight: f64,
    /// How many boundaries it spans.
    width: usize,
}

fn edges(counts: &[u32]) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut i = 1;
    while i < counts.len() {
        if counts[i] == 0 {
            i += 1;
            continue;
        }
        let start = i;
        let (mut weight, mut moment) = (0.0, 0.0);
        while i < counts.len() && counts[i] > 0 {
            weight += f64::from(counts[i]);
            #[allow(clippy::cast_precision_loss, reason = "picture sides are far below 2^52")]
            let at = i as f64;
            moment += f64::from(counts[i]) * at;
            i += 1;
        }
        edges.push(Edge { at: moment / weight, weight, width: i - start });
    }
    edges
}

/// The commonest gaps between strong edges, smallest first, as candidate cell sides.
fn seeds(axes: [&[Edge]; 2]) -> Vec<f64> {
    let mut gaps: BTreeMap<u32, usize> = BTreeMap::new();
    let mut total = 0;
    for edges in axes {
        #[allow(clippy::cast_precision_loss, reason = "edge counts are far below 2^52")]
        let mean = edges.iter().map(|e| e.weight).sum::<f64>() / edges.len().max(1) as f64;
        let strong: Vec<f64> = edges.iter().filter(|e| e.weight >= (0.1 * mean).max(2.0)).map(|e| e.at).collect();
        for pair in strong.windows(2) {
            let gap = (pair[1] - pair[0]).round();
            if gap >= MIN_PITCH {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a positive gap within a side"
                )]
                let gap = gap as u32;
                *gaps.entry(gap).or_default() += 1;
                total += 1;
            }
        }
    }
    let common = (total / 50).max(2);
    gaps.into_iter().filter(|&(_, n)| n >= common).map(|(gap, _)| f64::from(gap)).take(SEEDS).collect()
}

/// How tightly the edges line up on lines `pitch` apart, from 0 to 1, and the offset of
/// those lines in `[0, pitch)`. An axis without edges lines up with anything.
fn alignment(edges: &[Edge], pitch: f64) -> (f64, f64) {
    let (mut re, mut im, mut total) = (0.0, 0.0, 0.0);
    for edge in edges {
        let (sin, cos) = libm::sincos(TAU * edge.at / pitch);
        re += edge.weight * cos;
        im += edge.weight * sin;
        total += edge.weight;
    }
    if total == 0.0 {
        return (1.0, 0.0);
    }
    let offset = (libm::atan2(im, re) / TAU * pitch).rem_euclid(pitch);
    (libm::hypot(re, im) / total, offset)
}

/// A cell side with the offsets of its lines across and down, and how well both axes'
/// edges line up on them, as a share of the most they can (see [`ALIGNED`]).
#[derive(Clone, Copy)]
struct Candidate {
    pitch: f64,
    offsets: (f64, f64),
    score: f64,
}

/// The best-aligned cell side between `low` and `high`, if it lines up well enough.
///
/// A coarse pass finds the peak: over the longest side, a step moves the last line by at
/// most a fifth of a cell. A fine pass around it moves the last line by at most a fifth
/// of a pixel, so the cells stay on the picture's own to its far edge.
fn best_between(axes: [&[Edge]; 2], (low, high): (f64, f64), longest: f64) -> Option<Candidate> {
    let coarse = (0.2 * low * low / longest).clamp(1e-4, 0.01);
    let fine = (0.2 * low / longest).clamp(1e-5, coarse);
    let peak = scan(axes, (low, high), coarse)?;
    let best = scan(axes, ((peak.pitch - coarse).max(low), (peak.pitch + coarse).min(high)), fine)?;
    (best.score >= ALIGNED).then_some(best)
}

/// The cell side from `low` to `high`, in steps of `step`, on which the edges line up best.
fn scan(axes: [&[Edge]; 2], (low, high): (f64, f64), step: f64) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    let mut pitch = low;
    while pitch <= high {
        let (x, offset_x) = alignment(axes[0], pitch);
        let (y, offset_y) = alignment(axes[1], pitch);
        let scatter = std::f64::consts::PI / pitch;
        let score = x.min(y) / (libm::sin(scatter) / scatter);
        if best.is_none_or(|b| score > b.score) {
            best = Some(Candidate { pitch, offsets: (offset_x, offset_y), score });
        }
        pitch += step;
    }
    best
}

/// Where the first kept cell along an axis of `length` pixels starts, and how many cells
/// there are, for lines at `offset + k * pitch`. A cell the picture's edge cuts is kept
/// when at least [`KEEP_SHARE`] of it is inside.
fn axis_cells(length: u32, pitch: f64, offset: f64) -> (f64, u32) {
    let length = f64::from(length);
    let first = if offset >= KEEP_SHARE * pitch { offset - pitch } else { offset };
    let mut count = 0;
    let mut start = first;
    while start < length && (start + pitch).min(length) - start.max(0.0) >= KEEP_SHARE * pitch {
        count += 1;
        start += pitch;
    }
    (first, count)
}

/// The pixels in the middle half of each of `count` cells from `start` along an axis: those
/// whose centres lie there, or the pixel at the cell's centre when none do.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to the picture")]
fn axis_middles(length: u32, pitch: f64, start: f64, count: u32) -> Vec<Range<usize>> {
    let last = f64::from(length) - 1.0;
    (0..count)
        .map(|k| {
            let a = (start + f64::from(k) * pitch).max(0.0);
            let b = (start + f64::from(k + 1) * pitch).min(f64::from(length));
            let margin = (b - a) / 4.0;
            let (low, high) = ((a + margin - 0.5).ceil(), (b - margin - 0.5).floor());
            if low > high {
                let centre = f64::midpoint(a, b).floor().clamp(0.0, last) as usize;
                centre..centre + 1
            } else {
                low.clamp(0.0, last) as usize..high.clamp(0.0, last) as usize + 1
            }
        })
        .collect()
}

/// The median of each channel over a block of pixels, and the largest difference of any
/// pixel from it in any channel.
fn cell_colour(image: &Image, columns: &Range<usize>, rows: &Range<usize>) -> ([u8; 4], u8) {
    let width = image.width as usize;
    let pixels = image.rgba.as_chunks::<4>().0;
    let block: Vec<[u8; 4]> =
        rows.clone().flat_map(|y| columns.clone().map(move |x| seen(pixels[y * width + x]))).collect();
    let median = [0, 1, 2, 3].map(|c| {
        let mut values: Vec<u8> = block.iter().map(|p| p[c]).collect();
        let middle = values.len() / 2;
        *values.select_nth_unstable(middle).1
    });
    let deviation = block.iter().flat_map(|p| p.iter().zip(median).map(|(v, m)| v.abs_diff(m))).max().unwrap_or(0);
    (median, deviation)
}

/// Whether the middle of all but [`MIXED_CELLS`] of the grid's cells is one colour.
fn cells_are_flat(image: &Image, grid: &PixelGrid) -> bool {
    let (columns, rows) = grid.middles(image);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a share of a cell count"
    )]
    let allowed = (MIXED_CELLS * (columns.len() * rows.len()) as f64) as usize;
    let mut mixed = 0;
    for rows in &rows {
        for columns in &columns {
            if cell_colour(image, columns, rows).1 > CELL {
                mixed += 1;
                if mixed > allowed {
                    return false;
                }
            }
        }
    }
    true
}

/// The grid read within tolerance, as the module describes, if there is one.
fn tolerant_grid(image: &Image) -> Option<PixelGrid> {
    let (columns, rows) = edge_counts(image);
    let (across, down) = (edges(&columns), edges(&rows));
    let weight = |edges: &[Edge], crisp: bool| -> f64 {
        edges.iter().filter(|e| !crisp || e.width <= CRISP_PX).map(|e| e.weight).sum()
    };
    let total = weight(&across, false) + weight(&down, false);
    if total == 0.0 || weight(&across, true) + weight(&down, true) < CRISP_SHARE * total {
        return None;
    }
    let axes = [across.as_slice(), down.as_slice()];
    let longest = f64::from(image.width.max(image.height));
    let widest = f64::from(image.width.min(image.height)) / 2.0;
    let mut candidates: Vec<Candidate> = Vec::new();
    for seed in seeds(axes) {
        for (low, high) in [(seed - 1.0, seed + 1.0), (seed / 2.0 - 0.5, seed / 2.0 + 0.5)] {
            let (low, high) = (low.max(MIN_PITCH), high.min(widest));
            if low <= high
                && let Some(found) = best_between(axes, (low, high), longest)
                && candidates.iter().all(|c| (c.pitch - found.pitch).abs() > 0.05)
            {
                candidates.push(found);
            }
        }
    }
    candidates.sort_by(|a, b| b.pitch.total_cmp(&a.pitch));
    candidates.into_iter().find_map(|c| {
        let (start_x, count_x) = axis_cells(image.width, c.pitch, c.offsets.0);
        let (start_y, count_y) = axis_cells(image.height, c.pitch, c.offsets.1);
        let grid = PixelGrid { cells: (count_x, count_y), pitch: c.pitch, origin: (start_x, start_y), exact: false };
        (count_x >= 2 && count_y >= 2 && cells_are_flat(image, &grid)).then_some(grid)
    })
}

/// Gives colours closer than [`NOISE`] in every channel the commonest one among them, the
/// background colour before any other.
fn merge_noise(rgb: &mut [Rgb], background: Rgb) {
    let mut counts: BTreeMap<Rgb, usize> = BTreeMap::new();
    for &colour in rgb.iter() {
        *counts.entry(colour).or_default() += 1;
    }
    let mut by_count: Vec<(Rgb, usize)> = counts.into_iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let close = |a: Rgb, b: Rgb| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= NOISE);
    let mut kept = vec![background];
    let mut becomes: BTreeMap<Rgb, Rgb> = BTreeMap::new();
    for (colour, _) in by_count {
        let target = kept.iter().copied().find(|&k| close(k, colour)).unwrap_or_else(|| {
            kept.push(colour);
            colour
        });
        becomes.insert(colour, target);
    }
    for colour in rgb {
        *colour = becomes[colour];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    /// Well-separated colours, the first transparent.
    const PALETTE: [[u8; 4]; 8] = [
        [0, 0, 0, 0],
        [43, 35, 32, 255],
        [232, 119, 46, 255],
        [156, 61, 23, 255],
        [250, 240, 220, 255],
        [90, 140, 60, 255],
        [40, 80, 160, 255],
        [255, 210, 60, 255],
    ];

    /// `n` by `n` cells of random paints, with transparent patches.
    fn art(n: u32, seed: u64) -> Vec<usize> {
        let mut rng = Rng::new(seed);
        (0..n * n).map(|_| if rng.below(4) == 0 { 0 } else { rng.below(PALETTE.len()) }).collect()
    }

    /// The art drawn `size` pixels a side by nearest neighbour, as an image editor scales.
    fn drawn(cells: &[usize], n: u32, size: u32) -> Image {
        let cell = |p: u32| ((u64::from(p) * u64::from(n) + u64::from(n) / 2) / u64::from(size)).min(u64::from(n) - 1);
        let mut rgba = Vec::new();
        for y in 0..size {
            for x in 0..size {
                #[allow(clippy::cast_possible_truncation, reason = "below n")]
                let i = (cell(y) * u64::from(n) + cell(x)) as usize;
                rgba.extend(PALETTE[cells[i]]);
            }
        }
        Image { width: size, height: size, rgba }
    }

    /// The part of `image` from (`x`, `y`), `width` by `height`, transparent outside it.
    fn cut(image: &Image, (x, y): (i64, i64), (width, height): (u32, u32), border: [u8; 4]) -> Image {
        let mut rgba = Vec::new();
        for row in 0..i64::from(height) {
            for column in 0..i64::from(width) {
                let (sx, sy) = (column + x, row + y);
                let inside = (0..i64::from(image.width)).contains(&sx) && (0..i64::from(image.height)).contains(&sy);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "inside the image")]
                rgba.extend(if inside { image.pixel(sx as u32, sy as u32) } else { border });
            }
        }
        Image { width, height, rgba }
    }

    fn truth(cells: &[usize], background: Rgb) -> Vec<Rgb> {
        let rgba = cells.iter().flat_map(|&c| PALETTE[c]).collect();
        flatten(&Image { width: u32::try_from(cells.len()).unwrap(), height: 1, rgba }, background)
    }

    #[test]
    fn whole_blocks_from_the_corner_are_read_exactly() {
        let cells = art(50, 1);
        let grid = read_grid(&drawn(&cells, 50, 400));
        assert_eq!(grid, PixelGrid { cells: (50, 50), pitch: 8.0, origin: (0.0, 0.0), exact: true });
    }

    #[test]
    fn an_export_at_a_size_that_is_not_a_multiple_keeps_its_cells() {
        let cells = art(50, 2);
        for size in [567, 333, 129] {
            let image = drawn(&cells, 50, size);
            let grid = read_grid(&image);
            assert_eq!((grid.cells, grid.exact), ((50, 50), false), "{size}");
            assert!((grid.pitch - f64::from(size) / 50.0).abs() < 0.01, "{size}: {grid:?}");
            assert_eq!(sample_grid(&image, &grid, [255; 3]), truth(&cells, [255; 3]), "{size}");
        }
    }

    #[test]
    fn crops_borders_and_stray_rows_keep_the_cells() {
        let cells = art(50, 3);
        let image = drawn(&cells, 50, 400);
        let black = [0, 0, 0, 255];
        for (name, part, origin) in [
            ("crop by 4", cut(&image, (4, 4), (392, 392), black), (-4.0, -4.0)),
            ("crop by 3", cut(&image, (3, 3), (394, 394), black), (-3.0, -3.0)),
            ("1-pixel frame", cut(&image, (-1, -1), (402, 402), black), (1.0, 1.0)),
            ("extra row", cut(&image, (0, 0), (400, 401), [0; 4]), (0.0, 0.0)),
        ] {
            let grid = read_grid(&part);
            assert_eq!(grid.cells, (50, 50), "{name}: {grid:?}");
            assert!(
                (grid.origin.0 - origin.0).abs() < 0.1 && (grid.origin.1 - origin.1).abs() < 0.1,
                "{name}: {grid:?}"
            );
            assert_eq!(sample_grid(&part, &grid, [255; 3]), truth(&cells, [255; 3]), "{name}");
        }
    }

    #[test]
    fn jpeg_noise_is_read_through_and_merged_away() {
        let cells = art(40, 4);
        let image = drawn(&cells, 40, 320);
        // On white, as a JPEG has no transparency.
        let rgb: Vec<u8> = flatten(&image, [255; 3]).into_iter().flatten().collect();
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 90).encode(&rgb, 320, 320, jpeg_encoder::ColorType::Rgb).unwrap();
        let noisy = crate::source::decode(&jpeg).unwrap();
        assert_ne!(noisy.rgba, image.rgba);
        let grid = read_grid(&noisy);
        assert_eq!(grid.cells, (40, 40), "{grid:?}");
        let sampled = sample_grid(&noisy, &grid, [255; 3]);
        let expected = truth(&cells, [255; 3]);
        let distinct = |colours: &[Rgb]| colours.iter().collect::<std::collections::BTreeSet<_>>().len();
        assert_eq!(distinct(&sampled), distinct(&expected));
        for (got, want) in sampled.iter().zip(&expected) {
            assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(*w) <= 6), "{got:?} for {want:?}");
        }
        // The canvas colour stays exact, so it keeps its paint without a stencil.
        assert!(sampled.contains(&[255; 3]));
    }

    #[test]
    fn a_stray_pixel_leaves_the_cells_and_their_colours() {
        let cells = art(50, 5);
        let mut image = drawn(&cells, 50, 400);
        let at = (203 * 400 + 205) * 4;
        image.rgba[at..at + 4].copy_from_slice(&[255, 0, 255, 255]);
        let grid = read_grid(&image);
        assert_eq!(grid.cells, (50, 50));
        assert_eq!(sample_grid(&image, &grid, [255; 3]), truth(&cells, [255; 3]));
    }

    #[test]
    fn pictures_without_a_coarser_grid_keep_every_pixel() {
        // Pixel art at one pixel per cell.
        let one = drawn(&art(64, 6), 64, 64);
        assert_eq!(read_grid(&one).cells, (64, 64));
        // A smooth photo-like gradient with fine texture.
        let mut rng = Rng::new(7);
        let mut rgba = Vec::new();
        for y in 0..150_u32 {
            for x in 0..200_u32 {
                #[allow(clippy::cast_possible_truncation, reason = "below 256")]
                let mut shade = |v: u32| (v + u32::try_from(rng.below(30)).unwrap()).min(255) as u8;
                rgba.extend([shade(x), shade(y), shade(u32::midpoint(x, y)), 255]);
            }
        }
        let photo = Image { width: 200, height: 150, rgba };
        assert_eq!(read_grid(&photo).cells, (200, 150));
        // A plain picture and a few rectangles stay as the exact reading has them.
        let plain = Image { width: 30, height: 20, rgba: vec![9; 30 * 20 * 4] };
        assert_eq!(read_grid(&plain), PixelGrid { cells: (3, 2), pitch: 10.0, origin: (0.0, 0.0), exact: true });
    }

    #[test]
    fn smoothly_enlarged_art_is_not_read() {
        // Each cell a ramp to the next, as a bilinear enlargement makes it.
        let mut rgba = Vec::new();
        for _ in 0..80_u32 {
            for x in 0..80_u32 {
                #[allow(clippy::cast_possible_truncation, reason = "below 256")]
                let v = ((x * 255) / 79) as u8;
                rgba.extend([v, 255 - v, 128, 255]);
            }
        }
        let ramp = Image { width: 80, height: 80, rgba };
        assert!(read_grid(&ramp).exact);
    }

    #[test]
    fn noise_merges_into_the_commonest_colour_and_the_canvas_first() {
        let mut rgb =
            vec![[100, 100, 100], [103, 98, 100], [103, 98, 100], [250, 250, 250], [200, 0, 0], [130, 100, 100]];
        merge_noise(&mut rgb, [255; 3]);
        assert_eq!(
            rgb,
            [[103, 98, 100], [103, 98, 100], [103, 98, 100], [255, 255, 255], [200, 0, 0], [130, 100, 100]]
        );
    }
}
