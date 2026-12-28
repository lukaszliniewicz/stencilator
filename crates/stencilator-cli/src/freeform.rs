//! `stencilator freeform`: one plate per paint, with openings that follow the artwork, and
//! a report of what may not print well.

use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use serde_json::{Value, json};
use stencilator_core::artwork::{LabelMap, label_drawing, label_picture};
use stencilator_core::colour::Rgb;
use stencilator_core::drawing::{parse_svg, text_drawing};
use stencilator_core::geometry::BedFit;
use stencilator_core::plate::{
    CoatOrder, Mark, Plate, PlateProblems, PlateReport, PlateSettings, RaisedSettings, RoofProfile, Spot, SupportKind,
    build_plates, inspect_plate, plate_files, plate_parts, plates_3mf, registration_frame, reports_json,
};
use stencilator_core::project::{ArtworkSize, Colour, Freeform, Mode, Project, Source};
use stencilator_core::registration::{DEFAULT_RIM_MM, Film, FilmReport, Frame, FrameReport};
use stencilator_core::{source, zip};

use crate::sources::{Input, embed_fonts, font_data};
use crate::{ColourArgs, StencilArgs, files, hex, is_zip, parse_colour, parse_size, stencil_destinations};

/// Positions listed in a warning before the rest are counted.
const LISTED: usize = 3;

/// Below this share of a paint's area traced, detail is being lost.
const TRACED_ENOUGH: f64 = 0.95;

#[derive(Clone, Copy, ValueEnum)]
enum ConnectorRoof {
    Flat,
    Triangular,
    Teardrop,
}

#[derive(Args)]
pub(crate) struct FreeformArgs {
    /// A PNG, JPEG, WebP or SVG file, or a project saved with --save.
    #[arg(required_unless_present = "text", conflicts_with = "text")]
    input: Option<PathBuf>,

    /// Cut this text instead of a file; repeat for more lines, which are centred.
    #[arg(long, value_name = "TEXT", help_heading = "Text")]
    text: Vec<String>,
    /// Size of the font in millimetres; capitals are about 0.7 of it [default: 30]
    #[arg(long, value_name = "MM", help_heading = "Text")]
    font_size: Option<f64>,
    /// Colour of the text [default: 000000]
    #[arg(long, value_name = "RRGGBB", value_parser = parse_colour, help_heading = "Text")]
    text_colour: Option<Rgb>,
    /// A TrueType or OpenType file, or a built-in font: "Noto Sans Bold", the default, or
    /// "Allerta Stencil", whose letters have bridges so their middles stay put. It sets
    /// typed text or adds a font to a drawing. Repeat for more. A drawing keeps the
    /// fonts it carries unless given another file of the same name.
    #[arg(long, value_name = "FILE|NAME", help_heading = "Text")]
    font: Vec<PathBuf>,

    /// Make the artwork this wide in millimetres; the height follows [default for
    /// pictures: 200]
    #[arg(long, value_name = "MM", conflicts_with_all = ["height", "within", "natural"], help_heading = "Size")]
    width: Option<f64>,
    /// Make the artwork this tall in millimetres; the width follows.
    #[arg(long, value_name = "MM", conflicts_with_all = ["within", "natural"], help_heading = "Size")]
    height: Option<f64>,
    /// Make the artwork as large as fits a box this wide and tall, in millimetres.
    #[arg(long, value_name = "WxH", value_parser = parse_size, conflicts_with = "natural", help_heading = "Size")]
    within: Option<(f64, f64)>,
    /// Keep the artwork's own size: an SVG's width and height, text at its font size. The
    /// default for both.
    #[arg(long, help_heading = "Size")]
    natural: bool,
    /// Fit the artwork, margins and optional frame on the printer bed as drawn.
    #[arg(long, conflicts_with_all = ["width", "height", "within", "natural"], help_heading = "Size")]
    fit_to_bed: bool,
    /// Side of a cell in millimetres, the finest detail the plates follow [default: 0.1]
    #[arg(long, value_name = "MM", help_heading = "Size")]
    cell: Option<f64>,
    /// Patches of one paint smaller than this, in square millimetres, take the paints
    /// around them; 0 keeps every patch [default: 1]
    #[arg(long, value_name = "MM2", help_heading = "Size")]
    min_patch: Option<f64>,

    /// Solid border around the artwork in millimetres [default: 10]
    #[arg(long, value_name = "MM", help_heading = "Plates")]
    margin: Option<f64>,
    /// Report plate material narrower than this, in millimetres [default: 0.6]
    #[arg(long, value_name = "MM", help_heading = "Plates")]
    min_web: Option<f64>,
    /// Report openings narrower than this, in millimetres [default: 0.5]
    #[arg(long, value_name = "MM", help_heading = "Plates")]
    min_opening: Option<f64>,
    /// Hold islands with flat bridges (saved width, or 1.2 mm). Pass =MM to change
    /// the width, or =0 to turn them off.
    #[allow(clippy::option_option, reason = "Clap distinguishes an absent flag, a bare flag and an explicit width")]
    #[arg(
        long,
        value_name = "MM",
        num_args = 0..=1,
        require_equals = true,
        conflicts_with = "raised_connectors",
        help_heading = "Plates"
    )]
    flat_bridges: Option<Option<f64>>,
    /// Add a fill plate after each plate with flat bridges, open only where its bridges
    /// cover the opening, so the two leave no unpainted lines. Its windows reach 1 mm
    /// beyond each bridge; pass =MM to change that, or =0 for no fill plates.
    #[arg(
        long,
        value_name = "MM",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "1",
        help_heading = "Plates"
    )]
    fill_plates: Option<f64>,
    /// Trial: hold islands above the openings (saved width, or up to 1.6 mm). Pass =MM
    /// to change the width, or =0 to turn them off.
    #[allow(clippy::option_option, reason = "Clap distinguishes an absent flag, a bare flag and an explicit width")]
    #[arg(
        long, value_name = "MM", num_args = 0..=1, require_equals = true, help_heading = "Plates"
    )]
    raised_connectors: Option<Option<f64>>,
    /// Minimum height beneath a raised beam, from the work face [default: 5]
    #[arg(long, value_name = "MM", help_heading = "Plates")]
    connector_clearance: Option<f64>,
    /// Thickness of a raised beam [default: 1.4]
    #[arg(long, value_name = "MM", help_heading = "Plates")]
    beam_thickness: Option<f64>,
    /// Ceiling profile above a raised connector's clearance [default: triangular]
    #[arg(long, value_enum, help_heading = "Plates")]
    connector_roof: Option<ConnectorRoof>,
    /// Use continuous foot bevels and flush sloped roofs. Pass =false for the old joins.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Plates")]
    smooth_joins: Option<bool>,
    /// Fit each raised connector to its surroundings: up to the width given where there's
    /// room and down to 1.2 mm where there isn't, with wider feet further from the opening.
    /// Projects saved by earlier versions keep one size until given this; pass =false to go
    /// back to it.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Plates")]
    fit_to_room: Option<bool>,
    /// Warn about free spans longer than this [default: 40]
    #[arg(long, value_name = "MM", help_heading = "Plates")]
    warn_span: Option<f64>,
    /// Spread suggested supports round each island and set raised feet back from the
    /// openings. Projects saved by earlier versions keep their original placement until
    /// given this; pass =false to go back to it.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Plates")]
    spread_supports: Option<bool>,
    /// Key the plates to one registration frame (0.3 mm clearance at each edge).
    /// Pass =MM to set the clearance, or =0 for plain plates.
    #[arg(
        long,
        value_name = "MM",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "0.3",
        help_heading = "Plates"
    )]
    registration: Option<f64>,
    /// Help with film that covers the work around the frame. under cuts one groove into the
    /// rim: cut the film along it, then put the film on the work and the frame on the film.
    /// clip cuts two and adds a clip: lay the film over the frame, press it into the outer
    /// groove with the clip and trim it along the inner one. A frame without room for them
    /// gets a rim of 8 mm (under) or 10.2 mm (clip), and with plate and extra height at
    /// least 1.2 mm (under) or 2.4 mm (clip) high. none leaves the rim plain [possible
    /// values: under, clip, none]
    #[arg(long, value_name = "WHERE", value_parser = ["under", "clip", "none"], help_heading = "Plates")]
    film: Option<String>,
    /// Gap from the film clip's tongue to each wall of its groove, before any film; lower is
    /// tighter, down to -0.2. It changes only the clip [default: -0.05]
    #[arg(long, value_name = "MM", allow_negative_numbers = true, help_heading = "Plates")]
    clip_clearance: Option<f64>,
    #[command(flatten)]
    finishing: FinishingArgs,

    #[command(flatten)]
    colours: ColourArgs,
    #[command(flatten)]
    stencil_settings: StencilArgs,

    /// Write one STL per plate, fill plate and any registration frame and film clip into
    /// this folder, or into one zip if the name ends in .zip.
    #[arg(long, value_name = "DIR|ZIP", help_heading = "Output")]
    stencils: Option<PathBuf>,
    /// Write the plates and any registration frame and film clip side by side in one 3MF
    /// file.
    #[arg(long = "3mf", value_name = "FILE", help_heading = "Output")]
    three_mf: Option<PathBuf>,
    /// Write just the registration frame as STL. Requires registration to be enabled.
    #[arg(long, value_name = "FILE.stl", help_heading = "Output")]
    frame: Option<PathBuf>,
    /// Write just the film clip as STL. Requires a frame with --film clip.
    #[arg(long, value_name = "FILE.stl", help_heading = "Output")]
    clip: Option<PathBuf>,
    /// Save the project, with the artwork and every setting, to open again later.
    #[arg(long, value_name = "FILE.stencilator", help_heading = "Output")]
    save: Option<PathBuf>,
    /// Print the report as JSON. Places are in millimetres from a plate's bottom-left
    /// corner, as everywhere in the report.
    #[arg(long, help_heading = "Output")]
    json: bool,
}

#[derive(Args)]
struct FinishingArgs {
    /// Widen openings on the spray side, in steps [default: 0]
    #[arg(long, value_name = "MM", help_heading = "Finishing")]
    chamfer: Option<f64>,
    /// Tuck earlier coats under later ones wherever their openings meet [default: 0]
    #[arg(long, value_name = "MM", help_heading = "Finishing")]
    overlap: Option<f64>,
    /// Deboss the margin: coat puts the coat number large, then P and the plate number, then
    /// the RAL code with --match-ral, as room allows [default: coat] [possible values: coat,
    /// number, ral, none]
    #[arg(long, value_name = "MARK", value_parser = ["coat", "number", "ral", "none"], help_heading = "Finishing")]
    mark: Option<String>,
    /// Add the colour's name to the mark, as room allows: its RAL name with --match-ral or
    /// --mark ral, otherwise an everyday one such as NAVY. Pass =false to leave it off.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Finishing")]
    mark_name: Option<bool>,
    /// Show approximate RAL Classic paint matches. Pass =false to turn these off.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Finishing")]
    match_ral: Option<bool>,
    /// Apply these paints first, in this order; the others follow --coat-order.
    #[arg(long, value_name = "RRGGBB,...", value_delimiter = ',', value_parser = parse_colour, help_heading = "Finishing")]
    paint_order: Vec<Rgb>,
    /// Clear the paint order in a saved project, so every coat follows --coat-order.
    #[arg(long, conflicts_with = "paint_order", help_heading = "Finishing")]
    palette_order: bool,
    /// The order of coats not in --paint-order. Lightest first lets darker coats cover the
    /// edges of lighter ones [default: lightest; darkest in projects saved by earlier versions]
    /// [possible values: lightest, darkest]
    #[arg(long, value_name = "ORDER", value_parser = ["lightest", "darkest"], help_heading = "Finishing")]
    coat_order: Option<String>,
}

impl FinishingArgs {
    fn apply(&self, freeform: &mut Freeform) {
        let finish = &mut freeform.finish;
        finish.chamfer_mm = self.chamfer.unwrap_or(finish.chamfer_mm);
        finish.overlap_mm = self.overlap.unwrap_or(finish.overlap_mm);
        finish.match_ral = self.match_ral.unwrap_or(finish.match_ral);
        finish.mark_name = self.mark_name.unwrap_or(finish.mark_name);
        finish.mark = match self.mark.as_deref() {
            Some("coat") => Mark::Coat,
            Some("number") => Mark::Number,
            Some("ral") => Mark::Ral,
            Some("none") => Mark::None,
            _ => finish.mark,
        };
        freeform.coat_order = match self.coat_order.as_deref() {
            Some("lightest") => CoatOrder::Lightest,
            Some("darkest") => CoatOrder::Darkest,
            _ => freeform.coat_order,
        };
        if self.palette_order || !self.paint_order.is_empty() {
            freeform.paint_order = self.paint_order.iter().copied().map(Colour).collect();
        }
    }
}

impl FreeformArgs {
    fn apply(&self, project: &mut Project) -> Result<(), String> {
        project.mode = Mode::Freeform;
        if let Source::Text { font_mm, colour, .. } = &mut project.source {
            if let Some(size) = self.font_size {
                *font_mm = size;
            }
            if let Some(text_colour) = self.text_colour {
                *colour = Colour(text_colour);
            }
        } else if self.font_size.is_some() || self.text_colour.is_some() {
            return Err("--font-size and --text-colour are for typed text".to_owned());
        }
        if !self.font.is_empty() {
            let fonts = embed_fonts(&self.font)?;
            if matches!(project.source, Source::Svg { .. }) {
                for font in fonts {
                    if let Some(existing) = project.fonts.iter_mut().find(|existing| existing.name == font.name) {
                        *existing = font;
                    } else {
                        project.fonts.push(font);
                    }
                }
            } else {
                project.fonts = fonts;
            }
        }
        let f = &mut project.freeform;
        if let Some(size) = match (self.width, self.height, self.within) {
            (Some(w), _, _) => Some(ArtworkSize::WidthMm(w)),
            (_, Some(h), _) => Some(ArtworkSize::HeightMm(h)),
            (_, _, Some((w, h))) => Some(ArtworkSize::WithinMm([w, h])),
            _ if self.natural => Some(ArtworkSize::Natural),
            _ if self.fit_to_bed => Some(ArtworkSize::Bed),
            _ => None,
        } {
            f.size = size;
        }
        for (value, field) in [
            (self.cell, &mut f.cell_mm),
            (self.min_patch, &mut f.min_patch_mm2),
            (self.margin, &mut f.margin_mm),
            (self.min_web, &mut f.min_web_mm),
            (self.min_opening, &mut f.min_opening_mm),
        ] {
            if let Some(value) = value {
                *field = value;
            }
        }
        if let Some(value) = self.registration {
            f.registration_clearance_mm = (value != 0.0).then_some(value);
        }
        self.apply_connectors(f)?;
        self.finishing.apply(f);
        self.colours.apply(project);
        self.stencil_settings.apply(project);
        self.apply_film(project)
    }

    fn apply_film(&self, project: &mut Project) -> Result<(), String> {
        let thickness = project.stencils.thickness_mm;
        let f = &mut project.freeform;
        if let Some(film) = self.film.as_deref() {
            f.registration_film = match film {
                "under" => Some(Film::Under),
                "clip" => Some(Film::Clip),
                _ => None,
            };
        }
        if let (Some(_), Some(film)) = (&self.film, f.registration_film) {
            if f.registration_clearance_mm.is_none() {
                return Err("Film is cut or clipped on the registration frame: add --registration.".to_owned());
            }
            let now =
                (f.registration_rim_mm.unwrap_or(DEFAULT_RIM_MM), f.registration_extra_height_mm.unwrap_or_default());
            let (rim, extra) = film.room(now.0, now.1, thickness);
            if rim > now.0 {
                f.registration_rim_mm = Some(rim);
            }
            if extra > now.1 {
                f.registration_extra_height_mm = Some(extra);
            }
        }
        if let Some(clearance) = self.clip_clearance {
            if f.registration_film != Some(Film::Clip) {
                return Err("There is no film clip to set the clearance of: add --film clip.".to_owned());
            }
            f.registration_clip_clearance_mm = Some(clearance);
        }
        Ok(())
    }

    fn apply_connectors(&self, f: &mut Freeform) -> Result<(), String> {
        const FLAT_WIDTH: f64 = 1.2;
        if let Some(width) = self.flat_bridges {
            if width == Some(0.0) {
                if let Some(old) = f.bridge_width_mm.take() {
                    f.inactive_bridge_width_mm = (old != FLAT_WIDTH).then_some(old);
                }
            } else {
                if let Some(old) = f.raised_connectors.take() {
                    f.inactive_raised_connectors = (old != RaisedSettings::default()).then_some(old);
                }
                let saved = f.inactive_bridge_width_mm.take();
                f.bridge_width_mm = width.or(f.bridge_width_mm).or(saved).or(Some(FLAT_WIDTH));
            }
        }
        if let Some(value) = self.fill_plates {
            f.fill_overlap_mm = (value != 0.0).then_some(value);
        }
        if let Some(width) = self.raised_connectors {
            if width == Some(0.0) {
                if let Some(old) = f.raised_connectors.take() {
                    f.inactive_raised_connectors = (old != RaisedSettings::default()).then_some(old);
                }
            } else {
                if let Some(old) = f.bridge_width_mm.take() {
                    f.inactive_bridge_width_mm = (old != FLAT_WIDTH).then_some(old);
                }
                let saved = f.inactive_raised_connectors.take();
                let mut raised = f.raised_connectors.or(saved).unwrap_or_default();
                raised.width_mm = width.unwrap_or(raised.width_mm);
                f.raised_connectors = Some(raised);
            }
        }
        if let Some(spread) = self.spread_supports {
            f.spread_supports = spread;
        }
        let dimensions = [self.connector_clearance, self.beam_thickness, self.warn_span];
        let switches = [self.smooth_joins, self.fit_to_room];
        if dimensions.iter().any(Option::is_some)
            || self.connector_roof.is_some()
            || switches.iter().any(Option::is_some)
        {
            let raised = f.raised_connectors.as_mut().ok_or("Add --raised-connectors to set beam dimensions.")?;
            raised.clearance_mm = self.connector_clearance.unwrap_or(raised.clearance_mm);
            raised.beam_mm = self.beam_thickness.unwrap_or(raised.beam_mm);
            raised.warn_mm = self.warn_span.unwrap_or(raised.warn_mm);
            raised.smooth_joins = self.smooth_joins.unwrap_or(raised.smooth_joins);
            raised.fit_to_room = self.fit_to_room.unwrap_or(raised.fit_to_room);
            if let Some(roof) = self.connector_roof {
                raised.roof = match roof {
                    ConnectorRoof::Flat => RoofProfile::Flat,
                    ConnectorRoof::Triangular => RoofProfile::Triangular,
                    ConnectorRoof::Teardrop => RoofProfile::Teardrop,
                };
            }
        }
        if self.fill_plates.is_some_and(|value| value != 0.0) && f.bridge_width_mm.is_none() {
            return Err("Fill plates need flat bridges: add --flat-bridges.".to_owned());
        }
        Ok(())
    }
}

pub(crate) fn run(args: &FreeformArgs) -> Result<(), String> {
    let input = Input::new(args.input.as_ref(), &args.text);
    let mut project = input.project()?;
    args.apply(&mut project)?;
    // Settings first, so that a typing mistake is reported before a large file is read.
    let plate_settings = project.plate_settings();
    plate_settings.check().map_err(|e| e.to_string())?;
    project.artwork_settings().check().map_err(|e| e.to_string())?;
    if args.frame.is_some() && plate_settings.registration_clearance_mm.is_none() {
        return Err("Add --registration to make a registration frame.".to_owned());
    }
    let clipped = plate_settings.registration_film == Some(Film::Clip);
    if args.clip.is_some() && !(clipped && plate_settings.registration_clearance_mm.is_some()) {
        return Err("Add --registration and --film clip to make a film clip.".to_owned());
    }
    input.load(&mut project)?;

    let built = build(&project)?;
    let plates = &built.plates;
    if plates.is_empty() && [&args.three_mf, &args.stencils, &args.frame, &args.clip].into_iter().any(Option::is_some) {
        return Err("Every paint is skipped, so there are no plates to make.".to_owned());
    }

    let mut destinations: Vec<(String, PathBuf)> = Vec::new();
    for (flag, path) in
        [("--3mf", &args.three_mf), ("--frame", &args.frame), ("--clip", &args.clip), ("--save", &args.save)]
    {
        if let Some(path) = path {
            destinations.push((flag.to_owned(), path.clone()));
        }
    }
    if let Some(target) = &args.stencils {
        let names: Vec<(String, Rgb)> = plate_parts(plates).map(|p| (p.file_name(), p.colour)).collect();
        destinations.extend(stencil_destinations(target, &names));
        if let Some(report) = built.frame_report.filter(|_| !is_zip(target)) {
            destinations.push(("the registration frame".to_owned(), target.join(report.file)));
            if let Some(clip) = report.film.and_then(|film| film.clip) {
                destinations.push(("the film clip".to_owned(), target.join(clip.file)));
            }
        }
    }
    // Everything is computed before anything is written, so an error leaves no files.
    let thickness = project.stencils.thickness_mm;
    let mut outputs: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    if let Some(path) = &args.three_mf {
        outputs.push((path.clone(), plates_3mf(plates, thickness).map_err(|e| e.to_string())?));
    }
    if let (Some(path), Some(frame)) = (&args.frame, &built.frame) {
        outputs.push((path.clone(), frame.stl(thickness).map_err(|e| e.to_string())?));
    }
    if let (Some(path), Some(clip)) = (&args.clip, built.frame.as_ref().and_then(Frame::clip)) {
        outputs.push((path.clone(), clip.stl().map_err(|e| e.to_string())?));
    }
    if let Some(path) = &args.save {
        outputs.push((path.clone(), project.to_json()));
    }
    let mut created = Vec::new();
    if let Some(target) = &args.stencils {
        let stls = plate_files(plates, thickness).map_err(|e| e.to_string())?;
        if is_zip(target) {
            outputs.push((target.clone(), zip::zip(&stls).map_err(|e| e.to_string())?));
        } else {
            outputs.extend(stls.into_iter().map(|(name, stl)| (target.join(name), stl)));
            created = files::create_dirs(target)?;
        }
    }
    // Resolve destinations after creating the stencil folder, so a stand-alone
    // frame path and the frame in that folder cannot alias a newly created file.
    if let Err(message) = files::check_destinations(&destinations, &input).and_then(|()| files::write_all(&outputs)) {
        files::remove_dirs(&created);
        return Err(message);
    }

    let written: Vec<&Path> = outputs.iter().map(|(p, _)| p.as_path()).collect();
    let report = built.report(&project, &written);
    let warnings = report.warnings();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report.json(&warnings)).unwrap_or_default());
    } else {
        report.print();
        for warning in &warnings {
            eprintln!("warning: {warning}");
        }
    }
    Ok(())
}

pub(crate) struct Built {
    map: LabelMap,
    skip: Vec<Rgb>,
    pub(crate) plates: Vec<Plate>,
    pub(crate) reports: Vec<PlateReport>,
    /// The shapes behind each plate's report, for drawing them.
    pub(crate) problems: Vec<PlateProblems>,
    pub(crate) frame: Option<Frame>,
    frame_report: Option<FrameReport>,
}

/// Builds the plates and checks them without reading or writing any files.
pub(crate) fn build(project: &Project) -> Result<Built, String> {
    assemble(label(project)?.merged(&project.merges()), project)
}

fn assemble(map: LabelMap, project: &Project) -> Result<Built, String> {
    let settings = project.plate_settings();
    let skip = project.stencil_skip();
    let plates = build_plates(&map, &settings, &skip).map_err(|e| e.to_string())?;
    let (reports, problems): (Vec<_>, Vec<_>) = plates
        .iter()
        .map(|plate| inspect_plate(plate, &settings))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .unzip();
    let frame = registration_frame(&plates);
    let frame_report = frame.as_ref().map(|frame| frame.report(settings.bed_mm, settings.thickness_mm));
    Ok(Built { map, skip, plates, reports, problems, frame, frame_report })
}

impl Built {
    /// The plates that the project's settings give for this artwork, unchecked: for trying
    /// a change to the supports without tracing the artwork again.
    pub(crate) fn plates_for(&self, project: &Project) -> Result<Vec<Plate>, String> {
        build_plates(&self.map, &project.plate_settings(), &self.skip).map_err(|e| e.to_string())
    }

    /// The same artwork built again with the project's current settings.
    pub(crate) fn rebuilt(self, project: &Project) -> Result<Built, String> {
        assemble(self.map, project)
    }

    pub(crate) fn report<'a>(&'a self, project: &'a Project, written: &'a [&'a Path]) -> Report<'a> {
        Report {
            project,
            map: &self.map,
            skip: &self.skip,
            plates: &self.plates,
            reports: &self.reports,
            frame: self.frame_report,
            written,
        }
    }
}

/// The label map of the project's artwork.
fn label(project: &Project) -> Result<LabelMap, String> {
    let settings = project.artwork_settings();
    let map = match &project.source {
        Source::Picture { data, .. } => label_picture(&source::decode(data).map_err(|e| e.to_string())?, &settings),
        Source::Svg { data, .. } => {
            label_drawing(&parse_svg(data, &font_data(project)?).map_err(|e| e.to_string())?, &settings)
        }
        Source::Text { text, font_mm, colour } => label_drawing(
            &text_drawing(text, &font_data(project)?, *font_mm, colour.0).map_err(|e| e.to_string())?,
            &settings,
        ),
    };
    map.map_err(|e| e.to_string())
}

pub(crate) struct Report<'a> {
    project: &'a Project,
    map: &'a LabelMap,
    skip: &'a [Rgb],
    plates: &'a [Plate],
    reports: &'a [PlateReport],
    frame: Option<FrameReport>,
    written: &'a [&'a Path],
}

/// Millimetres to the micrometre, which is all the engine resolves.
fn um(mm: f64) -> f64 {
    (mm * 1000.0).round() / 1000.0
}

/// "x 12.3, y 45.6": the middle of a spot.
fn place(spot: &Spot) -> String {
    format!("x {:.1}, y {:.1}", spot.x_mm + spot.width_mm / 2.0, spot.y_mm + spot.height_mm / 2.0)
}

/// How much of each problem a report lists: every spot, or the count and the largest.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detail {
    Full,
    Summary,
}

/// The spots, largest area first.
fn largest_first(spots: &[Spot]) -> Vec<&Spot> {
    let mut sorted: Vec<&Spot> = spots.iter().collect();
    sorted.sort_by(|a, b| b.area_mm2.total_cmp(&a.area_mm2));
    sorted
}

/// A problem's spots as a count and the largest few, which is all a summary keeps.
fn spots_summary(spots: &[Spot]) -> Value {
    let largest: Vec<&Spot> = largest_first(spots).into_iter().take(LISTED).collect();
    json!({ "count": spots.len(), "largest": largest })
}

/// A plate's report in a summary: its spots as counts and the largest few, and no file
/// name, which the full report has.
fn summarise(entry: &mut Value, report: &PlateReport) {
    if let Some(entry) = entry.as_object_mut() {
        entry.remove("stencil");
    }
    entry["islands"] = spots_summary(&report.islands);
    entry["thin_webs"] = spots_summary(&report.thin_webs);
    entry["narrow_openings"] = spots_summary(&report.narrow_openings);
}

/// A plate's bridges, numbered from 1 as the web app numbers them, with where each came
/// from. A raised bridge lists its dimensions when they are its own: set by an edit, or
/// widened as the only support of an island.
pub(crate) fn bridges_json(plate: &Plate, settings: &PlateSettings) -> Value {
    let edits = &settings.support_edits;
    let bridges: Vec<Value> = plate
        .support_drawings()
        .iter()
        .enumerate()
        .map(|(index, bridge)| {
            let edit = bridge.edit.and_then(|i| edits.get(i));
            let source = match (bridge.edit, edit) {
                (None, _) => "suggested",
                (Some(_), Some(edit)) if edit.original.is_some() => "edited",
                _ => "added",
            };
            let [a, b] = bridge.ends.map(|end| end.map(|v| um(f64::from(v) / 1000.0)));
            let mut entry = json!({ "id": index + 1, "ends_mm": [a, b], "source": source });
            match bridge.issue {
                None => entry["span_mm"] = json!((bridge.span_mm * 100.0).round() / 100.0),
                Some(issue) => entry["issue"] = json!(issue.code()),
            }
            let own = edit.and_then(|edit| edit.raised).is_some() || bridge.raised != settings.raised_connectors;
            if let (true, Some(raised)) = (own, bridge.raised) {
                entry["raised"] = json!({
                    "width_mm": raised.width_mm,
                    "clearance_mm": raised.clearance_mm,
                    "beam_mm": raised.beam_mm,
                    "roof": raised.roof,
                });
            }
            if let Some(gap) = bridge.gap_mm {
                entry["gap_mm"] = json!(gap);
                entry["foot_flares_mm"] = json!(bridge.foot_flares_mm.unwrap_or([0.0; 2]));
            }
            entry
        })
        .collect();
    Value::Array(bridges)
}

/// The first few places, and how many more; or, in a summary, the largest.
fn places(spots: &[Spot], detail: Detail) -> String {
    if detail == Detail::Summary {
        return largest_first(spots).first().map_or_else(String::new, |s| format!("the largest at {}", place(s)));
    }
    let listed: Vec<String> = spots.iter().take(LISTED).map(place).collect();
    let more = spots.len().saturating_sub(LISTED);
    let text = format!("at {}", listed.join("; "));
    if more > 0 { format!("{text} and {more} more") } else { text }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Report<'_> {
    fn cell_mm2(&self) -> f64 {
        let cell = f64::from(self.map.cell_um) / 1000.0;
        cell * cell
    }

    fn plate_name(report: &PlateReport) -> String {
        format!("plate {} ({})", report.paint + 1, hex(report.colour))
    }

    pub(crate) fn warnings(&self) -> Vec<String> {
        self.warnings_with(Detail::Full)
    }

    fn warnings_with(&self, detail: Detail) -> Vec<String> {
        let settings = self.project.plate_settings();
        let mut warnings = Vec::new();
        for report in self.reports {
            let name = Self::plate_name(report);
            warnings.extend(Self::report_warnings(report, &name, &settings, self.map.cell_um, detail, false));
            if let Some(fill) = &report.fill {
                let name = format!("plate {} fill ({})", report.paint + 1, hex(fill.colour));
                warnings.extend(Self::report_warnings(fill, &name, &settings, self.map.cell_um, detail, true));
            }
        }
        let kind = if settings.raised_connectors.is_some() {
            Some(SupportKind::Raised)
        } else {
            settings.bridge_width_mm.map(|_| SupportKind::Flat)
        };
        let missing_paints = settings
            .support_edits
            .iter()
            .filter(|edit| Some(edit.kind) == kind && !self.plates.iter().any(|plate| plate.colour == edit.paint.0))
            .count();
        if missing_paints > 0 {
            let edits = count(missing_paints, "saved support edit", "saved support edits");
            warnings.push(format!("{edits} for unticked or missing paints."));
        }
        let [bed_w, bed_h] = self.project.stencils.bed_mm;
        if let Some(report) = self.reports.first() {
            match report.bed_fit {
                BedFit::QuarterTurn => warnings.push(format!(
                    "the plates, {:.1} x {:.1} mm, fit a {bed_w} x {bed_h} mm bed after a quarter-turn",
                    report.width_mm, report.height_mm
                )),
                BedFit::TooLarge => warnings.push(format!(
                    "the plates, {:.1} x {:.1} mm, do not fit a {bed_w} x {bed_h} mm bed",
                    report.width_mm, report.height_mm
                )),
                BedFit::AsDrawn => {}
            }
        }
        if let Some(frame) = self.frame {
            match frame.bed_fit {
                BedFit::QuarterTurn => warnings.push(format!(
                    "the registration frame, {:.1} x {:.1} mm, fits a {bed_w} x {bed_h} mm bed after a quarter-turn",
                    frame.width_mm, frame.height_mm
                )),
                BedFit::TooLarge => warnings.push(format!(
                    "the registration frame, {:.1} x {:.1} mm, does not fit a {bed_w} x {bed_h} mm bed",
                    frame.width_mm, frame.height_mm
                )),
                BedFit::AsDrawn => {}
            }
        }
        warnings
    }

    /// The warnings for one plate's report, under `name`. A fill plate opens only over
    /// its plate's bridges, so the share of the paint traced is not asked of it.
    fn report_warnings(
        report: &PlateReport,
        name: &str,
        settings: &PlateSettings,
        cell_um: u32,
        detail: Detail,
        is_fill: bool,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        if !report.islands.is_empty() {
            let islands = report.islands.len();
            let largest = report.islands.iter().max_by(|a, b| a.area_mm2.total_cmp(&b.area_mm2));
            let largest = largest.map_or(String::new(), |s| {
                format!("; the largest, {:.1} x {:.1} mm, is at {}", s.width_mm, s.height_mm, place(s))
            });
            let falls = if islands == 1 {
                "1 island falls out unless something holds it".to_owned()
            } else {
                format!("{islands} islands fall out unless something holds them")
            };
            warnings.push(format!("{name}: {falls}{largest}"));
        }
        if !report.thin_webs.is_empty() {
            warnings.push(format!(
                "{name}: {} thinner than {} mm may break, {}",
                count(report.thin_webs.len(), "web", "webs"),
                settings.min_web_mm,
                places(&report.thin_webs, detail)
            ));
        }
        if !report.narrow_openings.is_empty() {
            warnings.push(format!(
                "{name}: {} narrower than {} mm may close up in printing, {}",
                count(report.narrow_openings.len(), "opening", "openings"),
                settings.min_opening_mm,
                places(&report.narrow_openings, detail)
            ));
        }
        let mut traced_mm2 = report.opening_mm2;
        if let Some(bridges) = &report.flat_bridges {
            traced_mm2 += bridges.covered_mm2;
            let single = &bridges.single_bridge_islands;
            if !single.is_empty() {
                warnings.push(format!(
                    "{name}: {} only one flat bridge towards the rim, {}",
                    count(single.len(), "island has", "islands have"),
                    places(single, detail)
                ));
            }
        }
        traced_mm2 = report.traced_mm2.unwrap_or(traced_mm2);
        warnings.extend(Self::shaping_warnings(report, name, detail, is_fill));
        if !is_fill && report.paint_mm2 > 0.0 && traced_mm2 < TRACED_ENOUGH * report.paint_mm2 {
            warnings.push(format!(
                "{name}: only {:.0} % of the paint's area could be traced; detail finer than the {} mm cells is lost",
                100.0 * traced_mm2 / report.paint_mm2,
                f64::from(cell_um) / 1000.0
            ));
        }
        warnings
    }

    fn shaping_warnings(report: &PlateReport, name: &str, detail: Detail, is_fill: bool) -> Vec<String> {
        let mut warnings = Vec::new();
        if let Some(left_off) = report.mark.as_ref().and_then(|mark| mark.name_left_off.as_ref()) {
            warnings.push(format!("{name}: there is no room in the margin to deboss {left_off}."));
        }
        if let Some(raised) = &report.raised_connectors {
            let single = &raised.single_support_islands;
            if !single.is_empty() {
                warnings.push(format!(
                    "{name}: {} only one raised support towards the rim, {}",
                    count(single.len(), "island has", "islands have"),
                    places(single, detail),
                ));
            }
            if raised.long_spans > 0 {
                warnings.push(format!(
                    "{name}: {} may be too long to bridge in printing",
                    count(raised.long_spans, "free span", "free spans"),
                ));
            }
        }
        if report.unplaced_supports > 0 {
            let supports = count(
                report.unplaced_supports,
                "saved support no longer fits and was left out",
                "saved supports no longer fit and were left out",
            );
            warnings.push(format!("{name}: {supports}"));
        }
        if report.unmatched_suggestions > 0 {
            let removals = count(
                report.unmatched_suggestions,
                "saved removal no longer matches a suggestion",
                "saved removals no longer match any suggestions",
            );
            warnings.push(format!("{name}: {removals}. Review the suggested supports before printing."));
        }
        if let Some(mark) = &report.mark
            && !mark.applied
        {
            warnings.push(format!("{name}: there is not enough solid margin or thickness to deboss {}.", mark.text));
        }
        if report.chamfer_limited {
            warnings.push(format!("{name}: the chamfer is limited to keep the stencil intact."));
        }
        if report.overlap_limited {
            if is_fill {
                warnings.push(format!(
                    "{name}: some windows keep to their bridge's width so as not to cut material loose."
                ));
            } else {
                warnings.push(format!("{name}: paint overlap is limited to keep the stencil intact."));
            }
        }
        warnings
    }

    fn plate_file(&self, paint: usize) -> Option<String> {
        self.plates.iter().find(|p| p.paint == paint).map(Plate::file_name)
    }

    /// The whole report, as the command line prints it with `--json`. The browser build
    /// makes the same plate reports, so this one has no bridge lists.
    pub(crate) fn json(&self, warnings: &[String]) -> Value {
        self.document(warnings, Detail::Full, false)
    }

    /// The whole report, with each plate that has supports listing them as `bridges`.
    pub(crate) fn json_with_bridges(&self, warnings: &[String]) -> Value {
        self.document(warnings, Detail::Full, true)
    }

    /// The report with each problem as a count and its largest spots, and one warning per
    /// plate and kind of problem. Plates that have supports list them as `bridges`.
    pub(crate) fn summary_json(&self) -> Value {
        self.document(&self.warnings_with(Detail::Summary), Detail::Summary, true)
    }

    fn document(&self, warnings: &[String], detail: Detail, bridges: bool) -> Value {
        let map = self.map;
        let palette: Vec<Value> = map
            .palette
            .iter()
            .zip(map.cell_counts())
            .enumerate()
            .map(|(paint, (&colour, cells))| {
                #[allow(clippy::cast_precision_loss, reason = "at most 16 million cells")]
                let area = cells as f64 * self.cell_mm2();
                json!({ "colour": hex(colour), "cells": cells, "area_mm2": um(area), "stencil": self.plate_file(paint) })
            })
            .collect();
        let mut report = json!({
            "mode": "freeform",
            "size_mm": [um(map.width_mm()), um(map.height_mm())],
            "cells": [map.width, map.height],
            "cell_mm": f64::from(map.cell_um) / 1000.0,
            "thickness_mm": self.project.stencils.thickness_mm,
            "palette": palette,
            "plates": self.plates_json(detail, bridges),
            "written": self.written.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "warnings": warnings,
        });
        if let Some(frame) = self.frame {
            report["frame"] = json!(frame);
        }
        report
    }

    fn plates_json(&self, detail: Detail, bridges: bool) -> Value {
        let mut plates = reports_json(self.plates, self.reports);
        let settings = self.project.plate_settings();
        let supported = bridges && (settings.bridge_width_mm.is_some() || settings.raised_connectors.is_some());
        let entries = plates.as_array_mut().into_iter().flatten();
        for ((entry, plate), report) in entries.zip(self.plates).zip(self.reports) {
            if supported {
                entry["bridges"] = bridges_json(plate, &settings);
            }
            if detail == Detail::Summary {
                summarise(entry, report);
                if let Some(fill_entry) = entry.get_mut("fill")
                    && let Some(fill) = &report.fill
                {
                    summarise(fill_entry, fill);
                }
                if let Some(flat) = &report.flat_bridges {
                    entry["flat_bridges"]["single_bridge_islands"] = spots_summary(&flat.single_bridge_islands);
                }
                if let Some(raised) = &report.raised_connectors {
                    entry["raised_connectors"]["single_support_islands"] =
                        spots_summary(&raised.single_support_islands);
                }
            }
        }
        plates
    }

    fn print(&self) {
        let map = self.map;
        println!(
            "artwork  {:.1} x {:.1} mm, {} x {} cells of {} mm",
            map.width_mm(),
            map.height_mm(),
            map.width,
            map.height,
            f64::from(map.cell_um) / 1000.0
        );
        println!("paints   {}", map.palette.len());
        for (paint, (&colour, cells)) in map.palette.iter().zip(map.cell_counts()).enumerate() {
            #[allow(clippy::cast_precision_loss, reason = "at most 16 million cells")]
            let area = cells as f64 * self.cell_mm2();
            let stencil = self
                .plate_file(paint)
                .unwrap_or_else(|| if self.skip.contains(&colour) { "no stencil".to_owned() } else { String::new() });
            println!("  {:>2}  {}  {area:>9.1} mm²  {stencil}", paint + 1, hex(colour));
        }
        if let Some(first) = self.reports.first() {
            println!(
                "plates   {:.1} x {:.1} mm, {} mm thick, in the order to spray them",
                first.width_mm, first.height_mm, self.project.stencils.thickness_mm
            );
        } else {
            println!("plates   none (every paint is skipped)");
        }
        for r in self.reports {
            let supports = r.flat_bridges.as_ref().map_or_else(String::new, |flat| {
                let filled = if r.fill.is_some() { ", filled by the next plate" } else { "" };
                format!(
                    ", {} covering {:.1} mm²{filled}",
                    count(flat.count, "flat bridge", "flat bridges"),
                    flat.covered_mm2
                )
            });
            let supports = r.raised_connectors.as_ref().map_or(supports, |raised| {
                format!(", {}", count(raised.count, "trial raised connector", "trial raised connectors"))
            });
            let matched = r.ral.map_or_else(String::new, |ral| {
                format!(", RAL {} {} (approx. {})", ral.code, ral.name, hex(ral.colour))
            });
            println!(
                "  coat {}, plate {}  {}  {}, {}, {}, {}{supports}{matched}",
                r.coat,
                r.paint + 1,
                hex(r.colour),
                count(r.openings, "opening", "openings"),
                count(r.islands.len(), "island", "islands"),
                count(r.thin_webs.len(), "thin web", "thin webs"),
                count(r.narrow_openings.len(), "narrow opening", "narrow openings"),
            );
            if let Some(fill) = &r.fill {
                println!(
                    "  coat {} fill, plate {}  {}  {}, {}, {}, {}",
                    r.coat,
                    r.paint + 1,
                    hex(fill.colour),
                    count(fill.openings, "window", "windows"),
                    count(fill.islands.len(), "island", "islands"),
                    count(fill.thin_webs.len(), "thin web", "thin webs"),
                    count(fill.narrow_openings.len(), "narrow opening", "narrow openings"),
                );
            }
        }
        if let Some(frame) = self.frame {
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
        for path in self.written {
            println!("wrote    {}", path.display());
        }
    }
}
