//! Browser build of the Stencilator engine, called from the app's Web Worker.
//!
//! In tile mode the worker decodes an image once into a [`Source`], builds a [`Chart`]
//! from it for each change of settings, and asks the chart for files. Free-form mode and
//! projects are in [`freeform`]. Files come back as bytes, and errors as JavaScript
//! `Error`s carrying the engine's message. Objects made here live in WebAssembly memory
//! until JavaScript calls `free()` on them.

pub mod freeform;

use std::rc::Rc;

use serde_json::json;
use stencilator_core::chart::{ChartSettings, Sizing as CoreSizing, TileChart, build_chart_on, merge_paints};
use stencilator_core::colour::Rgb;
use stencilator_core::export::{ChartFormat, encode_chart};
use stencilator_core::geometry::{BedFit as CoreBedFit, bed_fit as fit};
use stencilator_core::grid::{PixelGrid, read_grid};
use stencilator_core::plate::{BED_MM, Plate, PlateSettings, plate_files, registration_frame, tile_plates};
use stencilator_core::quantise::ColourMode;
use stencilator_core::registration::Frame;
use stencilator_core::source::{Image, decode};
use stencilator_core::stencil::{
    RECOMMENDED_MIN_TILE_MM, RECOMMENDED_MIN_WEB_MM, stencil_file, stencil_filename, stencil_files,
};
use stencilator_core::zip::zip;
use wasm_bindgen::prelude::{JsError, wasm_bindgen};

/// The engine version.
#[wasm_bindgen]
#[must_use]
pub fn version() -> String {
    stencilator_core::VERSION.to_owned()
}

/// Thinnest grid line, in millimetres, that makes a sturdy stencil web.
#[wasm_bindgen(js_name = recommendedMinWebMm)]
#[must_use]
pub fn recommended_min_web_mm() -> f64 {
    RECOMMENDED_MIN_WEB_MM
}

/// Smallest tile, in millimetres, worth painting through.
#[wasm_bindgen(js_name = recommendedMinTileMm)]
#[must_use]
pub fn recommended_min_tile_mm() -> f64 {
    RECOMMENDED_MIN_TILE_MM
}

/// The orientation needed for one part on the bed.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedFit {
    /// Fits in its exported orientation.
    AsDrawn = "as-drawn",
    /// Fits after turning 90 degrees.
    QuarterTurn = "quarter-turn",
    /// Neither orientation fits.
    TooLarge = "too-large",
}

/// How the part fits when laid flat. An unfinished bed size has no fit result.
#[wasm_bindgen(js_name = bedFit)]
#[must_use]
pub fn bed_fit(width_mm: f64, depth_mm: f64, bed_width_mm: f64, bed_depth_mm: f64) -> Option<BedFit> {
    if !BED_MM.contains(&bed_width_mm) || !BED_MM.contains(&bed_depth_mm) {
        return None;
    }
    Some(match fit((width_mm, depth_mm), (bed_width_mm, bed_depth_mm)) {
        CoreBedFit::AsDrawn => BedFit::AsDrawn,
        CoreBedFit::QuarterTurn => BedFit::QuarterTurn,
        CoreBedFit::TooLarge => BedFit::TooLarge,
    })
}

pub(crate) fn error(e: &stencilator_core::Error) -> JsError {
    JsError::new(e.message())
}

/// A colour as `0xRRGGBB`, the form JavaScript colour inputs convert to most easily.
pub(crate) fn rgb(hex: u32) -> Rgb {
    let [_, r, g, b] = hex.to_be_bytes();
    [r, g, b]
}

/// How colours are reduced.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Colour clustering.
    Colour = "colour",
    /// Shades of grey.
    Greyscale = "greyscale",
    /// Black and white only.
    BlackWhite = "black-white",
}

/// How the number of tiles is decided.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    /// As many tiles as fit the canvas.
    Canvas = "canvas",
    /// One tile per pixel of the picture; the canvas follows.
    Pixels = "pixels",
    /// One tile per artwork pixel, with the tile size fitted to the supplied dimensions.
    Bed = "bed",
}

/// A chart file format.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Lossless raster.
    Png = "png",
    /// Raster at quality 95.
    Jpeg = "jpeg",
    /// Vector, at the exact size.
    Pdf = "pdf",
}

/// Chart settings, starting from the engine's defaults.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// How the number of tiles is decided.
    pub sizing: Sizing,
    /// Canvas width in millimetres.
    #[wasm_bindgen(js_name = canvasWidthMm)]
    pub canvas_width_mm: f64,
    /// Canvas height in millimetres.
    #[wasm_bindgen(js_name = canvasHeightMm)]
    pub canvas_height_mm: f64,
    /// Side of a tile in millimetres.
    #[wasm_bindgen(js_name = tileMm)]
    pub tile_mm: f64,
    /// Width of a grid line in millimetres; 0 for none.
    #[wasm_bindgen(js_name = lineMm)]
    pub line_mm: f64,
    /// Device pixels per inch.
    pub dpi: u32,
    /// How colours are reduced.
    pub mode: Mode,
    /// Most colours in the palette.
    pub colours: u32,
    /// Colour that transparent parts take, as `0xRRGGBB`.
    pub background: u32,
    /// Seed for the colour clustering.
    pub seed: u32,
}

#[wasm_bindgen]
impl Settings {
    /// The defaults: a 200 by 200 mm canvas, 5 mm tiles, 0.8 mm lines, 300 DPI, up to
    /// 16 colours on white.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Settings {
        let d = ChartSettings::default();
        let [r, g, b] = d.background;
        Settings {
            sizing: Sizing::Canvas,
            canvas_width_mm: d.canvas_mm.0,
            canvas_height_mm: d.canvas_mm.1,
            tile_mm: d.tile_mm,
            line_mm: d.line_mm,
            dpi: d.dpi,
            mode: Mode::Colour,
            colours: u32::try_from(d.n_colours).unwrap_or(u32::MAX),
            background: u32::from_be_bytes([0, r, g, b]),
            seed: 0,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings::new()
    }
}

impl TryFrom<&Settings> for ChartSettings {
    type Error = JsError;

    fn try_from(s: &Settings) -> Result<ChartSettings, JsError> {
        Ok(ChartSettings {
            sizing: match s.sizing {
                Sizing::Canvas => CoreSizing::Canvas,
                Sizing::Pixels => CoreSizing::Pixels,
                Sizing::Bed => CoreSizing::Bed,
                Sizing::__Invalid => return Err(JsError::new("Unknown sizing; use canvas, pixels or bed.")),
            },
            canvas_mm: (s.canvas_width_mm, s.canvas_height_mm),
            surround_mm: (0.0, 0.0),
            tile_mm: s.tile_mm,
            line_mm: s.line_mm,
            dpi: s.dpi,
            mode: match s.mode {
                Mode::Colour => ColourMode::Colour,
                Mode::Greyscale => ColourMode::Greyscale,
                Mode::BlackWhite => ColourMode::BlackWhite,
                // wasm-bindgen's stand-in for a string that is not one of the above.
                Mode::__Invalid => {
                    return Err(JsError::new("Unknown colour mode; use colour, greyscale or black-white."));
                }
            },
            n_colours: usize::try_from(s.colours).unwrap_or(usize::MAX),
            background: rgb(s.background),
            seed: u64::from(s.seed),
        })
    }
}

/// A decoded image, upright, as straight RGBA: a picture, or a drawing's pixel art.
#[wasm_bindgen]
pub struct Source {
    image: Rc<Image>,
    grid: PixelGrid,
}

impl Source {
    pub(crate) fn from_image(image: Image) -> Source {
        let grid = read_grid(&image);
        Source { image: Rc::new(image), grid }
    }

    /// The chart at `settings`, on this picture's own pixel grid.
    pub(crate) fn build_chart(&self, settings: &ChartSettings) -> Result<TileChart, JsError> {
        build_chart_on(&self.image, &self.grid, settings).map_err(|e| error(&e))
    }
}

#[wasm_bindgen]
impl Source {
    /// Decodes a PNG, JPEG or WebP file.
    ///
    /// # Errors
    ///
    /// When the bytes are not such an image, or it is too large.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<Source, JsError> {
        decode(bytes).map(Source::from_image).map_err(|e| error(&e))
    }

    /// The picture tile mode works from for a project: its picture decoded, or its drawing
    /// as pixel art, one pixel per square. `fonts` are the built-in ones, as for
    /// [`freeform::Artwork::new`], so that text in a drawing is found.
    ///
    /// # Errors
    ///
    /// When the picture cannot be read, the drawing is not pixel art (the message says
    /// why), or the project is typed text.
    #[wasm_bindgen(js_name = fromProject)]
    pub fn from_project(project: &freeform::Project, fonts: &freeform::Fonts) -> Result<Source, JsError> {
        freeform::tile_picture(project, fonts)
            .map(|picture| Source { image: Rc::new(picture.image), grid: picture.grid })
    }

    /// Width in pixels.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn width(&self) -> u32 {
        self.image.width
    }

    /// Height in pixels.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn height(&self) -> u32 {
        self.image.height
    }

    /// Columns of the picture's own pixel grid: the width, or for pixel art that was
    /// enlarged, even through a resampler or JPEG, the width it was drawn at.
    #[wasm_bindgen(getter, js_name = pixelsX)]
    #[must_use]
    pub fn pixels_x(&self) -> u32 {
        self.grid.cells.0
    }

    /// Rows of the picture's own pixel grid.
    #[wasm_bindgen(getter, js_name = pixelsY)]
    #[must_use]
    pub fn pixels_y(&self) -> u32 {
        self.grid.cells.1
    }

    /// Lays out the grid, reduces the colours, then merges paints: `merges` holds pairs
    /// of colours, `0xRRGGBB` from and to, applied in order.
    ///
    /// # Errors
    ///
    /// When a setting is out of range, the settings cannot produce a grid, or `merges`
    /// has an odd length.
    pub fn chart(&self, settings: &Settings, merges: &[u32]) -> Result<Chart, JsError> {
        let (pairs, rest) = merges.as_chunks::<2>();
        if !rest.is_empty() {
            return Err(JsError::new("Merges come in pairs of colours."));
        }
        let pairs: Vec<(Rgb, Rgb)> = pairs.iter().map(|&[from, to]| (rgb(from), rgb(to))).collect();
        let chart = self.build_chart(&settings.try_into()?)?;
        Ok(Chart { chart: merge_paints(&chart, &pairs), margin: None })
    }
}

/// A tile grid with one palette colour per tile.
#[wasm_bindgen]
pub struct Chart {
    chart: TileChart,
    /// The settings of its stencils when they have a margin.
    margin: Option<PlateSettings>,
}

#[wasm_bindgen]
#[allow(clippy::cast_precision_loss, reason = "pixel sizes are far below 2^53")]
impl Chart {
    /// Tiles across.
    #[wasm_bindgen(getter, js_name = tilesX)]
    #[must_use]
    pub fn tiles_x(&self) -> u32 {
        self.chart.layout.tiles_x
    }

    /// Tiles down.
    #[wasm_bindgen(getter, js_name = tilesY)]
    #[must_use]
    pub fn tiles_y(&self) -> u32 {
        self.chart.layout.tiles_y
    }

    /// Side of a tile in device pixels.
    #[wasm_bindgen(getter, js_name = tilePx)]
    #[must_use]
    pub fn tile_px(&self) -> u32 {
        self.chart.layout.tile_px
    }

    /// Width of a grid line in device pixels.
    #[wasm_bindgen(getter, js_name = linePx)]
    #[must_use]
    pub fn line_px(&self) -> u32 {
        self.chart.layout.line_px
    }

    /// Side of a tile in millimetres, after rounding to whole pixels.
    #[wasm_bindgen(getter, js_name = tileMm)]
    #[must_use]
    pub fn tile_mm(&self) -> f64 {
        self.chart.layout.tile_mm()
    }

    /// Width of a grid line in millimetres, after rounding to whole pixels.
    #[wasm_bindgen(getter, js_name = lineMm)]
    #[must_use]
    pub fn line_mm(&self) -> f64 {
        self.chart.layout.line_mm()
    }

    /// Width of the whole chart in millimetres.
    #[wasm_bindgen(getter, js_name = widthMm)]
    #[must_use]
    pub fn width_mm(&self) -> f64 {
        self.chart.layout.width_mm()
    }

    /// Height of the whole chart in millimetres.
    #[wasm_bindgen(getter, js_name = heightMm)]
    #[must_use]
    pub fn height_mm(&self) -> f64 {
        self.chart.layout.height_mm()
    }

    /// Width of the whole chart in device pixels.
    #[wasm_bindgen(getter, js_name = widthPx)]
    #[must_use]
    pub fn width_px(&self) -> f64 {
        self.chart.layout.width_px() as f64
    }

    /// Height of the whole chart in device pixels.
    #[wasm_bindgen(getter, js_name = heightPx)]
    #[must_use]
    pub fn height_px(&self) -> f64 {
        self.chart.layout.height_px() as f64
    }

    /// The palette as RGB triples, darkest first.
    #[must_use]
    pub fn palette(&self) -> Vec<u8> {
        self.chart.palette.concat()
    }

    /// The palette index of every tile, row by row from the top.
    #[must_use]
    pub fn labels(&self) -> Vec<u32> {
        self.chart.labels.clone()
    }

    /// Number of tiles of each palette colour.
    #[wasm_bindgen(js_name = tileCounts)]
    #[must_use]
    pub fn tile_counts(&self) -> Vec<u32> {
        self.chart.tile_counts().into_iter().map(|n| u32::try_from(n).unwrap_or(u32::MAX)).collect()
    }

    /// The chart as a file, with grid lines in `grid_colour` (`0xRRGGBB`), or with the
    /// tiles packed edge to edge.
    ///
    /// # Errors
    ///
    /// When the chart is too large for the format.
    #[wasm_bindgen(js_name = chartFile)]
    pub fn chart_file(&self, format: Format, grid_colour: u32, with_lines: bool) -> Result<Vec<u8>, JsError> {
        let format = match format {
            Format::Png => ChartFormat::Png,
            Format::Jpeg => ChartFormat::Jpeg,
            Format::Pdf => ChartFormat::Pdf,
            Format::__Invalid => return Err(JsError::new("Unknown chart format; use png, jpeg or pdf.")),
        };
        encode_chart(&self.chart, format, rgb(grid_colour), with_lines).map_err(|e| error(&e))
    }

    /// The file name of each colour's stencil, in palette order.
    #[wasm_bindgen(js_name = stencilNames)]
    #[must_use]
    pub fn stencil_names(&self) -> Vec<String> {
        let count = self.chart.palette.len();
        (0..).zip(&self.chart.palette).map(|(index, &colour)| stencil_filename(index, count, colour)).collect()
    }

    /// One colour's stencil as binary STL.
    ///
    /// # Errors
    ///
    /// When the grid has no lines, the thickness is out of range or too thin for the margin's
    /// mark, or there is no such colour.
    pub fn stencil(&self, index: u32, thickness_mm: f64) -> Result<Vec<u8>, JsError> {
        if let Some(settings) = &self.margin {
            let colour = self.chart.palette.get(index as usize);
            let others: Vec<Rgb> = self.chart.palette.iter().copied().filter(|other| Some(other) != colour).collect();
            let plates = tile_plates(&self.chart, settings, &others).map_err(|e| error(&e))?;
            let plate = plates.first().ok_or_else(|| JsError::new("There is no such stencil."))?;
            return plate.stl(thickness_mm).map_err(|e| error(&e));
        }
        Ok(stencil_file(&self.chart, index, thickness_mm).map_err(|e| error(&e))?.1)
    }

    /// The stencil of every colour not in `skip` (`0xRRGGBB` each), as STL files in one
    /// zip.
    ///
    /// # Errors
    ///
    /// When the grid has no lines, the thickness is out of range or too thin for the margin's
    /// mark, or every colour is skipped.
    #[wasm_bindgen(js_name = stencilsZip)]
    pub fn stencils_zip(&self, thickness_mm: f64, skip: &[u32]) -> Result<Vec<u8>, JsError> {
        let skip: Vec<Rgb> = skip.iter().map(|&c| rgb(c)).collect();
        let plates = self.margin.as_ref().map(|settings| tile_plates(&self.chart, settings, &skip)).transpose();
        let files = match plates.map_err(|e| error(&e))? {
            Some(plates) if !plates.is_empty() => plate_files(&plates, thickness_mm),
            _ => stencil_files(&self.chart, thickness_mm, &skip),
        };
        zip(&files.map_err(|e| error(&e))?).map_err(|e| error(&e))
    }

    /// What a margin makes of the stencils, as JSON, when they have one: their size with any
    /// key, how they fit the bed, any frame, and each colour's mark.
    ///
    /// # Errors
    ///
    /// When the grid has no lines or the stencils would be too large to work with.
    #[wasm_bindgen(js_name = marginReport)]
    pub fn margin_report(&self, bed_width_mm: f64, bed_depth_mm: f64) -> Result<Option<String>, JsError> {
        let Some(settings) = &self.margin else { return Ok(None) };
        let bed = (bed_width_mm, bed_depth_mm);
        let plates = tile_plates(&self.chart, settings, &[]).map_err(|e| error(&e))?;
        let Some(first) = plates.first() else { return Ok(None) };
        let (width_mm, height_mm) = first.size_mm();
        let mut report = json!({
            "width_mm": width_mm,
            "height_mm": height_mm,
            "bed_fit": fit((width_mm, height_mm), bed),
            "marks": plates.iter().map(Plate::mark).collect::<Vec<_>>(),
        });
        if let Some(frame) = registration_frame(&plates) {
            report["frame"] = json!(frame.report(bed, settings.thickness_mm));
        }
        Ok(Some(report.to_string()))
    }

    /// The frame, which is the same whatever is cut out of the stencils, and their thickness.
    fn frame(&self) -> Result<(Frame, f64), JsError> {
        let settings = self.margin.as_ref().ok_or_else(|| JsError::new("These stencils have no margin."))?;
        let others = self.chart.palette.get(1..).unwrap_or_default();
        let plates = tile_plates(&self.chart, settings, others).map_err(|e| error(&e))?;
        let frame = registration_frame(&plates).ok_or_else(|| JsError::new("This set has no registration frame."))?;
        Ok((frame, settings.thickness_mm))
    }

    /// Just the reusable registration frame as binary STL.
    ///
    /// # Errors
    ///
    /// When there is no frame or it cannot be meshed.
    #[wasm_bindgen(js_name = frameStl)]
    pub fn frame_stl(&self) -> Result<Vec<u8>, JsError> {
        let (frame, thickness_mm) = self.frame()?;
        frame.stl(thickness_mm).map_err(|e| error(&e))
    }

    /// Just the clip that holds film over the frame, as binary STL.
    ///
    /// # Errors
    ///
    /// When there is no clip.
    #[wasm_bindgen(js_name = clipStl)]
    pub fn clip_stl(&self) -> Result<Vec<u8>, JsError> {
        self.frame()?.0.clip().ok_or_else(|| JsError::new("This set has no film clip."))?.stl().map_err(|e| error(&e))
    }
}
