//! Project files: everything needed to make the same stencils again, in one JSON file.
//!
//! The artwork is embedded, with any fonts it needs that Stencilator does not bundle, next
//! to the settings of both modes and the paint choices, which name paints by colour. A
//! file needs `stencilator`, the format version, and `source`. Other settings can be left
//! out and take the engine's defaults. A drawing or typed text defaults to free-form mode
//! at its own size; a picture to tile mode, and to 200 mm wide in free-form mode. A drawing
//! that is pixel art can use tile mode too. Use the
//! extension `.stencilator` to open the file in the web app.
//! Flat bridges need format 2 and a registration frame needs format 3. Raised
//! connectors, support edits, custom dimensions for disabled supports, paint order
//! and finishing need format 4. Shaped roofs and per-connector dimensions need
//! format 5. Bed sizing, chamfered feet and normal roof thickness need format 6;
//! continuous bevels and flush shoulders need format 7; custom frame dimensions need format 8.
//! Lightest-first coats and coat marks need format 9: a project of an earlier format that
//! says nothing of them keeps darkest-first coats and plain margins, as it was made.
//! Spread supports need format 10, fill plates format 11, film round the frame or colour
//! names in marks format 12, raised connectors fitted to their room format 13, and a margin
//! round tile stencils format 14.
//! Projects save in the earliest format that describes their settings.
//!
//! ```json
//! {
//!   "stencilator": 1,
//!   "mode": "freeform",
//!   "source": { "kind": "text", "text": "Hello", "font_mm": 30, "colour": "#1d2f5c" },
//!   "fonts": [{ "name": "NotoSans-Bold.ttf" }],
//!   "freeform": { "size": "natural", "cell_mm": 0.1 }
//! }
//! ```

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::artwork::{ArtworkSettings, Size};
use crate::chart::{ChartSettings, Sizing};
use crate::colour::Rgb;
use crate::drawing::parse_svg;
use crate::geometry::{UM_PER_MM, mm, um};
use crate::grid::{PixelGrid, read_grid};
use crate::plate::{
    CoatOrder, FRAME_CLEARANCE_MM, FinishSettings, MARGIN_MM, Mark, PlateSettings, RaisedSettings, SupportEdit,
    check_tile_plates,
};
use crate::quantise::ColourMode;
use crate::registration::{DEFAULT_RIM_MM, FRAME_RIM_MM, Film, frame_allowance_um};
use crate::source::{Image, decode};
use crate::{Error, VERSION};

/// The newest format this engine reads and writes.
pub const FORMAT: u32 = TILE_MARGIN_FORMAT;

/// The format still understood by versions without flat bridges.
const BASE_FORMAT: u32 = 1;
const BRIDGES_FORMAT: u32 = 2;
const REGISTRATION_FORMAT: u32 = 3;
const SHAPING_FORMAT: u32 = 4;
const CONNECTOR_FORMAT: u32 = 5;
const BED_SIZING_FORMAT: u32 = 6;
const SMOOTH_JOINS_FORMAT: u32 = 7;
const FRAME_DIMENSIONS_FORMAT: u32 = 8;
const COAT_FORMAT: u32 = 9;
const SPREAD_FORMAT: u32 = 10;
const FILL_FORMAT: u32 = 11;
const FILM_FORMAT: u32 = 12;
const ROOM_FORMAT: u32 = 13;
const TILE_MARGIN_FORMAT: u32 = 14;
/// The raised connector clearance a project before [`SPREAD_FORMAT`] took when it gave none.
const EARLIER_CLEARANCE_MM: f64 = 4.0;
/// The raised connector width and thickness a project before [`ROOM_FORMAT`] took when it gave none.
const EARLIER_WIDTH_MM: f64 = 1.2;
const EARLIER_BEAM_MM: f64 = 1.0;

/// The extension of project files, without the dot.
pub const EXTENSION: &str = "stencilator";

/// The font every shell builds in, for text when a project names no other and for any
/// letter another font lacks. Projects name it without embedding it.
pub const BUILT_IN_FONT: &str = "NotoSans-Bold.ttf";

/// The stencil font every shell builds in: its letters have bridges drawn in, so their
/// middles stay in the plate.
pub const STENCIL_FONT: &str = "AllertaStencil-Regular.ttf";

/// The fonts every shell builds in, by file name, [`BUILT_IN_FONT`] first.
pub const BUILT_IN_FONTS: [&str; 2] = [BUILT_IN_FONT, STENCIL_FONT];

/// The size of typed text, in millimetres, unless chosen otherwise.
pub const TEXT_MM: f64 = 30.0;

/// A project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// The format's version.
    #[serde(default = "format")]
    pub stencilator: u32,
    /// The version of Stencilator that wrote the file, for information.
    #[serde(default)]
    pub written_by: String,
    /// Which kind of stencils the project makes.
    #[serde(default)]
    pub mode: Mode,
    /// The artwork.
    pub source: Source,
    /// Fonts for text, the first standing in for any the artwork names but lacks.
    #[serde(default)]
    pub fonts: Vec<Font>,
    /// How colours become paints, in both modes.
    #[serde(default)]
    pub colours: Colours,
    /// Tile mode.
    #[serde(default)]
    pub tiles: Tiles,
    /// Free-form mode.
    #[serde(default)]
    pub freeform: Freeform,
    /// Plates and the choices made about paints, in both modes.
    #[serde(default)]
    pub stencils: Stencils,
}

fn format() -> u32 {
    BASE_FORMAT
}

/// What tile mode lays its grid over, from [`Project::tile_picture`]. Build its chart with
/// [`crate::chart::build_chart_on`] and `grid`.
#[derive(Debug, Clone, PartialEq)]
pub struct TilePicture {
    /// The picture, or a drawing's pixel art at one pixel per square.
    pub image: Image,
    /// The cells one tile per pixel lays tiles on: a picture's own pixels, counting pixel
    /// art that was enlarged at the size it was drawn (see [`read_grid`]), or a drawing's
    /// squares exactly as drawn.
    pub grid: PixelGrid,
}

/// Which kind of stencils a project makes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// A grid of square tiles.
    #[default]
    Tiles,
    /// Outlines that follow the artwork.
    Freeform,
}

/// The artwork.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// A PNG, JPEG or WebP picture.
    Picture {
        /// Its file name.
        #[serde(default)]
        name: String,
        /// The file itself, in base64.
        #[serde(with = "bytes")]
        data: Vec<u8>,
    },
    /// An SVG drawing.
    Svg {
        /// Its file name.
        #[serde(default)]
        name: String,
        /// The file itself, in base64.
        #[serde(with = "bytes")]
        data: Vec<u8>,
    },
    /// Typed text in one colour, set in the first font.
    Text {
        /// The text; lines are separated by line breaks.
        text: String,
        /// The size of the font in millimetres.
        font_mm: f64,
        /// The colour of the letters.
        colour: Colour,
    },
}

impl Source {
    /// Typed text at the usual size, in black.
    pub fn text(text: impl Into<String>) -> Source {
        Source::Text { text: text.into(), font_mm: TEXT_MM, colour: Colour([0, 0, 0]) }
    }
}

/// A font.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Font {
    /// Its file name. Without `data`, the font Stencilator bundles under this name.
    pub name: String,
    /// The font file itself, in base64, when it is not one Stencilator bundles.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "optional_bytes")]
    pub data: Option<Vec<u8>>,
}

/// A colour, written `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema), schemars(with = "String"))]
pub struct Colour(pub Rgb);

impl Serialize for Colour {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let [r, g, b] = self.0;
        serializer.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}"))
    }
}

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.is_ascii());
        let byte = |i: usize| digits.and_then(|d| u8::from_str_radix(&d[i..i + 2], 16).ok());
        match (byte(0), byte(2), byte(4)) {
            (Some(r), Some(g), Some(b)) => Ok(Colour([r, g, b])),
            _ => Err(D::Error::custom(format!("{text:?} is not a colour written #rrggbb"))),
        }
    }
}

/// How colours become paints.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct Colours {
    /// Colour, greyscale or black and white.
    pub mode: Palette,
    /// Most paints.
    pub count: usize,
    /// The colour of the canvas, which transparent parts take.
    pub background: Colour,
    /// Seed for the colour clustering.
    pub seed: u64,
}

impl Default for Colours {
    fn default() -> Self {
        let engine = ChartSettings::default();
        Colours {
            mode: engine.mode.into(),
            count: engine.n_colours,
            background: Colour(engine.background),
            seed: engine.seed,
        }
    }
}

/// How colours are reduced, as the file names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Palette {
    /// Colours.
    Colour,
    /// Shades of grey.
    Greyscale,
    /// Black and white.
    BlackWhite,
}

impl From<ColourMode> for Palette {
    fn from(mode: ColourMode) -> Self {
        match mode {
            ColourMode::Colour => Palette::Colour,
            ColourMode::Greyscale => Palette::Greyscale,
            ColourMode::BlackWhite => Palette::BlackWhite,
        }
    }
}

impl From<Palette> for ColourMode {
    fn from(palette: Palette) -> Self {
        match palette {
            Palette::Colour => ColourMode::Colour,
            Palette::Greyscale => ColourMode::Greyscale,
            Palette::BlackWhite => ColourMode::BlackWhite,
        }
    }
}

/// Tile mode's settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct Tiles {
    /// Whether the tiles fill the canvas or follow the picture's pixels.
    pub sizing: TileSizing,
    /// Width and height of the canvas in millimetres.
    pub canvas_mm: [f64; 2],
    /// Side of a tile in millimetres.
    pub tile_mm: f64,
    /// Width of a grid line in millimetres.
    pub line_mm: f64,
    /// Resolution of the chart in dots per inch.
    pub dpi: u32,
    /// Colour of the grid lines on the chart.
    pub grid_colour: Colour,
    /// A solid margin round each stencil's grid; none when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<TileMargin>,
}

/// A solid margin round tile stencils, which can carry a key for a frame and a mark. The
/// frame's settings mean the same as in free-form mode.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct TileMargin {
    /// Width of the margin on every side in millimetres.
    pub width_mm: f64,
    /// Clearance in millimetres between the stencils and a keyed frame; no frame when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_clearance_mm: Option<f64>,
    /// Width of the frame's rim in millimetres; 5 when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_rim_mm: Option<f64>,
    /// How far the frame rises above the stencils in millimetres; level when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_extra_height_mm: Option<f64>,
    /// Where film that covers the work around the frame goes, which cuts grooves for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_film: Option<Film>,
    /// Gap in millimetres from the film clip's tongue to each wall of its groove; -0.05 when
    /// omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_clip_clearance_mm: Option<f64>,
    /// What is debossed into the margin: `none`, `number` for the number in the file name, or
    /// `ral` for the nearest RAL Classic code. Tile stencils have no `coat` to mark.
    pub mark: Mark,
    /// Whether the mark adds the colour's name where it fits.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mark_name: bool,
}

impl Default for TileMargin {
    fn default() -> Self {
        TileMargin {
            width_mm: PlateSettings::default().margin_mm,
            registration_clearance_mm: None,
            registration_rim_mm: None,
            registration_extra_height_mm: None,
            registration_film: None,
            registration_clip_clearance_mm: None,
            mark: Mark::Number,
            mark_name: false,
        }
    }
}

impl Default for Tiles {
    fn default() -> Self {
        Tiles::from(&ChartSettings::default())
    }
}

impl From<&ChartSettings> for Tiles {
    fn from(settings: &ChartSettings) -> Self {
        Tiles {
            sizing: settings.sizing.into(),
            canvas_mm: [settings.canvas_mm.0, settings.canvas_mm.1],
            tile_mm: settings.tile_mm,
            line_mm: settings.line_mm,
            dpi: settings.dpi,
            grid_colour: Colour([0, 0, 0]),
            margin: None,
        }
    }
}

/// How the number of tiles is decided, as the file names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum TileSizing {
    /// As many tiles as fit the canvas.
    Canvas,
    /// One tile per pixel.
    Pixels,
    /// One tile per artwork pixel, sized to fit the project's bed.
    Bed,
}

impl From<Sizing> for TileSizing {
    fn from(sizing: Sizing) -> Self {
        match sizing {
            Sizing::Canvas => TileSizing::Canvas,
            Sizing::Pixels => TileSizing::Pixels,
            Sizing::Bed => TileSizing::Bed,
        }
    }
}

impl From<TileSizing> for Sizing {
    fn from(sizing: TileSizing) -> Self {
        match sizing {
            TileSizing::Canvas => Sizing::Canvas,
            TileSizing::Pixels => Sizing::Pixels,
            TileSizing::Bed => Sizing::Bed,
        }
    }
}

/// Free-form mode's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct Freeform {
    /// How large the artwork is made.
    pub size: ArtworkSize,
    /// Side of a cell in millimetres.
    pub cell_mm: f64,
    /// Patches smaller than this, in square millimetres, take the paints around them.
    pub min_patch_mm2: f64,
    /// Solid border around the artwork, in millimetres.
    pub margin_mm: f64,
    /// Narrowest plate material not reported, in millimetres.
    pub min_web_mm: f64,
    /// Narrowest opening not reported, in millimetres.
    pub min_opening_mm: f64,
    /// Width of flat bridges in millimetres, when requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge_width_mm: Option<f64>,
    /// Gap at each edge of the registration frame in millimetres, when requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_clearance_mm: Option<f64>,
    /// Width of the rim around the keyed plate, in millimetres (default 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_rim_mm: Option<f64>,
    /// Height above the plain plate, in millimetres (default 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_extra_height_mm: Option<f64>,
    /// Helps with masking film or foil that covers the work around the frame. `under` cuts
    /// one groove round the rim: lay the film on the frame, cut it along the groove, then
    /// put it on the work with the frame on top (rim at least 6.7 mm, 8 holds more film
    /// down; frame at least 1.2 mm high, extra height included). `clip` cuts two and adds a
    /// clip: lay the film over the frame, press it into the outer groove with the clip, then
    /// trim it along the inner one (rim at least 10.2 mm, frame at least 2.4 mm high).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_film: Option<Film>,
    /// Gap from the film clip's tongue to each wall of its groove, in millimetres, before
    /// any film (-0.2 to 0.3, default -0.05). Lower is tighter; it changes only the clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_clip_clearance_mm: Option<f64>,
    /// Trial raised connectors, when requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raised_connectors: Option<RaisedSettings>,
    /// Adds a fill plate after each plate with flat bridges, solid except for windows over
    /// the strips those bridges cover: how far, in millimetres, each window reaches beyond
    /// its bridge (0.1 to 3, default 1). Kept while bridges are raised or off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_overlap_mm: Option<f64>,
    /// A custom flat bridge width to use the next time flat bridges are enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inactive_bridge_width_mm: Option<f64>,
    /// Custom raised connector dimensions to use the next time they are enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inactive_raised_connectors: Option<RaisedSettings>,
    /// Manual changes to the supports suggested for a paint.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub support_edits: Vec<SupportEdit>,
    /// Coat order by source paint, before the paints left out, which follow `coat_order`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paint_order: Vec<Colour>,
    /// The order of the coats `paint_order` leaves out: lightest first unless a project
    /// saved before format 9 says nothing, when it is darkest first, as it was made.
    #[serde(skip_serializing_if = "is_lightest")]
    pub coat_order: CoatOrder,
    /// Spread placement of suggested supports: on unless a project saved before format 10
    /// says nothing, when it keeps the original placement.
    #[serde(skip_serializing_if = "is_true")]
    pub spread_supports: bool,
    /// Optional chamfer, overlap, marks and paint matches.
    #[serde(skip_serializing_if = "FinishSettings::is_plain")]
    pub finish: FinishSettings,
}

impl Default for Freeform {
    fn default() -> Self {
        let (artwork, plates) = (ArtworkSettings::default(), PlateSettings::default());
        Freeform {
            size: artwork.size.into(),
            cell_mm: artwork.cell_mm,
            min_patch_mm2: artwork.min_patch_mm2,
            margin_mm: plates.margin_mm,
            min_web_mm: plates.min_web_mm,
            min_opening_mm: plates.min_opening_mm,
            bridge_width_mm: plates.bridge_width_mm,
            registration_clearance_mm: plates.registration_clearance_mm,
            registration_rim_mm: plates.registration_rim_mm,
            registration_extra_height_mm: plates.registration_extra_height_mm,
            registration_film: plates.registration_film,
            registration_clip_clearance_mm: plates.registration_clip_clearance_mm,
            raised_connectors: plates.raised_connectors,
            fill_overlap_mm: plates.fill_overlap_mm,
            inactive_bridge_width_mm: None,
            inactive_raised_connectors: None,
            support_edits: plates.support_edits,
            paint_order: Vec::new(),
            coat_order: plates.coat_order,
            spread_supports: plates.spread_supports,
            finish: plates.finish,
        }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes fields by reference")]
fn is_lightest(order: &CoatOrder) -> bool {
    *order == CoatOrder::Lightest
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes fields by reference")]
fn is_true(value: &bool) -> bool {
    *value
}

/// How large free-form artwork is made, as the file names it: `"natural"`,
/// `"bed"`, `{"width_mm": 200}`, `{"height_mm": 120}` or `{"within_mm": [200, 120]}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ArtworkSize {
    /// The artwork's own size.
    Natural,
    /// This wide.
    WidthMm(f64),
    /// This tall.
    HeightMm(f64),
    /// As large as fits this box.
    WithinMm([f64; 2]),
    /// As large as fits the bed, including the plate's margin and any keyed frame.
    Bed,
}

impl From<Size> for ArtworkSize {
    fn from(size: Size) -> Self {
        match size {
            Size::Natural => ArtworkSize::Natural,
            Size::Width(w) => ArtworkSize::WidthMm(w),
            Size::Height(h) => ArtworkSize::HeightMm(h),
            Size::Within(w, h) => ArtworkSize::WithinMm([w, h]),
        }
    }
}

/// Plates and the choices made about paints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct Stencils {
    /// Thickness of the plates in millimetres.
    pub thickness_mm: f64,
    /// Width and depth of the print bed in millimetres; larger plates are reported.
    pub bed_mm: [f64; 2],
    /// Pairs of paints, applied in order: the first becomes the second.
    pub merges: Vec<[Colour; 2]>,
    /// Paints that get no stencil.
    pub skipped: Vec<Colour>,
    /// Whether a paint of the canvas colour gets a stencil. It rarely needs one.
    pub stencil_canvas_colour: bool,
}

impl Default for Stencils {
    fn default() -> Self {
        let plates = PlateSettings::default();
        Stencils {
            thickness_mm: plates.thickness_mm,
            bed_mm: [plates.bed_mm.0, plates.bed_mm.1],
            merges: Vec::new(),
            skipped: Vec::new(),
            stencil_canvas_colour: false,
        }
    }
}

/// Everything in a project but the artwork and its fonts: what a shell's controls change.
/// As in a project file, fields left out take their JSON defaults.
/// Raised connector options omitted from JSON retain legacy geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
pub struct Settings {
    /// Which kind of stencils the project makes.
    #[serde(default)]
    pub mode: Mode,
    /// How colours become paints, in both modes.
    #[serde(default)]
    pub colours: Colours,
    /// Tile mode.
    #[serde(default)]
    pub tiles: Tiles,
    /// Free-form mode.
    #[serde(default)]
    pub freeform: Freeform,
    /// Plates and the choices made about paints, in both modes.
    #[serde(default)]
    pub stencils: Stencils,
}

impl Project {
    /// A project of `source` with every setting at the engine's default.
    pub fn new(source: Source) -> Project {
        let mut project = Project {
            stencilator: BASE_FORMAT,
            written_by: VERSION.to_owned(),
            mode: Mode::default(),
            source,
            fonts: Vec::new(),
            colours: Colours::default(),
            tiles: Tiles::default(),
            freeform: Freeform::default(),
            stencils: Stencils::default(),
        };
        if project.is_drawn() {
            project.mode = Mode::Freeform;
            project.freeform.size = ArtworkSize::Natural;
        }
        project
    }

    /// Whether the source is a drawing or text, which has a size of its own.
    fn is_drawn(&self) -> bool {
        matches!(self.source, Source::Svg { .. } | Source::Text { .. })
    }

    /// The picture tile mode lays its grid over: the project's picture, or its drawing as
    /// pixel art, one pixel per square (see [`crate::drawing::Drawing::pixel_art`]).
    /// `fonts` are the project's fonts, as [`Project::font_data`] gives them, so that text
    /// in a drawing is found rather than left out.
    ///
    /// # Errors
    ///
    /// [`Error::Image`] when the picture cannot be read, the drawing is not pixel art, or
    /// the source is typed text.
    pub fn tile_picture(&self, fonts: &[&[u8]]) -> Result<TilePicture, Error> {
        match &self.source {
            Source::Picture { data, .. } => {
                let image = decode(data)?;
                Ok(TilePicture { grid: read_grid(&image), image })
            }
            Source::Svg { data, .. } => {
                let image = parse_svg(data, fonts)?.pixel_art()?;
                Ok(TilePicture { grid: PixelGrid::each_pixel(image.width, image.height), image })
            }
            Source::Text { .. } => {
                Err(Error::Image("Tile mode takes pictures and pixel-art drawings, not typed text.".to_owned()))
            }
        }
    }

    /// Tile mode's settings for the engine.
    pub fn chart_settings(&self) -> ChartSettings {
        let t = &self.tiles;
        ChartSettings {
            sizing: t.sizing.into(),
            canvas_mm: match t.sizing {
                TileSizing::Bed => self.stencils.bed_mm.into(),
                _ => t.canvas_mm.into(),
            },
            surround_mm: t.margin.map_or((0.0, 0.0), |margin| {
                let (x, y) = surround_um(margin.width_mm, margin.registration_clearance_mm, margin.registration_rim_mm);
                (mm(x), mm(y))
            }),
            tile_mm: t.tile_mm,
            line_mm: t.line_mm,
            dpi: t.dpi,
            mode: self.colours.mode.into(),
            n_colours: self.colours.count,
            background: self.colours.background.0,
            seed: self.colours.seed,
        }
    }

    /// Takes tile mode's settings, and the colour settings both modes share.
    pub fn set_chart_settings(&mut self, settings: &ChartSettings) {
        let canvas = self.tiles.canvas_mm;
        self.tiles = Tiles { grid_colour: self.tiles.grid_colour, margin: self.tiles.margin, ..Tiles::from(settings) };
        if settings.sizing == Sizing::Bed {
            self.stencils.bed_mm = settings.canvas_mm.into();
            self.tiles.canvas_mm = canvas;
        }
        self.colours = Colours {
            mode: settings.mode.into(),
            count: settings.n_colours,
            background: Colour(settings.background),
            seed: settings.seed,
        };
    }

    /// Free-form mode's artwork settings for the engine.
    pub fn artwork_settings(&self) -> ArtworkSettings {
        let f = &self.freeform;
        ArtworkSettings {
            size: match f.size {
                ArtworkSize::Natural => Size::Natural,
                ArtworkSize::WidthMm(w) => Size::Width(w),
                ArtworkSize::HeightMm(h) => Size::Height(h),
                ArtworkSize::WithinMm([w, h]) => Size::Within(w, h),
                ArtworkSize::Bed => self.artwork_bed_size(),
            },
            cell_mm: f.cell_mm,
            mode: self.colours.mode.into(),
            n_colours: self.colours.count,
            background: self.colours.background.0,
            min_patch_mm2: f.min_patch_mm2,
            seed: self.colours.seed,
        }
    }

    fn artwork_bed_size(&self) -> Size {
        let f = &self.freeform;
        let (x, y) = surround_um(f.margin_mm, f.registration_clearance_mm, f.registration_rim_mm);
        // Snap the available artwork area down to complete cells before grid() rounds
        // its result. This also keeps an exact bed fit after exporting in micrometres.
        let cell = f64::from(um(f.cell_mm).max(1));
        let extent = |bed: f64, surround| {
            // Keep exact micrometre values even if multiplying by 1000 introduces a rounding error.
            let nearest = (bed * UM_PER_MM).round_ties_even();
            let bed_um = if nearest / UM_PER_MM > bed { nearest - 1.0 } else { nearest };
            ((bed_um - f64::from(surround)) / cell).floor() * cell / UM_PER_MM
        };
        Size::Within(extent(self.stencils.bed_mm[0], x), extent(self.stencils.bed_mm[1], y))
    }

    /// Takes free-form mode's artwork settings, and the colour settings both modes share.
    pub fn set_artwork_settings(&mut self, settings: &ArtworkSettings) {
        self.freeform.size = settings.size.into();
        self.freeform.cell_mm = settings.cell_mm;
        self.freeform.min_patch_mm2 = settings.min_patch_mm2;
        self.colours = Colours {
            mode: settings.mode.into(),
            count: settings.n_colours,
            background: Colour(settings.background),
            seed: settings.seed,
        };
    }

    /// The settings of tile stencils with a margin for the engine (see
    /// [`crate::plate::tile_plates`]), or none for plain stencils.
    pub fn tile_plate_settings(&self) -> Option<PlateSettings> {
        self.tiles.margin.map(|margin| PlateSettings {
            thickness_mm: self.stencils.thickness_mm,
            margin_mm: margin.width_mm,
            bed_mm: self.stencils.bed_mm.into(),
            registration_clearance_mm: margin.registration_clearance_mm,
            registration_rim_mm: margin.registration_rim_mm,
            registration_extra_height_mm: margin.registration_extra_height_mm,
            registration_film: margin.registration_film,
            registration_clip_clearance_mm: margin.registration_clip_clearance_mm,
            finish: FinishSettings { mark: margin.mark, mark_name: margin.mark_name, ..FinishSettings::BARE },
            ..PlateSettings::default()
        })
    }

    /// Free-form mode's plate settings for the engine.
    pub fn plate_settings(&self) -> PlateSettings {
        let f = &self.freeform;
        PlateSettings {
            thickness_mm: self.stencils.thickness_mm,
            margin_mm: f.margin_mm,
            min_web_mm: f.min_web_mm,
            min_opening_mm: f.min_opening_mm,
            bed_mm: (self.stencils.bed_mm[0], self.stencils.bed_mm[1]),
            bridge_width_mm: f.bridge_width_mm,
            registration_clearance_mm: f.registration_clearance_mm,
            registration_rim_mm: f.registration_rim_mm,
            registration_extra_height_mm: f.registration_extra_height_mm,
            registration_film: f.registration_film,
            registration_clip_clearance_mm: f.registration_clip_clearance_mm,
            raised_connectors: f.raised_connectors,
            fill_overlap_mm: f.fill_overlap_mm,
            support_edits: f.support_edits.clone(),
            paint_order: f.paint_order.iter().map(|colour| colour.0).collect(),
            coat_order: f.coat_order,
            spread_supports: f.spread_supports,
            finish: f.finish,
        }
    }

    /// Takes free-form mode's plate settings, and the thickness and bed both modes share.
    pub fn set_plate_settings(&mut self, settings: &PlateSettings) {
        self.stencils.thickness_mm = settings.thickness_mm;
        self.stencils.bed_mm = [settings.bed_mm.0, settings.bed_mm.1];
        self.freeform.margin_mm = settings.margin_mm;
        self.freeform.min_web_mm = settings.min_web_mm;
        self.freeform.min_opening_mm = settings.min_opening_mm;
        self.freeform.bridge_width_mm = settings.bridge_width_mm;
        self.freeform.registration_clearance_mm = settings.registration_clearance_mm;
        self.freeform.registration_rim_mm = settings.registration_rim_mm;
        self.freeform.registration_extra_height_mm = settings.registration_extra_height_mm;
        self.freeform.registration_film = settings.registration_film;
        self.freeform.registration_clip_clearance_mm = settings.registration_clip_clearance_mm;
        self.freeform.raised_connectors = settings.raised_connectors;
        self.freeform.fill_overlap_mm = settings.fill_overlap_mm;
        self.freeform.support_edits.clone_from(&settings.support_edits);
        self.freeform.paint_order = settings.paint_order.iter().copied().map(Colour).collect();
        self.freeform.coat_order = settings.coat_order;
        self.freeform.spread_supports = settings.spread_supports;
        self.freeform.finish = settings.finish;
    }

    /// The merges, as the engine takes them.
    pub fn merges(&self) -> Vec<(Rgb, Rgb)> {
        self.stencils.merges.iter().map(|[from, to]| (from.0, to.0)).collect()
    }

    /// The paints ticked off, as the engine takes them.
    pub fn skipped(&self) -> Vec<Rgb> {
        self.stencils.skipped.iter().map(|c| c.0).collect()
    }

    /// The paints that get no stencil: those ticked off, and the canvas colour unless
    /// [`Stencils::stencil_canvas_colour`] says it gets one.
    pub fn stencil_skip(&self) -> Vec<Rgb> {
        let mut skip = self.skipped();
        let canvas = self.colours.background.0;
        if !self.stencils.stencil_canvas_colour && !skip.contains(&canvas) {
            skip.push(canvas);
        }
        skip
    }

    /// The settings, apart from the artwork and its fonts.
    pub fn settings(&self) -> Settings {
        Settings {
            mode: self.mode,
            colours: self.colours,
            tiles: self.tiles,
            freeform: self.freeform.clone(),
            stencils: self.stencils.clone(),
        }
    }

    fn set_settings(&mut self, settings: Settings) {
        let Settings { mode, colours, tiles, freeform, stencils } = settings;
        (self.mode, self.colours, self.tiles, self.freeform, self.stencils) =
            (mode, colours, tiles, freeform, stencils);
    }

    /// The settings as JSON, in the form [`Project::set_settings_json`] takes.
    pub fn settings_json(&self) -> Vec<u8> {
        serde_json::to_vec(&self.settings()).unwrap_or_default()
    }

    /// Takes settings given as JSON, in the form of a project file without the source and
    /// the fonts. Fields left out take the engine's defaults, as when a project is read.
    ///
    /// # Errors
    ///
    /// [`Error::Project`] when the JSON cannot be read, or the error of the first setting
    /// out of range; the project is then left as it was.
    pub fn set_settings_json(&mut self, json: &[u8]) -> Result<(), Error> {
        let damaged = |e: serde_json::Error| Error::Project(format!("The settings could not be read: {e}."));
        let value: serde_json::Value = serde_json::from_slice(json).map_err(damaged)?;
        let given = Given::of(&value);
        let settings: Settings = serde_json::from_value(value).map_err(damaged)?;
        let previous = self.settings();
        self.set_settings(settings);
        self.drawn_defaults(given);
        self.check().inspect_err(|_| self.set_settings(previous))
    }

    /// A drawing or text is cut in free-form mode at its own size unless the JSON the
    /// settings came from says otherwise.
    fn drawn_defaults(&mut self, given: Given) {
        if self.is_drawn() {
            if !given.mode {
                self.mode = Mode::Freeform;
            }
            if !given.size {
                self.freeform.size = ArtworkSize::Natural;
            }
        }
    }

    /// Checks the settings of both modes. The plate's thickness only needs to
    /// accommodate raised connectors and finishing when cutting free-form.
    ///
    /// # Errors
    ///
    /// The first settings error.
    pub fn check(&self) -> Result<(), Error> {
        self.chart_settings().check()?;
        let plates = self.plate_settings();
        if self.mode == Mode::Freeform {
            plates.check()?;
        } else {
            plates.check_values()?;
        }
        if let Some(margin) = self.tile_plate_settings() {
            if self.mode == Mode::Tiles {
                check_tile_plates(&margin)?;
            } else {
                margin.check_values()?;
            }
        }
        let artwork = self.artwork_settings();
        if self.freeform.size == ArtworkSize::Bed {
            let Size::Within(w, h) = artwork.size else { unreachable!() };
            if w < 1.0 || h < 1.0 {
                return Err(Error::Settings(
                    "There is no room for artwork inside the margins and frame. Try a smaller margin or rim, remove the frame or use a larger bed.".to_owned(),
                ));
            }
        }
        artwork.check()
    }

    /// The font files the artwork is set in, in order: each font the project names, from
    /// its own data or from `built_in`, the shell's [`BUILT_IN_FONTS`] by name, and last
    /// [`BUILT_IN_FONT`], which sets text when the project names no font and gives any
    /// letter the others lack.
    ///
    /// # Errors
    ///
    /// [`Error::Project`] when the project names a font it does not embed and that is not
    /// built in, or `built_in` lacks [`BUILT_IN_FONT`].
    pub fn font_data<'a>(&'a self, built_in: &[(&str, &'a [u8])]) -> Result<Vec<&'a [u8]>, Error> {
        let find = |name: &str| built_in.iter().find(|(n, _)| *n == name).map(|&(_, data)| data);
        let mut fonts = self
            .fonts
            .iter()
            .map(|font| match &font.data {
                Some(data) => Ok(data.as_slice()),
                None => find(&font.name).ok_or_else(|| {
                    Error::Project(format!(
                        "The project uses the font {}, which it does not include and which is not built in.",
                        font.name
                    ))
                }),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !self.fonts.iter().any(|font| font.data.is_none() && font.name == BUILT_IN_FONT) {
            fonts.push(find(BUILT_IN_FONT).ok_or_else(|| Error::Project("The built-in font is missing.".to_owned()))?);
        }
        Ok(fonts)
    }

    /// The project as a file: indented JSON, stamped with the oldest format that supports
    /// its settings and this version of Stencilator. A drawing or text that names no font
    /// names the built-in one. The same project always gives the same bytes.
    pub fn to_json(&self) -> Vec<u8> {
        let (stencilator, _) = self.required_format();
        let mut stamped = Project { stencilator, written_by: VERSION.to_owned(), ..self.clone() };
        if stamped.is_drawn() && stamped.fonts.is_empty() {
            stamped.fonts.push(Font { name: BUILT_IN_FONT.to_owned(), data: None });
        }
        let mut out = serde_json::to_vec_pretty(&stamped).unwrap_or_default();
        out.push(b'\n');
        out
    }

    fn required_format(&self) -> (u32, &'static str) {
        let freeform = &self.freeform;
        let raised = [freeform.raised_connectors, freeform.inactive_raised_connectors];
        if self.tiles.margin.is_some() {
            (TILE_MARGIN_FORMAT, "a margin round tile stencils")
        } else if raised.into_iter().flatten().any(|r| r.fit_to_room) {
            (ROOM_FORMAT, "raised connectors fitted to their room")
        } else if freeform.registration_film.is_some()
            || freeform.registration_clip_clearance_mm.is_some()
            || freeform.finish.mark_name
        {
            (FILM_FORMAT, "film round the frame or colour names in marks")
        } else if freeform.fill_overlap_mm.is_some() {
            (FILL_FORMAT, "fill plates")
        } else if freeform.spread_supports {
            (SPREAD_FORMAT, "spread supports")
        } else if freeform.coat_order == CoatOrder::Lightest || freeform.finish.mark == Mark::Coat {
            (COAT_FORMAT, "lightest-first coats or coat marks")
        } else if freeform.registration_rim_mm.is_some() || freeform.registration_extra_height_mm.is_some() {
            (FRAME_DIMENSIONS_FORMAT, "adjustable registration frame dimensions")
        } else if raised.into_iter().flatten().any(|r| r.smooth_joins) {
            (SMOOTH_JOINS_FORMAT, "smooth raised connector joins")
        } else if self.tiles.sizing == TileSizing::Bed
            || freeform.size == ArtworkSize::Bed
            || raised.into_iter().flatten().any(|r| r.chamfer_feet || r.normal_roof)
        {
            (BED_SIZING_FORMAT, "bed sizing, chamfered connector feet or normal roof thickness")
        } else if raised.into_iter().flatten().any(|raised| !raised.roof.is_flat())
            || freeform.support_edits.iter().any(|edit| edit.raised.is_some())
        {
            (CONNECTOR_FORMAT, "shaped connector roofs or per-connector dimensions")
        } else if freeform.raised_connectors.is_some()
            || freeform.inactive_bridge_width_mm.is_some()
            || freeform.inactive_raised_connectors.is_some()
            || !freeform.support_edits.is_empty()
            || !freeform.paint_order.is_empty()
            || !freeform.finish.is_bare()
        {
            (SHAPING_FORMAT, "raised connectors, saved support settings, paint order or finishing")
        } else if freeform.registration_clearance_mm.is_some() {
            (REGISTRATION_FORMAT, "a registration frame")
        } else if self.freeform.bridge_width_mm.is_some() {
            (BRIDGES_FORMAT, "flat bridges")
        } else {
            (BASE_FORMAT, "")
        }
    }
}

/// What a margin, and a frame if there is one, add to the width and height of the artwork.
fn surround_um(margin_mm: f64, clearance_mm: Option<f64>, rim_mm: Option<f64>) -> (i32, i32) {
    // This can be asked before validation. Only convert usable dimensions; the plate
    // settings still report any invalid value.
    let rim = rim_mm.filter(|width| FRAME_RIM_MM.contains(width)).unwrap_or(DEFAULT_RIM_MM);
    let (x, y) = clearance_mm
        .filter(|gap| FRAME_CLEARANCE_MM.contains(gap))
        .map_or((0, 0), |gap| frame_allowance_um(um(gap), um(rim)));
    let margins = 2 * um(if MARGIN_MM.contains(&margin_mm) { margin_mm } else { 0.0 });
    (x + margins, y + margins)
}

/// Which settings whose defaults depend on the source a project or its settings give.
#[derive(Clone, Copy)]
struct Given {
    mode: bool,
    size: bool,
}

impl Given {
    fn of(value: &serde_json::Value) -> Given {
        Given { mode: value.get("mode").is_some(), size: value.pointer("/freeform/size").is_some() }
    }
}

/// Reads a project file and checks its settings.
///
/// # Errors
///
/// [`Error::Project`] when it is not a project, comes from a newer version of
/// Stencilator, or cannot be read; otherwise the error of the first setting out of range.
pub fn read_project(bytes: &[u8]) -> Result<Project, Error> {
    let damaged = |e: serde_json::Error| Error::Project(format!("The project could not be read: {e}."));
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(damaged)?;
    match value.get("stencilator").and_then(serde_json::Value::as_u64) {
        Some(format) if (1..=u64::from(FORMAT)).contains(&format) => {}
        Some(format) if format > u64::from(FORMAT) => {
            return Err(Error::Project(format!(
                "This project was saved by a newer version of Stencilator (format {format}); this one \
                 opens up to format {FORMAT}. Update Stencilator to open it."
            )));
        }
        _ => return Err(Error::Project("This is not a Stencilator project.".to_owned())),
    }
    let given = Given::of(&value);
    let (order_given, mark_given) =
        (value.pointer("/freeform/coat_order").is_some(), value.pointer("/freeform/finish/mark").is_some());
    let spread_given = value.pointer("/freeform/spread_supports").is_some();
    let raised_given = ["raised_connectors", "inactive_raised_connectors"].map(|kind| {
        ["clearance_mm", "width_mm", "beam_mm"]
            .map(|field| value.pointer(&format!("/freeform/{kind}/{field}")).is_some())
    });
    let mut project: Project = serde_json::from_value(value).map_err(damaged)?;
    if project.stencilator < SPREAD_FORMAT && !spread_given {
        // Made before spread supports: its suggestions, and the edits made to them, stay put.
        project.freeform.spread_supports = false;
    }
    let raised = [&mut project.freeform.raised_connectors, &mut project.freeform.inactive_raised_connectors];
    for (settings, [clearance, width, beam]) in raised.into_iter().zip(raised_given) {
        // What an older file leaves out keeps the size it was made with.
        let Some(settings) = settings.as_mut() else { continue };
        if project.stencilator < SPREAD_FORMAT && !clearance {
            settings.clearance_mm = EARLIER_CLEARANCE_MM;
        }
        if project.stencilator < ROOM_FORMAT && !width {
            settings.width_mm = EARLIER_WIDTH_MM;
        }
        if project.stencilator < ROOM_FORMAT && !beam {
            settings.beam_mm = EARLIER_BEAM_MM;
        }
    }
    if project.stencilator < COAT_FORMAT {
        // Made before lightest-first coats and coat marks: what it leaves out stays as it was.
        if !order_given {
            project.freeform.coat_order = CoatOrder::Darkest;
        }
        if !mark_given {
            project.freeform.finish.mark = Mark::None;
        }
    }
    let (format, feature) = project.required_format();
    if project.stencilator < format {
        return Err(Error::Project(format!("A project with {feature} needs format {format}.")));
    }
    project.drawn_defaults(given);
    project.check()?;
    Ok(project)
}

mod bytes {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    use super::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(|_| serde::de::Error::custom("an embedded file is damaged"))
    }
}

mod optional_bytes {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    use super::{Deserialize, Deserializer, Serializer};

    #[allow(clippy::ref_option, reason = "serde passes the field by reference")]
    pub(super) fn serialize<S: Serializer>(bytes: &Option<Vec<u8>>, serializer: S) -> Result<S::Ok, S::Error> {
        match bytes {
            Some(bytes) => serializer.serialize_str(&STANDARD.encode(bytes)),
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<u8>>, D::Error> {
        let text = Option::<String>::deserialize(deserializer)?;
        text.map(|t| STANDARD.decode(t).map_err(|_| serde::de::Error::custom("an embedded font is damaged")))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_source() -> Source {
        Source::Text { text: "Hi".to_owned(), font_mm: 20.0, colour: Colour([0, 0, 0]) }
    }

    #[test]
    fn a_short_project_takes_the_defaults() {
        let project = read_project(
            br##"{"stencilator": 1, "source": {"kind": "text", "text": "Hi", "font_mm": 20, "colour": "#000000"}}"##,
        )
        .unwrap();
        assert_eq!(project.source, text_source());
        // Text is cut free-form at its own size.
        assert_eq!(project.mode, Mode::Freeform);
        assert_eq!(project.chart_settings(), ChartSettings::default());
        assert_eq!(project.artwork_settings(), ArtworkSettings { size: Size::Natural, ..ArtworkSettings::default() });
        // Made before format 9, it keeps darkest-first coats, a bare margin and the
        // original support placement.
        let made_before_coats = PlateSettings {
            coat_order: CoatOrder::Darkest,
            finish: FinishSettings::BARE,
            spread_supports: false,
            ..PlateSettings::default()
        };
        assert_eq!(project.plate_settings(), made_before_coats);
        assert_eq!(project.tiles.grid_colour, Colour([0, 0, 0]));
        assert!(project.merges().is_empty() && project.skipped().is_empty() && !project.stencils.stencil_canvas_colour);
        let mut new = Project { written_by: String::new(), ..Project::new(text_source()) };
        new.set_plate_settings(&made_before_coats);
        assert_eq!(project, new);
        // Saved again, it says so and keeps its format.
        let saved = project.to_json();
        assert_eq!(read_project(&saved).unwrap().stencilator, 1);
        assert_eq!(read_project(&saved).unwrap().plate_settings(), made_before_coats);
        // From format 9 on, what a project leaves out is lightest first, with coat marks,
        // and from format 10 its supports are spread.
        let short = |format: u32| {
            let text = format!(
                r##"{{"stencilator": {format}, "source": {{"kind": "text", "text": "Hi", "font_mm": 20, "colour": "#000000"}}}}"##
            );
            read_project(text.as_bytes()).unwrap().plate_settings()
        };
        assert_eq!(short(9), PlateSettings { spread_supports: false, ..PlateSettings::default() });
        assert_eq!(short(10), PlateSettings::default());
        assert_eq!(short(10).coat_order, CoatOrder::Lightest);
        assert_eq!(short(10).finish.mark, Mark::Coat);
        assert!(short(10).spread_supports);
        assert_eq!(read_project(&Project::new(text_source()).to_json()).unwrap().stencilator, 10);
        // The canvas colour gets no stencil unless asked for.
        assert_eq!(project.stencil_skip(), [[255, 255, 255]]);
        let mut cut = project.clone();
        cut.stencils.stencil_canvas_colour = true;
        assert_eq!(cut.stencil_skip(), Vec::<[u8; 3]>::new());
        // A picture is a tile project, 200 mm wide in free-form mode, unless it says otherwise.
        let picture = read_project(br#"{"stencilator": 1, "source": {"kind": "picture", "data": ""}}"#).unwrap();
        assert_eq!((picture.mode, picture.artwork_settings()), (Mode::Tiles, ArtworkSettings::default()));
        let said = br#"{"stencilator": 1, "mode": "tiles", "freeform": {"size": {"width_mm": 50}},
            "source": {"kind": "svg", "data": ""}}"#;
        let said = read_project(said).unwrap();
        assert_eq!((said.mode, said.artwork_settings().size), (Mode::Tiles, Size::Width(50.0)));
    }

    #[test]
    fn settings_go_in_and_come_back() {
        let mut project = Project::new(Source::Picture { name: "fox.png".to_owned(), data: vec![1, 2, 3, 254, 255] });
        let chart = ChartSettings { sizing: Sizing::Pixels, tile_mm: 7.5, n_colours: 5, ..ChartSettings::default() };
        let artwork = ArtworkSettings {
            size: Size::Within(120.0, 80.5),
            cell_mm: 0.15,
            mode: ColourMode::Greyscale,
            n_colours: 7,
            background: [10, 20, 30],
            min_patch_mm2: 2.5,
            seed: 9,
        };
        let plates =
            PlateSettings { thickness_mm: 1.6, margin_mm: 6.0, bed_mm: (220.0, 250.0), ..PlateSettings::default() };
        project.set_chart_settings(&chart);
        project.set_artwork_settings(&artwork);
        project.set_plate_settings(&plates);
        project.mode = Mode::Freeform;
        project.fonts = vec![
            Font { name: "NotoSans-Bold.ttf".to_owned(), data: None },
            Font { name: "Mine.otf".to_owned(), data: Some(vec![0, 1, 0, 0]) },
        ];
        project.stencils.merges = vec![[Colour([1, 2, 3]), Colour([4, 5, 6])]];
        project.stencils.skipped = vec![Colour([255, 255, 255])];
        assert_eq!(project.artwork_settings(), artwork);
        assert_eq!(project.plate_settings(), plates);
        // The colours are shared, so tile mode now has the free-form ones.
        assert_eq!(
            project.chart_settings(),
            ChartSettings { mode: ColourMode::Greyscale, n_colours: 7, background: [10, 20, 30], seed: 9, ..chart }
        );
        assert_eq!(project.merges(), [([1, 2, 3], [4, 5, 6])]);

        let file = project.to_json();
        assert_eq!(file, project.to_json(), "the same bytes every time");
        let text = String::from_utf8(file.clone()).unwrap();
        assert!(text.contains(r#""data": "AQID/v8=""#), "{text}");
        assert!(text.contains(r#""within_mm": ["#), "{text}");
        assert!(text.contains(r#""mode": "greyscale""#), "{text}");
        // Spread supports are the default, which needs format 10.
        assert_eq!(read_project(&file).unwrap(), Project { stencilator: 10, ..project });
    }

    #[test]
    fn bed_chart_settings_update_the_bed_not_the_inactive_canvas() {
        let mut project = Project::new(Source::Picture { name: "fox.png".to_owned(), data: vec![1, 2, 3] });
        let canvas = project.tiles.canvas_mm;
        let chart = ChartSettings { sizing: Sizing::Bed, canvas_mm: (220.0, 180.0), ..project.chart_settings() };
        project.set_chart_settings(&chart);
        assert_eq!(project.chart_settings(), chart);
        let saved = read_project(&project.to_json()).unwrap();
        assert_eq!(saved.chart_settings(), chart);
        assert_eq!(saved.tiles.canvas_mm, canvas);
    }

    #[test]
    fn settings_travel_as_json_without_the_artwork() {
        let mut project = Project::new(Source::Picture { name: "fox.png".to_owned(), data: vec![1, 2, 3] });
        let json = br##"{"mode": "freeform", "colours": {"count": 4, "background": "#102030"},
            "freeform": {"size": {"height_mm": 80}, "cell_mm": 0.2},
            "stencils": {"merges": [["#9c3d17", "#e8772e"]], "stencil_canvas_colour": true}}"##;
        project.set_settings_json(json).unwrap();
        assert_eq!(project.mode, Mode::Freeform);
        assert_eq!(project.artwork_settings().size, Size::Height(80.0));
        assert_eq!((project.colours.count, project.colours.background), (4, Colour([16, 32, 48])));
        assert_eq!(project.tiles, Tiles::default());
        assert_eq!(project.stencil_skip(), Vec::<Rgb>::new());
        assert_eq!(project.source, Source::Picture { name: "fox.png".to_owned(), data: vec![1, 2, 3] });

        // What comes out goes back in unchanged, and holds no artwork.
        let out = project.settings_json();
        assert!(!String::from_utf8(out.clone()).unwrap().contains("source"));
        let mut again = Project::new(Source::Picture { name: "fox.png".to_owned(), data: vec![1, 2, 3] });
        again.set_settings_json(&out).unwrap();
        assert_eq!(again, Project { written_by: project.written_by.clone(), ..project.clone() });

        // A setting out of range changes nothing.
        let before = project.clone();
        let error = project.set_settings_json(br#"{"freeform": {"cell_mm": 3}}"#).unwrap_err();
        assert_eq!(error.to_string(), "The cell size must be between 0.05 and 0.5 mm.");
        assert_eq!(project, before);
        let error = project.set_settings_json(br#"{"mode": "zigzag"}"#).unwrap_err().to_string();
        assert!(error.starts_with("The settings could not be read: unknown variant"), "{error}");

        // Text is cut in free-form mode at its own size unless the settings say otherwise.
        let mut text = Project::new(Source::text("Hi"));
        text.set_settings_json(b"{}").unwrap();
        assert_eq!((text.mode, text.freeform.size), (Mode::Freeform, ArtworkSize::Natural));
        text.set_settings_json(br#"{"mode": "tiles", "freeform": {"size": {"width_mm": 50}}}"#).unwrap();
        assert_eq!((text.mode, text.freeform.size), (Mode::Tiles, ArtworkSize::WidthMm(50.0)));
    }

    #[test]
    fn fonts_come_from_the_project_or_are_built_in() {
        let (noto, stencil): (&[u8], &[u8]) = (b"noto", b"stencil");
        let built_in = [(BUILT_IN_FONT, noto), (STENCIL_FONT, stencil)];
        let mut project = Project::new(Source::text("Hi"));
        assert_eq!(project.source, Source::Text { text: "Hi".to_owned(), font_mm: TEXT_MM, colour: Colour([0, 0, 0]) });
        assert_eq!(project.font_data(&built_in).unwrap(), [noto]);
        // Saved, the project names the font it was cut in.
        let saved = read_project(&project.to_json()).unwrap();
        assert_eq!(saved.fonts, [Font { name: BUILT_IN_FONT.to_owned(), data: None }]);
        assert_eq!(saved.font_data(&built_in).unwrap(), [noto]);

        // The stencil font, then the default for the letters it lacks.
        project.fonts = vec![Font { name: STENCIL_FONT.to_owned(), data: None }];
        assert_eq!(project.font_data(&built_in).unwrap(), [stencil, noto]);
        project.fonts = vec![
            Font { name: "Mine.otf".to_owned(), data: Some(b"mine".to_vec()) },
            Font { name: BUILT_IN_FONT.to_owned(), data: None },
        ];
        assert_eq!(project.font_data(&built_in).unwrap(), [b"mine".as_slice(), noto]);
        project.fonts.push(Font { name: "Elsewhere.ttf".to_owned(), data: None });
        assert_eq!(
            project.font_data(&built_in).unwrap_err().to_string(),
            "The project uses the font Elsewhere.ttf, which it does not include and which is not built in."
        );
        assert!(Project::new(Source::text("Hi")).font_data(&[]).is_err());
        // A picture needs no font, and names none.
        let picture = Project::new(Source::Picture { name: String::new(), data: Vec::new() });
        assert_eq!(read_project(&picture.to_json()).unwrap().fonts, []);
    }

    #[test]
    fn mistakes_are_explained() {
        let message = |text: &str| read_project(text.as_bytes()).unwrap_err().to_string();
        assert!(message("not json").starts_with("The project could not be read: expected"));
        assert_eq!(message(r#"{"source": {}}"#), "This is not a Stencilator project.");
        assert_eq!(
            message(r#"{"stencilator": 15}"#),
            "This project was saved by a newer version of Stencilator (format 15); this one opens up to format 14. \
             Update Stencilator to open it."
        );
        let text = |colour: &str| {
            format!(
                r#"{{"stencilator": 1, "source": {{"kind": "text", "text": "A", "font_mm": 9, "colour": "{colour}"}}}}"#
            )
        };
        assert!(
            message(&text("#12345")).contains(r##""#12345" is not a colour written #rrggbb"##),
            "{}",
            message(&text("#12345"))
        );
        assert!(message(&text("#12345g")).contains("is not a colour"));
        let picture = r#"{"stencilator": 1, "source": {"kind": "picture", "data": "@@@"}}"#;
        assert!(message(picture).contains("an embedded file is damaged"), "{}", message(picture));
        let tiny = r#"{"stencilator": 1, "source": {"kind": "svg", "data": ""}, "tiles": {"tile_mm": 0}}"#;
        assert_eq!(message(tiny), "The tile size must be between 0.1 and 1000 mm.");
        let frame = r#"{"stencilator": 2, "source": {"kind": "svg", "data": ""},
            "freeform": {"registration_clearance_mm": 0.3}}"#;
        assert_eq!(message(frame), "A project with a registration frame needs format 3.");
    }

    #[test]
    fn finishing_support_edits_and_order_round_trip_in_format_four() {
        use crate::plate::{Mark, SupportKind};

        let mut project = Project::new(text_source());
        // As made before format 9: the formats before it describe these.
        let mut settings = PlateSettings {
            coat_order: CoatOrder::Darkest,
            finish: FinishSettings::BARE,
            spread_supports: false,
            ..project.plate_settings()
        };
        for (format, change) in [(1, None), (2, Some(1.2))] {
            settings.bridge_width_mm = change;
            project.set_plate_settings(&settings);
            assert_eq!(read_project(&project.to_json()).unwrap().stencilator, format);
        }
        settings.registration_clearance_mm = Some(0.35);
        project.set_plate_settings(&settings);
        assert_eq!(read_project(&project.to_json()).unwrap().stencilator, 3);

        settings.bridge_width_mm = None;
        settings.raised_connectors = Some(RaisedSettings {
            width_mm: 1.61,
            chamfer_feet: false,
            normal_roof: false,
            smooth_joins: false,
            ..RaisedSettings::EARLIER
        });
        settings.support_edits = vec![
            SupportEdit {
                paint: Colour([0; 3]),
                kind: SupportKind::Raised,
                original: Some([[1000, 2000], [3000, 4000]]),
                ends: None,
                raised: None,
            },
            SupportEdit {
                paint: Colour([0; 3]),
                kind: SupportKind::Raised,
                original: None,
                ends: Some([[50, 42], [90, 90]]),
                raised: None,
            },
        ];
        settings.paint_order = vec![[8, 9, 10], [0; 3]];
        settings.finish =
            FinishSettings { chamfer_mm: 0.4, overlap_mm: 0.2, mark: Mark::Ral, match_ral: true, mark_name: false };
        project.set_plate_settings(&settings);
        let bytes = project.to_json();
        let loaded = read_project(&bytes).unwrap();
        assert_eq!(loaded.stencilator, 4);
        assert_eq!(loaded.plate_settings(), settings);
        assert_eq!(loaded.to_json(), bytes);

        let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        older["stencilator"] = 3.into();
        assert!(
            read_project(&serde_json::to_vec(&older).unwrap()).unwrap_err().to_string().ends_with("needs format 4.")
        );

        let mut shaped = loaded;
        shaped.freeform.support_edits[1].raised = Some(crate::plate::RaisedOverrides {
            width_mm: Some(1.4),
            roof: Some(crate::plate::RoofProfile::Teardrop),
            ..crate::plate::RaisedOverrides::default()
        });
        let bytes = shaped.to_json();
        let loaded = read_project(&bytes).unwrap();
        assert_eq!(loaded.stencilator, 5);
        assert_eq!(loaded.plate_settings(), shaped.plate_settings());
        assert_eq!(loaded.to_json(), bytes);

        // Either lightest-first coats or a coat mark needs format 9, which then states
        // the other when it is as made before.
        for (order, mark) in [(CoatOrder::Lightest, Mark::Ral), (CoatOrder::Darkest, Mark::Coat)] {
            let mut coated = loaded.clone();
            coated.freeform.coat_order = order;
            coated.freeform.finish.mark = mark;
            let bytes = coated.to_json();
            let opened = read_project(&bytes).unwrap();
            assert_eq!(opened.stencilator, 9);
            assert_eq!(opened.plate_settings(), coated.plate_settings());
            assert_eq!(opened.to_json(), bytes);
            // Labelled older, the order it leaves out is darkest first; a coat mark is refused.
            let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            older["stencilator"] = 8.into();
            let older = read_project(&serde_json::to_vec(&older).unwrap());
            if mark == Mark::Coat {
                let refused = older.unwrap_err().to_string();
                assert_eq!(refused, "A project with lightest-first coats or coat marks needs format 9.");
            } else {
                assert_eq!(older.unwrap().freeform.coat_order, CoatOrder::Darkest);
            }
        }

        // Spread supports need format 10; labelled older, they are refused.
        let mut spread = loaded;
        spread.freeform.spread_supports = true;
        let bytes = spread.to_json();
        assert_eq!(read_project(&bytes).unwrap().stencilator, 10);
        assert!(!String::from_utf8(bytes.clone()).unwrap().contains("spread_supports"));
        let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        older["stencilator"] = 9.into();
        older["freeform"]["spread_supports"] = true.into();
        let refused = read_project(&serde_json::to_vec(&older).unwrap()).unwrap_err().to_string();
        assert_eq!(refused, "A project with spread supports needs format 10.");
    }

    #[test]
    fn fill_plates_need_format_eleven_and_wait_for_flat_bridges() {
        let mut filled = Project::new(Source::text("Hi"));
        filled.freeform.fill_overlap_mm = Some(1.5);
        filled.freeform.raised_connectors = Some(RaisedSettings::EARLIER);
        let bytes = filled.to_json();
        let opened = read_project(&bytes).unwrap();
        assert_eq!((opened.stencilator, opened.plate_settings().fill_overlap_mm), (11, Some(1.5)));
        assert_eq!(opened.to_json(), bytes);
        let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        older["stencilator"] = 10.into();
        let refused = read_project(&serde_json::to_vec(&older).unwrap()).unwrap_err().to_string();
        assert_eq!(refused, "A project with fill plates needs format 11.");
        let mut wide: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        wide["freeform"]["fill_overlap_mm"] = 4.into();
        let refused = read_project(&serde_json::to_vec(&wide).unwrap()).unwrap_err().to_string();
        assert_eq!(refused, "The fill plate overlap must be between 0.1 and 3 mm.");
    }

    #[test]
    fn film_and_colour_names_need_format_twelve() {
        let mut project = Project::new(Source::text("Hi"));
        assert_eq!(read_project(&project.to_json()).unwrap().stencilator, 10);
        let (mut named, mut clipped, mut looser) = (project.clone(), project.clone(), project.clone());
        named.freeform.finish.mark_name = true;
        clipped.freeform.registration_film = Some(Film::Clip);
        looser.freeform.registration_clip_clearance_mm = Some(0.1);
        for changed in [&named, &clipped, &looser] {
            let bytes = changed.to_json();
            let opened = read_project(&bytes).unwrap();
            assert_eq!((opened.stencilator, opened.plate_settings()), (12, changed.plate_settings()));
            assert_eq!(opened.to_json(), bytes);
            let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            older["stencilator"] = 11.into();
            let refused = read_project(&serde_json::to_vec(&older).unwrap()).unwrap_err().to_string();
            assert_eq!(refused, "A project with film round the frame or colour names in marks needs format 12.");
        }

        // The film waits while there is no frame, and then needs room on it.
        let refused = |project: &Project| read_project(&project.to_json()).unwrap_err().to_string();
        project = clipped;
        project.freeform.registration_clearance_mm = Some(0.3);
        assert!(refused(&project).contains("a rim at least 10.2 mm wide"), "{}", refused(&project));
        project.freeform.registration_rim_mm = Some(10.2);
        assert!(refused(&project).contains("raise it by another 1.2 mm"), "{}", refused(&project));
        project.freeform.registration_extra_height_mm = Some(1.2);
        assert!(read_project(&project.to_json()).is_ok());
        project.freeform.registration_clip_clearance_mm = Some(0.4);
        assert_eq!(refused(&project), "The film clip’s clearance must be between -0.2 and 0.3 mm.");
    }

    #[test]
    fn tile_thickness_only_has_to_fit_the_tile_settings() {
        let mut project = Project::new(Source::Picture { name: "fox.png".to_owned(), data: Vec::new() });
        project.freeform.raised_connectors = Some(RaisedSettings::default());
        project.stencils.thickness_mm = 5.0;
        let opened = read_project(&project.to_json()).unwrap();
        assert_eq!(opened.plate_settings(), project.plate_settings());
        project.mode = Mode::Freeform;
        assert!(project.check().unwrap_err().to_string().contains("connector clearance"));

        project.freeform.raised_connectors = None;
        project.freeform.finish.chamfer_mm = 0.4;
        project.stencils.thickness_mm = 0.3;
        assert!(project.check().unwrap_err().to_string().contains("work face"));
        project.mode = Mode::Tiles;
        assert!(read_project(&project.to_json()).is_ok());
    }

    #[test]
    fn new_roof_and_feet_flags_round_trip_without_upgrading_old_roofs() {
        let old = br##"{
            "stencilator": 5,
            "source": {"kind": "text", "text": "O", "font_mm": 30, "colour": "#000000"},
            "freeform": {"raised_connectors": {"roof": "teardrop", "beam_mm": 1.0}}
        }"##;
        let mut project = read_project(old).unwrap();
        let raised = project.freeform.raised_connectors.as_mut().unwrap();
        assert_eq!(raised.roof, crate::plate::RoofProfile::Teardrop);
        assert!(!raised.normal_roof && !raised.chamfer_feet && !raised.smooth_joins);
        assert!((raised.clearance_mm - 4.0).abs() < 1e-9, "an older project keeps the clearance it was made with");
        assert_eq!(read_project(&project.to_json()).unwrap().stencilator, 5);

        let raised = project.freeform.raised_connectors.as_mut().unwrap();
        raised.normal_roof = true;
        raised.chamfer_feet = true;
        let bytes = project.to_json();
        let reopened = read_project(&bytes).unwrap();
        assert_eq!(reopened.stencilator, 6);
        assert_eq!(reopened.plate_settings(), project.plate_settings());
        assert_eq!(reopened.to_json(), bytes);

        project.freeform.raised_connectors.as_mut().unwrap().smooth_joins = true;
        let bytes = project.to_json();
        let reopened = read_project(&bytes).unwrap();
        assert_eq!(reopened.stencilator, 7);
        assert_eq!(reopened.plate_settings(), project.plate_settings());
        assert_eq!(reopened.to_json(), bytes);
        let mut old_stamp: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        old_stamp["stencilator"] = 6.into();
        assert!(
            read_project(&serde_json::to_vec(&old_stamp).unwrap())
                .unwrap_err()
                .to_string()
                .ends_with("needs format 7.")
        );
    }

    #[test]
    fn connectors_fitted_to_their_room_need_format_thirteen() {
        let mut project = Project::new(Source::text("O"));
        project.freeform.raised_connectors = Some(RaisedSettings::default());
        let bytes = project.to_json();
        let opened = read_project(&bytes).unwrap();
        assert_eq!((opened.stencilator, opened.plate_settings()), (13, project.plate_settings()));
        assert_eq!(opened.to_json(), bytes);
        let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        older["stencilator"] = 12.into();
        let refused = read_project(&serde_json::to_vec(&older).unwrap()).unwrap_err().to_string();
        assert_eq!(refused, "A project with raised connectors fitted to their room needs format 13.");

        // What an older file leaves out is as it was then, active or not.
        for kind in ["raised_connectors", "inactive_raised_connectors"] {
            let settings = serde_json::json!({ "chamfer_feet": true, "normal_roof": true, "smooth_joins": true });
            older["freeform"] = serde_json::json!({ kind: settings });
            let opened = read_project(&serde_json::to_vec(&older).unwrap()).unwrap();
            let kept = opened.freeform.raised_connectors.or(opened.freeform.inactive_raised_connectors);
            assert_eq!(kept, Some(RaisedSettings::EARLIER));
        }
    }

    #[test]
    fn a_margin_round_tile_stencils_needs_format_fourteen_and_room_on_the_bed() {
        let mut project = Project::new(Source::Picture { name: String::new(), data: Vec::new() });
        project.tiles.sizing = TileSizing::Bed;
        assert_eq!((project.tile_plate_settings(), project.chart_settings().surround_mm), (None, (0.0, 0.0)));
        project.tiles.margin = Some(TileMargin { registration_clearance_mm: Some(0.3), ..TileMargin::default() });
        project.check().unwrap();
        // Margins of 10 mm, a rim of 5 mm and its clearance at both sides, and the key above.
        assert_eq!(project.chart_settings().surround_mm, (30.6, 33.6));
        let bytes = project.to_json();
        let opened = read_project(&bytes).unwrap();
        assert_eq!((opened.stencilator, opened.tiles), (14, project.tiles));
        let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        older["stencilator"] = 13.into();
        let refused = read_project(&serde_json::to_vec(&older).unwrap()).unwrap_err().to_string();
        assert_eq!(refused, "A project with a margin round tile stencils needs format 14.");

        // What the frame cannot hold is refused in tile mode, and waits while it is not used.
        let margin = project.tiles.margin.as_mut().unwrap();
        margin.registration_film = Some(Film::Clip);
        assert!(project.check().unwrap_err().to_string().contains("10.2 mm wide"));
        project.mode = Mode::Freeform;
        project.check().unwrap();
    }

    #[test]
    fn raised_connectors_without_a_clearance_stand_as_clear_as_their_format_made_them() {
        let project = |format: u32| {
            let bytes = format!(
                r##"{{"stencilator": {format},
                    "source": {{"kind": "text", "text": "O", "font_mm": 30, "colour": "#000000"}},
                    "freeform": {{"raised_connectors": {{"beam_mm": 1.0}},
                                  "inactive_raised_connectors": {{"clearance_mm": 6.0}}}}}}"##
            );
            let opened = read_project(bytes.as_bytes()).unwrap().freeform;
            (opened.raised_connectors.unwrap().clearance_mm, opened.inactive_raised_connectors.unwrap().clearance_mm)
        };
        assert_eq!(project(9), (4.0, 6.0));
        assert_eq!(project(10), (5.0, 6.0));
    }

    #[test]
    fn a_pixel_art_drawing_makes_the_tiles_its_picture_makes() {
        use crate::chart::{build_chart, build_chart_on};

        let fonts = [include_bytes!("../../../fonts/NotoSans-Bold.ttf").as_slice()];
        let svg = include_bytes!("../../../fixtures/pixel-art/fox.svg").to_vec();
        let png = include_bytes!("../../../fixtures/pixel-art/fox.png").to_vec();
        let settings = ChartSettings { sizing: Sizing::Pixels, ..ChartSettings::default() };
        let chart = |source| {
            let picture = Project::new(source).tile_picture(&fonts).unwrap();
            build_chart_on(&picture.image, &picture.grid, &settings).unwrap()
        };
        let drawn = chart(Source::Svg { name: "fox.svg".to_owned(), data: svg });
        assert_eq!((drawn.layout.tiles_x, drawn.layout.tiles_y), (22, 22));
        assert_eq!(drawn, chart(Source::Picture { name: "fox.png".to_owned(), data: png }));
        assert_eq!(
            Project::new(Source::text("Hi")).tile_picture(&fonts).unwrap_err().to_string(),
            "Tile mode takes pictures and pixel-art drawings, not typed text."
        );

        // A drawing's squares are its tiles, even where neighbours share a colour; a
        // picture of the same pixels reads as one pixel drawn twice as large.
        let squares = br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2">
            <rect width="1" height="1" fill="#f00"/><rect x="1" width="1" height="1" fill="#f00"/>
            <rect y="1" width="1" height="1" fill="#f00"/><rect x="1" y="1" width="1" height="1" fill="#f00"/></svg>"##;
        let drawn = chart(Source::Svg { name: "squares.svg".to_owned(), data: squares.to_vec() });
        assert_eq!((drawn.layout.tiles_x, drawn.layout.tiles_y), (2, 2));
        let picture = Project::new(Source::Svg { name: "squares.svg".to_owned(), data: squares.to_vec() })
            .tile_picture(&fonts)
            .unwrap();
        assert_eq!(build_chart(&picture.image, &settings).unwrap().layout.tiles_x, 1);
    }

    #[test]
    fn bed_sizing_leaves_room_for_margins_and_the_entire_keyed_frame() {
        use crate::artwork::label_drawing;
        use crate::geometry::{BedFit, bed_fit, mm};
        use crate::plate::{build_plates, registration_frame};

        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
            <rect width="100" height="100" fill="#000"/></svg>"##;
        let mut project = Project::new(Source::Svg { name: "square.svg".to_owned(), data: svg.to_vec() });
        project.freeform.size = ArtworkSize::Bed;
        project.freeform.cell_mm = 0.25;
        project.freeform.margin_mm = 4.0;
        project.freeform.registration_clearance_mm = Some(0.35);
        project.stencils.bed_mm = [75.0, 55.25];
        project.freeform.coat_order = CoatOrder::Darkest;
        project.freeform.finish = FinishSettings::BARE;
        project.freeform.spread_supports = false;
        let opened = read_project(&project.to_json()).unwrap();
        assert_eq!(opened.stencilator, 6);
        let drawing = parse_svg(svg, &[]).unwrap();
        let artwork = label_drawing(&drawing, &opened.artwork_settings()).unwrap();
        let plates = build_plates(&artwork, &opened.plate_settings(), &[]).unwrap();
        let frame = registration_frame(&plates).unwrap();
        let size = (mm(frame.size_um.0), mm(frame.size_um.1));
        assert_eq!(bed_fit(size, opened.stencils.bed_mm.into()), BedFit::AsDrawn);
        assert!(size.1 > 55.0 && size.1 <= 55.25, "{size:?}");

        project.freeform.registration_rim_mm = Some(8.0);
        project.freeform.registration_extra_height_mm = Some(0.6);
        let bytes = project.to_json();
        let reopened = read_project(&bytes).unwrap();
        assert_eq!(reopened.stencilator, 8);
        assert_eq!(reopened.to_json(), bytes);
        let mut old_stamp: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        old_stamp["stencilator"] = 7.into();
        assert!(
            read_project(&serde_json::to_vec(&old_stamp).unwrap())
                .unwrap_err()
                .to_string()
                .ends_with("needs format 8.")
        );
        let smaller = label_drawing(&drawing, &reopened.artwork_settings()).unwrap();
        assert_eq!(artwork.width_mm() - smaller.width_mm(), 6.0);
        let plates = build_plates(&smaller, &reopened.plate_settings(), &[]).unwrap();
        assert_eq!(registration_frame(&plates).unwrap().size_um, frame.size_um);

        project.freeform.registration_rim_mm = Some(3.0);
        assert!(project.check().unwrap_err().to_string().contains("rim width"));
        project.freeform.registration_rim_mm = Some(8.0);
        project.freeform.registration_extra_height_mm = Some(3.1);
        assert!(project.check().unwrap_err().to_string().contains("extra height"));
        project.freeform.registration_extra_height_mm = Some(0.6);
        project.freeform.margin_mm = 30.0;
        assert!(project.check().unwrap_err().to_string().contains("no room for artwork"));
    }

    #[test]
    fn bed_sizing_keeps_complete_cells_at_decimal_limits_and_rejects_invalid_clearance() {
        let mut project = Project::new(Source::Svg { name: "square.svg".to_owned(), data: Vec::new() });
        project.freeform.size = ArtworkSize::Bed;
        project.freeform.margin_mm = 2.0;
        project.freeform.cell_mm = 0.1;
        project.freeform.registration_clearance_mm = Some(0.1);
        project.stencils.bed_mm = [50.0, 50.3];
        assert_eq!(project.artwork_settings().size, Size::Within(35.8, 33.1));
        project.stencils.bed_mm[1] = 50.2999;
        assert_eq!(project.artwork_settings().size, Size::Within(35.8, 33.0));

        project.freeform.registration_clearance_mm = Some(1e9);
        assert!(project.check().unwrap_err().to_string().contains("registration clearance"));
        assert_eq!(project.artwork_settings().size, Size::Within(46.0, 46.2));
    }

    #[test]
    fn the_fox_project_opens_saves_and_makes_plates() {
        use crate::artwork::label_picture;
        use crate::plate::build_plates;

        const FOX: &[u8] = include_bytes!("../../../fixtures/projects/fox.stencilator");
        let project = read_project(FOX).unwrap();
        assert_eq!((project.mode, project.written_by.as_str()), (Mode::Freeform, "0.0.0"));
        // Saved again, the file is the same but for the version that saved it, and it now
        // says what it took for the coat order and finishing it left out, in the same format.
        let saved = String::from_utf8(project.to_json()).unwrap();
        let golden = String::from_utf8(FOX.to_vec()).unwrap();
        let stated = r#""min_opening_mm": 0.5,
    "coat_order": "darkest",
    "spread_supports": false,
    "finish": {
      "chamfer_mm": 0.0,
      "overlap_mm": 0.0,
      "mark": "none",
      "match_ral": false
    }"#;
        let golden = golden
            .replace(r#""written_by": "0.0.0""#, &format!(r#""written_by": "{VERSION}""#))
            .replace(r#""min_opening_mm": 0.5"#, stated);
        assert_eq!(saved, golden);
        assert_eq!(
            read_project(saved.as_bytes()).unwrap(),
            Project { written_by: VERSION.to_owned(), ..project.clone() }
        );

        let Source::Picture { name, data } = &project.source else { panic!("the fox is a picture") };
        assert_eq!(name, "fox.png");
        let image = decode(data).unwrap();
        let map = label_picture(&image, &project.artwork_settings()).unwrap().merged(&project.merges());
        let plates = build_plates(&map, &project.plate_settings(), &project.skipped()).unwrap();
        let names: Vec<String> = plates.iter().map(crate::plate::Plate::file_name).collect();
        assert_eq!(names, ["plate-01-2b2320.stl", "plate-02-e8772e.stl"]);
    }
}
