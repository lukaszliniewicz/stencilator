//! `stencilator tiles`: a grid of square tiles, a chart to paint from and one stencil per
//! colour.

use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::json;
use stencilator_core::chart::{Sizing, TileChart, build_chart_on, merge_paints, suggested_sizing};
use stencilator_core::colour::Rgb;
use stencilator_core::export::{ChartFormat, encode_chart};
use stencilator_core::geometry::{BedFit, bed_fit};
use stencilator_core::project::{Colour, Mode, Project, Source, TilePicture, TileSizing};
use stencilator_core::stencil::{RECOMMENDED_MIN_TILE_MM, RECOMMENDED_MIN_WEB_MM, stencil_filename, stencil_files};
use stencilator_core::zip;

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
    /// Write one STL stencil per paint into this folder, or into one zip if the name ends
    /// in .zip.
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
        Ok(())
    }
}

pub(crate) fn run(args: &TilesArgs) -> Result<(), String> {
    let input = Input::new(Some(&args.input), &[]);
    let mut project = input.project()?;
    args.apply(&mut project)?;
    // Settings first, so that a typing mistake is reported before a large picture is read.
    project.check().map_err(|e| e.to_string())?;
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
    let chart = chart_of(&picture, &project)?;
    let skip = project.stencil_skip();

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
            .filter(|(_, c)| !skip.contains(c))
            .map(|(index, &colour)| (stencil_filename(index, count, colour), colour))
            .collect();
        destinations.extend(stencil_destinations(target, &names));
    }
    files::check_destinations(&destinations, &input)?;

    // Everything is computed before anything is written, so an error leaves no files.
    let mut outputs: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let grid_colour = project.tiles.grid_colour.0;
    for (path, with_lines) in [(&args.chart, true), (&args.tiles, false)] {
        if let Some(path) = path {
            let format = ChartFormat::from_file_name(&path.to_string_lossy()).map_err(|e| e.to_string())?;
            outputs.push((
                path.clone(),
                encode_chart(&chart, format, grid_colour, with_lines).map_err(|e| e.to_string())?,
            ));
        }
    }
    if let Some(path) = &args.save {
        outputs.push((path.clone(), project.to_json()));
    }
    let mut created = Vec::new();
    if let Some(target) = &args.stencils {
        let stencils = stencil_files(&chart, project.stencils.thickness_mm, &skip).map_err(|e| e.to_string())?;
        if is_zip(target) {
            outputs.push((target.clone(), zip::zip(&stencils).map_err(|e| e.to_string())?));
        } else {
            outputs.extend(stencils.into_iter().map(|(name, stl)| (target.join(name), stl)));
            created = files::create_dirs(target)?;
        }
    }
    if let Err(message) = files::write_all(&outputs) {
        files::remove_dirs(&created);
        return Err(message);
    }

    let written: Vec<&Path> = outputs.iter().map(|(p, _)| p.as_path()).collect();
    let summary = Summary::new(&chart, &project, &skip, &written);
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

/// Builds the chart without reading or writing any files.
pub(crate) fn build(project: &Project) -> Result<TileChart, String> {
    chart_of(&tile_picture(project)?, project)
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
    chart: &'a TileChart,
    skip: &'a [Rgb],
    written: &'a [&'a Path],
    warnings: Vec<String>,
    bed_fit: BedFit,
    sizing: TileSizing,
}

impl<'a> Summary<'a> {
    pub(crate) fn new(chart: &'a TileChart, project: &Project, skip: &'a [Rgb], written: &'a [&'a Path]) -> Self {
        let g = &chart.layout;
        let size_mm = (g.width_mm(), g.height_mm());
        let [bed_w, bed_h] = project.stencils.bed_mm;
        let fit = bed_fit(size_mm, (bed_w, bed_h));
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
        match fit {
            BedFit::QuarterTurn => warnings.push(format!(
                "the stencils, {:.1} x {:.1} mm, fit a {bed_w} x {bed_h} mm bed after a quarter-turn",
                size_mm.0, size_mm.1
            )),
            BedFit::TooLarge => warnings.push(format!(
                "the stencils, {:.1} x {:.1} mm, do not fit a {bed_w} x {bed_h} mm bed",
                size_mm.0, size_mm.1
            )),
            BedFit::AsDrawn => {}
        }
        Self { chart, skip, written, warnings, bed_fit: fit, sizing: project.tiles.sizing }
    }

    pub(crate) fn json(&self) -> serde_json::Value {
        let g = &self.chart.layout;
        let count = self.chart.palette.len();
        let palette: Vec<_> = (0..)
            .zip(self.chart.palette.iter().zip(self.chart.tile_counts()))
            .map(|(index, (&c, n))| {
                let stencil = (!self.skip.contains(&c)).then(|| stencil_filename(index, count, c));
                json!({ "colour": hex(c), "tiles": n, "stencil": stencil })
            })
            .collect();
        json!({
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
        })
    }

    fn print(&self) {
        let g = &self.chart.layout;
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
        println!("colours  {}", self.chart.palette.len());
        for (i, (&colour, count)) in self.chart.palette.iter().zip(self.chart.tile_counts()).enumerate() {
            let note = if self.skip.contains(&colour) { ", no stencil" } else { "" };
            println!("  {:>2}  {}  {count} tiles{note}", i + 1, hex(colour));
        }
        for path in self.written {
            println!("wrote    {}", path.display());
        }
        for warning in &self.warnings {
            eprintln!("warning: {warning}");
        }
    }
}
