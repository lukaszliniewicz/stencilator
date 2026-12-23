//! Local MCP access to the same project builds, reports and exports as the CLI.

mod bridges;
mod design;
#[cfg(test)]
mod tests;
mod workspace;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clap::Args;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::service::{RequestContext, RoleServer, ServerInitializeError};
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use stencilator_core::VERSION;
use stencilator_core::chart::TileChart;
use stencilator_core::export::{ChartFormat, encode_chart};
use stencilator_core::plate::{plate_files, plates_3mf};
use stencilator_core::project::{Mode, Project};
use stencilator_core::stencil::stencil_files;
use stencilator_core::zip::zip;
use tokio::sync::Mutex;

use self::bridges::{EditRequest, PreviewRequest};
use self::design::{Design, Section, extension};
use self::workspace::{MAX_INPUT_BYTES, Workspace};
use crate::freeform::Detail;
use crate::{freeform, tiles};

const CANCELLED: &str = "The stencil request was cancelled.";

#[derive(Args)]
pub(crate) struct McpArgs {
    /// Folder containing the artwork, projects and exports. Tool paths are relative to it.
    #[arg(long, value_name = "FOLDER")]
    workspace: PathBuf,
}

pub(crate) fn run(args: &McpArgs) -> Result<(), String> {
    let server = Server { workspace: Arc::new(Mutex::new(Workspace::new(&args.workspace)?)) };
    let runtime =
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
    let result = runtime.block_on(async {
        match server.serve(rmcp::transport::stdio_pipes()).await {
            Ok(service) => service.waiting().await.map_err(|error| error.to_string())?,
            Err(ServerInitializeError::ConnectionClosed(_)) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        Ok(())
    });
    // The SDK has drained responses and cancelled any remaining requests.
    // Don't keep a disconnected client waiting for an entire engine build.
    runtime.shutdown_timeout(Duration::from_secs(1));
    result
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CheckRequest {
    design: Design,
    /// "summary" (default): problems as counts and largest spots. "full": every spot.
    #[serde(default)]
    detail: Level,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
enum Level {
    #[default]
    Summary,
    Full,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DescribeRequest {
    /// One part only; all if left out.
    section: Option<Section>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExportRequest {
    design: Design,
    /// New file in an existing folder: .stencilator, .json (report), .zip (STLs), .3mf
    /// (free-form), .pdf, .png or .jpg (tile chart).
    path: PathBuf,
}

#[derive(Clone)]
struct Server {
    workspace: Arc<Mutex<Workspace>>,
}

#[tool_router]
impl Server {
    #[tool(
        description = "Check a design: paints, size, bed fit and printability warnings; writes nothing. Free-form plates with bridges list them (id, ends in mm from the plate's bottom-left corner, y up). Plates count from 1, as in the web app.",
        annotations(title = "Check stencils", read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn check_stencil(
        &self,
        Parameters(request): Parameters<CheckRequest>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.run_tool(context, move |workspace, context| {
            let (project, built) = build(workspace, request.design, context)?;
            active(context)?;
            let detail = match request.detail {
                Level::Summary => Detail::Summary,
                Level::Full => Detail::Full,
            };
            Ok(Reply::Report(built.report_with(&project, &[], detail)))
        })
        .await
    }

    #[tool(
        description = "Picture one free-form plate as a PNG, with its bridge list as text. View 'top' (default) marks problems and numbered bridges on a mm grid. View '3d' shows the actual export mesh from an angle; optionally zoom in on a numbered bridge. With flat bridges and fill_overlap_mm, fill: true shows the plate's fill plate instead. Bridge positions: mm from the plate's bottom-left corner, y up.",
        annotations(title = "Picture a plate", read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn preview_plate(
        &self,
        Parameters(request): Parameters<PreviewRequest>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.run_tool(context, move |workspace, context| bridges::preview(workspace, request, context)).await
    }

    #[tool(
        description = "Remove, move, add or resize bridges on one free-form plate, by the web app's rules. Ids and ends come from check_stencil or preview_plate. If one change fails none is kept. Saves only to a new .stencilator file, when path is given.",
        annotations(
            title = "Edit plate bridges",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn edit_bridges(
        &self,
        Parameters(request): Parameters<EditRequest>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.run_tool(context, move |workspace, context| bridges::edit(workspace, request, context)).await
    }

    #[tool(
        description = "List the settings a design accepts, as JSON schema.",
        annotations(
            title = "Describe settings",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn describe_settings(&self, Parameters(request): Parameters<DescribeRequest>) -> CallToolResult {
        tool_result(Ok(Reply::Report(design::describe_settings(request.section))))
    }

    #[tool(
        description = "Export one new file for a design and report what may not print well. .stencilator opens in the web app; .zip and free-form .3mf include any registration frame. Never overwrites.",
        annotations(
            title = "Export a stencil file",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn export_stencil(
        &self,
        Parameters(request): Parameters<ExportRequest>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.run_tool(context, move |workspace, context| export(workspace, request, context).map(Reply::Report)).await
    }
}

#[tool_handler]
#[allow(clippy::unused_async_trait_impl, reason = "the SDK generates an async tools/list handler")]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("stencilator", VERSION))
            .with_instructions(
                "Make painting stencils locally. check_stencil reports printability and, for free-form plates, \
                 numbers the bridges with their exact ends. Use preview_plate from above, then in 3D (view: '3d', \
                 optional bridge number) to check the actual landings and clearance. Prefer broad solid landings \
                 set back from narrow edges and tips; leave room for feet and spray without making the crossing \
                 needlessly long. Spread independent supports around an island where practical. Check gap_mm \
                 and foot_flares_mm; zero free span is not zero gap. A clean report does not prove print or spray \
                 performance. Use edit_bridges to trial changes without a path, or save to a new project and \
                 reopen it before export. Plates are numbered from 1 by their paint, as in the web app; \
                 each report's coat is the order to spray in, lightest first unless paint_order or \
                 coat_order says otherwise. Bridge ends are mm from the plate's bottom-left corner, y up. With flat \
                 bridges, fill_overlap_mm adds a fill plate after each bridged plate (its report is under fill), open \
                 only where the bridges cover the opening; spray it straight after its plate. All tool \
                 paths are relative to the workspace chosen at launch; no tool overwrites a file. Tile mode \
                 takes pictures and pixel-art SVGs (filled squares on one grid); free-form also takes any SVG \
                 and text. describe_settings lists every setting.",
            )
    }
}

impl Server {
    async fn run_tool(
        &self,
        context: RequestContext<RoleServer>,
        work: impl FnOnce(&Workspace, &RequestContext<RoleServer>) -> Result<Reply, String> + Send + 'static,
    ) -> CallToolResult {
        // One build at a time to bound memory use. The blocking worker keeps
        // its slot until it exits, while stdio can still receive cancellation.
        let workspace = tokio::select! {
            workspace = Arc::clone(&self.workspace).lock_owned() => workspace,
            () = context.ct.cancelled() => return tool_result(Err(CANCELLED.to_owned())),
        };
        let result = tokio::task::spawn_blocking(move || {
            active(&context)?;
            work(&workspace, &context).map(|reply| match reply {
                Reply::Report(report) => Reply::Report(compact(report)),
                other @ Reply::Content(_) => other,
            })
        })
        .await
        .unwrap_or_else(|_| Err("The stencil build stopped unexpectedly. Try again with a simpler design.".to_owned()));
        tool_result(result)
    }
}

fn active(context: &RequestContext<RoleServer>) -> Result<(), String> {
    if context.ct.is_cancelled() {
        return Err(CANCELLED.to_owned());
    }
    Ok(())
}

/// What a tool answers with.
enum Reply {
    /// A report as structured content, with a text copy.
    Report(Value),
    /// Content blocks, such as a picture and the text that explains it.
    Content(Vec<ContentBlock>),
}

/// A free-form design built, for the tools that work on plates.
fn build_freeform(
    workspace: &Workspace,
    design: Design,
    context: &RequestContext<RoleServer>,
) -> Result<(Project, freeform::Built), String> {
    match build(workspace, design, context)? {
        (project, Built::Freeform(built)) => Ok((project, *built)),
        (_, Built::Tiles(_)) => Err("Plates and bridges are for free-form designs. Set mode to freeform.".to_owned()),
    }
}

fn build(
    workspace: &Workspace,
    design: Design,
    context: &RequestContext<RoleServer>,
) -> Result<(Project, Built), String> {
    let project = design.project(workspace)?;
    active(context)?;
    let built = match project.mode {
        Mode::Tiles => Built::Tiles(tiles::build(&project)?),
        Mode::Freeform => Built::Freeform(Box::new(freeform::build(&project)?)),
    };
    Ok((project, built))
}

fn export(
    workspace: &Workspace,
    request: ExportRequest,
    context: &RequestContext<RoleServer>,
) -> Result<Value, String> {
    let path = &request.path;
    let format = ExportFormat::from_path(path)?;
    let destination = workspace.destination(path)?;
    let (project, built) = build(workspace, request.design, context)?;
    active(context)?;
    let bytes = built.file(&project, format)?;
    active(context)?;
    let report = built.report(&project, &[path.as_path()]);
    active(context)?;
    workspace.write(&destination, &bytes, || active(context))?;
    Ok(report)
}

enum ExportFormat {
    Project,
    Report,
    StlZip,
    ThreeMf,
    Chart(ChartFormat),
}

impl ExportFormat {
    fn from_path(path: &Path) -> Result<Self, String> {
        match extension(path).as_deref() {
            Some("stencilator") => Ok(Self::Project),
            Some("json") => Ok(Self::Report),
            Some("zip") => Ok(Self::StlZip),
            Some("3mf") => Ok(Self::ThreeMf),
            Some("pdf" | "png" | "jpg" | "jpeg") => {
                ChartFormat::from_file_name(&path.to_string_lossy()).map(Self::Chart).map_err(|error| error.to_string())
            }
            _ => Err("Use .stencilator, .json, .zip, .3mf or a tile chart (.pdf, .png, .jpg or .jpeg).".to_owned()),
        }
    }
}

enum Built {
    Tiles(TileChart),
    Freeform(Box<freeform::Built>),
}

impl Built {
    /// The full report, as the `.json` export and the command line have it.
    fn report(&self, project: &Project, written: &[&Path]) -> Value {
        match self {
            Self::Tiles(chart) => tiles::Summary::new(chart, project, &project.stencil_skip(), written).json(),
            Self::Freeform(built) => {
                let report = built.report(project, written);
                report.json(&report.warnings())
            }
        }
    }

    /// The report for `check_stencil`, which also numbers the bridges.
    fn report_with(&self, project: &Project, written: &[&Path], detail: Detail) -> Value {
        match self {
            Self::Tiles(_) => self.report(project, written),
            Self::Freeform(built) => {
                let report = built.report(project, written);
                match detail {
                    Detail::Full => report.json_with_bridges(&report.warnings()),
                    Detail::Summary => report.summary_json(),
                }
            }
        }
    }

    fn file(&self, project: &Project, format: ExportFormat) -> Result<Vec<u8>, String> {
        let thickness = project.stencils.thickness_mm;
        let result = match (self, format) {
            (_, ExportFormat::Project) => {
                let bytes = project.to_json();
                if bytes.len() as u64 > MAX_INPUT_BYTES {
                    return Err("The saved project would exceed 128 MiB. Use a smaller source file.".to_owned());
                }
                return Ok(bytes);
            }
            (_, ExportFormat::Report) => {
                let mut bytes =
                    serde_json::to_vec_pretty(&self.report(project, &[])).map_err(|error| error.to_string())?;
                bytes.push(b'\n');
                return Ok(bytes);
            }
            (Self::Tiles(chart), ExportFormat::Chart(format)) => {
                encode_chart(chart, format, project.tiles.grid_colour.0, true)
            }
            (Self::Tiles(chart), ExportFormat::StlZip) => {
                stencil_files(chart, thickness, &project.stencil_skip()).and_then(|files| zip(&files))
            }
            (Self::Freeform(built), ExportFormat::ThreeMf | ExportFormat::StlZip) if built.plates.is_empty() => {
                return Err("Every paint is skipped, so there are no plates to make.".to_owned());
            }
            (Self::Freeform(built), ExportFormat::ThreeMf) => plates_3mf(&built.plates, thickness),
            (Self::Freeform(built), ExportFormat::StlZip) => {
                plate_files(&built.plates, thickness).and_then(|files| zip(&files))
            }
            (Self::Tiles(_), ExportFormat::ThreeMf) => {
                return Err("3MF is for free-form designs. Use .zip in tile mode.".to_owned());
            }
            (Self::Freeform(_), ExportFormat::Chart(_)) => return Err("Painting charts are for tile mode.".to_owned()),
        };
        result.map_err(|error| error.to_string())
    }
}

fn tool_result(result: Result<Reply, String>) -> CallToolResult {
    match result {
        Ok(Reply::Report(report)) => CallToolResult::structured(report),
        Ok(Reply::Content(content)) => CallToolResult::success(content),
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    }
}

fn compact(mut report: Value) -> Value {
    // An edit's reply carries the edited design's report inside it.
    if let Some(inner) = report.get_mut("report").filter(|inner| inner.is_object()) {
        *inner = compact(inner.take());
        return report;
    }
    // Complex art can put thousands of feature locations in the report. The full
    // report is available as a file; keep the tool result small enough to read.
    // Bridges are what a later edit refers to, so they stay however long they are.
    let mut bridges: Vec<Option<Value>> = report
        .get_mut("plates")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .map(|plate| plate.as_object_mut().and_then(|plate| plate.remove("bridges")))
        .collect();
    if report.to_string().len() > 32 * 1024 {
        for (field, count, keep) in [("palette", "paint_count", 8), ("warnings", "warning_count", 12)] {
            if let Some(items) = report.get_mut(field).and_then(Value::as_array_mut) {
                let total = items.len();
                items.truncate(keep);
                report[count] = Value::from(total);
            }
        }
        let total = bridges.len();
        if let Some(plates) = report.get_mut("plates").and_then(Value::as_array_mut) {
            for plate in plates {
                let filled = plate.get("fill").is_some();
                *plate =
                    serde_json::json!({ "paint": plate["paint"], "coat": plate["coat"], "colour": plate["colour"] });
                if filled {
                    plate["fill"] = Value::Bool(true);
                }
            }
            report["plate_count"] = Value::from(total);
        }
        report["report_truncated"] = Value::Bool(true);
    }
    let plates = report.get_mut("plates").and_then(Value::as_array_mut).into_iter().flatten();
    for (plate, list) in plates.zip(bridges.iter_mut()) {
        if let Some(list) = list.take() {
            plate["bridges"] = list;
        }
    }
    report
}
