//! `stencilator tiles`: a grid of square tiles, a chart to paint from and one stencil per
//! colour.

use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::json;
use stencilator_core::chart::{Sizing, TileChart, build_chart_on, merge_paints, suggested_sizing};
use stencilator_core::colour::Rgb;
use stencilator_core::export::{ChartFormat, encode_chart};
use stencilator_core::geometry::{BedFit, bed_fit};
use stencilator_core::plate::{Mark, Plate, plate_files, registration_frame, tile_plates};
use stencilator_core::project::{Colour, Mode, Project, Source, TileMargin, TilePicture, TileSizing};
use stencilator_core::registration::{Frame, FrameReport};
use stencilator_core::stencil::{RECOMMENDED_MIN_TILE_MM, RECOMMENDED_MIN_WEB_MM, stencil_filename, stencil_files};
use stencilator_core::{Error, zip};

use crate::frame::{self, FRAME, FrameArgs};
use crate::sources::{Input, font_data};
use crate::{ColourArgs, StencilArgs, files, hex, is_zip, parse_colour, parse_size, stencil_destinations};

#[derive(Args)]
pub(crate) struct TilesArgs {
    /// A PNG, JPEG or WebP picture, an SVG drawn as pixel art (filled squares on one
    /// grid; with --pixels or --fit-to-bed each square is a tile), or a project saved
    /// with --save.
    input: PathBuf,

    /// Canvas width and height in millimetres; the grid never exceeds it [default: 200x200].
    /// Artwork given with none of --canvas, --pixels and --fit-to-bed is sized as the web
    /// app sizes it: pixel art gets a tile per pixel fitted to the bed, while those tiles
    /// are at least 1 mm (with --tile, a tile per pixel of that size), and any other
    /// picture fills the canvas.
    #[arg(long, value_name = "WxH", value_parser = parse_size, help_heading = "Grid")]
    canvas: Option<(f64, f64)>,
    /// One tile per pixel, for pixel art, instead of fitting a canvas; the size follows
    /// from --tile and --line. Enlarged pixel art counts at its drawn size, even after a
    /// resampler, JPEG, a crop or a thin border.
    #[arg(long, conflicts_with = "canvas", help_heading = "Grid")]
    pixels: bool,
    /// Keep one tile per artwork pixel and calculate the tile side from the printer bed.
    #[arg(long, conflicts_with_all = ["canvas", "pixels", "tile"], help_heading = "Grid")]
    fit_to_bed: bool,
    /// Side of a tile in millimetres, when not fitting to the bed [default: 5]
    #[arg(long, value_name = "MM", help_heading = "Grid")]
    tile: Option<f64>,
    /// Width of the grid lines in millimetres; 0 for none [default: 0.8]
    #[arg(long, value_name = "MM", help_heading = "Grid")]
    line: Option<f64>,
    /// Resolution of the chart; sizes are rounded to whole pixels at it [default: 300]
    #[arg(long, help_heading = "Grid")]
    dpi: Option<u32>,
    /// Colour of the grid lines on the chart [default: 000000]
    #[arg(long, value_name = "RRGGBB", value_parser = parse_colour, help_heading = "Grid")]
    grid_colour: Option<Rgb>,

    /// Put a solid margin this wide round each stencil's grid, or =0 for none. A frame or
    /// a mark brings one of 10 mm.
    #[arg(long, value_name = "MM", help_heading = "Frame")]
    margin: Option<f64>,
    /// Deboss the margin with the stencil's number or its nearest RAL code [default:
    /// number] [possible values: number, ral, none]
    #[arg(long, value_name = "MARK", value_parser = ["number", "ral", "none"], help_heading = "Frame")]
    mark: Option<String>,
    /// Add the colour's name to the mark where it fits: its RAL name with --mark ral,
    /// otherwise an everyday one such as NAVY. Pass =false to leave it off.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Frame")]
    mark_name: Option<bool>,
    #[command(flatten)]
    frame: FrameArgs,

    #[command(flatten)]
    colours: ColourArgs,
    #[command(flatten)]
    stencil_settings: StencilArgs,

    /// Write the chart with grid lines: .png, .jpg or .pdf.
    #[arg(long, value_name = "FILE", help_heading = "Output")]
    chart: Option<PathBuf>,
    /// Write the tiles packed edge to edge: .png, .jpg or .pdf.
    #[arg(long, value_name = "FILE", help_heading = "Output")]
    tiles: Option<PathBuf>,
    /// Write one STL stencil per paint, and any registration frame and film clip, into this
    /// folder, or into one zip if the name ends in .zip.
    #[arg(long, value_name = "DIR|ZIP", help_heading = "Output")]
    stencils: Option<PathBuf>,
    /// Save the project, with the picture and every setting, to open again later.
    #[arg(long, value_name = "FILE.stencilator", help_heading = "Output")]
    save: Option<PathBuf>,
    /// Print the summary as JSON.
    #[arg(long, help_heading = "Output")]
    json: bool,
}

impl TilesArgs {
    /// Whether the options say how the tiles are sized.
    fn sizes_tiles(&self) -> bool {
        self.canvas.is_some() || self.pixels || self.fit_to_bed
    }

    fn apply(&self, project: &mut Project) -> Result<(), String> {
        project.mode = Mode::Tiles;
        let tiles = &mut project.tiles;
        if let Some((w, h)) = self.canvas {
            tiles.canvas_mm = [w, h];
            tiles.sizing = Sizing::Canvas.into();
        }
        if self.pixels {
            tiles.sizing = Sizing::Pixels.into();
        }
        if self.fit_to_bed {
            tiles.sizing = Sizing::Bed.into();
        }
        if let Some(tile) = self.tile {
            if tiles.sizing == Sizing::Bed.into() {
                return Err(
                    "This project fits its tiles to the bed. Use --pixels or --canvas to set --tile.".to_owned()
                );
            }
            tiles.tile_mm = tile;
        }
        if let Some(line) = self.line {
            tiles.line_mm = line;
        }
        if let Some(dpi) = self.dpi {
            tiles.dpi = dpi;
        }
        if let Some(colour) = self.grid_colour {
            tiles.grid_colour = Colour(colour);
        }
        self.colours.apply(project);
        self.stencil_settings.apply(project);
        self.apply_margin(project)
    }

    fn apply_margin(&self, project: &mut Project) -> Result<(), String> {
        let named = self.mark_name == Some(true) || self.mark.as_deref().is_some_and(|mark| mark != "none");
        let margin = &mut project.tiles.margin;
        if self.margin == Some(0.0) {
            if named || self.frame.asks_for_frame() {
                return Err("A frame and a mark both need a margin: leave out --margin 0.".to_owned());
            }
            *margin = None;
        } else if self.margin.is_some() || named || self.frame.asks_for_frame() {
            margin.get_or_insert_default();
        }
        let mut none = TileMargin::default();
        let settings = margin.as_mut().unwrap_or(&mut none);
        settings.width_mm = self.margin.unwrap_or(settings.width_mm);
        settings.mark_name = self.mark_name.unwrap_or(settings.mark_name);
        settings.mark = match self.mark.as_deref() {
            Some("number") => Mark::Number,
            Some("ral") => Mark::Ral,
            Some("none") => Mark::None,
            _ => settings.mark,
        };
        // Without a margin this only checks that the frame's options make sense together.
        self.frame.apply(settings.into(), project.stencils.thickness_mm)
    }
}

pub(crate) fn run(args: &TilesArgs) -> Result<(), String> {
    let input = Input::new(Some(&args.input), &[]);
    let mut project = input.project()?;
    args.apply(&mut project)?;
    // Settings first, so that a typing mistake is reported before a large picture is read.
    project.check().map_err(|e| e.to_string())?;
    let margin = project.tiles.margin.unwrap_or_default();
    args.frame.check_files(margin.registration_clearance_mm, margin.registration_film)?;
    if matches!(project.source, Source::Text { .. }) {
        return Err(
            "tiles take pictures and pixel-art SVG drawings; use stencilator freeform for typed text".to_owned()
        );
    }
    input.load(&mut project)?;
    let picture = tile_picture(&project)?;
    if matches!(input, Input::File(_)) && !args.sizes_tiles() {
        guess_sizing(&mut project, &picture, args.tile.is_some());
    }
    let built = Built::new(chart_of(&picture, &project)?, &project)?;
    let chart = &built.chart;
    if built.plates.as_ref().is_some_and(Vec::is_empty) && (args.frame.frame.is_some() || args.frame.clip.is_some()) {
        return Err("Every colour is skipped, so there are no stencils to make a frame for.".to_owned());
    }

    let mut destinations: Vec<(String, PathBuf)> = Vec::new();
    for (flag, path) in [("--chart", &args.chart), ("--tiles", &args.tiles), ("--save", &args.save)] {
        if let Some(path) = path {
            destinations.push((flag.to_owned(), path.clone()));
        }
    }
    if let Some(target) = &args.stencils {
        let count = chart.palette.len();
        let names: Vec<(String, Rgb)> = (0..)
            .zip(&chart.palette)
            .filter(|(_, c)| !built.skip.contains(c))
            .map(|(index, &colour)| (stencil_filename(index, count, colour), colour))
            .collect();
        destinations.extend(stencil_destinations(target, &names));
        if !is_zip(target) {
            destinations.extend(frame::folder_destinations(target, built.frame_report));
        }
    }
    destinations.extend(args.frame.destinations());

    // Everything is computed before anything is written, so an error leaves no files.
    let mut outputs: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let grid_colour = project.tiles.grid_colour.0;
    for (path, with_lines) in [(&args.chart, true), (&args.tiles, false)] {
        if let Some(path) = path {
            let format = ChartFormat::from_file_name(&path.to_string_lossy()).map_err(|e| e.to_string())?;
            outputs
                .push((path.clone(), encode_chart(chart, format, grid_colour, with_lines).map_err(|e| e.to_string())?));
        }
    }
    let thickness = project.stencils.thickness_mm;
    if let (Some(path), Some(frame)) = (&args.frame.frame, &built.frame) {
        outputs.push((path.clone(), frame.stl(thickness).map_err(|e| e.to_string())?));
    }
    if let (Some(path), Some(clip)) = (&args.frame.clip, built.frame.as_ref().and_then(Frame::clip)) {
        outputs.push((path.clone(), clip.stl().map_err(|e| e.to_string())?));
    }
    if let Some(path) = &args.save {
        outputs.push((path.clone(), project.to_json()));
    }
    let mut created = Vec::new();
    if let Some(target) = &args.stencils {
        let stencils = built.stencils(thickness).map_err(|e| e.to_string())?;
        if is_zip(target) {
            outputs.push((target.clone(), zip::zip(&stencils).map_err(|e| e.to_string())?));
        } else {
            outputs.extend(stencils.into_iter().map(|(name, stl)| (target.join(name), stl)));
            created = files::create_dirs(target)?;
        }
    }
    // Resolve destinations after creating the stencil folder, so a stand-alone frame path
    // and the frame in that folder cannot alias a newly created file.
    if let Err(message) = files::check_destinations(&destinations, &input).and_then(|()| files::write_all(&outputs)) {
        files::remove_dirs(&created);
        return Err(message);
    }

    let written: Vec<&Path> = outputs.iter().map(|(p, _)| p.as_path()).collect();
    let summary = Summary::new(&built, &project, &written);
    if args.json {
        println!("{}", serde_json::to_string_pretty(&summary.json()).unwrap_or_default());
    } else {
        summary.print();
    }
    Ok(())
}

/// Sizes new artwork's tiles as the web app does when it opens it: pixel art gets a tile
/// per pixel fitted to the bed, or of the size given with --tile, and any other picture
/// fills the canvas (see [`suggested_sizing`]).
fn guess_sizing(project: &mut Project, picture: &TilePicture, tile_given: bool) {
    let settings = project.chart_settings();
    let [bed_w, bed_h] = project.stencils.bed_mm;
    let sizing = match suggested_sizing(picture.grid.cells, (bed_w, bed_h), settings.line_mm, settings.dpi) {
        Sizing::Bed if tile_given => Sizing::Pixels,
        sizing => sizing,
    };
    project.tiles.sizing = sizing.into();
}

/// The chart and, with a margin round them, its stencils.
pub(crate) struct Built {
    pub(crate) chart: TileChart,
    skip: Vec<Rgb>,
    /// The stencils that have a margin; plain ones are made straight from the chart.
    plates: Option<Vec<Plate>>,
    frame: Option<Frame>,
    frame_report: Option<FrameReport>,
}

impl Built {
    fn new(chart: TileChart, project: &Project) -> Result<Self, String> {
        let skip = project.stencil_skip();
        let settings = project.tile_plate_settings();
        let plates = settings
            .as_ref()
            .map(|settings| tile_plates(&chart, settings, &skip))
            .transpose()
            .map_err(|e| e.to_string())?;
        let frame = plates.as_deref().and_then(registration_frame);
        let stencils = &project.stencils;
        let frame_report = frame.as_ref().map(|frame| frame.report(stencils.bed_mm.into(), stencils.thickness_mm));
        Ok(Self { chart, skip, plates, frame, frame_report })
    }

    /// Every stencil as an STL file, with any frame and clip.
    pub(crate) fn stencils(&self, thickness_mm: f64) -> Result<Vec<(String, Vec<u8>)>, Error> {
        match &self.plates {
            Some(plates) if !plates.is_empty() => plate_files(plates, thickness_mm),
            _ => stencil_files(&self.chart, thickness_mm, &self.skip),
        }
    }
}

/// Builds the chart and stencils without reading or writing any files.
pub(crate) fn build(project: &Project) -> Result<Built, String> {
    Built::new(chart_of(&tile_picture(project)?, project)?, project)
}

/// The picture tile mode lays its grid over: the project's picture, or its drawing's
/// pixel art, with the grid it was drawn on.
fn tile_picture(project: &Project) -> Result<TilePicture, String> {
    // Fonts matter only for finding text in a drawing.
    let fonts = if matches!(project.source, Source::Svg { .. }) { font_data(project)? } else { Vec::new() };
    project.tile_picture(&fonts).map_err(|e| match project.source {
        Source::Svg { .. } => format!("{e} Use stencilator freeform for this drawing."),
        _ => e.to_string(),
    })
}

fn chart_of(picture: &TilePicture, project: &Project) -> Result<TileChart, String> {
    let chart = build_chart_on(&picture.image, &picture.grid, &project.chart_settings()).map_err(|e| e.to_string())?;
    Ok(merge_paints(&chart, &project.merges()))
}

pub(crate) struct Summary<'a> {
    built: &'a Built,
    written: &'a [&'a Path],
    warnings: Vec<String>,
    /// Width and height of a stencil, with any margin and key.
    stencil_mm: (f64, f64),
    bed_fit: BedFit,
    sizing: TileSizing,
    margin: Option<TileMargin>,
}

impl<'a> Summary<'a> {
    pub(crate) fn new(built: &'a Built, project: &Project, written: &'a [&'a Path]) -> Self {
        let g = &built.chart.layout;
        let plates = built.plates.as_deref().unwrap_or_default();
        let stencil_mm = plates.first().map_or((g.width_mm(), g.height_mm()), Plate::size_mm);
        let bed = project.stencils.bed_mm;
        let fit = bed_fit(stencil_mm, bed.into());
        let mut warnings = Vec::new();
        if g.line_px > 0 && g.line_mm() < RECOMMENDED_MIN_WEB_MM {
            warnings.push(format!(
                "grid lines of {:.2} mm make a fragile stencil web; {RECOMMENDED_MIN_WEB_MM} mm or more suits a 0.4 mm nozzle",
                g.line_mm()
            ));
        }
        if g.tile_mm() < RECOMMENDED_MIN_TILE_MM {
            let fitted = if project.tiles.sizing == Sizing::Bed.into() {
                "; the picture has too many pixels for the bed, so try --canvas with a --tile of that size or more"
            } else {
                ""
            };
            warnings.push(format!(
                "tiles of {:.2} mm are hard to paint through; {RECOMMENDED_MIN_TILE_MM} mm or more works best{fitted}",
                g.tile_mm()
            ));
        }
        for plate in plates {
            let Some(mark) = plate.mark() else { continue };
            let name = format!("stencil {} ({})", plate.paint + 1, hex(plate.colour));
            if !mark.applied {
                warnings.push(format!("{name}: there is not enough margin or thickness to deboss {}.", mark.text));
            } else if let Some(left_off) = &mark.name_left_off {
                warnings.push(format!("{name}: there is no room in the margin to deboss {left_off}."));
            }
        }
        warnings.extend(frame::bed_warning(fit, "the stencils", true, stencil_mm, bed));
        warnings.extend(built.frame_report.and_then(|report| {
            frame::bed_warning(report.bed_fit, FRAME, false, (report.width_mm, report.height_mm), bed)
        }));
        let tiles = &project.tiles;
        Self { built, written, warnings, stencil_mm, bed_fit: fit, sizing: tiles.sizing, margin: tiles.margin }
    }

    pub(crate) fn json(&self) -> serde_json::Value {
        let Built { chart, skip, .. } = self.built;
        let g = &chart.layout;
        let count = chart.palette.len();
        let palette: Vec<_> = (0..)
            .zip(chart.palette.iter().zip(chart.tile_counts()))
            .map(|(index, (&c, n))| {
                let stencil = (!skip.contains(&c)).then(|| stencil_filename(index, count, c));
                json!({ "colour": hex(c), "tiles": n, "stencil": stencil })
            })
            .collect();
        let mut report = json!({
            "mode": "tiles",
            "sizing": self.sizing,
            "tiles": [g.tiles_x, g.tiles_y],
            "size_mm": [g.width_mm(), g.height_mm()],
            "size_px": [g.width_px(), g.height_px()],
            "tile_mm": g.tile_mm(),
            "line_mm": g.line_mm(),
            "dpi": g.dpi,
            "fits_bed": self.bed_fit.fits(),
            "bed_fit": self.bed_fit,
            "palette": palette,
            "written": self.written.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "warnings": self.warnings,
        });
        if let Some(margin) = self.margin {
            report["margin_mm"] = json!(margin.width_mm);
            report["stencil_mm"] = json!([self.stencil_mm.0, self.stencil_mm.1]);
        }
        if let Some(frame) = self.built.frame_report {
            report["frame"] = json!(frame);
        }
        report
    }

    fn print(&self) {
        let Built { chart, skip, .. } = self.built;
        let g = &chart.layout;
        let sizing = match self.sizing {
            TileSizing::Canvas => "filling the canvas",
            TileSizing::Pixels => "a tile per pixel",
            TileSizing::Bed => "a tile per pixel, fitted to the bed",
        };
        println!("grid     {} x {} tiles ({}), {sizing}", g.tiles_x, g.tiles_y, g.tile_count());
        println!(
            "size     {:.1} x {:.1} mm, {} x {} px at {} DPI",
            g.width_mm(),
            g.height_mm(),
            g.width_px(),
            g.height_px(),
            g.dpi
        );
        println!("tile     {:.3} mm, line {:.3} mm", g.tile_mm(), g.line_mm());
        if let Some(margin) = self.margin {
            let (w, h) = self.stencil_mm;
            println!("stencil  {w:.1} x {h:.1} mm, with a margin of {} mm", margin.width_mm);
        }
        println!("colours  {}", chart.palette.len());
        for (i, (&colour, count)) in chart.palette.iter().zip(chart.tile_counts()).enumerate() {
            let note = if skip.contains(&colour) { ", no stencil" } else { "" };
            println!("  {:>2}  {}  {count} tiles{note}", i + 1, hex(colour));
        }
        if let Some(frame) = self.built.frame_report {
            frame::print(frame);
        }
        for path in self.written {
            println!("wrote    {}", path.display());
        }
        for warning in &self.warnings {
            eprintln!("warning: {warning}");
        }
    }
}
