//! Fill plates: a second plate for a coat with flat bridges, open only where those
//! bridges cover the opening, so that the two plates sprayed in turn leave no unpainted
//! lines.
//!
//! Each window is a bridge's footprint grown by the overlap, then cut back to the opening
//! as it was before any bridges. The fill plate never opens beyond its paint's own
//! opening, and the overlap allows for the plates not landing in exactly the same place.

use crate::Error;
use crate::geometry::{Corners, Shapes, intersection, offset, um, union};

use super::{Finish, Plate, PlateSettings, Supports, plate_solid};

impl Plate {
    /// The fill plate for the bridges just added to this plate, if they cover any of it.
    pub(super) fn fill_plate(
        &self,
        settings: &PlateSettings,
        body: (i32, i32),
        outline: &Shapes,
        unbridged: &Shapes,
        bridges: &Shapes,
        overlap: i32,
    ) -> Result<Option<Plate>, Error> {
        let widths = Widths { web: um(settings.min_web_mm), opening: um(settings.min_opening_mm) };
        let (windows, limited) = fill_windows(unbridged, bridges, overlap, widths)?;
        if windows.is_empty() {
            return Ok(None);
        }
        let mut fill = Plate {
            paint: self.paint,
            coat: self.coat,
            paints: self.paints,
            colour: self.colour,
            size_um: self.size_um,
            paint_mm2: self.paint_mm2,
            solid: plate_solid(outline, &windows),
            openings: windows,
            flat_bridges: None,
            registration: self.registration,
            finish: Finish::default(),
            supports: Supports::default(),
            flat_base: None,
            traced_mm2: None,
            overlap_limited: limited,
            fill: None,
            is_fill: true,
            stem: self.stem,
        };
        if !settings.finish.is_bare() {
            let openings = fill.openings.clone();
            fill.finish(settings, body, outline, &openings, &Shapes::new())?;
        }
        Ok(Some(fill))
    }
}

/// The narrowest plate material and opening the plates are checked against.
#[derive(Clone, Copy)]
struct Widths {
    web: i32,
    opening: i32,
}

/// The fill plate's openings, and whether any had to keep to its bridge's own strip.
///
/// Only the strip under each bridge needs paint; the overlap around it is painted through
/// the plate as well, so the windows are tidied there for printing. Gaps narrower than a
/// web between windows are closed, since they would print as loose hairs, and parts of
/// the overlap narrower than an opening are left to the plate. A window that would ring
/// plate material would cut it loose, so the bridges behind it keep to the strip they
/// cover. That rings nothing unless a bridge placed by hand covers a whole speck of
/// plate, which the fill plate's report then lists as an island.
fn fill_windows(unbridged: &Shapes, bridges: &Shapes, overlap: i32, widths: Widths) -> Result<(Shapes, bool), Error> {
    if bridges.is_empty() {
        return Ok((Shapes::new(), false));
    }
    let strips = intersection(unbridged, bridges);
    let grown = intersection(unbridged, &offset(bridges, overlap, Corners::Sharp)?);
    let (web, opening) = (widths.web / 2, widths.opening / 2);
    let closed = intersection(unbridged, &offset(&offset(&grown, web, Corners::Sharp)?, -web, Corners::Sharp)?);
    let opened = intersection(&closed, &offset(&offset(&closed, -opening, Corners::Sharp)?, opening, Corners::Sharp)?);
    let wide = intersection(unbridged, &union(&opened, &strips));
    let (ringed, kept): (Shapes, Shapes) = wide.into_iter().partition(|shape| shape.len() > 1);
    if ringed.is_empty() {
        return Ok((kept, false));
    }
    let behind: Shapes =
        bridges.iter().filter(|bridge| !intersection(&vec![(*bridge).clone()], &ringed).is_empty()).cloned().collect();
    Ok((union(&kept, &intersection(unbridged, &behind)), true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{area_mm2, difference, rectangle};

    fn square(x0: i32, y0: i32, x1: i32, y1: i32) -> Shapes {
        vec![vec![rectangle(x0, y0, x1, y1)]]
    }

    const WIDTHS: Widths = Widths { web: 600, opening: 500 };

    fn same(a: &Shapes, b: &Shapes) -> bool {
        difference(a, b).is_empty() && difference(b, a).is_empty()
    }

    #[test]
    fn a_window_widens_the_strip_only_within_the_opening() {
        // A 4 mm channel between the rim and an island, crossed by a 1.2 mm bridge
        // whose ends rest 0.6 mm on each side.
        let opening = difference(&square(0, 0, 20_000, 20_000), &square(4_000, 4_000, 16_000, 16_000));
        let bridge = square(9_400, -600, 10_600, 4_600);
        let (windows, limited) = fill_windows(&opening, &bridge, 1_000, WIDTHS).unwrap();
        assert!(!limited);
        assert!(same(&windows, &square(8_400, 0, 11_600, 4_000)), "{windows:?}");
        assert_eq!(difference(&windows, &opening), Shapes::new());
        assert!((area_mm2(&windows) - 3.2 * 4.0).abs() < 1e-9);
    }

    #[test]
    fn windows_closer_than_a_web_join() {
        let opening = square(0, 0, 20_000, 4_000);
        let bridges = [square(5_000, -600, 6_200, 4_600), square(8_500, -600, 9_700, 4_600)].concat();
        // Grown by 1 mm, the windows are 0.3 mm apart: too narrow a web to print.
        let (windows, _) = fill_windows(&opening, &bridges, 1_000, WIDTHS).unwrap();
        assert!(same(&windows, &square(4_000, 0, 10_700, 4_000)), "{windows:?}");
        // Grown by 0.5 mm, they stay 1.3 mm apart.
        let (windows, _) = fill_windows(&opening, &bridges, 500, WIDTHS).unwrap();
        assert_eq!(windows.len(), 2);
    }

    #[test]
    fn narrow_parts_of_the_overlap_are_left_to_the_plate() {
        // A 0.3 mm slit of the same paint leaves the channel beside the bridge, and another
        // runs from the channel under the bridge itself.
        let channel = square(0, 0, 20_000, 4_000);
        let beside = square(11_000, 4_000, 11_300, 5_000);
        let under = square(9_900, 4_000, 10_200, 5_000);
        let opening = union(&union(&channel, &beside), &under);
        let bridge = square(9_400, -600, 10_600, 4_600);
        let (windows, limited) = fill_windows(&opening, &bridge, 1_000, WIDTHS).unwrap();
        assert!(!limited);
        let strip = intersection(&opening, &bridge);
        assert_eq!(difference(&strip, &windows), Shapes::new(), "the strip under the bridge is kept whole");
        assert!(intersection(&windows, &beside).is_empty(), "{windows:?}");
        assert!(same(&windows, &union(&square(8_400, 0, 11_600, 4_000), &strip)), "{windows:?}");
    }

    #[test]
    fn a_window_that_would_ring_material_keeps_to_its_strip() {
        // A speck of another paint sits in the channel just beside the bridge.
        let channel = square(0, 0, 20_000, 4_000);
        let speck = square(10_850, 1_800, 11_050, 2_200);
        let opening = difference(&channel, &speck);
        let bridge = square(9_400, -600, 10_600, 4_600);
        let (windows, limited) = fill_windows(&opening, &bridge, 1_000, WIDTHS).unwrap();
        assert!(limited);
        assert!(same(&windows, &square(9_400, 0, 10_600, 4_000)), "{windows:?}");
        assert!(windows.iter().all(|shape| shape.len() == 1));
    }
}
