//! Pieces of plate that nothing wide enough to trust holds on to the rest.
//!
//! A narrow part is only reported by itself when it is longer than it may be wide, since a
//! point or a blunted corner does no harm. But where short necks are all that joins a piece
//! to the plate, the piece breaks off with them. So cut everything narrower than the limit,
//! and see what is left standing on its own.

use std::collections::BTreeSet;

use super::Plate;
use super::supports::{near, overlap};
use crate::Error;
use crate::geometry::{Corners, Point, Shape, Shapes, bounds, offset};

/// The pieces of `plate` that would come loose if every part narrower than `limit` broke,
/// given its solid shrunk by half of that. Islands that are loose anyway are left out.
pub(super) fn weakly_held(plate: &Plate, shrunk: &Shapes, limit: i32) -> Result<Shapes, Error> {
    let solid = &plate.solid;
    let raised = plate.supports.raised().is_some();
    let loose = |piece: usize| piece > 0 && (!raised || plate.supports.loose.contains(&piece));
    let mut cores: Vec<Vec<usize>> = vec![Vec::new(); solid.len()];
    for (i, core) in shrunk.iter().enumerate() {
        cores[home(solid, core)].push(i);
    }
    // The part of the rim that runs all the way round holds the rest.
    let rim = cores.first().and_then(|cores| cores.iter().copied().max_by_key(|&i| extent(&shrunk[i])));
    let Some(rim) = rim.filter(|_| cores[0].len() > 1 || (1..solid.len()).any(|piece| !loose(piece))) else {
        return Ok(Shapes::new());
    };

    // The supports follow the cores, each linked to those it stands on.
    let mut links = vec![Vec::new(); shrunk.len() + plate.supports.count()];
    if raised {
        for (support, (feet, next)) in (shrunk.len()..).zip(plate.supports.feet()) {
            links[support].extend(next.into_iter().map(|other| shrunk.len() + other));
            for (piece, foot) in feet {
                // A foot holds on to what is left of the plate under it, if anything is.
                let reach = offset(&vec![foot], limit / 2, Corners::Round)?;
                for &core in &cores[piece] {
                    if overlap(&reach, &near(std::slice::from_ref(&shrunk[core]), &reach)) {
                        links[support].push(core);
                        links[core].push(support);
                    }
                }
            }
        }
    }
    let mut queue = vec![rim];
    let mut held = BTreeSet::from([rim]);
    while let Some(part) = queue.pop() {
        queue.extend(links[part].iter().copied().filter(|&next| held.insert(next)));
    }

    let mut pieces = Shapes::new();
    for &i in (0..solid.len()).filter(|&piece| !loose(piece)).flat_map(|piece| &cores[piece]) {
        let core = vec![shrunk[i].clone()];
        // A wide spot in a thin line is part of the line.
        if !held.contains(&i) && !offset(&core, -limit / 2, Corners::Sharp)?.is_empty() {
            // Round corners keep it inside the plate, where sharp ones would run on past a
            // neck. Cutting them off again takes minutes on a plate with thousands of pieces.
            pieces.extend(offset(&core, limit / 2, Corners::Round)?);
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

fn extent(shape: &Shape) -> i64 {
    bounds(std::slice::from_ref(shape)).map_or(0, |(lo, hi)| i64::from(hi.x - lo.x) * i64::from(hi.y - lo.y))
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
        let edit = bridge([[19_000, 27_000], [28_000, 27_000]]);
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

    /// `settings` without the suggested supports that `drop` picks.
    fn without(art: &LabelMap, settings: &PlateSettings, drop: impl Fn(&SupportDrawing) -> bool) -> PlateSettings {
        let suggested = build_plates(art, settings, &[PAPER]).unwrap()[0].support_drawings();
        let removed = suggested.iter().filter(|support| drop(support)).map(|support| SupportEdit {
            paint: Colour(INK),
            kind: SupportKind::Raised,
            original: Some(support.ends),
            ends: None,
            raised: None,
        });
        PlateSettings { support_edits: removed.collect(), ..settings.clone() }
    }

    fn bridge(ends: [[i32; 2]; 2]) -> SupportEdit {
        SupportEdit { paint: Colour(INK), kind: SupportKind::Raised, original: None, ends: Some(ends), raised: None }
    }

    #[test]
    fn an_island_goes_with_the_piece_that_holds_it() {
        // A 4 mm island in a hole of the hanging square: bridges join it to that square alone.
        let square = square_on_necks(2);
        let art = art(|x, y| {
            let within = |lo: u32, hi: u32| (lo..hi).contains(&x) && (lo..hi).contains(&y);
            square.labels[(y * 400 + x) as usize] == 1 && (!within(150, 250) || within(180, 220))
        });
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..settings() };
        let hanging = report(&art, &raised);
        assert_eq!((hanging.islands.len(), hanging.weakly_held.len()), (0, 2), "{hanging:?}");
        let bridged = PlateSettings { support_edits: vec![bridge([[19_000, 24_000], [24_000, 24_000]])], ..raised };
        let held = report(&art, &bridged);
        assert_eq!((held.unplaced_supports, held.islands.len(), held.weakly_held.len()), (0, 0, 0), "{held:?}");
    }

    #[test]
    fn a_foot_on_a_neck_breaks_off_with_it() {
        // A 5 mm island beside a neck 1.5 mm wide, bridged to the middle of that neck only.
        let art = art(|x, y| {
            let within = |lo: u32, hi: u32| (lo..hi).contains(&x) && (lo..hi).contains(&y);
            let neck = (193..208).contains(&y) && x < 200;
            let island = (70..120).contains(&x) && (120..170).contains(&y);
            within(150, 250) || !within(50, 350) || neck || island
        });
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..settings() };
        let mut bridged = without(&art, &raised, |_| true);
        bridged.support_edits.push(bridge([[19_500, 29_300], [19_500, 35_500]]));
        for (min_web_mm, found) in [(0.6, 0), (2.0, 2)] {
            let report = report(&art, &PlateSettings { min_web_mm, ..bridged.clone() });
            assert_eq!((report.unplaced_supports, report.islands.len()), (0, 0), "{report:?}");
            assert_eq!(report.weakly_held.len(), found, "webs of {min_web_mm} mm: {report:?}");
        }
    }

    #[test]
    fn bridges_on_one_pillar_hold_across_a_thin_island() {
        // From the rim over an island 1.6 mm wide to a square that nothing else holds.
        let art = art(|x, y| {
            let within = |lo: u32, hi: u32| (lo..hi).contains(&x) && (lo..hi).contains(&y);
            let island = (92..108).contains(&x) && (192..208).contains(&y);
            within(150, 250) || !within(50, 350) || island
        });
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..settings() };
        let mut bridged = without(&art, &raised, |_| true);
        let ends = [[[13_500, 30_000], [20_600, 30_000]], [[19_400, 30_000], [27_000, 30_000]]];
        bridged.support_edits.extend(ends.map(bridge));
        for min_web_mm in [0.6, 2.0] {
            let report = report(&art, &PlateSettings { min_web_mm, ..bridged.clone() });
            assert_eq!((report.unplaced_supports, report.islands.len()), (0, 0), "{report:?}");
            assert_eq!(report.weakly_held, [], "webs of {min_web_mm} mm");
        }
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
        let one_side = without(&dumbbell, &raised, |support| {
            support.ends.iter().any(|end| (29_800..36_200).contains(&end[0]) && (26_800..33_200).contains(&end[1]))
        });
        let after = report(&dumbbell, &one_side);
        assert_eq!((after.islands.len(), after.weakly_held.len()), (0, 1), "{after:?}");
    }
}
