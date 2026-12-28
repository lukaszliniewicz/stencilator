//! The options for a keyed frame and film round it, which both modes take.

use std::path::PathBuf;

use clap::Args;
use stencilator_core::geometry::BedFit;
use stencilator_core::project::{Freeform, TileMargin};
use stencilator_core::registration::{DEFAULT_RIM_MM, Film, FilmReport, FrameReport};

#[derive(Args)]
#[command(next_help_heading = "Frame")]
pub(crate) struct FrameArgs {
    /// Key the stencils to one registration frame (0.3 mm clearance at each edge).
    /// Pass =MM to set the clearance, or =0 for plain stencils.
    #[arg(long, value_name = "MM", num_args = 0..=1, require_equals = true, default_missing_value = "0.3")]
    pub(crate) registration: Option<f64>,
    /// Help with film that covers the work around the frame. under cuts one groove into the
    /// rim: cut the film along it, then put the film on the work and the frame on the film.
    /// clip cuts two and adds a clip: lay the film over the frame, press it into the outer
    /// groove with the clip and trim it along the inner one. A frame without room for them
    /// gets a rim of 8 mm (under) or 10.2 mm (clip), and with plate and extra height at
    /// least 1.2 mm (under) or 2.4 mm (clip) high. none leaves the rim plain [possible
    /// values: under, clip, none]
    #[arg(long, value_name = "WHERE", value_parser = ["under", "clip", "none"])]
    film: Option<String>,
    /// Gap from the film clip's tongue to each wall of its groove, before any film; lower is
    /// tighter, down to -0.2. It changes only the clip [default: -0.05]
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    clip_clearance: Option<f64>,
    /// Write just the registration frame as STL. Requires registration to be enabled.
    #[arg(long, value_name = "FILE.stl", help_heading = "Output")]
    pub(crate) frame: Option<PathBuf>,
    /// Write just the film clip as STL. Requires a frame with --film clip.
    #[arg(long, value_name = "FILE.stl", help_heading = "Output")]
    pub(crate) clip: Option<PathBuf>,
}

/// One mode's frame settings.
pub(crate) struct FrameSettings<'a> {
    clearance_mm: &'a mut Option<f64>,
    rim_mm: &'a mut Option<f64>,
    extra_height_mm: &'a mut Option<f64>,
    film: &'a mut Option<Film>,
    clip_clearance_mm: &'a mut Option<f64>,
}

impl<'a> From<&'a mut Freeform> for FrameSettings<'a> {
    fn from(settings: &'a mut Freeform) -> Self {
        FrameSettings {
            clearance_mm: &mut settings.registration_clearance_mm,
            rim_mm: &mut settings.registration_rim_mm,
            extra_height_mm: &mut settings.registration_extra_height_mm,
            film: &mut settings.registration_film,
            clip_clearance_mm: &mut settings.registration_clip_clearance_mm,
        }
    }
}

impl<'a> From<&'a mut TileMargin> for FrameSettings<'a> {
    fn from(settings: &'a mut TileMargin) -> Self {
        FrameSettings {
            clearance_mm: &mut settings.registration_clearance_mm,
            rim_mm: &mut settings.registration_rim_mm,
            extra_height_mm: &mut settings.registration_extra_height_mm,
            film: &mut settings.registration_film,
            clip_clearance_mm: &mut settings.registration_clip_clearance_mm,
        }
    }
}

impl FrameArgs {
    /// Whether the options ask for a frame.
    pub(crate) fn asks_for_frame(&self) -> bool {
        self.registration.is_some_and(|clearance| clearance != 0.0)
    }

    pub(crate) fn apply(&self, to: FrameSettings, thickness_mm: f64) -> Result<(), String> {
        let FrameSettings { clearance_mm, rim_mm, extra_height_mm, film, clip_clearance_mm } = to;
        if let Some(clearance) = self.registration {
            *clearance_mm = (clearance != 0.0).then_some(clearance);
        }
        if let Some(chosen) = self.film.as_deref() {
            *film = match chosen {
                "under" => Some(Film::Under),
                "clip" => Some(Film::Clip),
                _ => None,
            };
        }
        if let (Some(_), Some(film)) = (&self.film, *film) {
            if clearance_mm.is_none() {
                return Err("Film is cut or clipped on the registration frame: add --registration.".to_owned());
            }
            let now = (rim_mm.unwrap_or(DEFAULT_RIM_MM), extra_height_mm.unwrap_or_default());
            let (rim, extra) = film.room(now.0, now.1, thickness_mm);
            if rim > now.0 {
                *rim_mm = Some(rim);
            }
            if extra > now.1 {
                *extra_height_mm = Some(extra);
            }
        }
        if let Some(clearance) = self.clip_clearance {
            if *film != Some(Film::Clip) {
                return Err("There is no film clip to set the clearance of: add --film clip.".to_owned());
            }
            *clip_clearance_mm = Some(clearance);
        }
        Ok(())
    }

    /// Refuses a frame or clip file that the settings do not make.
    pub(crate) fn check_files(&self, clearance_mm: Option<f64>, film: Option<Film>) -> Result<(), String> {
        if self.frame.is_some() && clearance_mm.is_none() {
            return Err("Add --registration to make a registration frame.".to_owned());
        }
        if self.clip.is_some() && !(clearance_mm.is_some() && film == Some(Film::Clip)) {
            return Err("Add --registration and --film clip to make a film clip.".to_owned());
        }
        Ok(())
    }

    /// The files to write, with the options that name them.
    pub(crate) fn destinations(&self) -> impl Iterator<Item = (String, PathBuf)> {
        [("--frame", &self.frame), ("--clip", &self.clip)]
            .into_iter()
            .filter_map(|(flag, path)| path.clone().map(|path| (flag.to_owned(), path)))
    }
}

/// How warnings name the frame.
pub(crate) const FRAME: &str = "the registration frame";

/// Where a folder of stencils puts the frame and the clip.
pub(crate) fn folder_destinations(target: &std::path::Path, report: Option<FrameReport>) -> Vec<(String, PathBuf)> {
    let clip = report.and_then(|report| report.film).and_then(|film| film.clip);
    report
        .map(|report| (FRAME.to_owned(), target.join(report.file)))
        .into_iter()
        .chain(clip.map(|clip| ("the film clip".to_owned(), target.join(clip.file))))
        .collect()
}

/// A warning when a part does not fit the bed as drawn; `what` names it and `many` says
/// whether that is a plural.
pub(crate) fn bed_warning(fit: BedFit, what: &str, many: bool, size: (f64, f64), bed: [f64; 2]) -> Option<String> {
    let ([bed_w, bed_h], (w, h)) = (bed, size);
    match fit {
        BedFit::QuarterTurn => Some(format!(
            "{what}, {w:.1} x {h:.1} mm, {} a {bed_w} x {bed_h} mm bed after a quarter-turn",
            if many { "fit" } else { "fits" }
        )),
        BedFit::TooLarge => Some(format!(
            "{what}, {w:.1} x {h:.1} mm, {} not fit a {bed_w} x {bed_h} mm bed",
            if many { "do" } else { "does" }
        )),
        BedFit::AsDrawn => None,
    }
}

pub(crate) fn print(frame: FrameReport) {
    println!(
        "frame    {:.1} x {:.1} mm, {} mm clearance at each edge  {}",
        frame.width_mm, frame.height_mm, frame.clearance_mm, frame.file
    );
    match frame.film {
        Some(FilmReport { clip: Some(clip), .. }) => println!(
            "clip     {:.1} x {:.1} mm, {} mm clearance at each side of its groove  {}",
            frame.width_mm, frame.height_mm, clip.clearance_mm, clip.file
        ),
        Some(_) => println!("         with a groove to cut film along, to go under the frame"),
        None => {}
    }
}
