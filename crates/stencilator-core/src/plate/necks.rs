//! Pieces of plate that nothing wide enough to trust holds on to the rest.
//!
//! A narrow part is only reported by itself when it is longer than it may be wide, since a
//! point or a blunted corner does no harm. But where short necks are all that joins a piece
//! to the plate, the piece breaks off with them. So cut everything narrower than the limit,
//! and see what is left standing on its own.

use std::collections::BTreeSet;

use super::Plate;
use crate::Error;
use crate::geometry::{Corners, Point, Shape, Shapes, bounds, intersection, offset};

/// The pieces of `plate` that would come loose if every part narrower than `limit` broke,
/// given its solid shrunk by half of that. Islands that are loose anyway are left out.
pub(super) fn weakly_held(plate: &Plate, shrunk: &Shapes, limit: i32) -> Result<Shapes, Error> {
    let solid = &plate.solid;
    let raised = plate.supports.raised().is_some();
    let mut cores: Vec<Vec<usize>> = vec![Vec::new(); solid.len()];
    for (i, core) in shrunk.iter().enumerate() {
        cores[home(solid, core)].push(i);
    }
    let loose = |piece: usize| piece > 0 && (!raised || plate.supports.loose.contains(&piece));
    if (0..solid.len()).all(|piece| cores[piece].len() < 2 || loose(piece)) {
        return Ok(Shapes::new());
    }

    // What supports join, from the piece of the rim that runs all the way round.
    let mut links = vec![Vec::new(); shrunk.len()];
    if raised {
        for feet in plate.supports.feet() {
            let stood_on = feet.map(|(piece, foot)| {
                let on = cores[piece].iter().copied();
                on.clone().find(|&i| contains(&shrunk[i], foot)).or_else(|| largest(shrunk, on))
            });
            if let [Some(a), Some(b)] = stood_on {
                links[a].push(b);
                links[b].push(a);
            }
        }
    }
    let mut queue: Vec<usize> = largest(shrunk, cores[0].iter().copied()).into_iter().collect();
    let mut held: BTreeSet<usize> = queue.iter().copied().collect();
    while let Some(core) = queue.pop() {
        queue.extend(links[core].iter().copied().filter(|&next| held.insert(next)));
    }

    let mut pieces = Shapes::new();
    for piece in (0..solid.len()).filter(|&piece| cores[piece].len() > 1 && !loose(piece)) {
        for &i in cores[piece].iter().filter(|i| !held.contains(i)) {
            let core = vec![shrunk[i].clone()];
            // A wide spot in a thin line is part of the line.
            if !offset(&core, -limit / 2, Corners::Sharp)?.is_empty() {
                let whole = offset(&core, limit / 2, Corners::Sharp)?;
                let whole = intersection(&whole, &vec![solid[piece].clone()]);
                pieces.extend(largest(&whole, 0..whole.len()).map(|i| whole[i].clone()));
            }
        }
    }
    Ok(pieces)
}

/// The piece of the solid that a part of it belongs to. Any but the first lies in a hole of
/// another, so only the first can be confused with one inside it.
fn home(solid: &Shapes, part: &Shape) -> usize {
    let Some(&point) = part.first().and_then(|outline| outline.first()) else { return 0 };
    (1..solid.len()).find(|&i| contains(&solid[i], point)).unwrap_or(0)
}

fn largest(shapes: &Shapes, among: impl Iterator<Item = usize>) -> Option<usize> {
    let extent = |i: usize| {
        bounds(std::slice::from_ref(&shapes[i])).map_or(0, |(lo, hi)| i64::from(hi.x - lo.x) * i64::from(hi.y - lo.y))
    };
    among.max_by_key(|&i| (extent(i), std::cmp::Reverse(i)))
}

/// Whether a point lies in a shape, by how often a line from it crosses the outline.
fn contains(shape: &Shape, point: Point) -> bool {
    let near = bounds(std::slice::from_ref(shape))
        .is_some_and(|(lo, hi)| (lo.x..=hi.x).contains(&point.x) && (lo.y..=hi.y).contains(&point.y));
    let crossed = |contour: &Vec<Point>| {
        (0..contour.len())
            .filter(|&i| {
                let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
                let (low, high) = if a.y <= b.y { (a, b) } else { (b, a) };
                (low.y..high.y).contains(&point.y)
                    && (i64::from(point.x) - i64::from(low.x)) * i64::from(high.y - low.y)
                        < i64::from(high.x - low.x) * (i64::from(point.y) - i64::from(low.y))
            })
            .count()
    };
    near && shape.iter().map(crossed).sum::<usize>() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::project::Colour;

    const INK: Rgb = [20, 20, 20];
    const PAPER: Rgb = [255, 255, 255];

    fn settings() -> PlateSettings {
        PlateSettings { bridge_width_mm: None, raised_connectors: None, ..PlateSettings::default() }
    }

    /// A 40 mm drawing in 0.1 mm cells, with everything but `plate` inked.
    fn art(plate: impl Fn(u32, u32) -> bool) -> LabelMap {
        let cells = (0..400).flat_map(|y| (0..400).map(move |x| (x, y))).map(|(x, y)| u8::from(plate(x, y))).collect();
        LabelMap { width: 400, height: 400, cell_um: 100, palette: vec![INK, PAPER], labels: cells }
    }

    fn report(art: &LabelMap, settings: &PlateSettings) -> PlateReport {
        check_plate(&build_plates(art, settings, &[PAPER]).unwrap()[0], settings).unwrap()
    }

    /// A 15 mm square of plate with a 0.5 mm slit round it, crossed by a neck in the middle
    /// of each side, `width` cells wide.
    fn square_on_necks(width: u32) -> LabelMap {
        art(move |x, y| {
            let within = |lo: u32, hi: u32| (lo..hi).contains(&x) && (lo..hi).contains(&y);
            let neck = |v: u32| (200 - width / 2..200 + width.div_ceil(2)).contains(&v);
            within(125, 275) || !within(120, 280) || neck(x) || neck(y)
        })
    }

    #[test]
    fn a_piece_on_nothing_but_short_thin_necks_is_reported() {
        let settings = settings();
        for (width, found) in [(2, 1), (4, 1), (8, 0)] {
            let report = report(&square_on_necks(width), &settings);
            assert!(report.islands.is_empty() && report.thin_webs.is_empty(), "{report:?}");
            assert_eq!(report.weakly_held.len(), found, "necks {width} cells wide: {report:?}");
        }
        let held = report(&square_on_necks(2), &settings).weakly_held[0];
        assert!((held.width_mm - 15.0).abs() < 0.8 && (held.height_mm - 15.0).abs() < 0.8, "{held:?}");
        assert!((held.x_mm - 22.5).abs() < 0.5 && (held.y_mm - 22.5).abs() < 0.5, "{held:?}");
        // Under a lower limit the necks are wide enough.
        let lenient = PlateSettings { min_web_mm: 0.2, ..settings };
        assert_eq!(report(&square_on_necks(4), &lenient).weakly_held, []);
    }

    #[test]
    fn a_bridge_to_firm_plate_holds_such_a_piece() {
        let art = square_on_necks(2);
        let ends = [[19_000, 27_000], [28_000, 27_000]];
        let edit = SupportEdit {
            paint: Colour(INK),
            kind: SupportKind::Raised,
            original: None,
            ends: Some(ends),
            raised: None,
        };
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..settings() };
        assert_eq!(report(&art, &raised).weakly_held.len(), 1);
        let bridged = PlateSettings { support_edits: vec![edit], ..raised };
        let after = report(&art, &bridged);
        assert_eq!((after.unplaced_supports, after.weakly_held.len()), (0, 0), "{after:?}");
        let flat = SupportEdit { kind: SupportKind::Flat, ..edit };
        let bridged = PlateSettings { bridge_width_mm: Some(1.2), support_edits: vec![flat], ..settings() };
        let after = report(&art, &bridged);
        assert_eq!((after.unplaced_supports, after.weakly_held.len()), (0, 0), "{after:?}");
    }

    #[test]
    fn corners_lines_and_loose_islands_stay_quiet() {
        // Tapering points, a wide spot halfway along a thin line, and openings corner to corner.
        let quiet = art(|x, y| {
            let tooth = (100..300).contains(&x) && (50..100).contains(&y) && (x % 40) * 5 > (y - 50) * 4;
            let line = (100..300).contains(&x) && (197..203).contains(&y);
            let spot = (195..205).contains(&x) && (195..205).contains(&y);
            let frame = (100..300).contains(&x) && (50..350).contains(&y);
            tooth || line || spot || !frame
        });
        assert_eq!(report(&quiet, &settings()).weakly_held, []);
        let corners = art(|x, y| {
            let square = |x0: u32, y0: u32| (x0..x0 + 60).contains(&x) && (y0..y0 + 60).contains(&y);
            !(square(80, 80) || square(140, 140) || square(200, 80))
        });
        assert_eq!(report(&corners, &settings()).weakly_held, []);
        // Two halves of an island on a thin neck: loose as a whole, and reported as that.
        // Held by bridges on one half only, the other half still hangs on the neck.
        let dumbbell = art(|x, y| {
            let half = |x0: u32| (x0..x0 + 60).contains(&x) && (170..230).contains(&y);
            let neck = (160..240).contains(&x) && (199..201).contains(&y);
            let frame = (60..340).contains(&x) && (130..270).contains(&y);
            half(136) || half(200) || neck || !frame
        });
        let loose = report(&dumbbell, &settings());
        assert_eq!((loose.islands.len(), loose.weakly_held.len()), (1, 0), "{loose:?}");
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..settings() };
        let suggested = build_plates(&dumbbell, &raised, &[PAPER]).unwrap()[0].support_drawings();
        let on_the_right = |support: &SupportDrawing| {
            support.ends.iter().any(|end| (29_800..36_200).contains(&end[0]) && (26_800..33_200).contains(&end[1]))
        };
        let removed = suggested.iter().filter(|support| on_the_right(support)).map(|support| SupportEdit {
            paint: Colour(INK),
            kind: SupportKind::Raised,
            original: Some(support.ends),
            ends: None,
            raised: None,
        });
        let one_side = PlateSettings { support_edits: removed.collect(), ..raised.clone() };
        let after = report(&dumbbell, &one_side);
        assert_eq!((after.islands.len(), after.weakly_held.len()), (0, 1), "{suggested:?} {after:?}");
    }
}
