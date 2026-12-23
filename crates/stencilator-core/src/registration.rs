//! An optional key on the plate and a separate frame that holds it against the work.
//!
//! The frame can help with film that covers the work around it, in two ways. Film that goes
//! under the frame is cut to size on it first, along one groove in the rim. Film that goes
//! over the frame is pressed into an outer groove by a [`Clip`], then trimmed along an inner
//! one. The trimming groove guides the knife and keeps its tip off the work.

use serde::{Deserialize, Serialize};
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

/// How far the clip's tongue stays from each wall of its groove, in millimetres, before any
/// film. Below nothing it is wider than the groove, for printers that leave parts loose.
pub const CLIP_CLEARANCE_MM: RangeInclusive<f64> = -0.2..=0.3;
/// The clip's clearance when nobody chooses another, in millimetres. Of printed clips from
/// 0.1 mm down to -0.1 mm, this one held film best and still went in by thumb.
pub const DEFAULT_CLIP_CLEARANCE_MM: f64 = -0.05;

/// Width of the groove that guides the knife: room for a blade, and wide enough to print.
const TRIM_UM: i32 = 1_000;
/// Width of the groove that takes the clip's tongue.
const HOLD_UM: i32 = 2_000;
/// Rim left outside the outermost groove, and between two grooves.
const GROOVE_WALL_UM: i32 = 1_500;
/// Least rim between the trimming groove and the grip above the key.
const GRIP_WALL_UM: i32 = 1_200;
/// Frame left under the grooves.
const GROOVE_FLOOR_UM: i32 = 600;
/// From the opening to the far side of a trimming groove as close to it as can be.
const TRIM_REACH_UM: i32 = GRIP_DEPTH_UM + GRIP_WALL_UM + TRIM_UM;
/// The clip's tongue, and the frame's outer wall beside it, keep this far from the frame's
/// corners: folded film has somewhere to go, and a fingernail gets under the clip.
const CORNER_UM: i32 = 5_500;
const CLIP_BAND_UM: i32 = 2 * GROOVE_WALL_UM + HOLD_UM;
const CLIP_THICKNESS_UM: i32 = 1_000;
/// A little less than its groove is deep, so that the clip lies flat on the rim.
const TONGUE_UM: i32 = 1_600;
/// The tongue's tip is narrower by this much each side, to start it in the groove.
const TIP_TAPER_UM: i32 = 150;
const TIP_UM: i32 = 400;

/// Where film that covers the work around the frame goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Film {
    /// Under the frame, which holds it down. It is laid on the frame first and cut along
    /// the one groove, so that its edge ends up beneath the rim.
    Under,
    /// Over the frame, held in the outer of two grooves by a clip and trimmed along the
    /// inner one.
    Clip,
}

impl Film {
    fn depth_um(self) -> i32 {
        match self {
            Film::Under => 600,
            Film::Clip => 1_800,
        }
    }

    fn least_rim_um(self) -> i32 {
        TRIM_REACH_UM
            + match self {
                Film::Under => GROOVE_WALL_UM,
                Film::Clip => CLIP_BAND_UM,
            }
    }

    fn least_height_um(self) -> i32 {
        self.depth_um() + GROOVE_FLOOR_UM
    }

    /// The rim and the height above plates `thickness_mm` thick to give a frame for this
    /// film, in millimetres: what it has, or more where the grooves need it. A rim too
    /// narrow for film under the frame becomes 8 mm, which holds about 3 mm of it down.
    #[must_use]
    pub fn room(self, rim_mm: f64, extra_height_mm: f64, thickness_mm: f64) -> (f64, f64) {
        let rim = match self {
            _ if um(rim_mm) >= self.least_rim_um() => rim_mm,
            Film::Under => 8.0,
            Film::Clip => mm(self.least_rim_um()),
        };
        // Rounded as the frame is, thickness first, so that the two add up to enough. An
        // absurd thickness is refused later.
        let height = self.least_height_um() - um(thickness_mm.clamp(0.0, *FRAME_RIM_MM.end()));
        (rim, extra_height_mm.max(mm(height)))
    }

    /// Checks that a rim this wide and a frame this high have room for the grooves.
    pub(crate) fn check(self, rim_um: i32, height_um: i32) -> Result<(), Error> {
        let what = match self {
            Film::Under => "Cutting film on the frame needs",
            Film::Clip => "Clipping film to the frame needs",
        };
        let (rim, height) = (self.least_rim_um(), self.least_height_um());
        if rim_um < rim {
            return Err(Error::Settings(format!("{what} a rim at least {} mm wide.", mm(rim))));
        }
        if height_um < height {
            return Err(Error::Settings(format!(
                "{what} a frame at least {} mm high: raise it by another {} mm.",
                mm(height),
                mm(height - height_um)
            )));
        }
        Ok(())
    }
}

pub(crate) fn frame_allowance_um(clearance_um: i32, rim_um: i32) -> (i32, i32) {
    let rim = 2 * (rim_um + clearance_um);
    (rim, rim + KEY_DEPTH_UM)
}

/// The name of the frame in a set's print files.
pub const FRAME_NAME: &str = "registration-frame";
/// The name of the frame's STL in a folder or zip of print files.
pub const FRAME_FILE: &str = "registration-frame.stl";
/// The name of the clip in a set's print files.
pub const CLIP_NAME: &str = "film-clip";
/// The name of the clip's STL in a folder or zip of print files.
pub const CLIP_FILE: &str = "film-clip.stl";

/// The shared blank and its matching key pocket. All dimensions are in micrometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Registration {
    body: (i32, i32),
    clearance: i32,
    rim: i32,
    extra_height: i32,
    film: Option<Film>,
    clip_clearance: i32,
}

impl Registration {
    pub(crate) fn new(
        body_um: (i32, i32),
        clearance_um: i32,
        rim_um: i32,
        extra_height_um: i32,
    ) -> Result<Self, Error> {
        let registration = Self {
            body: body_um,
            clearance: clearance_um,
            rim: rim_um,
            extra_height: extra_height_um,
            film: None,
            clip_clearance: 0,
        };
        let (w, h) = registration.frame_size_um();
        if w.max(h) >= 1 << 30 {
            return Err(Error::Geometry("The registration frame would be too large to work with.".to_owned()));
        }
        Ok(registration)
    }

    /// The same frame with grooves for film, and the clearance of any clip.
    pub(crate) fn with_film(self, film: Option<Film>, clip_clearance_um: i32) -> Self {
        Self { film, clip_clearance: clip_clearance_um, ..self }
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
        let grooves = match self.film {
            None => Shapes::new(),
            // As close to the opening as it goes, for the most film under the rim.
            Some(Film::Under) => ring(size_um, self.rim - TRIM_REACH_UM, TRIM_UM),
            Some(Film::Clip) => {
                let held = [ring(size_um, GROOVE_WALL_UM, HOLD_UM), ring(size_um, CLIP_BAND_UM, TRIM_UM)].concat();
                union(&held, &corners(size_um))
            }
        };
        Frame {
            size_um,
            solid,
            grooves,
            film: self.film,
            clip_clearance_um: self.clip_clearance,
            clearance_um: self.clearance,
            extra_height_um: self.extra_height,
        }
    }
}

/// The outer wall at each corner of a frame of `size`, which a clip's groove leaves out.
fn corners((w, h): (i32, i32)) -> Shapes {
    let mut walls = Shapes::new();
    for (left, right) in [(0, CORNER_UM), (w - CORNER_UM, w)] {
        for (bottom, top) in [(0, GROOVE_WALL_UM), (h - GROOVE_WALL_UM, h)] {
            walls.push(vec![rectangle(left, bottom, right, top)]);
        }
    }
    for (left, right) in [(0, GROOVE_WALL_UM), (w - GROOVE_WALL_UM, w)] {
        for (bottom, top) in [(0, CORNER_UM), (h - CORNER_UM, h)] {
            walls.push(vec![rectangle(left, bottom, right, top)]);
        }
    }
    union(&walls, &Shapes::new())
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
    /// What is cut into the top of the rim for film; nothing unless requested.
    pub grooves: Shapes,
    film: Option<Film>,
    clip_clearance_um: i32,
    clearance_um: i32,
    extra_height_um: i32,
}

/// How a frame helps with film that covers the work around it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FilmReport {
    /// Where the film goes.
    pub mode: Film,
    /// Depth of the grooves in millimetres.
    pub depth_mm: f64,
    /// The clip that holds film over the frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<ClipReport>,
}

/// The clip that holds film over the frame. It is as wide and deep as the frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ClipReport {
    /// Gap from its tongue to each wall of the groove, in millimetres, before any film.
    pub clearance_mm: f64,
    /// Overall height off the bed.
    pub thickness_mm: f64,
    /// The STL file name in a set.
    pub file: &'static str,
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
    /// How it helps with film around the work, when requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub film: Option<FilmReport>,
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
        let Some(film) = self.film else {
            return mesh_slabs(&[Slab { z0: 0, z1: height, shapes: self.solid.clone() }]);
        };
        film.check(film.least_rim_um(), height)?;
        let floor = height - film.depth_um();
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

    /// The clip that holds film over this frame, when it was requested.
    #[must_use]
    pub fn clip(&self) -> Option<Clip> {
        (self.film == Some(Film::Clip)).then_some(Clip { size_um: self.size_um, clearance_um: self.clip_clearance_um })
    }

    /// The frame's dimensions and nominal clearance, and whether it fits the bed.
    pub fn report(&self, bed_mm: (f64, f64), plate_thickness_mm: f64) -> FrameReport {
        let (width_mm, height_mm) = (mm(self.size_um.0), mm(self.size_um.1));
        let fit = bed_fit((width_mm, height_mm), bed_mm);
        FrameReport {
            width_mm,
            height_mm,
            thickness_mm: (self.extra_height_um != 0).then(|| mm(um(plate_thickness_mm) + self.extra_height_um)),
            clearance_mm: mm(self.clearance_um),
            film: self.film.map(|film| FilmReport {
                mode: film,
                depth_mm: mm(film.depth_um()),
                clip: self.clip().map(|clip| ClipReport {
                    clearance_mm: mm(clip.clearance_um),
                    thickness_mm: mm(CLIP_THICKNESS_UM + TONGUE_UM),
                    file: CLIP_FILE,
                }),
            }),
            fits_bed: fit.fits(),
            bed_fit: fit,
            file: FRAME_FILE,
        }
    }
}

/// A ring as large as the frame, with a tongue that presses film into the frame's outer
/// groove. It prints flat, tongue up, and turns over to go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clip {
    /// Width and height in micrometres, those of its frame.
    pub size_um: (i32, i32),
    clearance_um: i32,
}

impl Clip {
    /// The tongue along each side, `gap` from both walls of the groove.
    fn tongue(self, gap: i32) -> Shapes {
        let (w, h) = self.size_um;
        let (near, far) = (GROOVE_WALL_UM + gap, GROOVE_WALL_UM + HOLD_UM - gap);
        vec![
            vec![rectangle(CORNER_UM, near, w - CORNER_UM, far)],
            vec![rectangle(CORNER_UM, h - far, w - CORNER_UM, h - near)],
            vec![rectangle(near, CORNER_UM, far, h - CORNER_UM)],
            vec![rectangle(w - far, CORNER_UM, w - near, h - CORNER_UM)],
        ]
    }

    /// The clip as a closed solid, as it prints.
    ///
    /// # Errors
    ///
    /// [`Error::Geometry`] if the mesh cannot be closed.
    pub fn mesh(self) -> Result<Mesh, Error> {
        let (shoulder, top) = (CLIP_THICKNESS_UM + TONGUE_UM - TIP_UM, CLIP_THICKNESS_UM + TONGUE_UM);
        mesh_slabs(&[
            Slab { z0: 0, z1: CLIP_THICKNESS_UM, shapes: ring(self.size_um, 0, CLIP_BAND_UM) },
            Slab { z0: CLIP_THICKNESS_UM, z1: shoulder, shapes: self.tongue(self.clearance_um) },
            Slab { z0: shoulder, z1: top, shapes: self.tongue(self.clearance_um + TIP_TAPER_UM) },
        ])
    }

    /// The clip as binary STL in millimetres.
    ///
    /// # Errors
    ///
    /// As [`Clip::mesh`].
    pub fn stl(self) -> Result<Vec<u8>, Error> {
        Ok(encode_stl(&self.mesh()?.triangles_mm(), "film clip"))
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

    /// On a large frame and on one so small that the grip reaches almost across it.
    const BODIES: [(i32, i32); 2] = [(90_000, 70_000), (4_050, 4_050)];

    #[test]
    fn grooves_for_film_run_all_round_the_rim_clear_of_the_pocket() {
        for (body, film) in BODIES.into_iter().flat_map(|body| [(body, Film::Under), (body, Film::Clip)]) {
            // At the narrowest rim and a wider one.
            for rim in [film.least_rim_um(), 12_000] {
                let plain = Registration::new(body, 300, rim, 1_200).unwrap();
                let frame = plain.with_film(Some(film), 50).frame();
                assert_eq!((&frame.solid, frame.size_um), (&plain.frame().solid, plain.frame().size_um));
                // No groove breaks into the pocket: 1.2 mm of rim is left at the grip.
                let shift = rim + 300;
                let grown = |by| offset(&translate(&plain.pocket(), shift, shift), by, Corners::Sharp).unwrap();
                assert_eq!(intersection(&frame.grooves, &grown(GRIP_WALL_UM - 1)), Shapes::new());
                let snug = film == Film::Under || rim == film.least_rim_um();
                assert_eq!(intersection(&frame.grooves, &grown(GRIP_WALL_UM + 1)).is_empty(), !snug);

                let mesh = inspect(&frame.mesh(1.2).unwrap());
                assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
                let depth = mm(film.depth_um());
                let volume = area_mm2(&frame.solid) * 2.4 - area_mm2(&frame.grooves) * depth;
                assert!((mesh.volume_mm3 - volume).abs() < 1e-6, "{mesh:?}");
                let report = frame.report((120.0, 120.0), 1.2).film.unwrap();
                assert_eq!((report.mode, report.depth_mm), (film, depth));
                assert_eq!((report.clip.is_some(), frame.clip().is_some()), (film == Film::Clip, film == Film::Clip));
                assert_eq!(plain.frame().report((120.0, 120.0), 1.2).film, None);
            }
        }
        // Under the frame, the cut lies 1.5 mm in at the narrowest and 2.8 mm at 8 mm.
        let cut = |rim| {
            let frame = Registration::new(BODIES[0], 300, rim, 0).unwrap().with_film(Some(Film::Under), 0).frame();
            bounds(&frame.grooves).unwrap().0.x
        };
        assert_eq!((cut(6_700), cut(8_000)), (1_500, 2_800));
    }

    #[test]
    fn the_clip_turned_over_fits_its_groove_and_leaves_the_corners_free() {
        for (body, clearance) in BODIES.into_iter().flat_map(|body| [(body, 100), (body, 0), (body, -100)]) {
            let registration = Registration::new(body, 300, 10_200, 1_200).unwrap();
            let frame = registration.with_film(Some(Film::Clip), clearance).frame();
            let clip = frame.clip().unwrap();
            let (w, h) = frame.size_um;
            assert_eq!(clip.size_um, (w, h));
            // The clip is the same turned over, so its tongue can be laid on the frame's top.
            let rim = difference(&frame.solid, &frame.grooves);
            let tongue = clip.tongue(clearance);
            assert_eq!(intersection(&rim, &tongue).is_empty(), clearance >= 0);
            let grown = |by| offset(&tongue, by, Corners::Sharp).unwrap();
            assert_eq!(intersection(&rim, &grown(clearance - 1)), Shapes::new());
            assert_ne!(intersection(&rim, &grown(clearance + 1)), Shapes::new());
            // Nothing stands under the clip's corners.
            let corner = vec![vec![rectangle(0, 0, 3_500, 3_500)], vec![rectangle(w - 3_500, h - 3_500, w, h)]];
            assert_eq!(intersection(&corner, &union(&rim, &tongue)), Shapes::new());
            // It covers its groove, and not the one the film is trimmed along.
            let trim = ring((w, h), CLIP_BAND_UM, TRIM_UM);
            let band = ring((w, h), 0, CLIP_BAND_UM);
            assert_eq!(intersection(&band, &trim), Shapes::new());
            assert_eq!(difference(&difference(&frame.grooves, &trim), &band), Shapes::new());

            let mesh = inspect(&clip.mesh().unwrap());
            assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
            assert_eq!(mesh.max_mm, [mm(w), mm(h), 2.6]);
            let volume =
                area_mm2(&band) + area_mm2(&tongue) * 1.2 + area_mm2(&clip.tongue(clearance + TIP_TAPER_UM)) * 0.4;
            assert!((mesh.volume_mm3 - volume).abs() < 1e-6, "{mesh:?}");
            let report = frame.report((120.0, 120.0), 1.2).film.unwrap().clip.unwrap();
            assert_eq!((report.clearance_mm, report.thickness_mm), (mm(clearance), 2.6));
        }
    }

    #[test]
    fn film_says_what_it_needs_when_there_is_no_room() {
        assert_eq!((Film::Under.room(5.0, 0.0, 1.2), Film::Clip.room(5.0, 0.6, 1.2)), ((8.0, 0.0), (10.2, 1.2)));
        // What is already enough stays.
        assert_eq!((Film::Under.room(6.7, 0.6, 1.2), Film::Clip.room(12.0, 2.0, 1.2)), ((6.7, 0.6), (12.0, 2.0)));
        assert!(Film::Under.check(6_700, 1_200).is_ok() && Film::Clip.check(10_200, 2_400).is_ok());
        let refused = |film: Film, rim, height| film.check(rim, height).unwrap_err().to_string();
        assert_eq!(refused(Film::Under, 6_699, 1_200), "Cutting film on the frame needs a rim at least 6.7 mm wide.");
        assert_eq!(
            refused(Film::Clip, 10_200, 1_800),
            "Clipping film to the frame needs a frame at least 2.4 mm high: raise it by another 0.6 mm."
        );
        // The height asked for is enough however the settings round to micrometres.
        for step in 0..2_000 {
            let thickness = 1.0 + f64::from(step) * 0.000_5;
            for film in [Film::Under, Film::Clip] {
                let (rim, extra) = film.room(5.0, 0.0, thickness);
                assert!(film.check(um(rim), um(thickness) + um(extra)).is_ok(), "{thickness} mm");
            }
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
