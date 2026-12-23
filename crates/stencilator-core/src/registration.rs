//! An optional key on the plate and a separate frame that holds it against the work.
//!
//! The frame's rim can have two grooves for film that covers the work around it. The film
//! is laid over the frame and pressed into the outer groove, which holds it, then trimmed
//! along the inner one, which guides the knife and keeps its tip off the work.

use serde::Serialize;
use std::ops::RangeInclusive;

use crate::Error;
use crate::geometry::{BedFit, Contour, Point, Shapes, bed_fit, difference, mm, rectangle, translate, um, union};
use crate::mesh::{Mesh, Slab, mesh_slabs};
use crate::stencil::{check_thickness, encode_stl};

const KEY_DEPTH_UM: i32 = 3_000;
const GRIP_DEPTH_UM: i32 = 3_000;

/// The rim used by project files without a custom frame width.
pub const DEFAULT_RIM_MM: f64 = 5.0;
/// Leave at least one millimetre of rim at the grip above the key.
pub const FRAME_RIM_MM: RangeInclusive<f64> = 4.0..=20.0;
/// Accepted heights above the top of the plain plate, in millimetres.
pub const FRAME_EXTRA_HEIGHT_MM: RangeInclusive<f64> = 0.0..=3.0;

/// Accepted widths of the groove that holds film, in millimetres.
pub const FRAME_GROOVE_MM: RangeInclusive<f64> = 1.0..=3.0;
/// The holding groove's width when nobody chooses another, in millimetres: a push fit for
/// thin film with a length of 1.75 mm printer filament over it.
pub const DEFAULT_GROOVE_MM: f64 = 1.8;
/// The least height of a frame with grooves, in millimetres.
pub const GROOVED_HEIGHT_MM: f64 = 1.6;

/// Width of the groove that guides the knife: room for a blade, and wide enough to print.
const TRIM_UM: i32 = 1_000;
/// Rim left outside the holding groove, and between the two grooves.
const GROOVE_WALL_UM: i32 = 1_500;
/// Least rim between the trimming groove and the grip above the key.
const GRIP_WALL_UM: i32 = 1_200;
/// Frame left under the grooves.
const GROOVE_FLOOR_UM: i32 = 600;
/// Deep enough for filament to lie flush; deeper only weakens the rim.
const GROOVE_DEPTH_UM: i32 = 2_000;

fn grooved_rim_um(groove_um: i32) -> i32 {
    2 * GROOVE_WALL_UM + groove_um + TRIM_UM + GRIP_WALL_UM + GRIP_DEPTH_UM
}

/// The narrowest rim, in millimetres, that takes a holding groove this wide and the
/// trimming groove inside it, clear of the grip above the key.
#[must_use]
pub fn grooved_rim_mm(groove_mm: f64) -> f64 {
    // Shells ask before the width is checked; an absurd one is refused later.
    mm(grooved_rim_um(um(groove_mm.clamp(0.0, *FRAME_RIM_MM.end()))))
}

/// The least height above plates this thick, in millimetres, that takes the grooves;
/// negative where the plates alone are high enough.
#[must_use]
pub fn grooved_extra_height_mm(thickness_mm: f64) -> f64 {
    // Rounded as the frame is, thickness first, so that the two add up to enough.
    mm(um(GROOVED_HEIGHT_MM) - um(thickness_mm.clamp(0.0, *FRAME_RIM_MM.end())))
}

/// Checks that a rim this wide and a frame this high have room for the grooves.
pub(crate) fn check_grooves(groove_um: i32, rim_um: i32, height_um: i32) -> Result<(), Error> {
    let least = grooved_rim_um(groove_um);
    if rim_um < least {
        return Err(Error::Settings(format!(
            "Film grooves need a wider frame: make the rim at least {} mm, or the groove narrower.",
            mm(least)
        )));
    }
    groove_depth(height_um).map(|_| ())
}

fn groove_depth(height_um: i32) -> Result<i32, Error> {
    let short = um(GROOVED_HEIGHT_MM) - height_um;
    if short > 0 {
        return Err(Error::Settings(format!(
            "Film grooves need a frame at least {GROOVED_HEIGHT_MM} mm high: raise it by another {} mm.",
            mm(short)
        )));
    }
    Ok((height_um - GROOVE_FLOOR_UM).min(GROOVE_DEPTH_UM))
}

pub(crate) fn frame_allowance_um(clearance_um: i32, rim_um: i32) -> (i32, i32) {
    let rim = 2 * (rim_um + clearance_um);
    (rim, rim + KEY_DEPTH_UM)
}

/// The name of the frame in a set's print files.
pub const FRAME_NAME: &str = "registration-frame";
/// The name of the frame's STL in a folder or zip of print files.
pub const FRAME_FILE: &str = "registration-frame.stl";

/// The shared blank and its matching key pocket. All dimensions are in micrometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Registration {
    body: (i32, i32),
    clearance: i32,
    rim: i32,
    extra_height: i32,
    groove: Option<i32>,
}

impl Registration {
    pub(crate) fn new(
        body_um: (i32, i32),
        clearance_um: i32,
        rim_um: i32,
        extra_height_um: i32,
    ) -> Result<Self, Error> {
        let registration =
            Self { body: body_um, clearance: clearance_um, rim: rim_um, extra_height: extra_height_um, groove: None };
        let (w, h) = registration.frame_size_um();
        if w.max(h) >= 1 << 30 {
            return Err(Error::Geometry("The registration frame would be too large to work with.".to_owned()));
        }
        Ok(registration)
    }

    /// The same frame with film grooves, the holding one this wide.
    pub(crate) fn with_groove(self, groove_um: Option<i32>) -> Self {
        Self { groove: groove_um, ..self }
    }

    pub(crate) fn plate_size_um(self) -> (i32, i32) {
        (self.body.0, self.body.1 + KEY_DEPTH_UM)
    }

    fn frame_size_um(self) -> (i32, i32) {
        let (x, y) = frame_allowance_um(self.clearance, self.rim);
        (self.body.0 + x, self.body.1 + y)
    }

    fn key(self) -> (i32, i32) {
        let w = self.body.0;
        let start = (w / 8).min(5_000);
        (start, start + (w / 4).min(8_000))
    }

    /// Move the keyed blank's edges out by `gap` to make its matching pocket.
    fn profile(self, gap: i32) -> Contour {
        let (w, h) = self.body;
        let (left, right) = self.key();
        let top = h + gap;
        vec![
            Point::new(-gap, -gap),
            Point::new(w + gap, -gap),
            Point::new(w + gap, top),
            Point::new(right + gap, top),
            Point::new(right + gap, top + KEY_DEPTH_UM),
            Point::new(left - gap, top + KEY_DEPTH_UM),
            Point::new(left - gap, top),
            Point::new(-gap, top),
        ]
    }

    pub(crate) fn outline(self) -> Shapes {
        vec![vec![self.profile(0)]]
    }

    fn pocket(self) -> Shapes {
        let (left, right) = self.key();
        let centre = left.midpoint(right);
        let half_grip = (self.body.0 / 4).min(6_000);
        let tip = self.plate_size_um().1 + self.clearance;
        // Leave room for a nail or pick at the tab's end without loosening its
        // shoulders or cutting all the way through the frame.
        let grip = rectangle(centre - half_grip, tip - 500, centre + half_grip, tip + GRIP_DEPTH_UM);
        union(&vec![vec![self.profile(self.clearance)]], &vec![vec![grip]])
    }

    pub(crate) fn frame(self) -> Frame {
        let size_um = self.frame_size_um();
        let outer = vec![vec![rectangle(0, 0, size_um.0, size_um.1)]];
        let shift = self.rim + self.clearance;
        let solid = difference(&outer, &translate(&self.pocket(), shift, shift));
        let grooves = self.groove.map_or_else(Shapes::new, |width| {
            let trim = 2 * GROOVE_WALL_UM + width;
            [ring(size_um, GROOVE_WALL_UM, width), ring(size_um, trim, TRIM_UM)].concat()
        });
        Frame {
            size_um,
            solid,
            grooves,
            groove_um: self.groove,
            clearance_um: self.clearance,
            extra_height_um: self.extra_height,
        }
    }
}

/// A band `width` wide all round a rectangle of `size`, `inset` from its edges.
fn ring((w, h): (i32, i32), inset: i32, width: i32) -> Shapes {
    let within = |gap: i32| vec![vec![rectangle(gap, gap, w - gap, h - gap)]];
    difference(&within(inset), &within(inset + width))
}

/// The reusable frame for a set of keyed plates.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Width and height in micrometres, including the entire rim.
    pub size_um: (i32, i32),
    /// Frame material, in micrometres from its bottom-left corner.
    pub solid: Shapes,
    /// Grooves cut into the top of the rim, the one that holds film first, then the one it
    /// is trimmed along; none unless requested.
    pub grooves: Shapes,
    groove_um: Option<i32>,
    clearance_um: i32,
    extra_height_um: i32,
}

/// The grooves for film in a frame's rim, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct GrooveReport {
    /// Width of the outer groove, which holds the film.
    pub hold_mm: f64,
    /// Width of the inner groove, which guides the knife.
    pub trim_mm: f64,
    /// Depth of both.
    pub depth_mm: f64,
}

/// The frame's size and its fit on the print bed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FrameReport {
    /// Overall width in millimetres.
    pub width_mm: f64,
    /// Overall depth along the bed in millimetres.
    pub height_mm: f64,
    /// Overall height off the bed, when different from the plate thickness.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
    /// Gap from the plate to the frame at each edge, in millimetres.
    pub clearance_mm: f64,
    /// The grooves for film, when requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grooves: Option<GrooveReport>,
    /// Whether the frame fits the bed, turned if need be.
    pub fits_bed: bool,
    /// How the frame fits the bed: as drawn, after a quarter-turn, or not at all.
    pub bed_fit: BedFit,
    /// The STL file name in a set.
    pub file: &'static str,
}

impl FrameReport {
    /// The report as JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

impl Frame {
    /// The frame as a closed solid, using the plate thickness plus the chosen extra height.
    ///
    /// # Errors
    ///
    /// [`Error::Stencil`] for an out-of-range thickness, [`Error::Settings`] if the frame
    /// is too low for its grooves, or [`Error::Geometry`] if the mesh cannot be closed.
    pub fn mesh(&self, thickness_mm: f64) -> Result<Mesh, Error> {
        check_thickness(thickness_mm)?;
        let height = um(thickness_mm) + self.extra_height_um;
        if self.grooves.is_empty() {
            return mesh_slabs(&[Slab { z0: 0, z1: height, shapes: self.solid.clone() }]);
        }
        let floor = height - groove_depth(height)?;
        mesh_slabs(&[
            Slab { z0: 0, z1: floor, shapes: self.solid.clone() },
            Slab { z0: floor, z1: height, shapes: difference(&self.solid, &self.grooves) },
        ])
    }

    /// The frame as binary STL in millimetres.
    ///
    /// # Errors
    ///
    /// As [`Frame::mesh`].
    pub fn stl(&self, thickness_mm: f64) -> Result<Vec<u8>, Error> {
        Ok(encode_stl(&self.mesh(thickness_mm)?.triangles_mm(), "registration frame"))
    }

    /// The frame's dimensions and nominal clearance, and whether it fits the bed.
    pub fn report(&self, bed_mm: (f64, f64), plate_thickness_mm: f64) -> FrameReport {
        let (width_mm, height_mm) = (mm(self.size_um.0), mm(self.size_um.1));
        let fit = bed_fit((width_mm, height_mm), bed_mm);
        let depth = groove_depth(um(plate_thickness_mm) + self.extra_height_um).ok();
        FrameReport {
            width_mm,
            height_mm,
            thickness_mm: (self.extra_height_um != 0).then(|| mm(um(plate_thickness_mm) + self.extra_height_um)),
            clearance_mm: mm(self.clearance_um),
            grooves: self.groove_um.zip(depth).map(|(width, depth)| GrooveReport {
                hold_mm: mm(width),
                trim_mm: mm(TRIM_UM),
                depth_mm: mm(depth),
            }),
            fits_bed: fit.fits(),
            bed_fit: fit,
            file: FRAME_FILE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Corners, area_mm2, bounds, intersection, offset};
    use crate::mesh::inspect;

    #[test]
    fn the_frame_fits_the_keyed_blank_with_clearance_and_room_to_lift_it() {
        let registration = Registration::new((90_000, 70_000), 300, 5_000, 0).unwrap();
        let frame = registration.frame();
        assert_eq!(registration.plate_size_um(), (90_000, 73_000));
        assert_eq!(frame.size_um, (100_600, 83_600));
        assert!(!frame.report((95.0, 90.0), 1.2).fits_bed);
        assert_eq!(frame.report((95.0, 90.0), 1.2).bed_fit, BedFit::TooLarge);
        assert!(frame.report((84.0, 101.0), 1.2).fits_bed, "the frame fits when turned");
        assert_eq!(frame.report((84.0, 101.0), 1.2).bed_fit, BedFit::QuarterTurn);
        assert_eq!(frame.report((101.0, 84.0), 1.2).bed_fit, BedFit::AsDrawn);
        let blank = translate(&registration.outline(), 5_300, 5_300);
        assert_eq!(intersection(&frame.solid, &blank), Shapes::new());
        let pocket = registration.pocket();
        // An 8 x 3 mm key with 0.3 mm clearance at its shoulders. The grip at
        // the tip leaves 2 mm of material to the outside of the rim.
        assert_eq!(intersection(&pocket, &vec![vec![rectangle(4699, 70_301, 4700, 72_800)]]), Shapes::new());
        assert_eq!(bounds(&pocket), Some((Point::new(-300, -300), Point::new(90_300, 76_300))));
        let mesh = inspect(&frame.mesh(1.2).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        assert!((mesh.volume_mm3 - area_mm2(&frame.solid) * 1.2).abs() < 1e-6, "{mesh:?}");
        assert_eq!(mesh.max_mm, [100.6, 83.6, 1.2]);
    }

    #[test]
    fn a_custom_rim_and_height_leave_the_key_and_work_face_unchanged() {
        let plain = Registration::new((90_000, 70_000), 300, 5_000, 0).unwrap();
        for rim in [4_000, 12_000] {
            let custom = Registration::new((90_000, 70_000), 300, rim, 600).unwrap();
            let frame = custom.frame();
            assert_eq!(custom.outline(), plain.outline());
            assert_eq!(custom.pocket(), plain.pocket());
            let shift = rim + 300;
            assert_eq!(intersection(&frame.solid, &translate(&custom.outline(), shift, shift)), Shapes::new());
            let mesh = inspect(&frame.mesh(1.2).unwrap());
            assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
            assert_eq!(mesh.min_mm, [0.0, 0.0, 0.0]);
            assert_eq!(mesh.max_mm, [mm(90_000 + 2 * shift), mm(73_000 + 2 * shift), 1.8]);
            assert_eq!(frame.report((120.0, 120.0), 1.2).thickness_mm, Some(1.8));
        }
    }

    #[test]
    fn grooves_run_all_round_the_rim_clear_of_the_pocket() {
        // At the narrowest rim, on a large frame and on one so small that the grip
        // reaches almost across it.
        for (body, groove) in [((90_000, 70_000), 1_800), ((4_050, 4_050), 3_000)] {
            let rim = grooved_rim_um(groove);
            let plain = Registration::new(body, 300, rim, 600).unwrap();
            let frame = plain.with_groove(Some(groove)).frame();
            assert_eq!((&frame.solid, frame.size_um), (&plain.frame().solid, plain.frame().size_um));
            let [hold, trim] = frame.grooves.as_slice() else { panic!("{:?}", frame.grooves) };
            assert_eq!(bounds(std::slice::from_ref(hold)).unwrap().0, Point::new(1_500, 1_500));
            assert_eq!(bounds(std::slice::from_ref(trim)).unwrap().0, Point::new(3_000 + groove, 3_000 + groove));
            // Neither groove breaks into the pocket: 1.2 mm of rim is left at the grip.
            let shift = rim + 300;
            let grown = |by| offset(&translate(&plain.pocket(), shift, shift), by, Corners::Sharp).unwrap();
            assert_eq!(intersection(&frame.grooves, &grown(GRIP_WALL_UM - 1)), Shapes::new());
            assert_ne!(intersection(&frame.grooves, &grown(GRIP_WALL_UM + 1)), Shapes::new());

            let mesh = inspect(&frame.mesh(1.2).unwrap());
            assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
            // 1.8 mm high with 0.6 mm left under the grooves.
            assert!((mesh.max_mm[2] - 1.8).abs() < 1e-9, "{mesh:?}");
            let volume = area_mm2(&frame.solid) * 1.8 - area_mm2(&frame.grooves) * 1.2;
            assert!((mesh.volume_mm3 - volume).abs() < 1e-6, "{mesh:?}");
            let report = frame.report((120.0, 120.0), 1.2).grooves.unwrap();
            assert_eq!((report.hold_mm, report.trim_mm, report.depth_mm), (mm(groove), 1.0, 1.2));
            assert_eq!(plain.frame().report((120.0, 120.0), 1.2).grooves, None);
        }
        // A thick frame's grooves stop at 2 mm.
        let thick = Registration::new((90_000, 70_000), 300, 10_000, 0).unwrap().with_groove(Some(1_800)).frame();
        assert_eq!(thick.report((120.0, 120.0), 5.0).grooves.unwrap().depth_mm, 2.0);
    }

    #[test]
    fn grooves_say_what_they_need_when_there_is_no_room() {
        assert_eq!((grooved_rim_mm(DEFAULT_GROOVE_MM), grooved_rim_mm(3.0)), (10.0, 11.2));
        assert!(check_grooves(1_800, 10_000, 1_600).is_ok());
        assert_eq!(
            check_grooves(1_800, 9_999, 1_800).unwrap_err().to_string(),
            "Film grooves need a wider frame: make the rim at least 10 mm, or the groove narrower."
        );
        assert_eq!(
            check_grooves(1_800, 10_000, 1_200).unwrap_err().to_string(),
            "Film grooves need a frame at least 1.6 mm high: raise it by another 0.4 mm."
        );
        // The room asked for is enough however the settings round to micrometres.
        for step in 0..2_000 {
            let value = 1.0 + f64::from(step) * 0.000_5;
            let height = um(value) + um(grooved_extra_height_mm(value));
            assert!(check_grooves(um(value), um(grooved_rim_mm(value)), height).is_ok(), "{value} mm");
        }
    }

    #[test]
    fn the_key_rejects_rotated_and_flipped_plates_even_on_small_square_blanks() {
        for side in [4_050, 12_000, 90_000] {
            let registration = Registration::new((side, side), 600, 5_000, 0).unwrap();
            let pocket = registration.pocket();
            for turned in 0..4 {
                for flipped in [false, true] {
                    let mut shape = registration.outline();
                    for p in shape.iter_mut().flatten().flatten() {
                        if flipped {
                            p.x = side - p.x;
                        }
                        for _ in 0..turned {
                            *p = Point::new(side - p.y, p.x);
                        }
                    }
                    // At the extrema of plate movement inside the frame; the
                    // wrong-facing key is still caught even at the closest side.
                    for dx in [-600, 0, 600] {
                        for dy in [-600, 0, 600] {
                            let fits = difference(&translate(&shape, dx, dy), &pocket).is_empty();
                            assert_eq!(
                                fits,
                                turned == 0 && !flipped,
                                "side {side}, turns {turned}, flipped {flipped}, offset {dx}, {dy}"
                            );
                        }
                    }
                }
            }
        }
    }
}
