//! Looking at one plate and changing its bridges.
//!
//! Plates are numbered from 1 by their paint, as "Plate N" in the web app. Bridges are
//! numbered from 1 in the order of the report's `bridges` list, and positions are millimetres
//! from the plate's bottom-left corner with y up. The plate includes its margin.

#![allow(clippy::doc_markdown, reason = "these comments are the tool descriptions a model reads")]

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rmcp::model::ContentBlock;
use rmcp::service::{RequestContext, RoleServer};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Deserialize;
use serde_json::{Value, json};
use stencilator_core::Error;
use stencilator_core::plate::{
    BridgeChange, BridgeRefusal, BridgeScope, Ends, MeshPreviewOptions, Plate, PlateSettings, PreviewLayers,
    PreviewOptions, RaisedDimensions, RoofProfile, SupportDrawing, SupportEdit, SupportIssue, SupportKind,
    apply_bridge_changes, mesh_preview_png, plate_preview_png,
};
use stencilator_core::project::{Colour, Project};

use super::design::Design;
use super::workspace::{MAX_INPUT_BYTES, Workspace};
use super::{Reply, active, compact};
use crate::freeform::{self, bridges_json};
use crate::hex;
use crate::sources::label_font;

/// The most changes one request may make.
const MAX_CHANGES: usize = 64;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PreviewRequest {
    pub(super) design: Design,
    /// Plate number from 1, as Plate N in the web app.
    #[schemars(range(min = 1))]
    pub(super) plate: u32,
    /// Longest side in pixels, 256 to 1600 (800).
    pub(super) size_px: Option<u32>,
    /// What to mark in the top view; all by default.
    pub(super) show: Option<Vec<Layer>>,
    /// "top" (default) for the marked mm grid, or "3d" to see the actual mesh.
    #[serde(default)]
    view: View,
    /// For 3D only: rotation around the plate, −180 to 180 degrees (default −15).
    #[schemars(range(min = -180, max = 180))]
    azimuth_deg: Option<f64>,
    /// For 3D only: angle above the plate, 10 to 85 degrees (default 38).
    #[schemars(range(min = 10, max = 85))]
    elevation_deg: Option<f64>,
    /// For 3D only: zoom in on a placed bridge by its current number.
    #[schemars(range(min = 1))]
    bridge: Option<u32>,
    /// true to show the plate's fill plate, which opens only where its flat bridges
    /// cover the opening.
    fill: Option<bool>,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[schemars(inline)]
enum View {
    #[default]
    #[serde(rename = "top")]
    Top,
    #[serde(rename = "3d")]
    ThreeD,
}

// Something a picture of a plate can mark.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub(super) enum Layer {
    Islands,
    ThinWebs,
    WeaklyHeld,
    NarrowOpenings,
    Bridges,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct EditRequest {
    pub(super) design: Design,
    /// Plate number from 1, as Plate N in the web app.
    #[schemars(range(min = 1))]
    pub(super) plate: u32,
    /// In order. Ids are bridge numbers of the design as given; one change per bridge.
    #[schemars(schema_with = "changes_schema")]
    pub(super) changes: Vec<Change>,
    /// New .stencilator file to save the edited design in; nothing is written without it.
    pub(super) path: Option<PathBuf>,
    /// Also return a picture of the edited plate.
    pub(super) preview: Option<bool>,
}

/// One change: exactly one of remove, move, add, resize and restore.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    /// Bridge id to remove. Removing an added bridge or an old removal forgets it.
    remove: Option<u32>,
    /// Bridge id to move to `ends_mm`.
    #[serde(rename = "move")]
    move_to: Option<u32>,
    /// {"ends_mm": [[x0, y0], [x1, y1]]}
    add: Option<NewBridge>,
    /// Raised bridge id to give `width_mm`, `clearance_mm`, `beam_mm` or `roof`.
    resize: Option<u32>,
    /// true: drop all saved edits on this plate, back to the suggestions.
    restore: Option<bool>,
    /// With move: new outside ends in mm from the plate's bottom-left corner, y up.
    ends_mm: Option<[[f64; 2]; 2]>,
    /// With resize: 0.6 to 5.
    width_mm: Option<f64>,
    /// With resize: 0.4 to 30, at least 0.2 above the plate's top.
    clearance_mm: Option<f64>,
    /// With resize: 0.4 to 5.
    beam_mm: Option<f64>,
    /// With resize.
    roof: Option<Roof>,
}

/// The changes as one flat shape, which keeps the tool list short; the fields that go with
/// each kind of change are checked when the request is read.
fn changes_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "type": "array",
        "minItems": 1,
        "maxItems": 64,
        "items": {
            "type": "object",
            "description": "Exactly one of: remove (bridge id); move (id, with ends_mm); add ({ends_mm}); resize \
                            (raised bridge id, with any of width_mm 0.6-5, clearance_mm 0.4-30, beam_mm 0.4-5, \
                            roof flat|triangular|teardrop); restore (true: drop this plate's saved edits). \
                            ends_mm: [[x0, y0], [x1, y1]] in mm from the plate's bottom-left corner, y up.",
            "properties": {
                "remove": { "type": "integer" },
                "move": { "type": "integer" },
                "add": { "type": "object", "properties": { "ends_mm": { "type": "array" } }, "required": ["ends_mm"] },
                "resize": { "type": "integer" },
                "restore": { "type": "boolean" },
                "ends_mm": { "type": "array" },
                "width_mm": { "type": "number" },
                "clearance_mm": { "type": "number" },
                "beam_mm": { "type": "number" },
                "roof": { "enum": ["flat", "triangular", "teardrop"] }
            },
            "additionalProperties": false
        }
    })
}

/// The shape of a raised bridge's ceiling.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Roof {
    Flat,
    Triangular,
    Teardrop,
}

impl From<Roof> for RoofProfile {
    fn from(roof: Roof) -> Self {
        match roof {
            Roof::Flat => Self::Flat,
            Roof::Triangular => Self::Triangular,
            Roof::Teardrop => Self::Teardrop,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewBridge {
    /// [[x0, y0], [x1, y1]] in mm from the plate's bottom-left corner, y up.
    ends_mm: [[f64; 2]; 2],
}

/// The number of a plate among the built plates: the paint's number counted from 1.
fn locate(built: &freeform::Built, number: u32) -> Result<usize, String> {
    let wanted = usize::try_from(number).ok().and_then(|number| number.checked_sub(1));
    wanted.and_then(|paint| built.plates.iter().position(|plate| plate.paint == paint)).ok_or_else(|| {
        let numbers: Vec<String> = built.plates.iter().map(|plate| (plate.paint + 1).to_string()).collect();
        if numbers.is_empty() {
            "Every paint is skipped, so there are no plates.".to_owned()
        } else {
            format!("There is no plate {number}. The plates are numbered {}.", numbers.join(", "))
        }
    })
}

/// The picture of a plate and its bridges.
pub(super) fn preview(
    workspace: &Workspace,
    request: PreviewRequest,
    context: &RequestContext<RoleServer>,
) -> Result<Reply, String> {
    if matches!(request.view, View::ThreeD) {
        return preview_3d(workspace, request, context);
    }
    let fill = request.fill == Some(true);
    if fill && request.bridge.is_some() {
        return Err(NO_FILL_BRIDGES.to_owned());
    }
    if request.azimuth_deg.is_some() || request.elevation_deg.is_some() || request.bridge.is_some() {
        return Err("Use view “3d” to change the camera or zoom in on a bridge.".to_owned());
    }
    let layers = request.show.map_or_else(PreviewLayers::default, |shown| {
        let has = |wanted: fn(Layer) -> bool| shown.iter().copied().any(wanted);
        PreviewLayers {
            islands: has(|layer| matches!(layer, Layer::Islands)),
            thin_webs: has(|layer| matches!(layer, Layer::ThinWebs)),
            weakly_held: has(|layer| matches!(layer, Layer::WeaklyHeld)),
            narrow_openings: has(|layer| matches!(layer, Layer::NarrowOpenings)),
            bridges: has(|layer| matches!(layer, Layer::Bridges)),
        }
    });
    let options = PreviewOptions { size_px: request.size_px.unwrap_or(800), layers };
    let (project, built) = super::build_freeform(workspace, request.design, context)?;
    let index = locate(&built, request.plate)?;
    active(context)?;
    let blocks = picture(&built, index, request.plate, &project.plate_settings(), options, fill)?;
    Ok(Reply::Content(blocks))
}

fn preview_3d(
    workspace: &Workspace,
    request: PreviewRequest,
    context: &RequestContext<RoleServer>,
) -> Result<Reply, String> {
    if request.show.is_some() {
        return Err("Problem markers are available in the top view only. Omit “show” for a 3D preview.".to_owned());
    }
    let mut options = MeshPreviewOptions::default();
    options.size_px = request.size_px.unwrap_or(options.size_px);
    options.azimuth_deg = request.azimuth_deg.unwrap_or(options.azimuth_deg);
    options.elevation_deg = request.elevation_deg.unwrap_or(options.elevation_deg);
    options.check().map_err(|error| error.to_string())?;
    let fill = request.fill == Some(true);
    if fill && request.bridge.is_some() {
        return Err(NO_FILL_BRIDGES.to_owned());
    }
    let (project, built) = super::build_freeform(workspace, request.design, context)?;
    let index = locate(&built, request.plate)?;
    let plate = if fill { fill_of(&built, index, request.plate)? } else { &built.plates[index] };
    if let Some(id) = request.bridge {
        let index = id.checked_sub(1).and_then(|value| usize::try_from(value).ok());
        let bridge = index
            .and_then(|i| plate.support_drawings().into_iter().nth(i))
            .ok_or_else(|| format!("There is no bridge {id} on plate {}.", request.plate))?;
        if bridge.issue.is_some() {
            return Err(format!("Bridge {id} could not be placed. Use the top view to see its saved position."));
        }
        options.focus = Some(bridge.ends);
    }
    active(context)?;
    let thickness = project.stencils.thickness_mm;
    let mesh = plate.mesh(thickness).map_err(|error| error.to_string())?;
    active(context)?;
    let preview = mesh_preview_png(&mesh, thickness, &options).map_err(|error| error.to_string())?;
    active(context)?;
    let text = json!({
        "view": "3d",
        "plate": request.plate,
        "colour": hex(plate.colour),
        "width_mm": f64::from(plate.size_um.0) / 1000.0,
        "height_mm": f64::from(plate.size_um.1) / 1000.0,
        "mesh_height_mm": f64::from(mesh.vertices.iter().map(|v| v[2]).max().unwrap_or(0)) / 1000.0,
        "azimuth_deg": options.azimuth_deg,
        "elevation_deg": options.elevation_deg,
        "focused_bridge": request.bridge,
        "origin": "bottom-left, y up",
        "bridges": bridges_json(plate, &project.plate_settings()),
    });
    Ok(Reply::Content(vec![
        ContentBlock::image(STANDARD.encode(&preview.png), "image/png"),
        ContentBlock::text(text.to_string()),
    ]))
}

const NO_FILL_BRIDGES: &str = "A fill plate has no bridges; preview its plate to see them.";

/// The plate's fill plate, or why it has none.
fn fill_of(built: &freeform::Built, index: usize, number: u32) -> Result<&Plate, String> {
    built.plates[index]
        .fill()
        .ok_or_else(|| format!("Plate {number} has no fill plate. Fill plates need flat bridges and fill_overlap_mm."))
}

/// A PNG of one plate, then a line of JSON saying what it shows.
fn picture(
    built: &freeform::Built,
    index: usize,
    number: u32,
    settings: &PlateSettings,
    options: PreviewOptions,
    fill: bool,
) -> Result<Vec<ContentBlock>, String> {
    let (plate, problems) = if fill {
        let plate = fill_of(built, index, number)?;
        let problems = built.problems[index]
            .fill
            .as_deref()
            .ok_or_else(|| format!("Plate {number}'s fill plate could not be checked."))?;
        (plate, problems)
    } else {
        (&built.plates[index], &built.problems[index])
    };
    let preview = plate_preview_png(plate, problems, &options, label_font()).map_err(|error| error.to_string())?;
    let mut text = json!({
        "plate": number,
        "colour": hex(plate.colour),
        "width_mm": f64::from(plate.size_um.0) / 1000.0,
        "height_mm": f64::from(plate.size_um.1) / 1000.0,
        "px_per_mm": (preview.px_per_mm * 10_000.0).round() / 10_000.0,
        "origin": "bottom-left, y up",
        "bridges": bridges_json(plate, settings),
    });
    if fill {
        text["fill"] = Value::Bool(true);
    }
    Ok(vec![ContentBlock::image(STANDARD.encode(&preview.png), "image/png"), ContentBlock::text(text.to_string())])
}

/// Why a change was not made.
struct Failure {
    issue: Option<&'static str>,
    message: String,
}

impl Failure {
    fn says(message: impl Into<String>) -> Self {
        Self { issue: None, message: message.into() }
    }

    fn issue(issue: SupportIssue) -> Self {
        let message = match issue {
            SupportIssue::Landings => "Each end needs room for its full landing on solid material.",
            SupportIssue::Span => "The support must reach across an opening, with room for a whole foot on each side.",
            SupportIssue::Conflict => "This support would touch another manual support.",
            SupportIssue::Clearance => "Leave at least 0.2 mm between the bridge clearance and the top of the plate.",
            SupportIssue::Suggestion => {
                "This saved removal no longer matches a suggested support. Review the new suggestions."
            }
        };
        Self { issue: Some(issue.code()), message: message.to_owned() }
    }

    fn refusal(refusal: BridgeRefusal, id: Option<usize>) -> Self {
        match refusal {
            BridgeRefusal::Issue(issue) => Self::issue(issue),
            BridgeRefusal::Dimensions => Self::says(
                "Use a width of 0.6 to 5 mm and a thickness of 0.4 to 5 mm. Clearance must be 0.4 to 30 mm and at \
                 least 0.2 mm above the top of the plate.",
            ),
            BridgeRefusal::TooMany => Self::says(
                "This project already has 512 support edits. Remove a manual addition or restore suggestions.",
            ),
            BridgeRefusal::NotRaised => Self::says("Only raised bridges have dimensions to change."),
            BridgeRefusal::Stale => Self::says(format!(
                "Bridge {} was already changed or restored earlier in this request, so its number no longer \
                 applies. Check the design again for new numbers.",
                id.map_or_else(String::new, |id| id.to_string())
            )),
            BridgeRefusal::Invalid(message) => Self::says(message),
        }
    }
}

/// The ends in whole micrometres, on the plate.
#[allow(clippy::cast_possible_truncation, reason = "the ends are checked to lie on the plate")]
fn ends_um(ends: [[f64; 2]; 2], size: (i32, i32)) -> Result<Ends, Failure> {
    let mut checked = [[0; 2]; 2];
    for (end, values) in ends.iter().enumerate() {
        for (axis, &value) in values.iter().enumerate() {
            if !value.is_finite() {
                return Err(Failure::says("The ends must be numbers of millimetres."));
            }
            let limit = f64::from(if axis == 0 { size.0 } else { size.1 });
            let micrometres = (value * 1000.0).round();
            if !(0.0..=limit).contains(&micrometres) {
                return Err(Failure::says(format!(
                    "The ends must lie on the plate, {} x {} mm, measured from its bottom-left corner with y up.",
                    f64::from(size.0) / 1000.0,
                    f64::from(size.1) / 1000.0
                )));
            }
            checked[end][axis] = micrometres as i32;
        }
    }
    Ok(checked)
}

/// The engine's changes and the bridge ids they came from.
type Plan<'a> = (Vec<BridgeChange<'a>>, Vec<Option<usize>>);

/// The requested changes as the engine's, with each bridge number resolved against the
/// bridges as they were, up to the first change that cannot be read, which comes back with
/// its position and why. The ids come back in step, for explaining a stale number.
fn plan<'a>(
    requested: &[Change],
    drawings: &'a [SupportDrawing],
    size: (i32, i32),
) -> (Plan<'a>, Option<(usize, Failure)>) {
    let mut changes = Vec::with_capacity(requested.len());
    let mut ids = Vec::with_capacity(requested.len());
    let mut used = Vec::new();
    for (index, change) in requested.iter().enumerate() {
        match plan_one(change, drawings, size, &mut used) {
            Ok((planned, id)) => {
                changes.push(planned);
                ids.push(id);
            }
            Err(failure) => return ((changes, ids), Some((index, failure))),
        }
    }
    ((changes, ids), None)
}

/// One requested change as the engine's, and the number of the bridge it changes. `used`
/// holds the positions of the bridges that earlier changes refer to.
fn plan_one<'a>(
    change: &Change,
    drawings: &'a [SupportDrawing],
    size: (i32, i32),
    used: &mut Vec<usize>,
) -> Result<(BridgeChange<'a>, Option<usize>), Failure> {
    let actions = [
        change.remove.is_some(),
        change.move_to.is_some(),
        change.add.is_some(),
        change.resize.is_some(),
        change.restore.is_some(),
    ];
    if actions.into_iter().filter(|&given| given).count() != 1 {
        return Err(Failure::says("Give exactly one of remove, move, add, resize and restore in each change."));
    }
    let dimensions = [change.width_mm, change.clearance_mm, change.beam_mm];
    let id = change.remove.or(change.move_to).or(change.resize);
    let resolved = id
        .map(|id| {
            let position = usize::try_from(id).ok().and_then(|id| id.checked_sub(1));
            let found = position.filter(|_| used.iter().all(|&earlier| Some(earlier) != position));
            match (position.and_then(|p| drawings.get(p)), found) {
                (Some(drawing), Some(position)) => {
                    used.push(position);
                    Ok((drawing, position + 1))
                }
                (Some(_), None) => Err(Failure::says(format!(
                    "Bridge {id} is already changed in this request. Send one change per bridge."
                ))),
                (None, _) => Err(Failure::says(format!(
                    "There is no bridge {id}. This plate has {} (numbered from 1).",
                    drawings.len()
                ))),
            }
        })
        .transpose()?;
    let bridge = || resolved.map(|(drawing, _)| drawing).ok_or_else(|| Failure::says("No bridge."));
    let stray = |fields: &[(&str, bool)]| match fields.iter().find(|(_, given)| *given) {
        Some((name, _)) => Err(Failure::says(format!("{name} does not go with this change."))),
        None => Ok(()),
    };
    let has_dimensions = dimensions.iter().any(Option::is_some) || change.roof.is_some();
    let planned = if change.remove.is_some() {
        stray(&[("ends_mm", change.ends_mm.is_some()), ("A dimension", has_dimensions)])?;
        BridgeChange::Remove(bridge()?)
    } else if change.move_to.is_some() {
        stray(&[("A dimension", has_dimensions)])?;
        let ends = change.ends_mm.ok_or_else(|| Failure::says("Move needs ends_mm."))?;
        BridgeChange::Move(bridge()?, ends_um(ends, size)?)
    } else if let Some(new) = &change.add {
        stray(&[("ends_mm", change.ends_mm.is_some()), ("A dimension", has_dimensions)])?;
        BridgeChange::Add(ends_um(new.ends_mm, size)?)
    } else if change.resize.is_some() {
        stray(&[("ends_mm", change.ends_mm.is_some())])?;
        if !has_dimensions {
            return Err(Failure::says("Resize needs width_mm, clearance_mm, beam_mm or roof."));
        }
        if dimensions.iter().flatten().any(|value| !value.is_finite()) {
            return Err(Failure::says("The dimensions must be numbers of millimetres."));
        }
        let drawing = bridge()?;
        let Some(current) = drawing.raised else {
            return Err(Failure::refusal(BridgeRefusal::NotRaised, None));
        };
        BridgeChange::Resize(
            drawing,
            RaisedDimensions {
                width_mm: change.width_mm.unwrap_or(current.width_mm),
                clearance_mm: change.clearance_mm.unwrap_or(current.clearance_mm),
                beam_mm: change.beam_mm.unwrap_or(current.beam_mm),
                roof: change.roof.map_or(current.roof, RoofProfile::from),
            },
        )
    } else {
        if change.restore != Some(true) {
            return Err(Failure::says("Use \"restore\": true, or leave it out."));
        }
        stray(&[("ends_mm", change.ends_mm.is_some()), ("A dimension", has_dimensions)])?;
        BridgeChange::Restore
    };
    Ok((planned, resolved.map(|(_, id)| id)))
}

/// The plate being changed, in the design as it was given.
struct Target<'a> {
    project: &'a Project,
    built: &'a freeform::Built,
    paint: usize,
    scope: BridgeScope,
}

/// The saved edits after the changes, or which change was refused and why. Each support is
/// tried against the plate that the edits so far would make. `go_on` is asked before each
/// rebuild; once it fails, so does the change being tried, with its message.
fn apply(
    target: &Target<'_>,
    changes: &[BridgeChange<'_>],
    go_on: impl Fn() -> Result<(), String>,
) -> Result<Vec<SupportEdit>, (usize, BridgeRefusal)> {
    let saved = target.project.plate_settings().support_edits;
    let mut working = target.project.clone();
    let mut tried: Option<(Vec<SupportEdit>, Vec<Plate>)> = None;
    apply_bridge_changes(&saved, &target.scope, changes, |current, ends, at, raised| {
        let plates: &[Plate] = if current == saved.as_slice() {
            &target.built.plates
        } else {
            if tried.as_ref().is_none_or(|(edits, _)| edits != current) {
                go_on().map_err(Error::Geometry)?;
                working.freeform.support_edits = current.to_vec();
                tried = Some((current.to_vec(), target.built.plates_for(&working).map_err(Error::Geometry)?));
            }
            tried.as_ref().map_or(&[][..], |(_, plates)| plates)
        };
        let plate = plates
            .iter()
            .find(|plate| plate.paint == target.paint)
            .ok_or_else(|| Error::Geometry("The plate could not be built again.".to_owned()))?;
        plate.support_issue_with(ends, at, raised)
    })
}

/// Applies changes to one plate's bridges, saves the design if asked, and reports.
pub(super) fn edit(
    workspace: &Workspace,
    request: EditRequest,
    context: &RequestContext<RoleServer>,
) -> Result<Reply, String> {
    if request.changes.is_empty() || request.changes.len() > MAX_CHANGES {
        return Err(format!("Send between 1 and {MAX_CHANGES} changes."));
    }
    let destination = match &request.path {
        Some(path) => {
            if super::design::extension(path).as_deref() != Some("stencilator") {
                return Err("Save the edited design as a new .stencilator file.".to_owned());
            }
            Some(workspace.destination(path)?)
        }
        None => None,
    };
    let (mut project, built) = super::build_freeform(workspace, request.design, context)?;
    let settings = project.plate_settings();
    let kind = match (settings.raised_connectors, settings.bridge_width_mm) {
        (Some(_), _) => SupportKind::Raised,
        (None, Some(_)) => SupportKind::Flat,
        (None, None) => {
            return Err("This design has no bridges to edit. Set freeform.bridge_width_mm for flat bridges, or \
                        freeform.raised_connectors ({} for the defaults) for raised ones."
                .to_owned());
        }
    };
    let index = locate(&built, request.plate)?;
    let (paint, size) = (built.plates[index].paint, built.plates[index].size_um);
    let colour = Colour(built.plates[index].colour);
    let drawings = built.plates[index].support_drawings();
    let scope =
        BridgeScope { paint: colour, kind, defaults: settings.raised_connectors, thickness_mm: settings.thickness_mm };
    active(context)?;

    // The changes before one that cannot be read are still tried, so that the failure
    // reported is the first in the request. A cancelled request stops between rebuilds
    // and is reported as cancelled just below.
    let ((changes, ids), unplanned) = plan(&request.changes, &drawings, size);
    let target = Target { project: &project, built: &built, paint, scope };
    let outcome = apply(&target, &changes, || active(context))
        .map_err(|(index, refusal)| (index, Failure::refusal(refusal, ids[index])))
        .and_then(|edits| unplanned.map_or(Ok(edits), Err));
    active(context)?;

    let (applied, outcomes, built) = match outcome {
        Ok(edits) => {
            project.freeform.support_edits = edits;
            let built = built.rebuilt(&project)?;
            (true, request.changes.iter().map(|_| Ok(())).collect::<Vec<Result<(), Failure>>>(), built)
        }
        Err((failed, failure)) => {
            let mut outcomes: Vec<Result<(), Failure>> = (0..failed).map(|_| Ok(())).collect();
            outcomes.push(Err(failure));
            (false, outcomes, built)
        }
    };
    let changes: Vec<Value> = outcomes
        .iter()
        .enumerate()
        .map(|(index, outcome)| match outcome {
            Ok(()) => json!({ "index": index, "ok": true }),
            Err(Failure { issue: Some(issue), message }) => {
                json!({ "index": index, "ok": false, "issue": issue, "message": message })
            }
            Err(Failure { issue: None, message }) => json!({ "index": index, "ok": false, "message": message }),
        })
        .collect();

    let saving = applied.then_some(destination.as_ref().zip(request.path.as_deref())).flatten();
    let written: Vec<&Path> = saving.iter().map(|(_, path)| *path).collect();
    let report = built.report(&project, &written).summary_json();
    if let Some((destination, _)) = saving {
        let bytes = project.to_json();
        if bytes.len() as u64 > MAX_INPUT_BYTES {
            return Err("The saved project would exceed 128 MiB. Use a smaller source file.".to_owned());
        }
        active(context)?;
        workspace.write(destination, &bytes, || active(context))?;
    }
    let result = json!({
        "applied": applied,
        "changes": changes,
        "report": report,
        "written": written.iter().map(|path| path.display().to_string()).collect::<Vec<_>>(),
    });
    if request.preview != Some(true) {
        return Ok(Reply::Report(result));
    }
    let edited = locate(&built, request.plate)?;
    let mut blocks = vec![ContentBlock::text(compact(result).to_string())];
    blocks.extend(
        picture(&built, edited, request.plate, &project.plate_settings(), PreviewOptions::default(), false)?
            .into_iter()
            .take(1),
    );
    Ok(Reply::Content(blocks))
}
