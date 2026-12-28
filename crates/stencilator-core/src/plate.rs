//! Free-form plates: one per paint, each the artwork's rectangle with a margin around it,
//! less the openings where that paint goes. A plate with flat bridges can have a fill
//! plate, open only where its bridges cover the opening, sprayed straight after it.
//!
//! Every plate has the same outline, optionally keyed to fit a registration frame. The
//! openings are the paint's cells traced into smooth outlines ([`crate::trace`]). A plate
//! is meshed from its cross-sections. Flat bridges or raised connectors can hold parts
//! cut off from the rim. Any pieces still loose stay in the mesh, and [`check_plate`] reports them with
//! everything else that may not print or paint well.
//!
//! Plate coordinates are in micrometres from the plate's bottom-left corner, y up, with
//! the artwork the right way up seen from above.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize, Serializer};

mod bridge_edits;
mod fill;
mod finishing;
mod necks;
mod preview;
mod supports;
mod tiles;
pub use bridge_edits::{BridgeChange, BridgeRefusal, BridgeScope, RaisedDimensions, apply_bridge_changes};
pub use finishing::{FinishSettings, Mark, MarkReport};
pub use preview::{
    MeshPreviewOptions, PREVIEW_PX, PlatePreview, PreviewLayers, PreviewOptions, mesh_preview_png, plate_preview_png,
};
pub use supports::{
    Ends, MAX_SUPPORT_EDITS, RaisedOverrides, RaisedSettings, RoofProfile, SupportDrawing, SupportEdit, SupportIssue,
    SupportKind,
};
pub(crate) use tiles::check_tile_plates;
pub use tiles::tile_plates;

use crate::Error;
use crate::artwork::LabelMap;
use crate::chart::COLOURS;
use crate::colour::{Rgb, hex, lightness};
use crate::geometry::{
    BedFit, Corners, Point, Shape, Shapes, UM_PER_MM, area_mm2, bed_fit, bounds, difference, mm, offset, rectangle,
    svg_path, translate, um, union,
};
use crate::mesh::{Mesh, mesh_attached};
use crate::ral;
use crate::registration::{
    CLIP_CLEARANCE_MM, CLIP_FILE, CLIP_NAME, DEFAULT_CLIP_CLEARANCE_MM, DEFAULT_RIM_MM, FRAME_EXTRA_HEIGHT_MM,
    FRAME_FILE, FRAME_NAME, FRAME_RIM_MM, Film, Frame, Registration,
};
use crate::stencil::{RECOMMENDED_MIN_WEB_MM, check_lines, check_thickness, encode_stl};
use crate::threemf::{Object, write_3mf};
use crate::trace::{TraceSettings, trace_mask};

use finishing::{Finish, trap};
use supports::{Spec, Supports, Surface, check_edits};

/// Accepted margins around the artwork, in millimetres.
pub const MARGIN_MM: RangeInclusive<f64> = 2.0..=100.0;

/// Accepted narrowest webs and openings, in millimetres.
pub const FEATURE_MM: RangeInclusive<f64> = 0.1..=5.0;

/// Accepted print bed sides, in millimetres.
pub const BED_MM: RangeInclusive<f64> = 50.0..=2000.0;

/// Accepted flat bridge widths in millimetres.
pub const BRIDGE_MM: RangeInclusive<f64> = RECOMMENDED_MIN_WEB_MM..=5.0;

/// Accepted gaps between a keyed plate and the frame at each edge, in millimetres.
pub const FRAME_CLEARANCE_MM: RangeInclusive<f64> = 0.1..=0.6;

/// Accepted overlaps of a fill plate's windows beyond the bridges they fill, in millimetres.
pub const FILL_OVERLAP_MM: RangeInclusive<f64> = 0.1..=3.0;

/// The overlap of fill plate windows when nobody chooses another, in millimetres: more
/// than a keyed plate can shift in its frame, with room for the spray's soft edge.
pub const DEFAULT_FILL_OVERLAP_MM: f64 = 1.0;

/// Space between plates laid out in a 3MF file, in micrometres.
const LAYOUT_GAP_UM: i32 = 10_000;

/// Narrow parts thinner than twice this, in micrometres, are rounding left over from the
/// polygon engine, not features: printers cannot resolve them, and tracing makes nothing
/// that thin.
const SLIVER_UM: i32 = 10;

/// How plates are made and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateSettings {
    /// Thickness of the plates in millimetres.
    pub thickness_mm: f64,
    /// Solid border around the artwork, in millimetres.
    pub margin_mm: f64,
    /// Plate material narrower than this, in millimetres, is reported: it prints badly and
    /// breaks.
    pub min_web_mm: f64,
    /// Openings narrower than this, in millimetres, are reported: the printer may close
    /// them and little paint gets through.
    pub min_opening_mm: f64,
    /// Width and depth of the print bed in millimetres; larger plates are reported.
    pub bed_mm: (f64, f64),
    /// Width of flat bridges in millimetres, or `None` to leave the openings as traced.
    pub bridge_width_mm: Option<f64>,
    /// Trial raised connectors, with openings clear at the work face.
    pub raised_connectors: Option<RaisedSettings>,
    /// Fill plates for the plates with flat bridges, their windows reaching this far
    /// beyond each bridge in millimetres, or `None` for none. Without flat bridges there is
    /// nothing to fill, and the setting waits until there is.
    pub fill_overlap_mm: Option<f64>,
    /// Manual changes to the suggested supports.
    pub support_edits: Vec<SupportEdit>,
    /// Suggest supports spread round each island: a second support on another side,
    /// between neighbouring islands or through a small island, and raised feet set back
    /// from the openings. Off for the original placement, which older projects keep.
    pub spread_supports: bool,
    /// Gap at each edge between the plate and the frame, or `None` for plain plates.
    pub registration_clearance_mm: Option<f64>,
    /// Width of the registration rim, or `None` for the original width.
    pub registration_rim_mm: Option<f64>,
    /// Height added to the plate thickness, or `None` for a flush frame.
    pub registration_extra_height_mm: Option<f64>,
    /// Where film that covers the work around the frame goes, which cuts grooves into its
    /// rim, or `None` for a plain rim.
    pub registration_film: Option<Film>,
    /// Gap from the film clip's tongue to each wall of its groove, or `None` for the
    /// default. Used with [`Film::Clip`].
    pub registration_clip_clearance_mm: Option<f64>,
    /// The order in which coats go on. Paints left out follow in the [`CoatOrder`].
    pub paint_order: Vec<Rgb>,
    /// The order of the coats [`PlateSettings::paint_order`] leaves out.
    pub coat_order: CoatOrder,
    /// Spray-side chamfer, overlap and identifying marks.
    pub finish: FinishSettings,
}

impl Default for PlateSettings {
    fn default() -> Self {
        PlateSettings {
            thickness_mm: 1.2,
            margin_mm: 10.0,
            min_web_mm: RECOMMENDED_MIN_WEB_MM,
            min_opening_mm: 0.5,
            bed_mm: (256.0, 256.0),
            bridge_width_mm: None,
            raised_connectors: None,
            fill_overlap_mm: None,
            support_edits: Vec::new(),
            spread_supports: true,
            registration_clearance_mm: None,
            registration_rim_mm: None,
            registration_extra_height_mm: None,
            registration_film: None,
            registration_clip_clearance_mm: None,
            paint_order: Vec::new(),
            coat_order: CoatOrder::default(),
            finish: FinishSettings::default(),
        }
    }
}

/// The order of coats no one has placed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CoatOrder {
    /// Lightest first, by CIELAB lightness. A darker coat covers a lighter one well, so
    /// each later coat hides the edges of those before it, and paint overlap tucks the
    /// lighter paints under the darker ones.
    #[default]
    Lightest,
    /// Palette order, darkest first: what projects saved before lightest-first coats used.
    Darkest,
}

impl PlateSettings {
    /// Checks every setting against its accepted range.
    ///
    /// # Errors
    ///
    /// [`Error::Settings`] naming the first setting out of range, and the range, or
    /// [`Error::Stencil`] for the thickness, as in tile mode.
    pub fn check(&self) -> Result<(), Error> {
        self.check_values()?;
        let thickness = um(self.thickness_mm);
        if let Some(raised) = self.raised_connectors {
            raised.check_clearance(thickness)?;
        }
        if let (Some(_), Some(film)) = (self.registration_clearance_mm, self.registration_film) {
            let rim = self.registration_rim_mm.unwrap_or(DEFAULT_RIM_MM);
            film.check(um(rim), thickness + um(self.registration_extra_height_mm.unwrap_or_default()))?;
        }
        self.finish.check_depth(thickness)
    }

    /// Tile mode shares the thickness, but does not use free-form geometry.
    pub(crate) fn check_values(&self) -> Result<(), Error> {
        check_thickness(self.thickness_mm)?;
        let mm = |name: &str, value: f64, range: &RangeInclusive<f64>| {
            if range.contains(&value) {
                Ok(())
            } else {
                Err(Error::Settings(format!("{name} must be between {} and {} mm.", range.start(), range.end())))
            }
        };
        mm("The margin", self.margin_mm, &MARGIN_MM)?;
        mm("The narrowest web", self.min_web_mm, &FEATURE_MM)?;
        mm("The narrowest opening", self.min_opening_mm, &FEATURE_MM)?;
        mm("The bed width", self.bed_mm.0, &BED_MM)?;
        mm("The bed depth", self.bed_mm.1, &BED_MM)?;
        if let Some(width) = self.bridge_width_mm {
            mm("The flat bridge width", width, &BRIDGE_MM)?;
        }
        if let Some(overlap) = self.fill_overlap_mm {
            mm("The fill plate overlap", overlap, &FILL_OVERLAP_MM)?;
        }
        if let Some(raised) = self.raised_connectors {
            if self.bridge_width_mm.is_some() {
                return Err(Error::Settings(
                    "Choose either flat bridges or raised connectors for the plates.".to_owned(),
                ));
            }
            raised.check()?;
        }
        check_edits(&self.support_edits)?;
        if let Some(clearance) = self.registration_clearance_mm {
            mm("The registration clearance", clearance, &FRAME_CLEARANCE_MM)?;
        }
        if let Some(rim) = self.registration_rim_mm {
            mm("The frame rim width", rim, &FRAME_RIM_MM)?;
        }
        if let Some(extra) = self.registration_extra_height_mm {
            mm("The frame’s extra height", extra, &FRAME_EXTRA_HEIGHT_MM)?;
        }
        if let Some(clearance) = self.registration_clip_clearance_mm {
            mm("The film clip’s clearance", clearance, &CLIP_CLEARANCE_MM)?;
        }
        if self.paint_order.len() > *COLOURS.end() {
            return Err(Error::Settings("The paint order may list at most 256 colours.".to_owned()));
        }
        self.finish.check()
    }
}

/// One paint's plate, or the fill plate that follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    /// The paint's place in the label map's palette, from 0.
    pub paint: usize,
    /// The plate's place in the coat order, from 1: which to spray first.
    pub coat: usize,
    /// How many paints the palette has, which sets the width of the number in file names.
    pub paints: usize,
    /// The paint's colour.
    pub colour: Rgb,
    /// Width and height in micrometres.
    pub size_um: (i32, i32),
    /// Area of the paint's cells in square millimetres.
    pub paint_mm2: f64,
    /// Where paint goes through.
    pub openings: Shapes,
    /// The plate itself: its outline less the openings. The first shape is the rim, the
    /// rest are islands.
    pub solid: Shapes,
    /// What the optional flat bridges changed.
    pub flat_bridges: Option<FlatBridgeReport>,
    registration: Option<Registration>,
    finish: Finish,
    supports: Supports,
    /// The material before adding flat bridges, used when editing their landings.
    flat_base: Option<Shapes>,
    traced_mm2: Option<f64>,
    overlap_limited: bool,
    /// The plate that fills the strips this plate's flat bridges cover.
    fill: Option<Box<Plate>>,
    is_fill: bool,
    /// What its file name starts with.
    stem: &'static str,
}

/// A place on a plate: the rectangle around it, in millimetres from the plate's
/// bottom-left corner, and its area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Spot {
    /// Left edge.
    #[serde(serialize_with = "thousandths")]
    pub x_mm: f64,
    /// Bottom edge.
    #[serde(serialize_with = "thousandths")]
    pub y_mm: f64,
    /// Width.
    #[serde(serialize_with = "thousandths")]
    pub width_mm: f64,
    /// Height.
    #[serde(serialize_with = "thousandths")]
    pub height_mm: f64,
    /// Area of the part itself.
    #[serde(serialize_with = "thousandths")]
    pub area_mm2: f64,
}

/// What changed when flat bridges were requested.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatBridgeReport {
    /// Number of bridges added to the plate.
    pub count: usize,
    /// Area of the opening covered by bridges, in square millimetres.
    #[serde(serialize_with = "thousandths")]
    pub covered_mm2: f64,
    /// Islands with just one bridge towards the rim, which may still be fragile.
    pub single_bridge_islands: Vec<Spot>,
}

/// What changed when raised connectors were requested.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RaisedReport {
    /// Number of connectors placed.
    pub count: usize,
    /// Islands with one support towards the rim.
    pub single_support_islands: Vec<Spot>,
    /// Beams still spanning further than the warning distance after stepping in their feet.
    pub long_spans: usize,
}

/// What may not print or paint well on one plate. Warnings only: the plate is made anyway.
///
/// As JSON, lengths and areas are rounded to thousandths and the colour is `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlateReport {
    /// The paint's place in the palette, from 0.
    pub paint: usize,
    /// The plate's place in the coat order, from 1: which to spray first.
    pub coat: usize,
    /// The paint's colour.
    #[serde(serialize_with = "hex")]
    pub colour: Rgb,
    /// What a person would call the colour: its RAL name when `ral` is given, otherwise an
    /// everyday name such as "Navy".
    pub colour_name: &'static str,
    /// Width of the plate.
    #[serde(serialize_with = "thousandths")]
    pub width_mm: f64,
    /// Height of the plate.
    #[serde(serialize_with = "thousandths")]
    pub height_mm: f64,
    /// Separate openings.
    pub openings: usize,
    /// Area of the paint's cells.
    #[serde(serialize_with = "thousandths")]
    pub paint_mm2: f64,
    /// Area of the traced openings. Far below the cells' area when much of the paint is in
    /// detail finer than tracing keeps.
    #[serde(serialize_with = "thousandths")]
    pub opening_mm2: f64,
    /// Area traced before adding paint overlap or removing flat bridges, when trapping.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "optional_thousandths")]
    pub traced_mm2: Option<f64>,
    /// Pieces of plate cut off from the rim, which fall out unless something holds them.
    pub islands: Vec<Spot>,
    /// Plate material narrower than [`PlateSettings::min_web_mm`] for longer than that:
    /// it prints badly and breaks.
    pub thin_webs: Vec<Spot>,
    /// Pieces of plate held only by material narrower than [`PlateSettings::min_web_mm`],
    /// however short it is: they come off if it breaks.
    pub weakly_held: Vec<Spot>,
    /// Openings narrower than [`PlateSettings::min_opening_mm`] for longer than that: the
    /// printer may close them, and little paint gets through.
    pub narrow_openings: Vec<Spot>,
    /// Whether the plate fits the bed, turned if need be.
    pub fits_bed: bool,
    /// How the plate fits the bed: as drawn, after a quarter-turn, or not at all.
    pub bed_fit: BedFit,
    /// What the optional flat bridges changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flat_bridges: Option<FlatBridgeReport>,
    /// What the optional raised connectors changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raised_connectors: Option<RaisedReport>,
    /// Overall height including raised connectors, when taller than the plate itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_with_supports_mm: Option<f64>,
    /// Saved supports whose ends no longer fit.
    #[serde(skip_serializing_if = "is_zero")]
    pub unplaced_supports: usize,
    /// Saved removals that no longer match a suggested support.
    #[serde(skip_serializing_if = "is_zero")]
    pub unmatched_suggestions: usize,
    /// The nearest RAL Classic code when requested, with its unofficial screen colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ral: Option<ral::Match>,
    /// Whether the requested digits could be cut into the margin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<MarkReport>,
    /// Whether the spray-side chamfer was stopped short to keep the plate intact.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chamfer_limited: bool,
    /// Whether paint overlap was reduced or omitted to keep the plate intact. On a fill
    /// plate: whether some windows keep to their bridges' strips so as not to cut
    /// material loose.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub overlap_limited: bool,
    /// The report of the plate's fill plate, if it has one. [`reports_json`] gives it with
    /// its file name.
    #[serde(skip)]
    pub fill: Option<Box<PlateReport>>,
}

/// A report with its plate's file name, as the command line prints it and the app reads it.
#[derive(Serialize)]
struct Summary<'a> {
    stencil: String,
    #[serde(flatten)]
    report: &'a PlateReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<Box<Summary<'a>>>,
}

impl<'a> Summary<'a> {
    fn of(plate: &Plate, report: &'a PlateReport) -> Self {
        let fill = plate.fill().zip(report.fill.as_deref()).map(|(plate, report)| Box::new(Summary::of(plate, report)));
        Summary { stencil: plate.file_name(), report, fill }
    }
}

/// The reports of `plates` as a JSON array, each with its plate's file name under
/// `stencil`, and any fill plate's report under `fill` in the same form: one form for the
/// command line's `--json` and for the app.
pub fn reports_json(plates: &[Plate], reports: &[PlateReport]) -> serde_json::Value {
    let summaries: Vec<Summary> =
        plates.iter().zip(reports).map(|(plate, report)| Summary::of(plate, report)).collect();
    serde_json::to_value(summaries).unwrap_or_default()
}

/// Lengths and areas to the thousandth; finer is noise from floating point.
#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes fields by reference")]
fn thousandths<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64((value * 1000.0).round() / 1000.0)
}

#[allow(clippy::ref_option, reason = "the serde callback must take the field by reference")]
fn optional_thousandths<S: Serializer>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => thousandths(value, serializer),
        None => serializer.serialize_none(),
    }
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes fields by reference")]
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// The plate of every paint not in `skip`, in coat order. Skipped paints are those
/// nobody paints, such as the canvas colour; the others keep their numbers. If every
/// paint is skipped, there are no plates.
///
/// # Errors
///
/// [`Error::Settings`] or [`Error::Stencil`] when a setting is out of range, and
/// [`Error::Geometry`] when the plates would be too large to work with.
pub fn build_plates(map: &LabelMap, settings: &PlateSettings, skip: &[Rgb]) -> Result<Vec<Plate>, Error> {
    settings.check()?;
    if map.palette.iter().all(|colour| skip.contains(colour)) {
        return Ok(Vec::new());
    }
    let side = |cells: u32| i32::try_from(u64::from(cells) * u64::from(map.cell_um)).unwrap_or(i32::MAX);
    let blank = Blank::new((side(map.width), side(map.height)), settings)?;
    let trace = TraceSettings { cell_um: map.cell_um, ..TraceSettings::default() };
    let cell_mm = f64::from(map.cell_um) / UM_PER_MM;
    let cell_mm2 = cell_mm * cell_mm;
    let counts = map.cell_counts();

    let mut order: Vec<usize> =
        map.palette.iter().enumerate().filter(|(_, colour)| !skip.contains(colour)).map(|(paint, _)| paint).collect();
    if settings.coat_order == CoatOrder::Lightest {
        order.sort_by(|&a, &b| lightness(map.palette[b]).total_cmp(&lightness(map.palette[a])).then_with(|| b.cmp(&a)));
    }
    let requested = &settings.paint_order;
    order.sort_by_key(|&paint| {
        requested.iter().position(|&colour| colour == map.palette[paint]).unwrap_or(requested.len())
    });
    let mut coats = vec![0; map.palette.len()];
    for (coat, &paint) in (1..).zip(&order) {
        coats[paint] = coat;
    }
    let overlap = um(settings.finish.overlap_mm);
    // Working backwards keeps overlap inside the openings the later coats will
    // really use, including the parts already taken out by their flat bridges.
    if overlap > 0 {
        order.reverse();
    }
    let mut later = Shapes::new();
    let mut plates = Vec::with_capacity(order.len());
    for paint in order {
        let traced = trace_mask(&map.mask(paint), map.width, map.height, &trace)?;
        let traced_mm2 = (overlap > 0).then(|| area_mm2(&traced));
        let openings = translate(&traced, blank.margin, blank.margin);
        let (openings, overlap_limited) = if later.is_empty() {
            (openings, false)
        } else {
            trap(&openings, &later, overlap, um(settings.min_web_mm))?
        };
        #[allow(clippy::cast_precision_loss, reason = "at most 16 million cells")]
        let paint_mm2 = counts[paint] as f64 * cell_mm2;
        let mut plate = blank.plate(paint, map.palette.len(), map.palette[paint], openings);
        plate.coat = coats[paint];
        plate.paint_mm2 = paint_mm2;
        plate.traced_mm2 = traced_mm2;
        plate.overlap_limited = overlap_limited;
        plate.shape(settings, blank.body, &blank.outline)?;
        if overlap > 0 {
            later = union(&later, &plate.openings);
            if let Some(fill) = plate.fill() {
                later = union(&later, &fill.openings);
            }
        }
        plates.push(plate);
    }
    if overlap > 0 {
        plates.reverse();
    }
    Ok(plates)
}

/// What the plates of a set have in common before anything is cut out of them.
struct Blank {
    margin: i32,
    /// The artwork with its margin, without the key.
    body: (i32, i32),
    registration: Option<Registration>,
    size_um: (i32, i32),
    outline: Shapes,
}

impl Blank {
    /// The blank for artwork of `artwork_um`, with the margin and key of `settings`.
    fn new(artwork_um: (i32, i32), settings: &PlateSettings) -> Result<Self, Error> {
        let too_large = || Error::Geometry("The plates would be too large to work with.".to_owned());
        let margin = um(settings.margin_mm);
        let grown = |side: i32| side.checked_add(2 * margin).filter(|&s| s < 1 << 30).ok_or_else(too_large);
        let body = (grown(artwork_um.0)?, grown(artwork_um.1)?);
        let registration = settings
            .registration_clearance_mm
            .map(|clearance| {
                Registration::new(
                    body,
                    um(clearance),
                    um(settings.registration_rim_mm.unwrap_or(DEFAULT_RIM_MM)),
                    um(settings.registration_extra_height_mm.unwrap_or_default()),
                )
                .map(|registration| {
                    let clearance = settings.registration_clip_clearance_mm.unwrap_or(DEFAULT_CLIP_CLEARANCE_MM);
                    registration.with_film(settings.registration_film, um(clearance))
                })
            })
            .transpose()?;
        let size_um = registration.map_or(body, Registration::plate_size_um);
        let outline = registration.map_or_else(|| vec![vec![rectangle(0, 0, body.0, body.1)]], Registration::outline);
        Ok(Self { margin, body, registration, size_um, outline })
    }

    /// The plate of paint `paint` out of `paints`, with `openings` cut out and nothing else.
    fn plate(&self, paint: usize, paints: usize, colour: Rgb, openings: Shapes) -> Plate {
        Plate {
            paint,
            coat: paint + 1,
            paints,
            colour,
            size_um: self.size_um,
            paint_mm2: 0.0,
            solid: plate_solid(&self.outline, &openings),
            openings,
            flat_bridges: None,
            registration: self.registration,
            finish: Finish::default(),
            supports: Supports::default(),
            flat_base: None,
            traced_mm2: None,
            overlap_limited: false,
            fill: None,
            is_fill: false,
            stem: "plate",
        }
    }
}

fn plate_solid(outline: &Shapes, openings: &Shapes) -> Shapes {
    let mut solid = difference(outline, openings);
    // The rim is the piece that keeps the outline's corner.
    if let Some(rim) = solid.iter().position(|shape| shape[0].contains(&Point::new(0, 0))) {
        solid[..=rim].rotate_right(1);
    }
    solid
}

impl Plate {
    fn shape(&mut self, settings: &PlateSettings, body: (i32, i32), outline: &Shapes) -> Result<(), Error> {
        let fill_overlap = settings.fill_overlap_mm.filter(|_| settings.bridge_width_mm.is_some()).map(um);
        let unbridged = (!settings.finish.is_bare() || fill_overlap.is_some()).then(|| self.openings.clone());
        let bridges = settings.bridge_width_mm.map_or_else(Vec::new, |width| {
            self.supports = Supports::build(
                Spec { width: um(width), raised: None },
                &self.surface(),
                self.colour,
                &settings.support_edits,
                0,
                um(settings.thickness_mm),
                settings.spread_supports,
            );
            self.add_flat_bridges(outline)
        });
        if let Some(unbridged) = &unbridged {
            if !settings.finish.is_bare() {
                self.finish(settings, body, outline, unbridged, &bridges)?;
            }
            if let Some(overlap) = fill_overlap {
                self.fill = self.fill_plate(settings, body, outline, unbridged, &bridges, overlap)?.map(Box::new);
            }
        }
        if let Some(raised) = settings.raised_connectors {
            self.supports = Supports::build(
                Spec { width: um(raised.width_mm), raised: Some(raised) },
                &self.surface(),
                self.colour,
                &settings.support_edits,
                um(settings.finish.chamfer_mm),
                um(settings.thickness_mm),
                settings.spread_supports,
            );
        }
        Ok(())
    }

    fn surface(&self) -> Surface<'_> {
        let base = self.flat_base.as_ref().unwrap_or(&self.solid);
        // A new flat bridge protects its own landings from the chamfer on rebuild.
        let top = if self.flat_bridges.is_some() { base } else { self.finish.top_solid(&self.solid) };
        Surface { base, top, size: self.size_um }
    }

    fn add_flat_bridges(&mut self, outline: &Shapes) -> Shapes {
        let bridges = self.supports.footprints();
        let single_bridge_islands = self.supports.single.iter().filter_map(|&i| spot(&self.solid[i])).collect();
        let mut covered_mm2 = 0.0;
        if !bridges.is_empty() {
            let openings = difference(&self.openings, &bridges);
            covered_mm2 = (area_mm2(&self.openings) - area_mm2(&openings)).max(0.0);
            self.flat_base = Some(std::mem::replace(&mut self.solid, plate_solid(outline, &openings)));
            self.openings = openings;
        }
        self.flat_bridges = Some(FlatBridgeReport { count: bridges.len(), covered_mm2, single_bridge_islands });
        bridges
    }

    /// The supports on this plate in the order the web app numbers them, from 1: the placed
    /// ones, then saved edits that could not be placed.
    pub fn support_drawings(&self) -> Vec<SupportDrawing> {
        self.supports.drawing(self.size_um.1)
    }

    /// Check two new ends against the current plate, ignoring the edited support itself.
    pub fn support_issue(&self, ends: Ends, edit: Option<usize>) -> Option<SupportIssue> {
        self.support_issue_with(ends, edit, None).ok().flatten()
    }

    /// Check new ends and optional local dimensions against this plate.
    ///
    /// # Errors
    ///
    /// [`Error::Settings`] if a proposed dimension is out of range.
    pub fn support_issue_with(
        &self,
        ends: Ends,
        edit: Option<usize>,
        raised: Option<RaisedOverrides>,
    ) -> Result<Option<SupportIssue>, Error> {
        self.supports.issue(&self.surface(), ends, edit, raised)
    }

    /// The name, such as `plate-03-c02f34`: the paint's number counted from 1, padded so
    /// that the names sort in palette order, then its colour. A fill plate's name ends
    /// in `-fill`, and a tile stencil's starts with `stencil`.
    pub fn name(&self) -> String {
        let [r, g, b] = self.colour;
        let width = self.paints.to_string().len().max(2);
        let fill = if self.is_fill { "-fill" } else { "" };
        format!("{}-{:0width$}-{r:02x}{g:02x}{b:02x}{fill}", self.stem, self.paint + 1)
    }

    /// The plate that fills the strips this plate's flat bridges cover, sprayed straight
    /// after it in the same paint, when fill plates were requested.
    pub fn fill(&self) -> Option<&Plate> {
        self.fill.as_deref()
    }

    /// Width and height in millimetres, with any key.
    pub fn size_mm(&self) -> (f64, f64) {
        (mm(self.size_um.0), mm(self.size_um.1))
    }

    /// The digits asked for in the margin, and whether they could be cut.
    pub fn mark(&self) -> Option<&MarkReport> {
        self.finish.mark.as_ref()
    }

    /// Whether this is a fill plate.
    pub fn is_fill(&self) -> bool {
        self.is_fill
    }

    /// The STL file name: the [`Plate::name`] with `.stl`.
    pub fn file_name(&self) -> String {
        format!("{}.stl", self.name())
    }

    /// The plate as a closed solid, with the work face at z = 0.
    ///
    /// # Errors
    ///
    /// [`Error::Stencil`] when the thickness is out of range, [`Error::Geometry`] when the
    /// mesh cannot be closed, which would be a fault in the engine.
    pub fn mesh(&self, thickness_mm: f64) -> Result<Mesh, Error> {
        check_thickness(thickness_mm)?;
        let thickness = um(thickness_mm);
        let mut slabs = self.finish.slabs(&self.solid, thickness)?;
        let attachments = self.supports.extend_slabs(&mut slabs, thickness)?;
        mesh_attached(&slabs, &attachments)
    }

    /// The plate as binary STL in millimetres.
    ///
    /// # Errors
    ///
    /// As [`Plate::mesh`].
    pub fn stl(&self, thickness_mm: f64) -> Result<Vec<u8>, Error> {
        let [r, g, b] = self.colour;
        Ok(encode_stl(&self.mesh(thickness_mm)?.triangles_mm(), &format!("plate rgb({r}, {g}, {b})")))
    }
}

/// Every part to print and spray in coat order: each plate, then its fill plate if it has one.
pub fn plate_parts(plates: &[Plate]) -> impl Iterator<Item = &Plate> {
    plates.iter().flat_map(|plate| std::iter::once(plate).chain(plate.fill()))
}

/// The matching frame when registration was requested for this set of plates.
pub fn registration_frame(plates: &[Plate]) -> Option<Frame> {
    plates.first()?.registration.map(Registration::frame)
}

/// Every plate and fill plate as binary STL with its [`Plate::file_name`], and the optional
/// frame and film clip, ready to be zipped.
///
/// # Errors
///
/// As [`Plate::mesh`].
pub fn plate_files(plates: &[Plate], thickness_mm: f64) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut files = plate_parts(plates)
        .map(|plate| Ok((plate.file_name(), plate.stl(thickness_mm)?)))
        .collect::<Result<Vec<_>, Error>>()?;
    if let Some(frame) = registration_frame(plates) {
        files.push((FRAME_FILE.to_owned(), frame.stl(thickness_mm)?));
        if let Some(clip) = frame.clip() {
            files.push((CLIP_FILE.to_owned(), clip.stl()?));
        }
    }
    Ok(files)
}

/// Every plate in one 3MF file, each an object named as [`Plate::name`] in its paint's
/// colour and followed by its fill plate, if any, then the optional registration frame and
/// its film clip.
/// They lie in a grid with at least 10 mm between them, in coat order from the top left.
///
/// # Errors
///
/// As [`Plate::mesh`], and [`Error::Geometry`] when the grid would be too large to work
/// with.
pub fn plates_3mf(plates: &[Plate], thickness_mm: f64) -> Result<Vec<u8>, Error> {
    let parts: Vec<&Plate> = plate_parts(plates).collect();
    let meshes = parts.iter().map(|plate| plate.mesh(thickness_mm)).collect::<Result<Vec<_>, _>>()?;
    let names: Vec<String> = parts.iter().map(|plate| plate.name()).collect();
    let frame = registration_frame(plates);
    let mut extras = Vec::new();
    if let Some(frame) = &frame {
        extras.push((FRAME_NAME, frame.mesh(thickness_mm)?));
        if let Some(clip) = frame.clip() {
            extras.push((CLIP_NAME, clip.mesh()?));
        }
    }
    let count = parts.len() + extras.len();
    let columns = (1..=count).find(|c| c * c >= count).unwrap_or(1);
    let rows = count.div_ceil(columns);
    let (width, height) = parts
        .iter()
        .map(|plate| plate.size_um)
        .chain(frame.iter().map(|frame| frame.size_um))
        .fold((0, 0), |(w, h), (p_w, p_h)| (w.max(p_w), h.max(p_h)));
    let too_large = || Error::Geometry("The plates would be too large to lay out together.".to_owned());
    let place = |index: usize, step: i32| {
        i32::try_from(index).ok().and_then(|i| i.checked_mul(step.checked_add(LAYOUT_GAP_UM)?)).ok_or_else(too_large)
    };
    let position = |i| Ok((place(i % columns, width)?, place(rows - 1 - i / columns, height)?));
    let mut objects = parts
        .iter()
        .zip(&meshes)
        .zip(&names)
        .enumerate()
        .map(|(i, ((plate, mesh), name))| Ok(Object { name, colour: plate.colour, mesh, position_um: position(i)? }))
        .collect::<Result<Vec<_>, Error>>()?;
    for (i, (name, mesh)) in extras.iter().enumerate() {
        objects.push(Object { name, colour: [128; 3], mesh, position_um: position(parts.len() + i)? });
    }
    write_3mf(&objects)
}

/// What may not print or paint well on a plate.
///
/// # Errors
///
/// [`Error::Settings`] or [`Error::Stencil`] when a setting is out of range, and
/// [`Error::Geometry`] when the plate is too large to work with.
pub fn check_plate(plate: &Plate, settings: &PlateSettings) -> Result<PlateReport, Error> {
    inspect_plate(plate, settings).map(|(report, _)| report)
}

/// The shapes a plate's report describes, in the plate's coordinates, for drawing them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlateProblems {
    /// Pieces of plate cut off from the rim.
    pub islands: Shapes,
    /// Plate material too narrow to print well.
    pub thin_webs: Shapes,
    /// Pieces of plate that only such material holds.
    pub weakly_held: Shapes,
    /// Openings too narrow to print well.
    pub narrow_openings: Shapes,
    /// The same for the plate's fill plate, if it has one.
    pub fill: Option<Box<PlateProblems>>,
}

/// What may not print or paint well on a plate, as [`check_plate`] reports it, with the
/// shapes the report describes.
///
/// # Errors
///
/// As [`check_plate`].
pub fn inspect_plate(plate: &Plate, settings: &PlateSettings) -> Result<(PlateReport, PlateProblems), Error> {
    settings.check()?;
    let (width_mm, height_mm) = (mm(plate.size_um.0), mm(plate.size_um.1));
    let placed = |shapes: Shapes| -> (Shapes, Vec<Spot>) {
        shapes.into_iter().filter_map(|shape| spot(&shape).map(|s| (shape, s))).unzip()
    };
    // A narrow part no longer than the limit is a blunted corner, or the point where two
    // shapes touch diagonally: it neither breaks nor closes up.
    let long = |shapes: Shapes, limit: f64| {
        placed(
            shapes
                .into_iter()
                .filter(|shape| spot(shape).is_some_and(|s| s.width_mm.max(s.height_mm) > limit))
                .collect(),
        )
    };
    let raised = plate.supports.raised();
    let loose = if raised.is_some() {
        plate.supports.loose.iter().map(|&i| plate.solid[i].clone()).collect()
    } else {
        plate.solid.get(1..).unwrap_or_default().to_vec()
    };
    let (islands, island_spots) = placed(loose);
    let minimum = um(settings.min_web_mm);
    let (mut webs, shrunk) = narrow_parts(&plate.solid, minimum)?;
    let (weakly_held, weakly_held_spots) = placed(necks::weakly_held(plate, &shrunk, minimum)?);
    if plate.finish.top_openings.is_some() {
        // The mark is recessed into a solid floor, not a narrow web through the plate.
        let spray_face = union(plate.finish.top_solid(&plate.solid), &plate.finish.engraving);
        webs = union(&webs, &narrow_parts(&spray_face, minimum)?.0);
    }
    let (thin_webs, web_spots) = long(webs, settings.min_web_mm);
    let (narrow_openings, narrow_spots) =
        long(narrow_parts(&plate.openings, um(settings.min_opening_mm))?.0, settings.min_opening_mm);
    let fit = bed_fit((width_mm, height_mm), settings.bed_mm);
    let (fill, fill_problems) = match plate.fill() {
        Some(fill) => {
            let (report, problems) = inspect_plate(fill, settings)?;
            (Some(Box::new(report)), Some(Box::new(problems)))
        }
        None => (None, None),
    };
    let report = PlateReport {
        paint: plate.paint,
        coat: plate.coat,
        colour: plate.colour,
        colour_name: plate.colour_name(),
        width_mm,
        height_mm,
        openings: plate.openings.len(),
        paint_mm2: plate.paint_mm2,
        opening_mm2: area_mm2(&plate.openings),
        traced_mm2: plate.traced_mm2,
        islands: island_spots,
        thin_webs: web_spots,
        weakly_held: weakly_held_spots,
        narrow_openings: narrow_spots,
        fits_bed: fit.fits(),
        bed_fit: fit,
        flat_bridges: plate.flat_bridges.clone(),
        raised_connectors: raised.map(|settings| RaisedReport {
            count: plate.supports.count(),
            single_support_islands: plate.supports.single.iter().filter_map(|&i| spot(&plate.solid[i])).collect(),
            long_spans: plate.supports.long_spans(um(settings.warn_mm)),
        }),
        height_with_supports_mm: plate.supports.height().map(mm),
        unplaced_supports: plate.supports.unplaced(),
        unmatched_suggestions: plate.supports.unmatched_suggestions(),
        ral: plate.finish.ral,
        mark: plate.finish.mark.clone(),
        chamfer_limited: plate.finish.chamfer_limited,
        overlap_limited: plate.overlap_limited,
        fill,
    };
    Ok((report, PlateProblems { islands, thin_webs, weakly_held, narrow_openings, fill: fill_problems }))
}

/// A plate as a page draws it: SVG path data in millimetres, y down, to fill with the
/// even-odd rule. The plate path holds all its material, islands included, with the
/// openings as holes; the others lie over it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlateDrawing {
    /// Width of the plate.
    pub width_mm: f64,
    /// Height of the plate.
    pub height_mm: f64,
    /// All of the plate's material.
    pub plate: String,
    /// The pieces that fall out.
    pub islands: String,
    /// Material too narrow to print well.
    pub thin_webs: String,
    /// The pieces that only such material holds.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub weakly_held: String,
    /// Openings too narrow to print well.
    pub narrow_openings: String,
    /// Material removed around the openings by the spray-side chamfer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chamfer: Option<String>,
    /// The digits recessed into the spray side.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mark: String,
    /// Where the feet of a new support must rest, when that differs from `plate`: the
    /// material before any flat bridges, or the top of a chamfered or numbered plate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landing: Option<String>,
    /// Projected connectors and any saved edits that could not fit.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<SupportDrawing>,
}

impl PlateDrawing {
    /// The drawing as JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// `plate` and its `problems` as a page draws them.
pub fn plate_drawing(plate: &Plate, problems: &PlateProblems) -> PlateDrawing {
    let height = plate.size_um.1;
    // The plate's own material, unless flat bridges or the finishing change what feet rest on.
    let top = plate.surface().top;
    let landing =
        (plate.supports.enabled() && !std::ptr::eq(top, &raw const plate.solid)).then(|| svg_path(top, height));
    PlateDrawing {
        width_mm: mm(plate.size_um.0),
        height_mm: mm(height),
        plate: svg_path(&plate.solid, height),
        islands: svg_path(&problems.islands, height),
        thin_webs: svg_path(&problems.thin_webs, height),
        weakly_held: svg_path(&problems.weakly_held, height),
        narrow_openings: svg_path(&problems.narrow_openings, height),
        chamfer: plate
            .finish
            .top_openings
            .as_ref()
            .map(|openings| svg_path(&difference(openings, &plate.openings), height)),
        mark: svg_path(&plate.finish.engraving, height),
        landing,
        supports: plate.supports.drawing(height),
    }
}

/// Work-face openings in coat order, each plate followed by its fill plate, as SVG paths
/// in millimetres from the artwork's top-left corner. The workspace clips the views to
/// the artwork rectangle.
pub fn paint_paths_json(plates: &[Plate], settings: &PlateSettings, art_height_mm: f64) -> String {
    #[derive(Serialize)]
    struct Coat {
        paint: usize,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        fill: bool,
        #[serde(serialize_with = "hex")]
        colour: Rgb,
        path: String,
    }

    let margin = um(settings.margin_mm);
    let height = um(art_height_mm);
    let coats: Vec<_> = plate_parts(plates)
        .map(|plate| Coat {
            paint: plate.paint,
            fill: plate.is_fill,
            colour: if settings.finish.match_ral {
                plate.finish.ral.map_or(plate.colour, |matched| matched.colour)
            } else {
                plate.colour
            },
            path: svg_path(&translate(&plate.openings, -margin, -margin), height),
        })
        .collect();
    serde_json::to_string(&coats).unwrap_or_default()
}

fn spot(shape: &Shape) -> Option<Spot> {
    let shapes = std::slice::from_ref(shape);
    let (lo, hi) = bounds(shapes)?;
    Some(Spot {
        x_mm: mm(lo.x),
        y_mm: mm(lo.y),
        width_mm: mm(hi.x - lo.x),
        height_mm: mm(hi.y - lo.y),
        area_mm2: area_mm2(shapes),
    })
}

/// The parts of `shapes` narrower than `width_um`, and `shapes` shrunk by half of it.
///
/// Shrinking by half the width removes them; growing back restores the rest. With sharp
/// corners, rather than round ones, growing back restores corners exactly, so only narrow
/// parts and corners sharper than 1/32 turn are left over; it is also several times faster,
/// since round corners add many points.
fn narrow_parts(shapes: &Shapes, width_um: i32) -> Result<(Shapes, Shapes), Error> {
    let half = width_um / 2;
    let shrunk = offset(shapes, -half, Corners::Sharp)?;
    let kept = offset(&shrunk, half, Corners::Sharp)?;
    let left_over = difference(shapes, &kept);
    let narrow = offset(&offset(&left_over, -SLIVER_UM, Corners::Sharp)?, SLIVER_UM, Corners::Sharp)?;
    Ok((narrow, shrunk))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults with a bare margin and darkest-first coats: what these plates were
    /// checked against before coat marks.
    fn plain() -> PlateSettings {
        PlateSettings { finish: FinishSettings::BARE, coat_order: CoatOrder::Darkest, ..PlateSettings::default() }
    }
    use crate::mesh::inspect;
    use crate::project::Colour;

    const INK: Rgb = [20, 20, 20];
    const PAPER: Rgb = [250, 250, 250];

    /// A map of `width` by `height` cells of 0.1 mm, ink where `ink` says.
    fn map(width: u32, height: u32, ink: impl Fn(u32, u32) -> bool) -> LabelMap {
        let labels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| u8::from(!ink(x, y)));
        LabelMap { width, height, cell_um: 100, palette: vec![INK, PAPER], labels: labels.collect() }
    }

    fn ring(x: u32, y: u32) -> bool {
        let (dx, dy) = (f64::from(x) - 99.5, f64::from(y) - 59.5);
        (30.0 * 30.0..50.0 * 50.0).contains(&(dx * dx + dy * dy))
    }

    #[test]
    fn a_ring_leaves_an_island() {
        let map = map(200, 120, ring);
        let plates = build_plates(&map, &plain(), &[PAPER]).unwrap();
        assert_eq!(plates.len(), 1);
        let plate = &plates[0];
        assert_eq!((plate.paint, plate.size_um), (0, (40_000, 32_000)));
        assert_eq!(plate.file_name(), "plate-01-141414.stl");
        let report = check_plate(plate, &plain()).unwrap();
        assert_eq!((report.width_mm, report.height_mm, report.openings), (40.0, 32.0, 1));
        // The disc inside the ring, 6 mm across, centred on the artwork's centre.
        assert_eq!(report.islands.len(), 1);
        let disc = report.islands[0];
        assert!((disc.x_mm + disc.width_mm / 2.0 - 20.0).abs() < 0.02, "{disc:?}");
        assert!((disc.width_mm - 6.0).abs() < 0.1, "{disc:?}");
        // The traced ring is within a percent of its cells; nothing is narrow; it fits.
        assert!((report.opening_mm2 / report.paint_mm2 - 1.0).abs() < 0.01, "{report:?}");
        assert!(report.thin_webs.is_empty() && report.narrow_openings.is_empty(), "{report:?}");
        assert!(report.fits_bed);

        // The shapes behind the report, and the plate as a page draws it.
        let (_, problems) = inspect_plate(plate, &plain()).unwrap();
        assert_eq!((problems.islands.len(), problems.thin_webs.len()), (1, 0));
        let drawing = plate_drawing(plate, &problems);
        assert_eq!((drawing.width_mm, drawing.height_mm), (40.0, 32.0));
        assert!(drawing.plate.starts_with('M') && drawing.islands.starts_with('M'), "{drawing:?}");
        assert_eq!((drawing.thin_webs.as_str(), drawing.narrow_openings.as_str()), ("", ""));
        assert_eq!(drawing.landing, None, "a plate without supports has no landings to show");

        // As JSON, with the plate's file name and figures to the thousandth.
        let json = reports_json(&plates, std::slice::from_ref(&report));
        let entry = &json[0];
        assert_eq!(
            (entry["stencil"].as_str(), entry["colour"].as_str()),
            (Some("plate-01-141414.stl"), Some("#141414"))
        );
        assert_eq!((entry["paint"].as_u64(), entry["width_mm"].as_f64()), (Some(0), Some(40.0)));
        let x = entry["islands"][0]["x_mm"].as_f64().unwrap();
        assert!((x - disc.x_mm).abs() < 0.0005 && (x * 1000.0).fract() == 0.0, "{x}");
        assert_eq!(entry["thin_webs"], serde_json::json!([]));
        assert_eq!((entry["fits_bed"].as_bool(), entry["bed_fit"].as_str()), (Some(true), Some("as-drawn")));
    }

    #[test]
    fn the_mesh_is_the_plate_less_its_openings() {
        let map = map(200, 120, ring);
        let plates = build_plates(&map, &plain(), &[]).unwrap();
        assert_eq!(plates.len(), 2);
        for plate in &plates {
            let report = inspect(&plate.mesh(1.2).unwrap());
            assert!(report.is_closed(), "{report:?}");
            assert_eq!(report.pieces, plate.solid.len());
            let area = 40.0 * 32.0 - area_mm2(&plate.openings);
            assert!((report.volume_mm3 - area * 1.2).abs() < 1e-6, "{} {}", report.volume_mm3, area * 1.2);
            assert_eq!((report.min_mm, report.max_mm), ([0.0; 3], [40.0, 32.0, 1.2]));
        }
        // The paper's plate: the ring itself is cut off by the paper inside and outside it.
        assert_eq!(plates[1].solid.len(), 2);
        let files = plate_files(&plates, 1.2).unwrap();
        assert_eq!(
            files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
            ["plate-01-141414.stl", "plate-02-fafafa.stl"]
        );
        assert!(files[1].1.starts_with(b"stencilator plate rgb(250, 250, 250)"));
        // Side by side in one 3MF: two columns, one row.
        let xml = crate::zip::unzip(&plates_3mf(&plates, 1.2).unwrap()).remove(2).1;
        let xml = String::from_utf8(xml).unwrap();
        assert!(xml.contains(r#"<item objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>"#));
        assert!(xml.contains(r#"<item objectid="3" transform="1 0 0 0 1 0 0 0 1 50 0 0"/>"#));
    }

    #[test]
    fn flat_bridges_hold_nested_islands_in_one_solid() {
        let nested = map(300, 240, |x, y| {
            let r = x.abs_diff(149).max(y.abs_diff(119));
            (15..35).contains(&r) || (60..100).contains(&r)
        });
        let settings = plain();
        let original = &build_plates(&nested, &settings, &[PAPER]).unwrap()[0];
        assert_eq!(original.solid.len(), 3);
        let settings = PlateSettings { bridge_width_mm: Some(1.2), ..settings };
        let plate = &build_plates(&nested, &settings, &[PAPER]).unwrap()[0];
        let report = check_plate(plate, &settings).unwrap();
        let bridges = report.flat_bridges.unwrap();
        assert!(report.islands.is_empty() && bridges.single_bridge_islands.is_empty(), "{bridges:?}");
        assert_eq!(bridges.count, 4, "{bridges:?}");
        assert!(bridges.covered_mm2 > 0.0, "{bridges:?}");
        assert_eq!(plate.size_um, original.size_um);
        assert!((report.opening_mm2 + bridges.covered_mm2 - area_mm2(&original.openings)).abs() < 1e-6, "{bridges:?}");
        // New feet rest on the plate as it was before its bridges, which the drawing gives.
        let (_, problems) = inspect_plate(plate, &settings).unwrap();
        let drawing = plate_drawing(plate, &problems);
        assert_eq!(drawing.landing, Some(svg_path(plate.flat_base.as_ref().unwrap(), plate.size_um.1)));
        assert_ne!(drawing.landing.as_deref(), Some(drawing.plate.as_str()));
        let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        let area = report.width_mm * report.height_mm - report.opening_mm2;
        assert!((mesh.volume_mm3 - area * settings.thickness_mm).abs() < 1e-6, "{mesh:?}");

        let finished = PlateSettings { finish: FinishSettings { chamfer_mm: 1.0, ..FinishSettings::BARE }, ..settings };
        let chamfered = &build_plates(&nested, &finished, &[PAPER]).unwrap()[0];
        assert_eq!(chamfered.openings, plate.openings);
        assert!(area_mm2(chamfered.finish.top_openings.as_ref().unwrap()) > area_mm2(&plate.openings));
        let spray_face = chamfered.finish.top_solid(&chamfered.solid);
        assert_eq!(spray_face.len(), 1, "all bridge ends still join the plate at the spray face");
        assert!(difference(&plate.supports.footprints(), spray_face).is_empty(), "landings stay full thickness");
        let mesh = inspect(&chamfered.mesh(finished.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
    }

    #[test]
    fn raised_feet_rest_on_the_finished_spray_face() {
        let art = map(200, 120, ring);
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..plain() };
        let plain = &build_plates(&art, &raised, &[PAPER]).unwrap()[0];
        let (_, problems) = inspect_plate(plain, &raised).unwrap();
        assert_eq!(plate_drawing(plain, &problems).landing, None, "the plate itself");
        let chamfered = PlateSettings { finish: FinishSettings { chamfer_mm: 1.0, ..FinishSettings::BARE }, ..raised };
        let plate = &build_plates(&art, &chamfered, &[PAPER]).unwrap()[0];
        let (_, problems) = inspect_plate(plate, &chamfered).unwrap();
        let top = plate.finish.top_solid(&plate.solid);
        assert_eq!(plate_drawing(plate, &problems).landing, Some(svg_path(top, plate.size_um.1)));
    }

    #[test]
    fn a_fill_plate_paints_what_the_flat_bridges_cover() {
        let art = map(200, 120, ring);
        let unbridged = build_plates(&art, &plain(), &[PAPER]).unwrap().remove(0).openings;
        let settings = PlateSettings { bridge_width_mm: Some(1.2), fill_overlap_mm: Some(1.0), ..plain() };
        let plates = build_plates(&art, &settings, &[PAPER]).unwrap();
        let plate = &plates[0];
        let fill = plate.fill().expect("the bridged plate has a fill plate");
        assert!(fill.is_fill() && !plate.is_fill() && fill.fill().is_none());
        assert_eq!((fill.paint, fill.coat, fill.colour, fill.size_um), (plate.paint, plate.coat, INK, plate.size_um));

        // Between them the two plates open exactly what the plate opened before its bridges.
        let painted = union(&plate.openings, &fill.openings);
        assert!(area_mm2(&difference(&unbridged, &painted)) < 1e-3, "no strip is left unpainted");
        assert!(area_mm2(&difference(&painted, &unbridged)) < 1e-3, "only rounding where the two meet");
        assert!(difference(&fill.openings, &unbridged).is_empty(), "the fill plate opens nothing new");
        // Each window reaches 1 mm beyond its 1.2 mm bridge on either side.
        let covered = plate.flat_bridges.as_ref().unwrap().covered_mm2;
        assert!(area_mm2(&fill.openings) > 2.5 * covered, "{} {covered}", area_mm2(&fill.openings));
        assert_eq!(fill.solid.len(), 1, "nothing on the fill plate is loose");

        let report = check_plate(plate, &settings).unwrap();
        let filled = report.fill.as_deref().unwrap();
        assert!(filled.islands.is_empty() && filled.thin_webs.is_empty(), "{filled:?}");
        assert_eq!(filled.openings, report.flat_bridges.as_ref().unwrap().count);
        assert!(filled.fill.is_none() && filled.flat_bridges.is_none() && !filled.overlap_limited);
        let mesh = inspect(&fill.mesh(1.2).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        let area = 40.0 * 32.0 - area_mm2(&fill.openings);
        assert!((mesh.volume_mm3 - area * 1.2).abs() < 1e-6, "{mesh:?}");

        // It follows its plate in the files, the slicer project, the reports and the paint.
        let files = plate_files(&plates, 1.2).unwrap();
        let names: Vec<_> = files.iter().map(|file| file.0.as_str()).collect();
        assert_eq!(names, ["plate-01-141414.stl", "plate-01-141414-fill.stl"]);
        let xml = crate::zip::unzip(&plates_3mf(&plates, 1.2).unwrap()).remove(2).1;
        let xml = String::from_utf8(xml).unwrap();
        assert!(xml.contains(r#"name="plate-01-141414-fill""#), "{xml}");
        assert!(xml.contains(r#"<item objectid="3" transform="1 0 0 0 1 0 0 0 1 50 0 0"/>"#), "{xml}");
        let json = reports_json(&plates, std::slice::from_ref(&report));
        assert_eq!(json[0]["fill"]["stencil"].as_str(), Some("plate-01-141414-fill.stl"));
        assert_eq!(json[0]["fill"]["coat"].as_u64(), Some(1));
        assert!(json[0]["fill"].get("fill").is_none());
        let coats: serde_json::Value = serde_json::from_str(&paint_paths_json(&plates, &settings, 12.0)).unwrap();
        assert_eq!(coats.as_array().map(Vec::len), Some(2));
        assert_eq!((coats[0].get("fill"), coats[1]["fill"].as_bool()), (None, Some(true)));

        // The mark tells the two apart.
        let marked = PlateSettings { finish: FinishSettings::default(), ..settings };
        let plates = build_plates(&art, &marked, &[PAPER]).unwrap();
        let report = check_plate(&plates[0], &marked).unwrap();
        let fill_mark = report.fill.as_deref().and_then(|fill| fill.mark.clone());
        assert_eq!(report.mark.map(|mark| (mark.text, mark.applied)), Some(("1 P1".to_owned(), true)));
        assert_eq!(fill_mark.map(|mark| (mark.text, mark.applied)), Some(("1F P1".to_owned(), true)));
        let mesh = inspect(&plates[0].fill().unwrap().mesh(1.2).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
    }

    #[test]
    fn fill_plates_wait_for_flat_bridges() {
        let art = map(200, 120, ring);
        for settings in [
            PlateSettings { fill_overlap_mm: Some(1.0), ..plain() },
            PlateSettings { fill_overlap_mm: Some(1.0), raised_connectors: Some(RaisedSettings::default()), ..plain() },
        ] {
            let plates = build_plates(&art, &settings, &[PAPER]).unwrap();
            assert!(plates[0].fill().is_none());
            assert!(check_plate(&plates[0], &settings).unwrap().fill.is_none());
        }
        // A plate with nothing to hold has no bridges, so nothing to fill.
        let solid = map(200, 120, |x, y| (20..180).contains(&x) && (20..100).contains(&y));
        let settings = PlateSettings { bridge_width_mm: Some(1.2), fill_overlap_mm: Some(1.0), ..plain() };
        assert!(build_plates(&solid, &settings, &[PAPER]).unwrap()[0].fill().is_none());
        let wide = PlateSettings { fill_overlap_mm: Some(3.5), ..settings };
        assert!(matches!(build_plates(&art, &wide, &[PAPER]), Err(Error::Settings(_))));
    }

    #[test]
    fn earlier_coats_overlap_under_the_fill_plate_too() {
        // Ink first, then paper: the ink ring's edges tuck under the paper, whose plate
        // has bridges from the rim to the ring and a fill plate for them.
        let art = map(200, 120, ring);
        let base = PlateSettings {
            bridge_width_mm: Some(1.2),
            finish: FinishSettings { overlap_mm: 0.5, ..FinishSettings::BARE },
            ..plain()
        };
        let ink = |settings: &PlateSettings| build_plates(&art, settings, &[]).unwrap().remove(0);
        let without = ink(&base);
        let with = ink(&PlateSettings { fill_overlap_mm: Some(1.0), ..base.clone() });
        assert_eq!((without.paint, with.paint), (0, 0));
        let paper = &build_plates(&art, &PlateSettings { fill_overlap_mm: Some(1.0), ..base }, &[]).unwrap()[1];
        assert!(paper.fill().is_some());
        let unbridged_ink =
            |plate: &Plate| union(&plate.openings, &plate.fill().map_or_else(Shapes::new, |f| f.openings.clone()));
        assert!(
            area_mm2(&unbridged_ink(&with)) > area_mm2(&unbridged_ink(&without)) + 0.01,
            "where the paper's bridges were, the ink now reaches under its fill"
        );
    }

    #[test]
    fn a_flat_bridge_needs_material_across_its_full_width() {
        let tiny = map(200, 120, |x, y| {
            (20..180).contains(&x) && (20..100).contains(&y) && !((98..102).contains(&x) && (58..62).contains(&y))
        });
        let settings = PlateSettings { bridge_width_mm: Some(1.2), ..plain() };
        let plate = &build_plates(&tiny, &settings, &[PAPER]).unwrap()[0];
        let report = check_plate(plate, &settings).unwrap();
        assert_eq!(report.flat_bridges.unwrap().count, 0);
        assert_eq!(report.islands.len(), 1);
    }

    #[test]
    fn spread_supports_hold_a_small_island_from_both_sides_with_feet_set_back() {
        // A 9 mm opening, 10 mm in from the plate's edges, round a 3 mm island.
        let art = map(90, 90, |x, y| !((30..60).contains(&x) && (30..60).contains(&y)));
        let build = |settings: &PlateSettings| {
            let plate = build_plates(&art, settings, &[PAPER]).unwrap().remove(0);
            let (report, problems) = inspect_plate(&plate, settings).unwrap();
            let supports = plate_drawing(&plate, &problems).supports;
            let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
            assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
            (report.raised_connectors.unwrap(), supports)
        };
        let raised = RaisedSettings::EARLIER;
        let spread = PlateSettings { raised_connectors: Some(raised), ..plain() };

        // The original placement holds it from one side, its foot 0.1 mm from the edge.
        let (report, supports) = build(&PlateSettings { spread_supports: false, ..spread.clone() });
        assert_eq!((report.count, report.single_support_islands.len()), (1, 1));
        assert_eq!(supports[0].ends, [[8_700, 14_500], [14_300, 14_500]]);

        // Spread, a second span carries on from the same pillar, centred on the island,
        // and the feet on the rim stand 1 mm back from the opening.
        let (report, supports) = build(&spread);
        assert_eq!((report.count, report.single_support_islands.len()), (2, 0));
        let ends: Vec<_> = supports.iter().map(|support| support.ends).collect();
        assert_eq!(ends, [[[7_800, 14_500], [15_100, 14_500]], [[13_900, 14_500], [21_200, 14_500]]]);

        // Sloped roofs didn't share pillars then, so the one support left is widened instead.
        let sloped = RaisedSettings { roof: RoofProfile::Triangular, ..raised };
        let sloped = PlateSettings { raised_connectors: Some(sloped), ..spread };
        let (report, supports) = build(&sloped);
        assert_eq!((report.count, report.single_support_islands.len()), (1, 1));
        assert_eq!(supports[0].raised.map(|raised| raised.width_mm), Some(2.0));
        let suggested = [[7_800, 14_500], [15_100, 14_500]];
        assert_eq!(supports[0].ends, suggested);

        // It stays widened when only its clearance is changed, and keeps a width set by hand.
        let edited = |raised: RaisedOverrides| PlateSettings {
            support_edits: vec![SupportEdit {
                paint: Colour(INK),
                kind: SupportKind::Raised,
                original: Some(suggested),
                ends: Some(suggested),
                raised: Some(raised),
            }],
            ..sloped.clone()
        };
        let higher = RaisedOverrides { clearance_mm: Some(6.0), ..RaisedOverrides::default() };
        let (_, supports) = build(&edited(higher));
        let drawn = supports[0].raised.unwrap();
        assert_eq!((supports[0].issue, drawn.width_mm, drawn.clearance_mm), (None, 2.0, 6.0));
        let narrow = RaisedOverrides { width_mm: Some(1.2), ..higher };
        let (_, supports) = build(&edited(narrow));
        assert_eq!(supports[0].raised.map(|raised| raised.width_mm), Some(1.2));
    }

    /// The one plate of `art` with today's raised connectors, checked to be one closed solid.
    fn fitted(art: &LabelMap, settings: &PlateSettings) -> (RaisedReport, Vec<SupportDrawing>) {
        let settings = PlateSettings {
            raised_connectors: settings.raised_connectors.or(Some(RaisedSettings::default())),
            ..settings.clone()
        };
        let plate = build_plates(art, &settings, &[PAPER]).unwrap().remove(0);
        let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        (check_plate(&plate, &settings).unwrap().raised_connectors.unwrap(), plate.support_drawings())
    }

    fn width(support: &SupportDrawing) -> f64 {
        support.raised.unwrap().width_mm
    }

    /// Art `size` tenths of a millimetre square: an opening round an island, each given by
    /// its corners.
    fn island(size: u32, [x0, y0, x1, y1]: [u32; 4], [a0, b0, a1, b1]: [u32; 4]) -> LabelMap {
        map(size, size, move |x, y| {
            (x0..x1).contains(&x) && (y0..y1).contains(&y) && !((a0..a1).contains(&x) && (b0..b1).contains(&y))
        })
    }

    #[test]
    fn connectors_grow_where_there_is_room_and_stay_modest_where_there_is_not() {
        // A 5 mm opening round a 20 mm island.
        let roomy = island(400, [50, 50, 350, 350], [100, 100, 300, 300]);
        let (report, supports) = fitted(&roomy, &plain());
        assert_eq!((report.count, report.single_support_islands.len()), (3, 0));
        for support in &supports {
            assert_eq!((width(support), support.foot_flares_mm), (1.6, Some([0.8, 0.8])), "{support:?}");
            // Each foot stands 1.5 mm back from the opening.
            assert_eq!(support.gap_mm, Some(8.0));
        }

        // Asked for more, they take it. A 2.4 mm island gives them less.
        let wide = RaisedSettings { width_mm: 3.0, ..RaisedSettings::default() };
        let wide = PlateSettings { raised_connectors: Some(wide), ..plain() };
        assert!(fitted(&roomy, &wide).1.iter().all(|support| width(support) > 2.9));
        let small = island(400, [150, 150, 250, 250], [188, 188, 212, 212]);
        let (report, supports) = fitted(&small, &wide);
        assert_eq!((report.count, report.single_support_islands.len()), (2, 0));
        assert!(supports.iter().all(|support| (1.2..2.4).contains(&width(support))), "{supports:?}");
        // One that asks for less than the least keeps to it.
        let thin = RaisedSettings { width_mm: 0.8, ..RaisedSettings::default() };
        let thin = PlateSettings { raised_connectors: Some(thin), ..plain() };
        assert!(fitted(&roomy, &thin).1.iter().all(|support| width(support) < 0.9));
    }

    #[test]
    fn sloped_roofs_share_a_pillar_on_a_small_island() {
        // 3 mm across, with 3 mm of opening on two sides and 7 mm on the others.
        let art = island(200, [55, 15, 145, 185], [85, 85, 115, 115]);
        for roof in [RoofProfile::Triangular, RoofProfile::Teardrop, RoofProfile::Flat] {
            for (normal_roof, smooth_joins) in [(true, true), (true, false), (false, true), (false, false)] {
                let raised = RaisedSettings { roof, normal_roof, smooth_joins, ..RaisedSettings::default() };
                let settings = PlateSettings { raised_connectors: Some(raised), ..plain() };
                let (report, supports) = fitted(&art, &settings);
                assert_eq!((report.count, report.single_support_islands.len()), (2, 0), "{raised:?}");
                // The two feet on the island are one, where one beam ends and the other begins.
                let (last, first) = (supports[0].ends[1], supports[1].ends[0]);
                assert_eq!([last[0] - first[0], last[1] - first[1]], [um(width(&supports[0])), 0], "{supports:?}");
            }
        }
    }

    #[test]
    fn editing_one_of_two_bridges_on_a_pillar_keeps_the_other() {
        let art = island(200, [55, 15, 145, 185], [85, 85, 115, 115]);
        let edit = |bridge: &SupportDrawing, ends: Ends, raised: RaisedOverrides| SupportEdit {
            paint: Colour(INK),
            kind: SupportKind::Raised,
            original: Some(bridge.ends),
            ends: Some(ends),
            raised: Some(raised).filter(|own| *own != RaisedOverrides::default()),
        };
        let own = RaisedOverrides::default();
        let higher = RaisedOverrides { clearance_mm: Some(6.0), ..own };
        for roof in [RoofProfile::Triangular, RoofProfile::Teardrop, RoofProfile::Flat] {
            let settings = PlateSettings {
                raised_connectors: Some(RaisedSettings { roof, ..RaisedSettings::default() }),
                ..plain()
            };
            let (_, before) = fitted(&art, &settings);
            let [a, b] = &before[..] else { panic!("{before:?}") };
            let held = |edits: Vec<SupportEdit>| {
                let placed = edits.len();
                let settings = PlateSettings { support_edits: edits, ..settings.clone() };
                let plate = build_plates(&art, &settings, &[PAPER]).unwrap().remove(0);
                let report = check_plate(&plate, &settings).unwrap();
                let raised = report.raised_connectors.unwrap();
                assert_eq!((raised.count, raised.single_support_islands.len()), (2, 0), "{:?}", settings.support_edits);
                assert_eq!(report.unplaced_supports, 0);
                let mesh = inspect(&plate.mesh(1.2).unwrap());
                assert!(mesh.is_closed() && mesh.pieces == 1, "{:?}: {mesh:?}", settings.support_edits);
                let supports = plate.support_drawings();
                assert_eq!(supports.iter().filter(|support| support.edit.is_some()).count(), placed);
                supports
            };
            for own in [
                higher,
                RaisedOverrides { clearance_mm: Some(4.0), beam_mm: Some(2.0), ..own },
                RaisedOverrides { beam_mm: Some(0.8), ..own },
                RaisedOverrides { width_mm: Some(1.2), ..own },
                RaisedOverrides { width_mm: Some(2.0), ..own },
                RaisedOverrides { roof: Some(RoofProfile::Flat), ..own },
                RaisedOverrides { roof: Some(RoofProfile::Teardrop), clearance_mm: Some(9.0), ..own },
            ] {
                // Whichever of the two is changed, the other stays exactly as it was.
                let supports = held(vec![edit(a, a.ends, own)]);
                assert_eq!((supports[0].ends, supports[1].ends, supports[1].raised), (a.ends, b.ends, b.raised));
                let supports = held(vec![edit(b, b.ends, own)]);
                assert_eq!((supports[0].ends, supports[1].ends, supports[1].raised), (b.ends, a.ends, a.raised));
                // And then the other one can be changed too, before or after it was checked.
                held(vec![edit(a, a.ends, own), edit(b, b.ends, higher)]);
                let first = PlateSettings { support_edits: vec![edit(a, a.ends, own)], ..settings.clone() };
                let plate = build_plates(&art, &first, &[PAPER]).unwrap().remove(0);
                assert_eq!(plate.support_issue_with(b.ends, None, Some(higher)).unwrap(), None);
                assert_eq!(plate.support_issue_with(a.ends, Some(0), Some(higher)).unwrap(), None);
            }
            // The far end can swing round, and a bridge can be drawn from either end.
            let [from, to] = a.ends;
            for swing in [-1_500, 300, 1_500] {
                let moved = [[from[0], from[1] + swing], to];
                held(vec![edit(a, moved, own)]);
                held(vec![edit(a, [moved[1], moved[0]], higher)]);
                held(vec![edit(a, moved, own), edit(b, [b.ends[1], b.ends[0]], higher)]);
            }
        }
    }

    #[test]
    fn the_original_placement_still_gives_way_to_a_bridge_on_the_same_pillar() {
        let art = island(200, [55, 15, 145, 185], [85, 85, 115, 115]);
        let settings =
            PlateSettings { raised_connectors: Some(RaisedSettings::EARLIER), spread_supports: false, ..plain() };
        let (_, before) = fitted(&art, &settings);
        let [from, to] = before.iter().map(|support| support.ends).find(|[a, b]| a[1] == b[1]).unwrap();
        // On from its foot on the island, or back from it, to the other side of the opening.
        let ends = if from[0] < 18_000 {
            [[to[0] - 1_200, to[1]], [to[0] + 6_400, to[1]]]
        } else {
            [[from[0] - 6_400, from[1]], [from[0] + 1_200, from[1]]]
        };
        let edit = SupportEdit {
            paint: Colour(INK),
            kind: SupportKind::Raised,
            original: None,
            ends: Some(ends),
            raised: None,
        };
        for (spread_supports, kept) in [(false, false), (true, true)] {
            let settings = PlateSettings { support_edits: vec![edit], spread_supports, ..settings.clone() };
            let (_, supports) = fitted(&art, &settings);
            assert_eq!(supports[0].issue, None, "{supports:?}");
            let in_line = |support: &&SupportDrawing| support.edit.is_none() && support.ends[0][1] == from[1];
            assert_eq!(supports.iter().any(|support| in_line(&support)), kept, "{supports:?}");
        }
    }

    #[test]
    fn a_bridge_drawn_across_another_still_takes_its_place() {
        let art = island(200, [55, 15, 145, 185], [85, 85, 115, 115]);
        let settings = plain();
        let (_, before) = fitted(&art, &settings);
        // Beside the first, over the same opening: they would run into each other.
        let ends = before[0].ends.map(|[x, y]| [x, y + 700]);
        let edit = SupportEdit {
            paint: Colour(INK),
            kind: SupportKind::Raised,
            original: None,
            ends: Some(ends),
            raised: None,
        };
        let settings = PlateSettings { support_edits: vec![edit], ..settings };
        let (report, supports) = fitted(&art, &settings);
        assert!(supports.iter().all(|support| support.ends != before[0].ends), "{supports:?}");
        assert!(supports.iter().any(|support| support.edit == Some(0) && support.issue.is_none()));
        assert_eq!(report.count, supports.len());
    }

    #[test]
    fn edits_to_fitted_connectors_keep_matching_their_suggestions() {
        let art = island(400, [50, 50, 350, 350], [100, 100, 300, 300]);
        let (_, suggested) = fitted(&art, &plain());
        let [from, to] = suggested[0].ends;
        let edited = |original, ends, own: Option<f64>| {
            let raised = own.map(|width| RaisedOverrides { width_mm: Some(width), ..RaisedOverrides::default() });
            let edit = SupportEdit { paint: Colour(INK), kind: SupportKind::Raised, original, ends, raised };
            PlateSettings { support_edits: vec![edit], ..plain() }
        };
        // Removing one leaves the others exactly as they were.
        let original = Some(suggested[0].ends);
        assert_eq!(fitted(&art, &edited(original, None, None)).1, suggested[1..]);
        // Moved a little it still fits its room, and a width of its own is kept exactly.
        let moved = [[from[0] + 300, from[1] + 300], [to[0] + 300, to[1] + 300]];
        for (own, expected) in [(None, 1.6), (Some(2.2), 2.2), (Some(1.4), 1.4)] {
            let (_, supports) = fitted(&art, &edited(original, Some(moved), own));
            assert_eq!((supports[0].ends, um(width(&supports[0]))), (moved, um(expected)));
            assert_eq!(supports[1..], suggested[1..]);
        }

        // On an island 1.5 mm across, a connector placed by hand is made narrower to fit,
        // but one told to be 1.6 mm wide is refused.
        let slim = island(400, [50, 50, 350, 350], [100, 192, 300, 207]);
        let ends = [[13_000, 30_050], [22_000, 30_050]];
        let place = |own| {
            let settings =
                PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..edited(None, Some(ends), own) };
            build_plates(&slim, &settings, &[PAPER]).unwrap()[0]
                .support_drawings()
                .into_iter()
                .find(|s| s.edit == Some(0))
                .unwrap()
        };
        let drawn = place(None);
        assert_eq!((drawn.issue, um(width(&drawn))), (None, 1_400));
        assert_eq!(place(Some(1.6)).issue, Some(SupportIssue::Landings));
    }

    #[test]
    fn a_connector_beside_an_opening_is_as_wide_as_it_must_be_to_reach_over_it() {
        // Along the edge of a 10 mm by 5 mm opening, 0.7 mm away.
        let art = map(400, 320, |x, y| (150..250).contains(&x) && (150..200).contains(&y));
        let place = |y| {
            let settings =
                PlateSettings { raised_connectors: Some(RaisedSettings::default()), spread_supports: false, ..plain() };
            let edit = SupportEdit {
                paint: Colour(INK),
                kind: SupportKind::Raised,
                original: None,
                ends: Some([[22_000, y], [38_000, y]]),
                raised: None,
            };
            let settings = PlateSettings { support_edits: vec![edit], ..settings };
            build_plates(&art, &settings, &[PAPER]).unwrap()[0].support_drawings().remove(0)
        };
        let drawn = place(27_700);
        assert_eq!((drawn.issue, um(width(&drawn))), (None, 1_600));
        assert_eq!(place(28_000).issue, Some(SupportIssue::Span));
    }

    #[test]
    fn raised_supports_hold_the_ring_without_blocking_the_work_face() {
        let art = map(200, 120, ring);
        let plain = plain();
        let original = &build_plates(&art, &plain, &[PAPER]).unwrap()[0];
        let mut settings = PlateSettings {
            raised_connectors: Some(RaisedSettings { warn_mm: 1.0, ..RaisedSettings::EARLIER }),
            ..plain
        };
        let raised = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        assert_eq!(raised.openings, original.openings);
        assert_eq!(
            paint_paths_json(std::slice::from_ref(raised), &settings, 12.0),
            paint_paths_json(std::slice::from_ref(original), &settings, 12.0)
        );
        let (report, problems) = inspect_plate(raised, &settings).unwrap();
        assert_eq!(
            report.raised_connectors.unwrap(),
            RaisedReport { count: 2, single_support_islands: vec![], long_spans: 2 }
        );
        assert_eq!(report.islands, []);
        // 5 mm clearance and a 1 mm beam.
        assert_eq!(report.height_with_supports_mm, Some(6.0));
        let mesh = inspect(&raised.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        assert_eq!(mesh.max_mm, [40.0, 32.0, 6.0]);

        // Move one suggestion to a diagonal, remove the other, and leave the new
        // support as the only one on the island.
        let drawn = plate_drawing(raised, &problems);
        assert!(drawn.supports.iter().all(|support| support.foot_flares_mm.is_some()));
        let ends = [[12_000, 16_000], [20_000, 17_200]];
        assert_eq!(raised.support_issue(ends, None), None);
        assert_eq!(raised.support_issue([[500, 4000], [5000, 4000]], None), Some(SupportIssue::Span));
        assert_eq!(raised.support_issue([[16_000, 16_000], [20_000, 17_000]], None), Some(SupportIssue::Landings));
        settings.support_edits = drawn
            .supports
            .iter()
            .enumerate()
            .map(|(i, support)| SupportEdit {
                paint: Colour(INK),
                kind: SupportKind::Raised,
                original: Some(support.ends),
                ends: (i == 0).then_some(ends),
                raised: None,
            })
            .collect();
        let moved = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        let (report, problems) = inspect_plate(moved, &settings).unwrap();
        assert_eq!(report.islands, []);
        let raised = report.raised_connectors.unwrap();
        assert_eq!((raised.count, raised.single_support_islands.len()), (1, 1));
        assert_eq!(moved.support_issue(ends, None), Some(SupportIssue::Conflict));
        assert_eq!(moved.support_issue(ends, Some(0)), None);
        assert_eq!(plate_drawing(moved, &problems).supports[0].edit, Some(0));
        let mesh = inspect(&moved.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");

        settings.margin_mm = 2.0;
        let resized = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        let (report, problems) = inspect_plate(resized, &settings).unwrap();
        assert_eq!(report.unplaced_supports, 1);
        assert_eq!(report.unmatched_suggestions, 2);
        let drawing = plate_drawing(resized, &problems);
        let unplaced = drawing.supports.iter().find(|item| item.issue == Some(SupportIssue::Landings)).unwrap();
        assert_eq!((unplaced.edit, unplaced.ends, unplaced.issue), (Some(0), ends, Some(SupportIssue::Landings)));
        assert_eq!(unplaced.path, "");
        let old_removal = drawing.supports.iter().find(|item| item.edit == Some(1)).unwrap();
        assert_eq!(old_removal.ends, settings.support_edits[1].original.unwrap());
        assert_eq!(old_removal.issue, Some(SupportIssue::Suggestion));
    }

    /// Plates of `art` with one support placed by hand, checked and meshed.
    fn placed_by_hand(art: &LabelMap, settings: &PlateSettings, ends: Ends) -> (Plate, PlateReport) {
        let kind = if settings.raised_connectors.is_some() { SupportKind::Raised } else { SupportKind::Flat };
        let edit = SupportEdit { paint: Colour(INK), kind, original: None, ends: Some(ends), raised: None };
        let settings = PlateSettings { support_edits: vec![edit], ..settings.clone() };
        let plate = build_plates(art, &settings, &[PAPER]).unwrap().remove(0);
        let report = check_plate(&plate, &settings).unwrap();
        assert_eq!(report.unplaced_supports, 0, "{report:?}");
        let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1 + report.islands.len(), "{mesh:?}");
        (plate, report)
    }

    /// The report of the plate of `art` with a flat bridge placed by hand and no others.
    fn placed_alone(art: &LabelMap, settings: &PlateSettings, ends: Ends) -> PlateReport {
        let suggested = build_plates(art, settings, &[PAPER]).unwrap()[0].support_drawings();
        let edit =
            |original, ends| SupportEdit { paint: Colour(INK), kind: SupportKind::Flat, original, ends, raised: None };
        let mut edits: Vec<_> = suggested.iter().map(|support| edit(Some(support.ends), None)).collect();
        edits.push(edit(None, Some(ends)));
        let settings = PlateSettings { support_edits: edits, ..settings.clone() };
        let report = check_plate(&build_plates(art, &settings, &[PAPER]).unwrap()[0], &settings).unwrap();
        assert_eq!((report.unplaced_supports, report.flat_bridges.as_ref().unwrap().count), (0, 1), "{report:?}");
        report
    }

    #[test]
    fn a_support_can_stiffen_one_piece_where_two_openings_meet() {
        // Two 10 mm openings touch at a corner, so the plate beside them does not.
        let art = map(400, 400, |x, y| {
            let square = |from: u32| (from..from + 100).contains(&x) && (from..from + 100).contains(&y);
            square(100) || square(200)
        });
        let across = [[25_000, 25_000], [35_000, 35_000]];
        for roof in [RoofProfile::Flat, RoofProfile::Triangular, RoofProfile::Teardrop] {
            let raised = RaisedSettings { roof, ..RaisedSettings::default() };
            let settings = PlateSettings { raised_connectors: Some(raised), ..plain() };
            let bare = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
            assert_eq!((bare.solid.len(), bare.support_drawings().len()), (1, 0), "nothing needs holding");
            assert_eq!(bare.support_issue(across, None), None);
            // Both feet on solid plate are not enough: it has to reach over an opening.
            assert_eq!(bare.support_issue([[3_000, 5_000], [9_000, 5_000]], None), Some(SupportIssue::Span));
            let (plate, report) = placed_by_hand(&art, &settings, across);
            assert_eq!(report.raised_connectors.unwrap().count, 1);
            assert_eq!(plate.support_drawings()[0].ends, across);
        }
        let settings = PlateSettings { bridge_width_mm: Some(1.2), ..plain() };
        let (plate, report) = placed_by_hand(&art, &settings, across);
        assert_eq!((report.flat_bridges.unwrap().count, plate.openings.len()), (1, 2), "the openings part");
    }

    #[test]
    fn a_support_can_cross_several_openings() {
        // Two 5 mm slots, 3 mm apart, with solid plate at their ends.
        let slots = map(300, 200, |x, y| (20..180).contains(&y) && ((50..100).contains(&x) || (130..180).contains(&x)));
        let ends = [[13_000, 20_000], [30_000, 20_000]];
        let raised = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..plain() };
        let (_, report) = placed_by_hand(&slots, &raised, ends);
        assert_eq!(report.raised_connectors.unwrap().count, 1);

        // An island 8 mm wide in a 20 mm opening: a flat bridge running through it holds
        // it from both sides, and a raised one passes over it.
        let ringed = map(300, 300, |x, y| {
            let square = |from: u32, to: u32| (from..to).contains(&x) && (from..to).contains(&y);
            square(50, 250) && !square(110, 190)
        });
        let ends = [[13_000, 25_000], [37_000, 25_000]];
        let flat = PlateSettings { bridge_width_mm: Some(1.2), ..plain() };
        let (_, report) = placed_by_hand(&ringed, &flat, ends);
        assert_eq!((report.islands.len(), report.flat_bridges.clone().unwrap().count), (0, 1), "{report:?}");
        assert_eq!(report.flat_bridges.unwrap().single_bridge_islands, []);
        let (_, report) = placed_by_hand(&ringed, &raised, ends);
        assert_eq!((report.islands.len(), report.raised_connectors.unwrap().count), (1, 1), "still loose");
    }

    #[test]
    fn islands_in_a_row_on_one_bridge_hold_each_other_in_turn() {
        // Three islands 4 mm wide in a 30 mm opening, along one flat bridge.
        let row = map(400, 200, |x, y| {
            (50..350).contains(&x)
                && (50..150).contains(&y)
                && !([100, 180, 260].iter().any(|&from| (from..from + 40).contains(&x)) && (80..120).contains(&y))
        });
        let flat = PlateSettings { bridge_width_mm: Some(1.2), spread_supports: false, ..plain() };
        let single = |ends| placed_alone(&row, &flat, ends).flat_bridges.unwrap().single_bridge_islands.len();
        // From rim to rim, each island is held from both sides.
        assert_eq!(single([[13_000, 20_000], [47_000, 20_000]]), 0);
        // Stopping on the last island, only the one before it holds that one, and through
        // it the others too hang from one side.
        assert_eq!(single([[13_000, 20_000], [39_000, 20_000]]), 3);
    }

    #[test]
    fn a_fill_plate_reports_a_speck_its_bridge_covers() {
        // A bridge 2 mm wide runs over a 0.6 mm speck, which the fill plate cannot hold.
        let art = map(200, 200, |x, y| {
            (50..150).contains(&x) && (50..150).contains(&y) && !((97..103).contains(&x) && (97..103).contains(&y))
        });
        let settings = PlateSettings { bridge_width_mm: Some(2.0), fill_overlap_mm: Some(1.0), ..plain() };
        let (_, report) = placed_by_hand(&art, &settings, [[13_000, 20_000], [27_000, 20_000]]);
        assert_eq!(report.islands, [], "the bridge holds the speck");
        assert_eq!(report.fill.unwrap().islands.len(), 1);
    }

    #[test]
    fn a_long_manual_connector_steps_in_from_both_landings() {
        let art = map(1200, 100, |x, y| {
            (40..1160).contains(&x) && (2..98).contains(&y) && !((584..616).contains(&x) && (32..68).contains(&y))
        });
        let settings = PlateSettings {
            raised_connectors: Some(RaisedSettings { warn_mm: 35.0, ..RaisedSettings::EARLIER }),
            support_edits: vec![SupportEdit {
                paint: Colour(INK),
                kind: SupportKind::Raised,
                original: None,
                ends: Some([[12_000, 15_000], [69_900, 15_000]]),
                raised: None,
            }],
            ..plain()
        };
        let plate = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        let (report, problems) = inspect_plate(plate, &settings).unwrap();
        assert_eq!(report.unplaced_supports, 0);
        assert_eq!(report.raised_connectors.unwrap().long_spans, 1);
        assert_eq!(report.height_with_supports_mm, Some(14.0));
        let drawing = plate_drawing(plate, &problems);
        let manual = drawing.supports.iter().find(|support| support.edit == Some(0)).unwrap();
        assert!((manual.span_mm - 39.5).abs() < 0.001, "{manual:?}");
        let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        assert_eq!(mesh.max_mm[2], 14.0);
    }

    #[test]
    fn shaped_roofs_close_diagonal_connectors_at_the_reported_height() {
        let art = map(120, 120, |x, y| {
            (10..110).contains(&x) && (10..110).contains(&y) && !((40..80).contains(&x) && (40..80).contains(&y))
        });
        let ends = [[8_000, 13_500], [15_000, 15_000]];
        let mut settings = PlateSettings { raised_connectors: Some(RaisedSettings::default()), ..plain() };
        let plain = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        let openings = plain.openings.clone();
        let mut previous_height = 0.0;
        for roof in [RoofProfile::Triangular, RoofProfile::Teardrop] {
            let raised = RaisedOverrides {
                width_mm: Some(0.901),
                clearance_mm: Some(5.3),
                beam_mm: Some(0.7),
                roof: Some(roof),
            };
            assert_eq!(plain.support_issue_with(ends, None, Some(raised)).unwrap(), None);
            settings.support_edits = vec![SupportEdit {
                paint: Colour(INK),
                kind: SupportKind::Raised,
                original: None,
                ends: Some(ends),
                raised: Some(raised),
            }];
            let plate = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
            let (report, problems) = inspect_plate(plate, &settings).unwrap();
            let drawing = plate_drawing(plate, &problems);
            let support = drawing.supports.iter().find(|s| s.edit == Some(0)).unwrap();
            assert_eq!(support.issue, None);
            assert_eq!(support.feet_path.matches('M').count(), 2);
            assert_eq!(support.raised.unwrap().width_mm.to_bits(), 0.901f64.to_bits());
            assert_eq!(support.span_mm.to_bits(), 0.0f64.to_bits());
            assert_eq!(plate.openings, openings);
            let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
            assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
            let height = report.height_with_supports_mm.unwrap();
            assert!((mesh.max_mm[2] - height).abs() < 1e-9);
            assert!(height > previous_height);
            previous_height = height;
        }
    }

    #[test]
    fn a_chamfer_and_mark_shape_the_spray_face_while_the_bottom_stays_clear() {
        let art = map(200, 120, ring);
        let mut settings = PlateSettings {
            finish: FinishSettings { chamfer_mm: 0.35, mark: Mark::Ral, ..FinishSettings::BARE },
            ..plain()
        };
        let original = &build_plates(&art, &plain(), &[PAPER]).unwrap()[0];
        let plate = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        assert_eq!(plate.openings, original.openings);
        assert!(area_mm2(plate.finish.top_openings.as_ref().unwrap()) > area_mm2(&plate.openings));
        let (report, problems) = inspect_plate(plate, &settings).unwrap();
        let matched = report.ral.unwrap();
        let mark = report.mark.unwrap();
        assert_eq!(matched.code, 9005);
        assert_eq!(mark.text, "9005");
        assert!(mark.applied);
        let drawing = plate_drawing(plate, &problems);
        assert!(drawing.chamfer.unwrap().starts_with('M') && drawing.mark.starts_with('M'));
        let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 2, "{mesh:?}");
        assert!(mesh.volume_mm3 < inspect(&original.mesh(1.2).unwrap()).volume_mm3);
        assert_eq!(mesh.max_mm, [40.0, 32.0, 1.2]);

        // A narrow margin cannot hold the digits. The plate still exports.
        settings.margin_mm = 2.0;
        let small = &build_plates(&art, &settings, &[PAPER]).unwrap()[0];
        assert!(!check_plate(small, &settings).unwrap().mark.unwrap().applied);
        assert_eq!(small.finish.engraving, Shapes::new());
        assert!(inspect(&small.mesh(settings.thickness_mm).unwrap()).is_closed());
    }

    #[test]
    fn a_chamfer_does_not_pinch_the_web_between_letters() {
        use crate::artwork::{ArtworkSettings, Size, label_drawing};
        use crate::drawing::text_drawing;

        let fonts = [include_bytes!("../../../fonts/NotoSans-Bold.ttf").as_slice()];
        let drawing = text_drawing("Stencilator", &fonts, 10.0, [0; 3]).unwrap();
        let art =
            label_drawing(&drawing, &ArtworkSettings { size: Size::Natural, ..ArtworkSettings::default() }).unwrap();
        let original = &build_plates(&art, &plain(), &[[255; 3]]).unwrap()[0];
        let settings = PlateSettings { finish: FinishSettings { chamfer_mm: 0.7, ..FinishSettings::BARE }, ..plain() };
        let plate = &build_plates(&art, &settings, &[[255; 3]]).unwrap()[0];
        assert_eq!(plate.openings, original.openings);
        assert!(check_plate(plate, &settings).unwrap().chamfer_limited);
        assert!(area_mm2(plate.finish.top_openings.as_ref().unwrap()) > area_mm2(&plate.openings));
        let mesh = inspect(&plate.mesh(settings.thickness_mm).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == original.solid.len(), "{mesh:?}");
    }

    #[test]
    fn overlap_follows_coat_order_without_renumbering_or_painting_a_skipped_colour() {
        let art = map(80, 60, |x, _| x < 40);
        let settings = plain();
        let base = build_plates(&art, &settings, &[]).unwrap();
        let settings = PlateSettings {
            paint_order: vec![PAPER, INK],
            finish: FinishSettings { overlap_mm: 0.5, ..FinishSettings::BARE },
            ..settings
        };
        let ordered = build_plates(&art, &settings, &[]).unwrap();
        let [earlier, later] = ordered.as_slice() else { panic!("two coats") };
        assert_eq!(earlier.file_name(), base[1].file_name());
        assert_eq!(later.file_name(), base[0].file_name());
        assert_eq!(later.openings, base[0].openings);
        let extension = difference(&earlier.openings, &base[1].openings);
        assert!(area_mm2(&extension) > 1.0);
        assert_eq!(difference(&extension, &later.openings), Shapes::new());
        assert_eq!(difference(&base[1].openings, &earlier.openings), Shapes::new());
        assert!(!check_plate(earlier, &settings).unwrap().overlap_limited);
        let paths: serde_json::Value = serde_json::from_str(&paint_paths_json(&ordered, &settings, 6.0)).unwrap();
        assert_eq!(paths[0]["paint"], 1);
        assert_eq!(paths[1]["paint"], 0);
        let skipped = build_plates(&art, &settings, &[INK]).unwrap();
        assert_eq!(skipped[0].openings, base[1].openings);
    }

    #[test]
    fn coats_go_on_lightest_first_and_overlap_tucks_light_paint_under_dark() {
        let art = map(80, 60, |x, _| x < 40);
        let lightest = PlateSettings { finish: FinishSettings::BARE, ..PlateSettings::default() };
        let plates = build_plates(&art, &lightest, &[]).unwrap();
        // The palette stays darkest first, so the plates keep their numbers and names.
        let named: Vec<_> = plates.iter().map(|plate| (plate.coat, plate.file_name())).collect();
        assert_eq!(named, [(1, "plate-02-fafafa.stl".to_owned()), (2, "plate-01-141414.stl".to_owned())]);
        assert_eq!(check_plate(&plates[0], &lightest).unwrap().coat, 1);
        // As made before, darkest first.
        let darkest = build_plates(&art, &plain(), &[]).unwrap();
        assert_eq!(darkest.iter().map(|plate| (plate.paint, plate.coat)).collect::<Vec<_>>(), [(0, 1), (1, 2)]);
        // A placed paint comes first, and the rest follow lightest first.
        let three = LabelMap { palette: vec![INK, [128; 3], PAPER], ..map(90, 30, |_, _| false) };
        let three = LabelMap { labels: (0..90 * 30).map(|i| u8::try_from(i % 90 / 30).unwrap()).collect(), ..three };
        let placed = PlateSettings { paint_order: vec![INK], ..lightest.clone() };
        let coats: Vec<_> = build_plates(&three, &placed, &[]).unwrap().iter().map(|plate| plate.paint).collect();
        assert_eq!(coats, [0, 2, 1]);
        // Overlap reaches from the lighter, earlier coat under the darker one.
        let overlapping =
            PlateSettings { finish: FinishSettings { overlap_mm: 0.5, ..FinishSettings::BARE }, ..lightest };
        let [light, dark] = build_plates(&art, &overlapping, &[]).unwrap().try_into().unwrap();
        assert_eq!(dark.openings, darkest[0].openings);
        assert!(area_mm2(&difference(&light.openings, &darkest[1].openings)) > 1.0);
    }

    #[test]
    fn a_coat_mark_is_large_with_the_plate_number_and_shrinks_to_fit() {
        let art = map(400, 120, ring);
        let marked = |margin_mm, match_ral| {
            let settings = PlateSettings {
                margin_mm,
                finish: FinishSettings { match_ral, ..FinishSettings::default() },
                ..PlateSettings::default()
            };
            let plate = build_plates(&art, &settings, &[PAPER]).unwrap().remove(0);
            let mark = check_plate(&plate, &settings).unwrap().mark.unwrap();
            let height = bounds(&plate.finish.engraving).map_or(0, |(lo, hi)| hi.y - lo.y);
            (mark.text, mark.applied, height)
        };
        // A 6.2 mm coat number with 3.1 mm digits beside it, and the RAL code when matched.
        assert_eq!(marked(10.0, false), ("1 P1".to_owned(), true, 6_200));
        assert_eq!(marked(10.0, true), ("1 P1 9005".to_owned(), true, 6_200));
        // A narrower margin takes the small size, then nothing.
        assert_eq!(marked(5.0, false), ("1 P1".to_owned(), true, 3_100));
        assert_eq!(marked(2.0, false), ("1 P1".to_owned(), false, 0));
        // A plate 21 mm wide drops the RAL code, which would need 22 mm.
        let narrow = map(10, 120, |x, y| x > 2 && x < 8 && y > 10 && y < 110);
        let settings = PlateSettings {
            finish: FinishSettings { match_ral: true, ..FinishSettings::default() },
            ..PlateSettings::default()
        };
        let plate = build_plates(&narrow, &settings, &[PAPER]).unwrap().remove(0);
        let mark = check_plate(&plate, &settings).unwrap().mark.unwrap();
        assert_eq!((mark.text.as_str(), mark.applied), ("1 P1", true));
        assert!(inspect(&plate.mesh(settings.thickness_mm).unwrap()).is_closed());
        // The colour's name follows what else is asked for, and is left off first.
        let named = |art: &LabelMap, margin_mm, mark, match_ral| {
            let finish = FinishSettings { mark, match_ral, mark_name: true, ..FinishSettings::BARE };
            let settings = PlateSettings { margin_mm, finish, ..PlateSettings::default() };
            let plate = build_plates(art, &settings, &[PAPER]).unwrap().remove(0);
            assert!(inspect(&plate.mesh(settings.thickness_mm).unwrap()).is_closed());
            let report = check_plate(&plate, &settings).unwrap();
            let mark = report.mark.unwrap();
            assert!(mark.applied);
            (report.colour_name, mark.text, mark.name_left_off)
        };
        assert_eq!(named(&art, 10.0, Mark::Coat, false), ("Black", "1 P1 BLACK".to_owned(), None));
        assert_eq!(named(&art, 10.0, Mark::Coat, true), ("Jet black", "1 P1 9005 JET BLACK".to_owned(), None));
        assert_eq!(named(&art, 5.0, Mark::Coat, true).1, "1 P1 9005 JET BLACK");
        assert_eq!(named(&art, 10.0, Mark::Number, false).1, "1 BLACK");
        assert_eq!(named(&art, 10.0, Mark::Ral, false).1, "9005 JET BLACK");
        assert_eq!(named(&narrow, 10.0, Mark::Coat, false), ("Black", "1 P1".to_owned(), Some("BLACK".to_owned())));
        // The plate number alone, as made before, is unchanged.
        let numbered =
            PlateSettings { finish: FinishSettings { mark: Mark::Number, ..FinishSettings::BARE }, ..plain() };
        let plate = build_plates(&art, &numbered, &[PAPER]).unwrap().remove(0);
        assert_eq!(check_plate(&plate, &numbered).unwrap().mark.unwrap().text, "1");
        assert_eq!(bounds(&plate.finish.engraving).map(|(lo, hi)| hi.y - lo.y), Some(3_100));
    }

    #[test]
    fn thin_webs_and_narrow_openings_are_found_and_corners_are_not() {
        // Two square openings 0.3 mm apart, two 0.8 mm apart, and a slit 0.3 mm wide.
        let ink = |x: u32, y: u32| {
            let square = |x0: u32| (x0..x0 + 40).contains(&x) && (20..60).contains(&y);
            square(10) || square(53) || square(101) || ((150..190).contains(&x) && (38..41).contains(&y))
        };
        let plate = &build_plates(&map(200, 80, ink), &plain(), &[PAPER]).unwrap()[0];
        let report = check_plate(plate, &plain()).unwrap();
        assert_eq!(report.thin_webs.len(), 1, "{report:?}");
        let web = report.thin_webs[0];
        // Between x = 5 and 5.3 mm on the artwork, 10 mm in from the plate's edge.
        assert!((web.x_mm + web.width_mm / 2.0 - 15.15).abs() < 0.05, "{web:?}");
        assert!((web.height_mm - 4.0).abs() < 0.3, "{web:?}");
        assert_eq!(report.narrow_openings.len(), 1, "{report:?}");
        assert!((report.narrow_openings[0].width_mm - 4.0).abs() < 0.2, "{report:?}");
        // The shapes are the narrow parts themselves: the web is 0.3 mm wide, not a box.
        let (_, problems) = inspect_plate(plate, &plain()).unwrap();
        assert_eq!((problems.thin_webs.len(), problems.narrow_openings.len()), (1, 1));
        let web_area = area_mm2(&problems.thin_webs);
        assert!(web_area > 0.5 && web_area < 1.5, "{web_area}");
        // Squares that touch at a corner make a point narrower than anything, but a harmless one.
        let corners = |x: u32, y: u32| {
            let square = |x0: u32, y0: u32| (x0..x0 + 40).contains(&x) && (y0..y0 + 40).contains(&y);
            square(10, 10) || square(50, 50) || square(90, 10)
        };
        let touching = &build_plates(&map(140, 100, corners), &plain(), &[]).unwrap();
        for plate in touching {
            let report = check_plate(plate, &plain()).unwrap();
            assert!(report.thin_webs.is_empty() && report.narrow_openings.is_empty(), "{report:?}");
        }
        // With lower limits nothing is reported.
        let lenient = PlateSettings { min_web_mm: 0.2, min_opening_mm: 0.2, ..plain() };
        let report = check_plate(plate, &lenient).unwrap();
        assert!(report.thin_webs.is_empty() && report.narrow_openings.is_empty(), "{report:?}");
    }

    #[test]
    fn large_plates_do_not_fit_the_bed() {
        let map = LabelMap { width: 2400, height: 1000, cell_um: 100, palette: vec![INK], labels: vec![0; 2_400_000] };
        let settings = plain();
        let plate = &build_plates(&map, &settings, &[]).unwrap()[0];
        // 260 by 120 mm with the margins.
        let report = check_plate(plate, &settings).unwrap();
        assert!(!report.fits_bed);
        assert_eq!(report.bed_fit, BedFit::TooLarge);
        let turned = check_plate(plate, &PlateSettings { bed_mm: (150.0, 300.0), ..settings.clone() }).unwrap();
        assert!(turned.fits_bed);
        assert_eq!(turned.bed_fit, BedFit::QuarterTurn);
        let drawn = check_plate(plate, &PlateSettings { bed_mm: (260.0, 120.0), ..settings }).unwrap();
        assert_eq!(drawn.bed_fit, BedFit::AsDrawn);
    }

    #[test]
    fn mistakes_are_explained() {
        let map = map(10, 10, |x, _| x < 5);
        assert_eq!(build_plates(&map, &plain(), &[INK, PAPER]).unwrap(), Vec::<Plate>::new());
        let message =
            |settings: PlateSettings, skip: &[Rgb]| build_plates(&map, &settings, skip).unwrap_err().to_string();
        let narrow = PlateSettings { margin_mm: 1.0, ..plain() };
        assert_eq!(message(narrow, &[INK, PAPER]), "The margin must be between 2 and 100 mm.");
        let thin = PlateSettings { thickness_mm: 0.1, ..plain() };
        assert_eq!(message(thin, &[]), "The stencil thickness must be between 0.2 and 20 mm.");
    }
}
