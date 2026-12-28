//! Flat and raised supports, with manual edits replayed against the current plate.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::bridges::{Bridge, Layout, grow, holds, suggestions};
use crate::colour::Rgb;
use crate::geometry::{Corners, Point, Shape, Shapes, bounds, difference, intersection, mm, offset, svg_path, um};
use crate::mesh::{ALIGN_UM, Attachment, Slab};
use crate::project::Colour;

/// Maximum number of manually edited supports in a project.
pub const MAX_SUPPORT_EDITS: usize = 512;
pub(super) const STEP: i32 = 200;
const FOOT_FLARE: i32 = 2 * STEP;
/// The wider flares tried where connectors fit their room, widest first.
const WIDER_FLARES: [i32; 2] = [4 * STEP, 3 * STEP];
const SHORT_SPAN: i32 = 30_000;
const MAX_REACH: i32 = 8_000;
/// The least distance from a raised foot to the opening it leans over, as before format 10.
const LEAST_SETBACK: i32 = 100;
/// Where there's room, spread placement sets raised feet this far back from the opening,
/// so spray reaches the edge under the beam.
const SETBACK: i32 = 1_000;
/// How far back they go where connectors fit their room.
const ROOMY_SETBACK: i32 = 1_500;
/// The width at which connectors that fit their room are chosen, and the least they get
/// when the project asks for more.
const LEAST_FITTED_WIDTH: i32 = 1_200;
/// How much wider a suggested connector is tried when it is a piece's only support.
const SOLE_WIDENING: [i32; 2] = [800, 400];
/// The widest connector the settings allow.
const MAX_WIDTH: i32 = 5_000;
/// The least length along either side of a pillar that two supports share.
const LEAST_PILLAR: i64 = 400;

/// The shape above a raised connector's clearance, along its span.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum RoofProfile {
    /// A flat beam, with stepped shoulders on long spans.
    #[default]
    Flat,
    /// Two 45-degree slopes meeting at the middle.
    Triangular,
    /// Rounded shoulders leading into a 45-degree peak.
    Teardrop,
}

impl RoofProfile {
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's field predicate takes a reference")]
    pub(crate) fn is_flat(&self) -> bool {
        *self == Self::Flat
    }
}

/// Settings for raised connectors. All dimensions are trial settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
#[allow(clippy::struct_excessive_bools, reason = "each one a choice that older projects made without")]
pub struct RaisedSettings {
    /// Width of the beam and square landings.
    pub width_mm: f64,
    /// Minimum clearance below the beam, from the work face at z = 0.
    pub clearance_mm: f64,
    /// Thickness of the beam. See `normal_roof` for sloped roofs.
    pub beam_mm: f64,
    /// Report free spans longer than this.
    pub warn_mm: f64,
    /// Shape of the ceiling across the opening. Omitted for a flat beam.
    #[serde(default, skip_serializing_if = "RoofProfile::is_flat")]
    pub roof: RoofProfile,
    /// Measure sloped roof thickness normal to the profile, not vertically.
    /// An older saved project without this field keeps its original roof.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub normal_roof: bool,
    /// Widen the base of each raised foot where there's enough solid material.
    /// Older saved projects without this field retain their plain feet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chamfer_feet: bool,
    /// Use a continuous foot bevel and carry the sloped roof to the outer pillar walls.
    /// Saved projects without this setting retain their original joins.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smooth_joins: bool,
    /// Fit each connector to its surroundings: up to `width_mm` wide where there's room and
    /// down to 1.2 mm where there isn't, with feet that flare and stand back further.
    /// Saved projects without this setting keep every connector at `width_mm`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fit_to_room: bool,
}

impl Default for RaisedSettings {
    fn default() -> Self {
        Self {
            width_mm: 1.6,
            clearance_mm: 5.0,
            beam_mm: 1.4,
            warn_mm: 40.0,
            roof: RoofProfile::Triangular,
            normal_roof: true,
            chamfer_feet: true,
            smooth_joins: true,
            fit_to_room: true,
        }
    }
}

impl RaisedSettings {
    /// The defaults before connectors fitted their room, which older projects keep.
    #[cfg(test)]
    pub(crate) const EARLIER: Self = Self {
        width_mm: 1.2,
        clearance_mm: 5.0,
        beam_mm: 1.0,
        warn_mm: 40.0,
        roof: RoofProfile::Flat,
        normal_roof: true,
        chamfer_feet: true,
        smooth_joins: true,
        fit_to_room: false,
    };

    pub(super) fn check(self) -> Result<(), Error> {
        for (label, value, min, max) in [
            ("connector width", self.width_mm, 0.6, mm(MAX_WIDTH)),
            ("connector clearance", self.clearance_mm, 0.4, 30.0),
            ("beam thickness", self.beam_mm, 0.4, 5.0),
            ("span warning", self.warn_mm, 1.0, 200.0),
        ] {
            if !(min..=max).contains(&value) {
                return Err(Error::Settings(format!("The {label} must be between {min} and {max} mm.")));
            }
        }
        Ok(())
    }

    pub(super) fn check_clearance(self, thickness: i32) -> Result<(), Error> {
        if um(self.clearance_mm) - thickness < STEP {
            return Err(Error::Settings(
                "The connector clearance from the work must be at least 0.2 mm above the top of the plate.".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Local dimensions for one raised connector. Omitted values follow the project settings.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct RaisedOverrides {
    /// Width of the beam and feet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    /// Minimum clearance from the work face.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance_mm: Option<f64>,
    /// Thickness measured as in the project's raised connector settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam_mm: Option<f64>,
    /// Shape of the ceiling across the opening.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roof: Option<RoofProfile>,
}

impl RaisedOverrides {
    fn apply(self, base: RaisedSettings) -> RaisedSettings {
        RaisedSettings {
            width_mm: self.width_mm.unwrap_or(base.width_mm),
            clearance_mm: self.clearance_mm.unwrap_or(base.clearance_mm),
            beam_mm: self.beam_mm.unwrap_or(base.beam_mm),
            roof: self.roof.unwrap_or(base.roof),
            ..base
        }
    }
}

/// Supports for one way of printing and painting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SupportKind {
    /// A bridge cut out of the opening at the work face.
    Flat,
    /// A beam held above the work by two feet.
    Raised,
}

/// The two outside ends of a support, in micrometres from the plate's bottom-left.
pub type Ends = [[i32; 2]; 2];

/// Remove or move a suggestion at these exact ends, or add a new support.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "project-schema", derive(schemars::JsonSchema))]
pub struct SupportEdit {
    /// Source paint, independent of the coat order and of any RAL match.
    pub paint: Colour,
    /// Manual changes to one kind do not alter suggestions for the other kind.
    pub kind: SupportKind,
    /// The suggestion to suppress, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Ends>,
    /// The edited ends, if any. A removal has only the original ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Ends>,
    /// Dimensions that this raised connector does not inherit from the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raised: Option<RaisedOverrides>,
}

pub(super) fn check_edits(edits: &[SupportEdit]) -> Result<(), Error> {
    if edits.len() > MAX_SUPPORT_EDITS {
        return Err(Error::Settings(format!("A project may store at most {MAX_SUPPORT_EDITS} support edits.")));
    }
    for edit in edits {
        if edit.original.is_none() && edit.ends.is_none() {
            return Err(Error::Settings("A support edit needs original or new ends.".to_owned()));
        }
        if edit.original.into_iter().chain(edit.ends).flatten().flatten().any(|v| !(-(1 << 30)..=1 << 30).contains(&v))
        {
            return Err(Error::Settings("A support coordinate is too far from the plate.".to_owned()));
        }
        if let Some(raised) = edit.raised {
            if edit.kind != SupportKind::Raised || edit.ends.is_none() {
                return Err(Error::Settings("Only a placed raised connector can have its own dimensions.".to_owned()));
            }
            raised.apply(RaisedSettings::default()).check()?;
        }
    }
    Ok(())
}

/// Why an edited support cannot go on the plate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportIssue {
    /// The full landing must fit on solid material at each end.
    Landings,
    /// A support must reach across an opening.
    Span,
    /// The support would meet another manual support.
    Conflict,
    /// The connector needs room above the top of the plate.
    Clearance,
    /// The saved removal no longer matches an automatic suggestion.
    Suggestion,
}

impl SupportIssue {
    /// Stable code for the interface to explain in its own language.
    pub fn code(self) -> &'static str {
        match self {
            Self::Landings => "landings",
            Self::Span => "span",
            Self::Conflict => "conflict",
            Self::Clearance => "clearance",
            Self::Suggestion => "suggestion",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Beam {
    ends: Ends,
    length: f64,
    width: i32,
    /// How far each foot reaches from its end, along the beam.
    depth: i32,
}

impl Beam {
    fn new(ends: Ends, width: i32) -> Self {
        let [[x0, y0], [x1, y1]] = ends;
        let length = libm::hypot(f64::from(x1) - f64::from(x0), f64::from(y1) - f64::from(y0));
        Self { ends, length, width, depth: width }
    }

    /// The same beam and feet made wider, with the feet no deeper, so they keep their
    /// distance from the opening.
    fn widened(self, width: i32) -> Self {
        Self { width, ..self }
    }

    #[allow(clippy::cast_possible_truncation, reason = "the ends were checked against the plate's bounds")]
    fn point(self, along: f64, across: f64) -> Point {
        let [[x0, y0], [x1, y1]] = self.ends;
        let ux = (f64::from(x1) - f64::from(x0)) / self.length;
        let uy = (f64::from(y1) - f64::from(y0)) / self.length;
        Point::new(
            (f64::from(x0) + ux * along - uy * across).round_ties_even() as i32,
            (f64::from(y0) + uy * along + ux * across).round_ties_even() as i32,
        )
    }

    fn sides(self, along: f64) -> [Point; 2] {
        let half = f64::from(self.width / 2);
        let other = f64::from(self.width) - half;
        [self.point(along, -half), self.point(along, other)]
    }

    fn section(self, from: f64, to: f64) -> Shape {
        let [a, d] = self.sides(from);
        let [b, c] = self.sides(to);
        vec![vec![a, b, c, d]]
    }

    fn outline(self) -> Shape {
        self.section(0.0, self.length)
    }

    fn feet(self, depth: i32) -> [Shape; 2] {
        [self.foot(0, depth, 0), self.foot(1, depth, 0)]
    }

    fn foot(self, end: usize, depth: i32, flare: i32) -> Shape {
        let (depth, flare) = (f64::from(depth), f64::from(flare));
        // Widen to the sides and away from the opening, not into the span.
        let (from, to) = if end == 0 { (-flare, depth) } else { (self.length - depth, self.length + flare) };
        if flare == 0.0 {
            return self.section(from, to);
        }
        let left = -f64::from(self.width / 2) - flare;
        let right = f64::from(self.width - self.width / 2) + flare;
        vec![vec![self.point(from, left), self.point(to, left), self.point(to, right), self.point(from, right)]]
    }

    /// The same beam, told from its other end.
    fn reversed(self) -> Self {
        Self { ends: [self.ends[1], self.ends[0]], ..self }
    }

    /// The same beam, told so that it leads to this end.
    fn towards(self, end: usize) -> Self {
        if end == 1 { self } else { self.reversed() }
    }

    /// Where the foot at the last end begins, along the beam.
    fn last_foot(self) -> f64 {
        self.length - f64::from(self.depth)
    }

    fn span(self, landing: i32) -> i32 {
        #[allow(clippy::cast_possible_truncation, reason = "the checked span is shorter than the plate diagonal")]
        let span = (self.length - 2.0 * f64::from(landing)).round_ties_even() as i32;
        span
    }
}

/// Where a support ends on a pillar that another one starts from.
#[derive(Debug, Clone, PartialEq)]
struct Joint {
    /// The other support's place in the list, and which of its ends it is.
    with: (usize, usize),
    /// The pillar they share, in place of a foot of each.
    pillar: Shape,
}

/// The pillar between two supports, from the inside of the last foot of one to the inside
/// of the first foot of the next, or `None` where they do not carry on from each other.
/// It takes in a change of width or direction, so either support can be edited alone.
fn shared_pillar(from: Beam, to: Beam) -> Option<Shape> {
    let along = |beam: Beam| {
        let [[x0, y0], [x1, y1]] = beam.ends.map(|end| end.map(f64::from));
        [(x1 - x0) / beam.length, (y1 - y0) / beam.length]
    };
    let ([from_x, from_y], [to_x, to_y]) = (along(from), along(to));
    // At most 60 degrees apart.
    if from_x * to_x + from_y * to_y < 0.5 {
        return None;
    }
    let ([near, far], [next_near, next_far]) = (from.sides(from.last_foot()), to.sides(f64::from(to.depth)));
    let corners = [near, next_near, next_far, far];
    let side = |i: usize| {
        let (start, end) = (corners[i % 4], corners[(i + 1) % 4]);
        [i64::from(end.x) - i64::from(start.x), i64::from(end.y) - i64::from(start.y)]
    };
    let convex = (0..4).all(|i| {
        let (this, next) = (side(i), side(i + 1));
        this[0] * next[1] > this[1] * next[0]
    });
    let long_enough = [0, 2].into_iter().all(|i| side(i).map(|d| d * d).iter().sum::<i64>() >= LEAST_PILLAR.pow(2));
    // Past the pillar, they must keep clear of each other.
    let apart = || {
        let free = to.section(f64::from(to.depth), to.length);
        !overlap(&vec![from.section(0.0, from.last_foot())], &vec![free])
    };
    (convex && long_enough && apart()).then(|| vec![corners.to_vec()])
}

#[derive(Debug, Clone, PartialEq)]
struct Placed {
    beam: Beam,
    shape: Shape,
    /// The piece of plate under each foot: the same one twice when the support stiffens it.
    pieces: [usize; 2],
    /// Every piece it holds, in order along it. A flat bridge also joins those it runs into
    /// between its feet.
    along: Vec<usize>,
    gap: i32,
    edit: Option<usize>,
    raised: Option<RaisedSettings>,
    /// How far each foot flares at the plate, or 0 for a plain one.
    flares: [i32; 2],
    /// The support that carries on from each end, if one does.
    joints: [Option<Joint>; 2],
}

impl Placed {
    /// The pairs of pieces this support joins, each to the next along it.
    fn links(&self) -> impl Iterator<Item = [usize; 2]> {
        self.along.windows(2).map(|pair| [pair[0], pair[1]]).filter(|[a, b]| a != b)
    }

    fn free_span(&self) -> i32 {
        match self.raised.map(|raised| raised.roof) {
            None => self.gap,
            Some(RoofProfile::Flat) => self.gap - 2 * reach(self.gap),
            Some(_) => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Unplaced {
    ends: Ends,
    edit: usize,
    issue: SupportIssue,
    raised: Option<RaisedSettings>,
}

/// A suggested or manually edited support in the top view.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SupportDrawing {
    /// Outer ends, in the project's coordinate system.
    pub ends: Ends,
    /// The projected beam or bridge, as a path in millimetres with y down.
    pub path: String,
    /// The two footprints where the feet meet the plate, in the same coordinates.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub feet_path: String,
    /// How far each chamfered landing flares, in millimetres. Zero for a plain foot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foot_flares_mm: Option<[f64; 2]>,
    /// The free span of the beam, or the gap crossed by a flat bridge.
    pub span_mm: f64,
    /// Distance between the inside faces of the pillars, even under a sloped roof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_mm: Option<f64>,
    /// Where the edit is stored in the project, if this is a manual support.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit: Option<usize>,
    /// Why the support was left out of the plate, if it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<SupportIssue>,
    /// Effective dimensions for a raised connector.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raised: Option<RaisedSettings>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spec {
    pub(super) width: i32,
    pub(super) raised: Option<RaisedSettings>,
}

impl Spec {
    fn kind(self) -> SupportKind {
        if self.raised.is_some() { SupportKind::Raised } else { SupportKind::Flat }
    }

    fn landing(self) -> i32 {
        if self.raised.is_some() { self.width } else { self.width / 2 }
    }

    /// A width of the support's own is exact, so it no longer gives way to its surroundings.
    fn customised(self, raised: Option<RaisedOverrides>) -> Self {
        match (self.raised, raised) {
            (Some(base), Some(overrides)) => {
                let raised = overrides.apply(base);
                let fit_to_room = raised.fit_to_room && overrides.width_mm.is_none();
                Self { width: um(raised.width_mm), raised: Some(RaisedSettings { fit_to_room, ..raised }) }
            }
            _ => self,
        }
    }

    fn fits_room(self) -> bool {
        self.raised.is_some_and(|raised| raised.fit_to_room)
    }

    /// The width to choose suggestions at.
    fn least_width(self) -> i32 {
        if self.fits_room() { self.width.min(LEAST_FITTED_WIDTH) } else { self.width }
    }

    /// The widths to try before the least, widest first.
    fn wider(self) -> impl Iterator<Item = i32> {
        let least = self.least_width();
        (0..).map(move |step| self.width - step * STEP).take_while(move |&width| width > least)
    }

    /// The settings of a connector `width` wide.
    fn drawn(self, width: i32) -> Option<RaisedSettings> {
        self.raised
            .map(|raised| if width == self.width { raised } else { RaisedSettings { width_mm: mm(width), ..raised } })
    }
}

/// Materials on which the ends are allowed to land.
pub(super) struct Surface<'a> {
    pub(super) base: &'a Shapes,
    pub(super) top: &'a Shapes,
    pub(super) size: (i32, i32),
}

impl Surface<'_> {
    /// The pieces the two feet stand on.
    fn landings(&self, beam: Beam, landing: i32) -> Result<[usize; 2], SupportIssue> {
        let (w, h) = self.size;
        if beam.ends.iter().any(|&[x, y]| !(0..=w).contains(&x) || !(0..=h).contains(&y)) {
            return Err(SupportIssue::Landings);
        }
        if beam.span(landing) <= 2 * ALIGN_UM {
            return Err(SupportIssue::Span);
        }
        let [left, right] = beam.feet(landing);
        let anchor = |foot: Shape| {
            let foot = vec![foot];
            let (lo, hi) = bounds(&foot)?;
            self.base.iter().position(|piece| {
                let Some((a, b)) = bounds(std::slice::from_ref(piece)) else { return false };
                a.x <= lo.x
                    && a.y <= lo.y
                    && b.x >= hi.x
                    && b.y >= hi.y
                    && lies_on(&foot, &near(std::slice::from_ref(piece), &foot))
                    && lies_on(&foot, self.top)
            })
        };
        match (anchor(left), anchor(right)) {
            (Some(a), Some(b)) => Ok([a, b]),
            _ => Err(SupportIssue::Landings),
        }
    }

    /// Whether a foot, flared this far, stands on the finished top.
    fn takes_foot(&self, beam: Beam, end: usize, flare: i32) -> bool {
        let foot = beam.foot(end, beam.depth, flare);
        let foot = if flare > 0 { padded(foot) } else { vec![foot] };
        lies_on(&foot, self.top)
    }

    /// Whether the plate takes both feet of a grown beam, and leaves room to flare each one
    /// that could before: a flared foot holds better than a wider plain one.
    fn holds_as_well(&self, grown: Beam, before: Beam) -> bool {
        (0..2).all(|end| {
            self.takes_foot(grown, end, FOOT_FLARE)
                || (self.takes_foot(grown, end, 0) && !self.takes_foot(before, end, FOOT_FLARE))
        })
    }

    /// Whether any of the beam lies over an opening.
    fn crosses_an_opening(&self, beam: Beam) -> bool {
        !lies_on(&vec![beam.outline()], self.base)
    }

    /// Whether the beam crosses a single opening from one piece to another and touches
    /// nothing else, as every suggested support does.
    fn joins_two_pieces(&self, beam: Beam) -> bool {
        let outline = padded(beam.outline());
        let base = near(self.base, &outline);
        intersection(&outline, &base).len() == 2 && difference(&vec![beam.outline()], &base).len() == 1
    }

    /// The pieces a flat bridge touches, in the order it reaches them.
    fn along(&self, beam: Beam) -> Vec<usize> {
        let outline = vec![beam.outline()];
        let [[x0, y0], [x1, y1]] = beam.ends.map(|end| end.map(i64::from));
        let reached = |part: &Shape| {
            part[0].iter().map(|p| (i64::from(p.x) - x0) * (x1 - x0) + (i64::from(p.y) - y0) * (y1 - y0)).min()
        };
        let mut parts: Vec<_> = (0..)
            .zip(self.base)
            .flat_map(|(i, piece)| {
                let touched = intersection(&outline, &near(std::slice::from_ref(piece), &outline));
                touched.iter().map(|part| (reached(part), i)).collect::<Vec<_>>()
            })
            .collect();
        parts.sort_unstable();
        parts.into_iter().map(|(_, piece)| piece).collect()
    }
}

fn boxes_meet((a0, a1): (Point, Point), (b0, b1): (Point, Point)) -> bool {
    a0.x <= b1.x && b0.x <= a1.x && a0.y <= b1.y && b0.y <= a1.y
}

/// The pieces and holes of a solid that could touch a few small shapes. Leaving out the
/// rest changes nothing about how they meet, and a plate can have thousands of holes.
pub(super) fn near(solid: &[Shape], shapes: &Shapes) -> Shapes {
    let Some(area) = bounds(shapes) else { return Shapes::new() };
    let meets = |contour: &Vec<Point>| {
        let mut corners = contour.iter().copied();
        let Some(first) = corners.next() else { return false };
        let (lo, hi) = corners.fold((first, first), |(lo, hi), p| {
            (Point::new(lo.x.min(p.x), lo.y.min(p.y)), Point::new(hi.x.max(p.x), hi.y.max(p.y)))
        });
        boxes_meet((lo, hi), area)
    };
    solid
        .iter()
        .filter(|piece| meets(&piece[0]))
        .map(|piece| {
            let holes = piece[1..].iter().filter(|hole| meets(hole));
            std::iter::once(&piece[0]).chain(holes).cloned().collect()
        })
        .collect()
}

/// Whether small shapes lie wholly on a solid.
fn lies_on(shapes: &Shapes, solid: &Shapes) -> bool {
    difference(shapes, &near(solid, shapes)).is_empty()
}

/// Whether two sets of small shapes overlap.
pub(super) fn overlap(a: &Shapes, b: &Shapes) -> bool {
    matches!((bounds(a), bounds(b)), (Some(a), Some(b)) if boxes_meet(a, b)) && !intersection(a, b).is_empty()
}

/// Whether any of these small shapes overlap another one.
fn meets(shapes: &Shapes, other: &Shape) -> bool {
    let areas = (bounds(shapes), bounds(std::slice::from_ref(other)));
    matches!(areas, (Some(a), Some(b)) if boxes_meet(a, b)) && !intersection(shapes, &vec![other.clone()]).is_empty()
}

/// Leave more than the mesher's snapping tolerance between neighbouring supports.
fn padded(shape: Shape) -> Shapes {
    let shapes = vec![shape];
    offset(&shapes, 3 * ALIGN_UM, Corners::Bevel).unwrap_or(shapes)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Supports {
    spec: Option<Spec>,
    thickness: i32,
    placed: Vec<Placed>,
    unplaced: Vec<Unplaced>,
    pub(super) loose: Vec<usize>,
    pub(super) single: Vec<usize>,
}

impl Supports {
    /// Whether the plate has supports of either kind.
    pub(super) fn enabled(&self) -> bool {
        self.spec.is_some()
    }

    pub(super) fn build(
        spec: Spec,
        surface: &Surface<'_>,
        paint: Rgb,
        edits: &[SupportEdit],
        chamfer: i32,
        thickness: i32,
        spread: bool,
    ) -> Self {
        let mut supports = Self { spec: Some(spec), thickness, ..Self::default() };
        let kind = spec.kind();
        let relevant: Vec<_> =
            edits.iter().enumerate().filter(|(_, edit)| edit.paint.0 == paint && edit.kind == kind).collect();
        for &(i, edit) in &relevant {
            let Some(ends) = edit.ends else { continue };
            let local = spec.customised(edit.raised);
            match supports.manual(local, surface, ends, Some(i)) {
                Ok(placed) => supports.add(placed),
                Err(issue) => supports.unplaced.push(Unplaced { ends, edit: i, issue, raised: local.raised }),
            }
        }

        let least = Spec { width: spec.least_width(), ..spec };
        let setback = match (spec.raised, spread) {
            (None, _) => [0, 0],
            (Some(_), false) => [LEAST_SETBACK + chamfer; 2],
            (Some(_), true) => [LEAST_SETBACK + chamfer, SETBACK + chamfer],
        };
        let shared_feet = spec.raised.is_none_or(|raised| raised.roof.is_flat() || raised.fit_to_room);
        let layout = Layout { width: least.width, landing: least.landing(), setback, spread, shared_feet };
        // Raised feet stand on the finished top, clear of the chamfer and the mark.
        let finished = !std::ptr::eq(surface.base, surface.top);
        let beam_of = |bridge: Bridge| Beam::new([bridge.end(0), bridge.end(1)].map(|p| [p.x, p.y]), bridge.width());
        let fits = |bridge: Bridge| {
            kind == SupportKind::Flat || !finished || (0..2).all(|end| surface.takes_foot(beam_of(bridge), end, 0))
        };
        let (mut suggested, single) = suggestions(surface.base, surface.size, layout, &fits);
        if spec.fits_room() {
            // Each width stands as far back as it can, if need be no further than a plain one.
            let sizes: Vec<_> = spec
                .wider()
                .chain([least.width])
                .flat_map(|width| {
                    let roomy =
                        Layout { width, landing: width, setback: [setback[0], ROOMY_SETBACK + chamfer], ..layout };
                    [roomy, Layout { setback, ..roomy }]
                })
                .collect();
            grow(&mut suggested, surface.base, surface.size, &sizes, &|grown, chosen| {
                surface.holds_as_well(beam_of(grown), beam_of(chosen))
            });
        }
        let mut unmatched: BTreeSet<_> = relevant.iter().filter_map(|(_, edit)| edit.original).collect();
        for bridge in suggested {
            let ends = [bridge.end(0), bridge.end(1)].map(|p| [p.x, p.y]);
            if unmatched.remove(&ends) {
                continue;
            }
            let beam = beam_of(bridge);
            let shape = if spec.raised.is_some_and(|r| !r.roof.is_flat()) { beam.outline() } else { bridge.shape() };
            let Some(joints) = supports.joints_of_suggestion(beam, bridge.pieces, surface, spread) else { continue };
            if kind == SupportKind::Raised && !(0..2).all(|end| surface.takes_foot(beam, end, 0)) {
                continue;
            }
            let gap = if kind == SupportKind::Raised { beam.span(beam.depth) } else { bridge.gap };
            supports.add(Placed {
                beam,
                shape,
                pieces: bridge.pieces,
                along: bridge.pieces.into(),
                gap,
                edit: None,
                raised: spec.drawn(beam.width),
                flares: [0; 2],
                joints,
            });
        }
        for (edit, saved) in &relevant {
            if let Some(ends) = saved.original.filter(|ends| unmatched.contains(ends)) {
                supports.unplaced.push(Unplaced { ends, edit: *edit, issue: SupportIssue::Suggestion, raised: None });
            }
        }
        // Preserve the original flat-bridge report for existing projects.
        if kind == SupportKind::Flat && relevant.is_empty() && !spread {
            supports.single = single;
        } else {
            supports.check_pieces(surface.base.len());
        }
        if spread && kind == SupportKind::Raised {
            supports.widen_sole_supports(surface, edits);
        }
        if spec.raised.is_some_and(|r| r.chamfer_feet) {
            supports.chamfer_feet(surface);
        }
        supports
    }

    fn add(&mut self, placed: Placed) {
        let i = self.placed.len();
        for (end, joint) in placed.joints.iter().enumerate() {
            if let Some(Joint { with: (j, other), pillar }) = joint {
                self.placed[*j].joints[*other] = Some(Joint { with: (i, end), pillar: pillar.clone() });
            }
        }
        self.placed.push(placed);
    }

    /// The pillars a suggested support shares, or `None` when it gives way to one placed by
    /// hand.
    fn joints_of_suggestion(
        &self,
        beam: Beam,
        pieces: [usize; 2],
        surface: &Surface<'_>,
        spread: bool,
    ) -> Option<[Option<Joint>; 2]> {
        let shares = self.joints(beam, pieces, surface, |other| other.edit.is_some())?.iter().any(Option::is_some);
        // The original placement never shared pillars, and its projects keep their plates.
        if shares && !spread {
            return None;
        }
        // Another suggestion may already have carried on from the same end. Suggestions that
        // only meet each other were chosen to go together.
        self.joints(beam, pieces, surface, |_| true).or_else(|| (!shares).then_some([None, None]))
    }

    /// The pillars a support shares with those of the `others` it meets, or `None` when it
    /// runs into one of them. Each end carries on into one other support at most.
    fn joints(
        &self,
        beam: Beam,
        pieces: [usize; 2],
        surface: &Surface<'_>,
        others: impl Fn(&Placed) -> bool,
    ) -> Option<[Option<Joint>; 2]> {
        let raised = self.raised().is_some();
        let standing = |beam: Beam| if raised { beam } else { Beam { depth: beam.width / 2, ..beam } };
        let beam = standing(beam);
        let clear = padded(beam.outline());
        let others = || self.placed.iter().enumerate().filter(|(_, other)| others(other));
        let carries_on = |joint: &Joint| others().any(|(j, _)| j == joint.with.0);
        let mut joints = [None, None];
        for (j, other) in others() {
            if !meets(&clear, &other.shape) {
                // At a bend, a pillar reaches a little past the beams on it.
                let mut pillars = other.joints.iter().flatten().filter(|joint| carries_on(joint));
                if pillars.any(|joint| meets(&clear, &joint.pillar)) {
                    return None;
                }
                continue;
            }
            let from = standing(other.beam);
            let (end, joint) = [(0, 0), (0, 1), (1, 0), (1, 1)].into_iter().find_map(|(end, to)| {
                let piece = pieces[end];
                let taken = joints[end].is_some() || other.joints[to].as_ref().is_some_and(carries_on);
                if taken
                    || other.pieces[to] != piece
                    || !overlap(&vec![beam.foot(end, beam.depth, 0)], &vec![from.foot(to, from.depth, 0)])
                {
                    return None;
                }
                let pillar = shared_pillar(beam.towards(end), from.towards(1 - to))?;
                let foot = vec![pillar.clone()];
                let stands = lies_on(&foot, surface.top)
                    && lies_on(&foot, &near(std::slice::from_ref(&surface.base[piece]), &foot))
                    && !others().any(|(k, third)| k != j && meets(&foot, &third.shape));
                stands.then_some((end, Joint { with: (j, to), pillar }))
            })?;
            joints[end] = Some(joint);
        }
        // A run of beams that came back to where it began would have no first one.
        if let [Some(a), Some(b)] = &joints {
            let mut last = a.with;
            while let Some(joint) = self.placed[last.0].joints[1 - last.1].as_ref().filter(|joint| carries_on(joint)) {
                last = joint.with;
            }
            if last.0 == b.with.0 {
                return None;
            }
        }
        Some(joints)
    }

    /// Widen a raised connector that is all that holds a piece, unless its width was set by
    /// hand, where the wider one fits.
    fn widen_sole_supports(&mut self, surface: &Surface<'_>, edits: &[SupportEdit]) {
        let mut held = vec![0_usize; surface.base.len()];
        for piece in self.placed.iter().flat_map(Placed::links).flatten() {
            held[piece] += 1;
        }
        for i in 0..self.placed.len() {
            let p = &self.placed[i];
            // A width set by hand is kept as it is.
            let follows = p.edit.is_none_or(|i| edits[i].raised.is_none_or(|own| own.width_mm.is_none()));
            let Some(raised) = p.raised.filter(|_| follows) else { continue };
            if !p.pieces.iter().any(|&piece| piece != 0 && held[piece] == 1) {
                continue;
            }
            let widths = SOLE_WIDENING.iter().map(|extra| p.beam.width + extra).filter(|&width| width <= MAX_WIDTH);
            let wider = widths.map(|width| p.beam.widened(width)).find(|beam| {
                let clear = padded(beam.outline());
                surface.landings(*beam, beam.depth) == Ok(p.pieces)
                    && surface.joins_two_pieces(*beam)
                    && (!raised.fit_to_room || surface.holds_as_well(*beam, p.beam))
                    && self
                        .placed
                        .iter()
                        .enumerate()
                        .all(|(j, other)| j == i || !overlap(&clear, &vec![other.shape.clone()]))
            });
            if let Some(beam) = wider {
                let p = &mut self.placed[i];
                p.beam = beam;
                p.shape = beam.outline();
                p.raised = Some(RaisedSettings { width_mm: mm(beam.width), ..raised });
            }
        }
    }

    /// Flare each foot where there's room, but never move or drop an otherwise valid bridge.
    /// Where connectors fit their room, a second round widens the flares that can take it,
    /// so that no foot's wide flare costs another its plain one.
    fn chamfer_feet(&mut self, surface: &Surface<'_>) {
        let beams: Vec<_> = self.placed.iter().map(|p| padded(p.beam.outline())).collect();
        let stands = self.stands();
        let pillars: Vec<_> =
            self.placed.iter().flat_map(|p| p.joints.iter().flatten()).map(|j| j.pillar.clone()).collect();
        let mut used: Vec<[Option<Shapes>; 2]> = vec![[None, None]; self.placed.len()];
        let rounds: &[&[i32]] =
            if self.spec.is_some_and(Spec::fits_room) { &[&[FOOT_FLARE], &WIDER_FLARES] } else { &[&[FOOT_FLARE]] };
        for (flares, i, end) in rounds
            .iter()
            .flat_map(|flares| (0..beams.len()).flat_map(move |i| (0..2).map(move |end| (*flares, i, end))))
        {
            let p = &self.placed[i];
            let Some(raised) = p.raised.filter(|_| flares[0] == FOOT_FLARE || p.flares[end] > 0) else { continue };
            let widest = flares.iter().copied().find_map(|flare| {
                let footprint = p.beam.foot(end, p.beam.depth, flare);
                // Keep the bevel inside the solid, clear of the mesher's
                // near-edge alignment tolerance.
                let clear = padded(footprint.clone());
                let foot = if raised.smooth_joins { clear.clone() } else { vec![footprint] };
                let fits = bevel_fits_height(raised, stands[i].top - self.thickness, flare)
                    && lies_on(&foot, surface.top)
                    && lies_on(&foot, &near(std::slice::from_ref(&surface.base[p.pieces[end]]), &foot))
                    && !beams.iter().enumerate().any(|(j, beam)| j != i && overlap(&foot, beam))
                    && !pillars.iter().any(|pillar| meets(&clear, pillar))
                    && !used.iter().enumerate().any(|(j, feet)| {
                        (0..2)
                            .any(|k| (j, k) != (i, end) && feet[k].as_ref().is_some_and(|other| overlap(&foot, other)))
                    });
                fits.then_some((flare, clear))
            });
            if let Some((flare, clear)) = widest {
                self.placed[i].flares[end] = flare;
                used[i][end] = Some(clear);
            }
        }
    }

    /// A support placed by hand, at the greatest of its widths that fits.
    fn manual(
        &self,
        spec: Spec,
        surface: &Surface<'_>,
        ends: Ends,
        edit: Option<usize>,
    ) -> Result<Placed, SupportIssue> {
        let place = |width| self.placed_by_hand(Spec { width, raised: spec.drawn(width) }, surface, ends, edit);
        let mut wider = spec.wider().filter_map(|width| place(width).ok());
        let least = match place(spec.least_width()) {
            // Beside an opening, only a wider one may reach over it.
            Err(SupportIssue::Span) => return wider.next().ok_or(SupportIssue::Span),
            least => least?,
        };
        Ok(wider.find(|p| surface.holds_as_well(p.beam, least.beam)).unwrap_or(least))
    }

    fn placed_by_hand(
        &self,
        spec: Spec,
        surface: &Surface<'_>,
        ends: Ends,
        edit: Option<usize>,
    ) -> Result<Placed, SupportIssue> {
        if spec.raised.is_some_and(|raised| raised.check_clearance(self.thickness).is_err()) {
            return Err(SupportIssue::Clearance);
        }
        let beam = Beam::new(ends, spec.width);
        let pieces = surface.landings(beam, spec.landing())?;
        if !surface.crosses_an_opening(beam) {
            return Err(SupportIssue::Span);
        }
        let joints = self
            .joints(beam, pieces, surface, |other| other.edit.is_some() && other.edit != edit)
            .ok_or(SupportIssue::Conflict)?;
        Ok(Placed {
            beam,
            shape: beam.outline(),
            pieces,
            // A raised beam passes over them.
            along: if spec.raised.is_some() { pieces.into() } else { surface.along(beam) },
            gap: beam.span(spec.landing()),
            edit,
            raised: spec.raised,
            flares: [0; 2],
            joints,
        })
    }

    pub(super) fn issue(
        &self,
        surface: &Surface<'_>,
        ends: Ends,
        edit: Option<usize>,
        raised: Option<RaisedOverrides>,
    ) -> Result<Option<SupportIssue>, Error> {
        let Some(spec) = self.spec else { return Ok(None) };
        let spec = spec.customised(raised);
        if let Some(raised) = spec.raised {
            raised.check()?;
        }
        Ok(self.manual(spec, surface, ends, edit).err())
    }

    fn check_pieces(&mut self, count: usize) {
        (self.loose, self.single) = holds(count, self.placed.iter().flat_map(Placed::links));
    }

    pub(super) fn footprints(&self) -> Shapes {
        self.placed.iter().map(|p| p.shape.clone()).collect()
    }

    /// For each support, the piece it stands on at both ends and its foot there, and the
    /// supports that carry on from it.
    pub(super) fn feet(&self) -> impl Iterator<Item = ([(usize, Shape); 2], Vec<usize>)> {
        self.placed.iter().map(|p| {
            let next = p.joints.iter().flatten().map(|joint| joint.with.0).collect();
            ([0, 1].map(|end| (p.pieces[end], foot_at(p, end, 0))), next)
        })
    }

    pub(super) fn count(&self) -> usize {
        self.placed.len()
    }

    pub(super) fn raised(&self) -> Option<RaisedSettings> {
        self.spec?.raised
    }

    pub(super) fn unplaced(&self) -> usize {
        self.unplaced.len() - self.unmatched_suggestions()
    }

    pub(super) fn unmatched_suggestions(&self) -> usize {
        self.unplaced.iter().filter(|item| item.issue == SupportIssue::Suggestion).count()
    }

    pub(super) fn long_spans(&self, warn: i32) -> usize {
        self.placed.iter().filter(|p| p.free_span() > warn).count()
    }

    pub(super) fn height(&self) -> Option<i32> {
        self.placed
            .iter()
            .filter_map(|p| {
                let raised = p.raised?;
                let rise = if raised.roof.is_flat() { reach(p.gap) } else { peak(p.beam, raised.roof) };
                let roof = roof_thickness_at_peak(raised);
                Some(um(raised.clearance_mm) + rise + roof)
            })
            .max()
    }

    pub(super) fn drawing(&self, height: i32) -> Vec<SupportDrawing> {
        let feet = |p: &Placed, stand: &Stand| {
            [0, 1].map(|end| match &p.joints[end] {
                Some(joint) if stand.roofed => joint.pillar.clone(),
                _ => foot_at(p, end, 0),
            })
        };
        self.placed
            .iter()
            .zip(&self.stands())
            .map(|(p, stand)| SupportDrawing {
                ends: p.beam.ends,
                path: svg_path(std::slice::from_ref(&p.shape), height),
                feet_path: p.raised.map_or_else(String::new, |_| svg_path(&feet(p, stand), height)),
                foot_flares_mm: (p.flares != [0; 2]).then(|| p.flares.map(mm)),
                span_mm: mm(p.free_span()),
                gap_mm: p.raised.map(|_| mm(p.gap)),
                edit: p.edit,
                issue: None,
                raised: p.raised,
            })
            .chain(self.unplaced.iter().map(|p| SupportDrawing {
                ends: p.ends,
                path: String::new(),
                feet_path: String::new(),
                foot_flares_mm: None,
                span_mm: 0.0,
                gap_mm: None,
                edit: Some(p.edit),
                issue: Some(p.issue),
                raised: p.raised,
            }))
            .collect()
    }

    pub(super) fn extend_slabs(&self, slabs: &mut Vec<Slab>, thickness: i32) -> Result<Vec<Attachment>, Error> {
        let mut attachments = Vec::new();
        let mut levels = vec![thickness];
        let stands = self.stands();
        for (p, stand) in self.placed.iter().zip(&stands) {
            let Some(raised) = p.raised else { continue };
            raised.check_clearance(thickness)?;
            levels.push(stand.top);
            for (end, flare) in (0..).zip(p.flares).filter(|&(_, flare)| flare > 0) {
                if !bevel_fits_height(raised, stand.top - thickness, flare) {
                    return Err(Error::Settings(
                        "There is no room for the chamfered connector feet. Rebuild the plate at this thickness."
                            .to_owned(),
                    ));
                }
                if raised.smooth_joins {
                    levels.push(thickness + flare);
                    attachments.push(bevel(p.beam, end, flare, thickness));
                } else {
                    levels.extend((1..=flare / STEP).map(|step| thickness + step * STEP));
                }
            }
            if !stand.roofed {
                let top = stand.top + reach(p.gap);
                levels.extend((stand.top..top).step_by(STEP as usize));
                levels.extend([top, top + um(raised.beam_mm)]);
            }
        }
        for run in self.roofed_runs() {
            attachments.push(match run[..] {
                [(beam, raised)] => roof(beam, raised)?,
                _ => joined_roofs(&run)?,
            });
        }
        levels.sort_unstable();
        levels.dedup();
        for z in levels.windows(2) {
            let [z0, z1] = [z[0], z[1]];
            let mut shapes = Shapes::new();
            for (p, stand) in self.placed.iter().zip(&stands) {
                let Some(raised) = p.raised else { continue };
                let clearance = stand.top;
                if z0 < clearance {
                    for (end, (flare, joint)) in p.flares.into_iter().zip(&p.joints).enumerate() {
                        shapes.extend(match joint {
                            Some(joint) if stand.roofed => Some(joint.pillar.clone()),
                            _ if raised.smooth_joins => {
                                (z0 >= thickness + flare).then(|| p.beam.foot(end, p.beam.depth, 0))
                            }
                            _ => Some(foot_at(p, end, z0 - thickness)),
                        });
                    }
                    continue;
                }
                if stand.roofed {
                    continue;
                }
                let top = clearance + reach(p.gap);
                let beam = um(raised.beam_mm);
                if (top..top + beam).contains(&z0) {
                    shapes.push(p.shape.clone());
                } else if z0 < top {
                    // Another connector's beam may end partway through this
                    // one's step. Its feet still grow on the 0.2 mm grid.
                    let extension = (z0 - clearance) / STEP * STEP + STEP;
                    shapes.extend(p.beam.feet(p.beam.depth + extension));
                }
            }
            slabs.push(Slab { z0, z1, shapes });
        }
        Ok(attachments)
    }

    /// The supports that carry on from each other through `start`, in order. Each comes with
    /// the end it leads to.
    fn run(&self, start: usize) -> Vec<(usize, usize)> {
        let mut first = (start, 1);
        while let Some(joint) = &self.placed[first.0].joints[1 - first.1] {
            first = joint.with;
        }
        let (mut run, mut last) = (vec![first], first);
        while let Some(joint) = &self.placed[last.0].joints[last.1] {
            let (next, end) = joint.with;
            last = (next, 1 - end);
            run.push(last);
        }
        run
    }

    /// Every run with a sloped roof in it, whose beams and roofs are built as one solid. Flat
    /// beams on their own are layers of the plate.
    fn roofed(&self) -> impl Iterator<Item = Vec<(usize, usize)>> {
        let sloped = |&(i, _): &(usize, usize)| self.placed[i].raised.is_some_and(|raised| !raised.roof.is_flat());
        (0..self.placed.len()).filter_map(move |i| {
            let run = self.run(i);
            (run.iter().all(|&(j, _)| j >= i) && run.iter().any(sloped)).then_some(run)
        })
    }

    fn roofed_runs(&self) -> impl Iterator<Item = Vec<(Beam, RaisedSettings)>> {
        self.roofed().map(|run| {
            run.into_iter()
                .filter_map(|(i, end)| Some((self.placed[i].beam.towards(end), self.placed[i].raised?)))
                .collect()
        })
    }

    /// How the plate's layers carry each support.
    fn stands(&self) -> Vec<Stand> {
        let clearance = |p: &Placed| p.raised.map_or(0, |raised| um(raised.clearance_mm));
        let mut stands: Vec<_> = self.placed.iter().map(|p| Stand { top: clearance(p), roofed: false }).collect();
        for run in self.roofed() {
            let top = run.iter().map(|&(i, _)| clearance(&self.placed[i])).min().unwrap_or(0);
            for (i, _) in run {
                stands[i] = Stand { top, roofed: true };
            }
        }
        stands
    }
}

/// The part of a support that belongs to the plate's layers.
struct Stand {
    /// The height its pillars reach, from the work face.
    top: i32,
    /// Whether what they carry is a solid of its own, not more layers.
    roofed: bool,
}

fn bevel_fits_height(raised: RaisedSettings, available: i32, flare: i32) -> bool {
    // A continuous bevel joins to a pillar slab, so some pillar must
    // remain between its top and the roof. Legacy steps are slabs themselves.
    available > flare || (!raised.smooth_joins && available == flare)
}

/// The four ruled faces of a flared foot. The gap-facing face stays vertical.
fn bevel(beam: Beam, end: usize, flare: i32, low: i32) -> Attachment {
    let base = beam.foot(end, beam.depth, flare);
    let top = beam.foot(end, beam.depth, 0);
    let high = low + flare;
    let mut faces = Vec::with_capacity(8);
    for index in 0..4 {
        let next = (index + 1) % 4;
        let vertex = |section: &Shape, k: usize, h| {
            let point = section[0][k];
            [point.x, point.y, h]
        };
        let [a, b] = [index, next].map(|k| vertex(&base, k, low));
        let [c, d] = [next, index].map(|k| vertex(&top, k, high));
        faces.extend([[a, b, c], [a, c, d]]);
    }
    Attachment { z: low, base: vec![base], top: Some((high, vec![top])), faces }
}

fn foot_at(p: &Placed, end: usize, above_plate: i32) -> Shape {
    p.beam.foot(end, p.beam.depth, (p.flares[end] - above_plate / STEP * STEP).max(0))
}

fn reach(gap: i32) -> i32 {
    ((gap - SHORT_SPAN).max(0) / (2 * STEP) * STEP).min(MAX_REACH)
}

// The two profiles close along the span, so every part of the inside edge
// is supported by material to its side. The arc meets the slope at 45°.
fn shoulder_radius(half_gap: f64, profile: RoofProfile) -> f64 {
    if profile == RoofProfile::Teardrop && half_gap >= 100.0 { half_gap } else { 0.0 }
}

#[allow(clippy::cast_possible_truncation, reason = "the rise is bounded by the already checked plate diagonal")]
fn peak(beam: Beam, profile: RoofProfile) -> i32 {
    let half_gap = beam.length / 2.0 - f64::from(beam.depth);
    (half_gap + shoulder_radius(half_gap, profile) * (std::f64::consts::SQRT_2 - 1.0)).ceil() as i32
}

#[allow(clippy::cast_possible_truncation, reason = "beam thickness is at most 5 mm")]
fn roof_thickness_at_peak(raised: RaisedSettings) -> i32 {
    let thickness = um(raised.beam_mm);
    if raised.normal_roof && !raised.roof.is_flat() {
        (f64::from(thickness) * std::f64::consts::SQRT_2).round_ties_even() as i32
    } else {
        thickness
    }
}

/// The positive arc from the pillar to the start of the 45-degree roof.
#[allow(clippy::cast_possible_truncation, reason = "the rise is bounded by the plate diagonal")]
fn arc(start: f64, radius: f64, clearance: i32) -> impl Iterator<Item = (f64, i32)> {
    (1..=4).map(move |step| {
        let angle = f64::from(step) * std::f64::consts::FRAC_PI_4 / 4.0;
        (start + radius * (1.0 - libm::cos(angle)), clearance + (radius * libm::sin(angle)).round_ties_even() as i32)
    })
}

/// Offset the smooth arc and its tangent, *then* sample them. Clip the profile
/// to the pillar wall and its horizontal cap before taking any arc stations.
#[allow(clippy::cast_possible_truncation, reason = "roof heights fit comfortably in i32")]
fn outer_shoulder(depth: f64, radius: f64, clearance: i32, thickness: i32, join: Option<f64>) -> Vec<(f64, i32)> {
    let t = f64::from(thickness);
    let centre = depth + radius;
    let outer_radius = radius + t;
    let shoulder = outer_radius * std::f64::consts::FRAC_1_SQRT_2;
    // z = x + intercept on the offset tangent, relative to clearance.
    let intercept = 2.0 * shoulder - centre;
    let on_arc = radius > 0.0 && shoulder > t;
    let cap = if on_arc { centre - libm::sqrt(outer_radius * outer_radius - t * t) } else { t - intercept };
    let wall = if cap >= 0.0 {
        t
    } else if on_arc && centre > shoulder {
        libm::sqrt((outer_radius - centre) * (outer_radius + centre))
    } else {
        intercept
    };
    let base = clearance + thickness;
    let mut outer = vec![(0.0, clearance + wall.round_ties_even() as i32)];
    // Two micrometres along the span stay distinct after rounding even on a diagonal.
    if cap >= 2.0 && join.is_none() {
        outer.push((cap, base));
    }
    if on_arc {
        for (x, z) in arc(depth - t, outer_radius, clearance) {
            let (previous, _) = *outer.last().expect("the outer profile starts at the wall");
            if x - previous >= 2.0 && z >= base && (join.is_none() || z > base) {
                outer.push((x, z));
            }
        }
    } else if let Some(midpoint) = join.filter(|midpoint| cap >= 2.0 && *midpoint - cap >= 4.0) {
        // Blend in extra material over the pillar, then recover the exact
        // 45-degree offset before the peak rather than carrying a flat ledge.
        let x = midpoint.midpoint(cap);
        outer.push((x, clearance + (x + intercept).round_ties_even() as i32));
    }
    outer
}

/// A point along a beam and its two sides there, at one height.
type Station = (f64, [[i32; 3]; 2]);

/// The underside and the top of one beam, from its first outer end to its last.
fn roof_profile(beam: Beam, raised: RaisedSettings) -> [Vec<(f64, i32)>; 2] {
    let depth = f64::from(beam.depth);
    let clearance = um(raised.clearance_mm);
    let thickness = um(raised.beam_mm);
    if raised.roof.is_flat() {
        let rise = reach(beam.span(beam.depth));
        let steps = (0..rise / STEP).flat_map(|step| {
            let x = depth + f64::from((step + 1) * STEP);
            [(x, clearance + step * STEP), (x, clearance + (step + 1) * STEP)]
        });
        let left: Vec<_> = [(0.0, clearance), (depth, clearance)].into_iter().chain(steps).collect();
        let right = left.iter().rev().map(|&(x, z)| (beam.length - x, z));
        let top = clearance + rise + thickness;
        return [left.iter().copied().chain(right).collect(), vec![(0.0, top), (beam.length, top)]];
    }
    let half_gap = beam.length / 2.0 - depth;
    let radius = shoulder_radius(half_gap, raised.roof);
    let mut left = vec![(0.0, clearance), (depth, clearance)];
    if radius > 0.0 {
        left.extend(arc(depth, radius, clearance));
    }
    let crest = clearance + peak(beam, raised.roof);
    let midpoint = beam.length / 2.0;
    let outer = if raised.normal_roof {
        outer_shoulder(depth, radius, clearance, thickness, raised.smooth_joins.then_some(midpoint))
    } else {
        let top = clearance + thickness;
        let mut outer = vec![(0.0, top)];
        if !raised.smooth_joins {
            outer.push((depth, top));
        } else if radius == 0.0 {
            // The arc already has a station where the offset resumes. For a
            // straight roof add one just inside the opening, keeping enough
            // space before the peak for it to survive rounding.
            let rise = (f64::from(thickness) / 2.0).min(half_gap / 2.0);
            if rise >= f64::from(ALIGN_UM + 1) {
                #[allow(clippy::cast_possible_truncation, reason = "the rise is bounded by half the beam thickness")]
                let z = top + rise.round_ties_even() as i32;
                outer.push((depth + rise, z));
            }
        }
        outer.extend(left[2..].iter().map(|&(x, z)| (x, z + thickness)));
        outer
    };
    let whole = |side: &[(f64, i32)], peak| {
        side.iter()
            .copied()
            .chain(std::iter::once((midpoint, peak)))
            .chain(side.iter().rev().map(|&(x, z)| (beam.length - x, z)))
            .collect()
    };
    [whole(&left, crest), whole(&outer, crest + roof_thickness_at_peak(raised))]
}

/// The height of a profile at `x`.
#[allow(clippy::cast_possible_truncation, reason = "the height lies between two of the profile's own")]
fn height_at(profile: &[(f64, i32)], x: f64) -> i32 {
    let after = profile.partition_point(|&(at, _)| at < x).clamp(1, profile.len() - 1);
    let ((x0, z0), (x1, z1)) = (profile[after - 1], profile[after]);
    let share = (x - x0) / (x1 - x0);
    (f64::from(z0) + share * (f64::from(z1) - f64::from(z0))).round_ties_even() as i32
}

/// The two triangles of each quad, seen from outside.
#[derive(Default)]
struct Faces(Vec<[[i32; 3]; 3]>);

impl Faces {
    fn quad(&mut self, a: [i32; 3], b: [i32; 3], c: [i32; 3], d: [i32; 3]) {
        self.0.extend([[a, b, c], [a, c, d]]);
    }

    /// The upper side between neighbouring stations, or a wall where they are one above the
    /// other.
    fn over(&mut self, stations: &[Station]) {
        for pair in stations.windows(2) {
            let ([a, b], [c, d]) = (pair[0].1, pair[1].1);
            self.quad(a, c, d, b);
        }
    }

    /// The underside between neighbouring stations.
    fn under(&mut self, stations: &[Station]) {
        for pair in stations.windows(2) {
            let ([a, b], [c, d]) = (pair[0].1, pair[1].1);
            self.quad(a, b, d, c);
        }
    }

    /// Both sides of a beam between its underside and its top.
    fn sides(&mut self, lower: &[Station], upper: &[Station]) -> Result<(), Error> {
        // Triangulate the simple side outline in span/height coordinates. Joining
        // stations greedily by x could draw a diagonal through the curved opening.
        let outline: Vec<_> = lower.iter().chain(upper.iter().rev()).collect();
        let coords: Vec<_> = outline.iter().flat_map(|(x, [near, _])| [*x, f64::from(near[2])]).collect();
        let indices = earcutr::earcut(&coords, &[], 2)
            .map_err(|_| Error::Geometry("The sides of the raised connector could not be triangulated.".to_owned()))?;
        for &[a, b, c] in indices.as_chunks::<3>().0 {
            self.0.extend([[a, b, c].map(|i| outline[i].1[0]), [a, c, b].map(|i| outline[i].1[1])]);
        }
        Ok(())
    }
}

/// The sloped roof over one beam on its two feet.
fn roof(beam: Beam, raised: RaisedSettings) -> Result<Attachment, Error> {
    let base = beam.feet(beam.depth).to_vec();
    let [lower, upper] = roof_profile(beam, raised).map(|side| {
        let station = |(x, z)| (x, beam.sides(x).map(|p| [p.x, p.y, z]));
        side.into_iter().map(station).collect::<Vec<Station>>()
    });
    let mut faces = Faces::default();
    let last = lower.len() - 1;
    faces.quad(lower[0].1[0], upper[0].1[0], upper[0].1[1], lower[0].1[1]);
    if !raised.normal_roof && !raised.smooth_joins {
        // Preserve the faces and their order for saved vertical-thickness roofs.
        for i in 0..last {
            let ([near, far], [next_near, next_far]) = (lower[i].1, lower[i + 1].1);
            let ([top_near, top_far], [next_top_near, next_top_far]) = (upper[i].1, upper[i + 1].1);
            faces.quad(near, next_near, next_top_near, top_near);
            faces.quad(far, top_far, next_top_far, next_far);
            faces.quad(top_near, next_top_near, next_top_far, top_far);
            if i > 0 && i + 1 < last {
                faces.quad(near, far, next_far, next_near);
            }
        }
        faces.quad(lower[last].1[0], lower[last].1[1], upper[last].1[1], upper[last].1[0]);
    } else {
        faces.over(&upper);
        faces.under(&lower[1..last]);
        let upper_last = upper.len() - 1;
        faces.quad(lower[last].1[0], lower[last].1[1], upper[upper_last].1[1], upper[upper_last].1[0]);
        faces.sides(&lower, &upper)?;
    }
    Ok(Attachment { z: um(raised.clearance_mm), base, top: None, faces: faces.0 })
}

/// The beams of a run of supports that share pillars, as one solid. Each keeps its own
/// height, thickness, width and shape, so that one can be changed without the others.
fn joined_roofs(run: &[(Beam, RaisedSettings)]) -> Result<Attachment, Error> {
    let low = run.iter().map(|(_, raised)| um(raised.clearance_mm)).min().unwrap_or(0);
    let profiles: Vec<_> = run.iter().map(|&(beam, raised)| roof_profile(beam, raised)).collect();
    let mut base = Shapes::new();
    let mut faces = Faces::default();
    for (i, (&(beam, raised), [under, over])) in run.iter().zip(&profiles).enumerate() {
        let (first, next) = (i == 0, run.get(i + 1).zip(profiles.get(i + 1)));
        let clearance = um(raised.clearance_mm);
        let station = |&(x, z): &(f64, i32)| (x, beam.sides(x).map(|p| [p.x, p.y, z]));
        let (depth, last_foot) = (f64::from(beam.depth), beam.last_foot());
        // A foot of its own rises to a higher beam as part of the solid.
        let rises = clearance > low;
        let mut opening: Vec<_> = under[1..under.len() - 1].iter().map(station).collect();
        if first && rises {
            opening.insert(0, station(&(depth, low)));
        }
        if next.is_none() && rises {
            opening.push(station(&(last_foot, low)));
        }
        faces.under(&opening);
        let (from, to) = (if first { 0.0 } else { depth }, if next.is_some() { last_foot } else { beam.length });
        let ends = [from, to].map(|x| station(&(x, height_at(over, x))));
        let between = over.iter().filter(|(x, _)| *x >= from + 2.0 && *x <= to - 2.0).map(station);
        let upper: Vec<_> = std::iter::once(ends[0]).chain(between).chain(std::iter::once(ends[1])).collect();
        faces.over(&upper);
        let mut lower = opening;
        if first {
            base.push(beam.foot(0, beam.depth, 0));
            let (_, [near, far]) = station(&(0.0, low));
            faces.quad(near, ends[0].1[0], ends[0].1[1], far);
            lower.insert(0, (0.0, [near, far]));
        }
        if let Some((&(to, raised), [_, to_over])) = next {
            let sides = [beam.sides(last_foot), to.sides(f64::from(to.depth))];
            let [[a, d], [b, c]] = sides;
            base.push(vec![vec![a, b, c, d]]);
            Junction {
                sides,
                clearances: [clearance, um(raised.clearance_mm)],
                over: &|share| {
                    [height_at(over, last_foot + share * depth), height_at(to_over, share * f64::from(to.depth))]
                },
            }
            .build(low, &mut faces);
        } else {
            base.push(beam.foot(1, beam.depth, 0));
            let (_, [near, far]) = station(&(beam.length, low));
            faces.quad(near, far, ends[1].1[1], ends[1].1[0]);
            lower.push((beam.length, [near, far]));
        }
        faces.sides(&lower, &upper)?;
    }
    Ok(Attachment { z: low, base, top: None, faces: faces.0 })
}

/// The top of a pillar where one beam of a run gives way to the next.
struct Junction<'a> {
    /// The two sides where the first beam arrives and where the next one leaves.
    sides: [[Point; 2]; 2],
    /// The undersides of the two beams.
    clearances: [i32; 2],
    /// The tops of the two beams at a share of the way across the pillar.
    over: &'a dyn Fn(f64) -> [i32; 2],
}

impl Junction<'_> {
    /// How far across the pillar the falling top of the first beam meets the rising top of
    /// the next: midway when one of them is above the other all the way.
    fn valley(&self) -> f64 {
        let above = |share| {
            let [a, b] = (self.over)(share);
            a - b
        };
        let (mut low, mut high) = (0.0, 1.0);
        if above(low) <= 0 || above(high) >= 0 || above(0.5) == 0 {
            return 0.5;
        }
        for _ in 0..12 {
            let middle = f64::midpoint(low, high);
            if above(middle) > 0 { low = middle } else { high = middle }
        }
        low.clamp(0.1, 0.9)
    }

    fn build(&self, low: i32, faces: &mut Faces) {
        let [arrival, departure] = self.sides;
        let at = |sides: [Point; 2], z| (0.0, sides.map(|p| [p.x, p.y, z]));
        let ([a0, b0], [a1, b1]) = ((self.over)(0.0), (self.over)(1.0));
        let share = self.valley();
        #[allow(clippy::cast_possible_truncation, reason = "the point lies between two others")]
        let between = |p: i32, q: i32| (f64::from(p) + share * f64::from(q - p)).round_ties_even() as i32;
        let across = std::array::from_fn(|i| {
            let (p, q) = (arrival[i], departure[i]);
            Point::new(between(p.x, q.x), between(p.y, q.y))
        });
        let [a, b] = (self.over)(share);
        let valley: Station = at(across, a.max(b));

        // Each side of the pillar's top, upwards: its foot, the underside and the top of the
        // beam there, and the top of the other beam where that is higher.
        let mut left = vec![low, self.clearances[0], a0, a0.max(b0)];
        let mut right = vec![low, self.clearances[1], b1, a1.max(b1)];
        left.dedup();
        right.dedup();
        if self.clearances[0] > low {
            faces.under(&[at(arrival, self.clearances[0]), at(arrival, low)]);
        }
        if self.clearances[1] > low {
            faces.under(&[at(departure, low), at(departure, self.clearances[1])]);
        }
        let mut over = vec![at(arrival, a0)];
        over.extend((b0 > a0).then(|| at(arrival, b0)));
        over.push(valley);
        over.extend((a1 > b1).then(|| at(departure, a1)));
        over.push(at(departure, b1));
        faces.over(&over);

        // Every point of the outline can be seen from the valley.
        let left = left.into_iter().rev().map(|z| at(arrival, z).1);
        let outline: Vec<_> = left.chain(right.into_iter().map(|z| at(departure, z).1)).collect();
        let [near, far] = valley.1;
        for pair in outline.windows(2) {
            faces.0.extend([[pair[0][0], pair[1][0], near], [pair[1][1], pair[0][1], far]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::rectangle;
    use crate::mesh::{inspect, mesh_attached};
    use crate::rng::Rng;

    #[test]
    fn each_foot_is_chamfered_only_when_it_fits() {
        let plain = vec![vec![rectangle(0, 0, 3_000, 4_000)], vec![rectangle(5_000, 1_250, 7_500, 2_750)]];
        let surface = Surface { base: &plain, top: &plain, size: (7_500, 4_000) };
        let ends = [[1_300, 2_000], [6_250, 2_000]];
        let raised = RaisedSettings { roof: RoofProfile::Teardrop, clearance_mm: 4.0, ..RaisedSettings::EARLIER };
        let spec = Spec { width: um(raised.width_mm), raised: Some(raised) };
        let mut supports = Supports { spec: Some(spec), thickness: 1_200, ..Supports::default() };
        supports.add(supports.manual(spec, &surface, ends, None).unwrap());
        supports.chamfer_feet(&surface);
        assert_eq!(supports.placed[0].flares, [FOOT_FLARE, 0]);
        assert_eq!(supports.placed[0].beam.ends, ends);
        let mut slabs = vec![Slab { z0: 0, z1: 1_200, shapes: plain }];
        let attachments = supports.extend_slabs(&mut slabs, 1_200).unwrap();
        let mesh = mesh_attached(&slabs, &attachments).unwrap();
        let report = inspect(&mesh);
        assert!(report.is_closed() && report.pieces == 1, "{report:?}");
        assert_eq!(attachments.iter().filter(|attachment| attachment.top.is_some()).count(), 1);
        assert!(!mesh.vertices.iter().any(|v| v[2] == 1_400), "the foot must not have a halfway tread");
        let has_slope = mesh.triangles.iter().any(|face| {
            let vertices = face.map(|i| mesh.vertices[i as usize]);
            vertices.iter().all(|v| v[0] <= 1_300)
                && vertices.iter().any(|v| v[2] == 1_200)
                && vertices.iter().any(|v| v[2] == 1_600)
        });
        assert!(has_slope, "the back of the foot must rise from the wider landing to the pillar");
        // A caller meshing at another thickness cannot overrun the clearance.
        assert!(matches!(supports.extend_slabs(&mut Vec::new(), 3_800), Err(Error::Settings(_))));
        assert!(matches!(supports.extend_slabs(&mut Vec::new(), 3_600), Err(Error::Settings(_))));
    }

    #[test]
    fn a_smooth_vertical_triangle_recovers_its_thickness_after_the_pillar() {
        let raised = RaisedSettings {
            width_mm: 1.2,
            roof: RoofProfile::Triangular,
            normal_roof: false,
            smooth_joins: true,
            ..RaisedSettings::default()
        };
        let width = um(raised.width_mm);
        let beam = Beam::new([[0, 0], [12_400, 0]], width);
        let roof = roof(beam, raised).unwrap();
        // Intersect the meshed near side at x, including the edges shared by
        // the top and underside. Sample between vertices as well as at the peak.
        let range = |x: i32| {
            roof.faces
                .iter()
                .flat_map(|f| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])])
                .filter(|&([ax, ay, _], [bx, by, _])| {
                    ay == -width / 2 && by == ay && ax != bx && (ax.min(bx)..=ax.max(bx)).contains(&x)
                })
                .map(|([ax, _, az], [bx, _, bz])| {
                    f64::from(az) + f64::from(bz - az) * f64::from(x - ax) / f64::from(bx - ax)
                })
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), z| (low.min(z), high.max(z)))
        };
        let (_, at_wall) = range(0);
        let (_, over_pillar) = range(width / 2);
        assert!(over_pillar > at_wall, "the outer roof must rise without a ledge");
        for x in [2_000, 3_700, 6_200, 8_700, 10_400] {
            let (low, high) = range(x);
            let thickness = f64::from(um(raised.beam_mm));
            assert!((high - low - thickness).abs() <= 1.0, "x={x}: roof thickness was {}", high - low);
        }
    }

    #[test]
    fn narrow_pillars_and_short_spans_still_make_closed_roofs() {
        for profile in [RoofProfile::Triangular, RoofProfile::Teardrop] {
            for width_mm in [0.6, 5.0] {
                let width = um(width_mm);
                let depth = f64::from(width);
                for beam_mm in [0.4, 1.0, 1.446, 5.0] {
                    for step in [[2 * width + 9, 0], [2 * width + 200, 0], [2 * width, 1_000], [30_000, 0]] {
                        let beam = Beam::new([[0, 0], step], width);
                        for (normal_roof, smooth_joins) in [(false, false), (false, true), (true, false), (true, true)]
                        {
                            let raised = RaisedSettings {
                                width_mm,
                                beam_mm,
                                roof: profile,
                                normal_roof,
                                smooth_joins,
                                ..RaisedSettings::default()
                            };
                            let roof = roof(beam, raised).unwrap();
                            let slab = Slab { z0: 0, z1: roof.z, shapes: roof.base.clone() };
                            let mesh = mesh_attached(&[slab], &[roof]).unwrap();
                            let report = inspect(&mesh);
                            assert!(report.is_closed() && report.pieces == 1, "{raised:?}, {step:?}: {report:?}");
                            let top = um(raised.clearance_mm) + peak(beam, profile) + roof_thickness_at_peak(raised);
                            assert_eq!(mesh.vertices.iter().map(|v| v[2]).max(), Some(top));
                            if normal_roof {
                                let radius = shoulder_radius(beam.length / 2.0 - depth, profile);
                                let outer = outer_shoulder(
                                    depth,
                                    radius,
                                    um(raised.clearance_mm),
                                    um(beam_mm),
                                    Some(beam.length / 2.0),
                                );
                                assert!(outer.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "{outer:?}");
                                assert!(outer.last().unwrap().0 < beam.length / 2.0 && outer.last().unwrap().1 <= top);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_end_carries_on_into_one_other_support() {
        // Two pieces with an opening between them, and one to the right across another.
        let plate = [[0, 8_000], [12_000, 20_000], [24_000, 32_000]];
        let plate: Shapes = plate.into_iter().map(|[from, to]| vec![rectangle(from, 0, to, 20_000)]).collect();
        let surface = Surface { base: &plate, top: &plate, size: (32_000, 20_000) };
        let raised = RaisedSettings { width_mm: 5.0, ..RaisedSettings::default() };
        let spec = Spec { width: 5_000, raised: Some(raised) };
        let mut supports = Supports { spec: Some(spec), thickness: 1_200, ..Supports::default() };
        supports.add(supports.manual(spec, &surface, [[2_000, 10_000], [18_000, 10_000]], Some(0)).unwrap());
        // Each of these could carry on from the wide foot of the one placed by hand.
        let suggested = |y| Beam::new([[16_500, y], [26_000, y]], 1_200);
        let joints =
            |supports: &Supports, y, spread| supports.joints_of_suggestion(suggested(y), [1, 2], &surface, spread);
        assert_eq!(joints(&supports, 9_000, false), None, "the original placement does not share");
        let first = joints(&supports, 9_000, true).unwrap();
        assert!(first[0].is_some() && first[1].is_none());
        let beam = suggested(9_000);
        supports.add(Placed {
            beam,
            shape: beam.outline(),
            pieces: [1, 2],
            along: vec![1, 2],
            gap: beam.span(beam.depth),
            edit: None,
            raised: Some(RaisedSettings { width_mm: 1.2, ..raised }),
            flares: [0; 2],
            joints: first,
        });
        // The second gives way, and the two that share go on pointing at each other.
        assert_eq!(joints(&supports, 11_000, true), None);
        for (i, end) in [(0, 1), (1, 0)] {
            let (j, other) = supports.placed[i].joints[end].as_ref().unwrap().with;
            assert_eq!(supports.placed[j].joints[other].as_ref().unwrap().with, (i, end));
        }
        assert_eq!(supports.roofed().collect::<Vec<_>>(), [[(0, 1), (1, 1)]]);
        // The top view shows the pillar they share, which is not the foot of either.
        let drawn = supports.drawing(20_000);
        let pillar = svg_path(&[supports.placed[0].joints[1].as_ref().unwrap().pillar.clone()], 20_000);
        assert!(drawn.iter().all(|support| support.feet_path.contains(&pillar)), "{drawn:?}");
    }

    #[test]
    #[allow(clippy::cast_possible_truncation, reason = "the runs stay within a plate or two")]
    fn beams_of_any_size_and_shape_close_over_the_pillars_they_share() {
        fn pick<T: Copy>(rng: &mut Rng, options: &[T]) -> T {
            options[rng.below(options.len())]
        }
        let mut rng = Rng::new(7);
        let mut built = 0;
        for case in 0..1_500 {
            let (normal_roof, smooth_joins) = (case % 2 == 0, case % 4 < 2);
            let mut start = [40_000.0_f64; 2];
            let mut angle: f64 = pick(&mut rng, &[0.0, 90.0, 17.0, 45.0, 133.0, 211.0, 300.5]);
            let mut run: Vec<(Beam, RaisedSettings)> = Vec::new();
            for _ in 0..2 + case % 3 {
                let raised = RaisedSettings {
                    width_mm: pick(&mut rng, &[0.6, 1.2, 1.4, 1.6, 2.0, 5.0]),
                    clearance_mm: pick(&mut rng, &[5.0, 5.0, 5.001, 6.0, 4.4, 12.0]),
                    beam_mm: pick(&mut rng, &[0.4, 1.0, 1.4, 1.446, 5.0]),
                    roof: pick(&mut rng, &[RoofProfile::Triangular, RoofProfile::Teardrop, RoofProfile::Flat]),
                    normal_roof,
                    smooth_joins,
                    ..RaisedSettings::default()
                };
                let width = f64::from(um(raised.width_mm));
                let length = 2.0 * width + pick(&mut rng, &[500.0, 1_500.0, 7_000.0, 34_800.0]);
                let way = [libm::cos(angle.to_radians()), libm::sin(angle.to_radians())];
                let end = [0, 1].map(|i| start[i] + length * way[i]);
                let ends = [start, end].map(|p| p.map(|v| v.round_ties_even() as i32));
                let beam = Beam::new(ends, um(raised.width_mm));
                if run.last().is_some_and(|&(last, _)| shared_pillar(last, beam).is_none()) {
                    break;
                }
                run.push((beam, raised));
                // The next one starts at the back of this one's last foot, or near it.
                let back = width + pick(&mut rng, &[0.0, 0.0, 150.0, -200.0]);
                start = [0, 1].map(|i| end[i] - back * way[i]);
                angle += pick(&mut rng, &[0.0, 0.0, 0.3, 8.0, -20.0, 40.0]);
            }
            if run.len() < 2 || run.iter().all(|(_, raised)| raised.roof.is_flat()) {
                continue;
            }
            built += 1;
            let solid = joined_roofs(&run).unwrap();
            let slab = Slab { z0: 0, z1: solid.z, shapes: solid.base.clone() };
            let mesh = mesh_attached(&[slab], &[solid]).unwrap_or_else(|error| panic!("{run:?}: {error}"));
            let report = inspect(&mesh);
            assert!(report.is_closed() && report.pieces == 1, "{run:?}: {report:?}");
        }
        assert!(built > 1_000, "only {built} runs were built");
    }

    #[test]
    fn the_end_of_one_beam_does_not_add_a_step_to_another() {
        let raised = RaisedSettings { beam_mm: 0.9, clearance_mm: 4.0, ..RaisedSettings::EARLIER };
        let width = um(raised.width_mm);
        let placed = |y, gap| {
            let beam = Beam::new([[0, y], [2 * width + gap, y]], width);
            Placed {
                beam,
                shape: beam.outline(),
                pieces: [0, 1],
                along: vec![0, 1],
                gap,
                edit: None,
                raised: Some(raised),
                flares: [0; 2],
                joints: [None, None],
            }
        };
        let supports = Supports {
            spec: Some(Spec { width, raised: Some(raised) }),
            placed: vec![placed(0, 30_400), placed(4_000, 34_800)],
            ..Supports::default()
        };
        let mut slabs = Vec::new();
        supports.extend_slabs(&mut slabs, 1_200).unwrap();
        let at = |z| &slabs.iter().find(|slab| slab.z0 == z).unwrap().shapes;
        let long = supports.placed[1].beam;
        assert!(at(5_000).ends_with(&long.feet(2_400)));
        assert_eq!(at(5_100), &long.feet(2_400));
        assert_eq!(at(5_200), &long.feet(2_600));
    }
}
