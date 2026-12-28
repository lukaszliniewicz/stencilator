//! The tool list, summaries, bridge numbers, pictures and bridge edits, through the same
//! stdio framing a client uses.

#![allow(clippy::unwrap_used, reason = "a failed setup or protocol exchange should stop the test")]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf, duplex};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use super::{Server, WAIT, Workspace};

struct Client {
    input: WriteHalf<DuplexStream>,
    replies: Lines<BufReader<ReadHalf<DuplexStream>>>,
    next: u64,
    service: JoinHandle<()>,
}

impl Client {
    async fn start(folder: &Path) -> Self {
        let server = Server { workspace: Arc::new(Mutex::new(Workspace::new(folder).unwrap())) };
        let (client, transport) = duplex(1 << 20);
        let service = tokio::spawn(async move {
            server.serve(transport).await.unwrap().waiting().await.unwrap();
        });
        let (output, input) = tokio::io::split(client);
        let mut client = Self { input, replies: BufReader::new(output).lines(), next: 1, service };
        client
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": {"name": "stencilator-test", "version": "1"}
                }),
            )
            .await;
        let initialised = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        client.input.write_all(format!("{initialised}\n").as_bytes()).await.unwrap();
        client
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.input.write_all(format!("{message}\n").as_bytes()).await.unwrap();
        let reply: Value = serde_json::from_str(&self.replies.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(reply["id"], id, "{reply}");
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].clone()
    }

    /// The result of a tool call, which must not be an error.
    async fn call(&mut self, name: &str, arguments: Value) -> Value {
        let result = self.request("tools/call", json!({"name": name, "arguments": arguments})).await;
        assert_eq!(result["isError"], false, "{result}");
        result
    }

    /// The message of a tool call that failed.
    async fn refused(&mut self, name: &str, arguments: Value) -> String {
        let result = self.request("tools/call", json!({"name": name, "arguments": arguments})).await;
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_owned()
    }

    async fn finish(mut self) {
        self.input.shutdown().await.unwrap();
        assert!(self.replies.next_line().await.unwrap().is_none());
        self.service.await.unwrap();
    }
}

/// A text "O" with raised connectors: one plate with three suggested bridges.
fn letter() -> Value {
    json!({
        "source": {"kind": "text", "text": "O"},
        "settings": {"freeform": {"raised_connectors": {}, "size": {"width_mm": 30}}}
    })
}

fn project(path: &str) -> Value {
    json!({"source": {"kind": "project", "path": path}})
}

fn bridges(report: &Value) -> &Vec<Value> {
    report["plates"][0]["bridges"].as_array().unwrap()
}

fn saved_edits(folder: &Path, name: &str) -> Value {
    let project: Value = serde_json::from_slice(&fs::read(folder.join(name)).unwrap()).unwrap();
    // An empty list is left out of the file.
    project["freeform"].get("support_edits").cloned().unwrap_or_else(|| json!([]))
}

const ORIGINAL: [[f64; 2]; 2] = [[6.9, 26.25], [20.2, 26.25]];

async fn within<T>(work: impl Future<Output = T>) -> T {
    tokio::time::timeout(WAIT * 3, work).await.unwrap()
}

#[tokio::test]
async fn the_tool_list_is_short() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let tools = client.request("tools/list", json!({})).await["tools"].clone();
        let mut names: Vec<&str> =
            tools.as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        names.sort_unstable();
        assert_eq!(names, ["check_stencil", "describe_settings", "edit_bridges", "export_stencil", "preview_plate"]);
        let bytes = serde_json::to_vec(&tools).unwrap().len();
        assert!(bytes < 9_000, "{bytes} bytes");
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn settings_are_described_on_request_and_unknown_ones_are_still_refused() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let all = client.call("describe_settings", json!({})).await["structuredContent"].clone();
        let all = all.to_string();
        assert!(all.contains("raised_connectors") && all.contains("registration_clearance_mm"));
        let section =
            client.call("describe_settings", json!({"section": "freeform"})).await["structuredContent"].clone();
        assert_eq!(section["section"], "freeform");
        assert!(section["schema"]["properties"]["raised_connectors"].is_object(), "{section}");
        let mut design = letter();
        design["settings"]["freeform"]["bogus"] = json!(1);
        let message = client.refused("check_stencil", json!({"design": design})).await;
        assert!(message.starts_with("Unknown setting"), "{message}");
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn a_summary_keeps_counts_and_the_largest_and_full_keeps_every_spot() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let badge = include_str!("../../../../../fixtures/svg/badge.svg");
        let design = json!({
            "source": {"kind": "svg", "svg": badge},
            "settings": {"freeform": {"bridge_width_mm": null, "raised_connectors": {}}}
        });
        let summary = client.call("check_stencil", json!({"design": design})).await["structuredContent"].clone();
        let full = client.call("check_stencil", json!({"design": design, "detail": "full"})).await["structuredContent"]
            .clone();
        // The navy plate, palette paint 0, is the second coat: lightest first.
        let navy = |report: &Value| report["plates"].as_array().unwrap().iter().position(|p| p["paint"] == 0);
        assert_eq!((navy(&summary), navy(&full)), (Some(1), Some(1)));
        let (short, long) = (&summary["plates"][1], &full["plates"][1]);
        assert!(short.get("stencil").is_none() && long["stencil"].is_string());
        for kind in ["islands", "thin_webs", "weakly_held", "narrow_openings"] {
            assert_eq!(short[kind]["count"], long[kind].as_array().unwrap().len(), "{kind}");
            assert!(short[kind]["largest"].as_array().unwrap().len() <= 3);
        }
        assert_eq!(short["islands"]["count"], 4);
        let largest = short["islands"]["largest"].as_array().unwrap();
        assert!(largest[0]["area_mm2"].as_f64() >= largest[1]["area_mm2"].as_f64());
        assert_eq!(
            short["raised_connectors"]["single_support_islands"]["count"],
            long["raised_connectors"]["single_support_islands"].as_array().unwrap().len()
        );
        assert_eq!(short["bridges"], long["bridges"]);
        let warnings = summary["warnings"].as_array().unwrap();
        let sentence = |text: &str| warnings.iter().any(|warning| warning.as_str().unwrap().contains(text));
        assert!(sentence("plate 1 (#1d2f5c): 4 islands fall out") && sentence("3 webs thinner than"));
        assert!(sentence("the largest at x "), "{warnings:?}");
        assert!(warnings.len() < full["warnings"].as_array().unwrap().len() + 1);
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn a_piece_that_only_thin_necks_hold_is_reported() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        // A 15 mm square with a slit round it, left standing on a 0.4 mm neck in each side.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="40mm" viewBox="0 0 40 40">
            <path fill="#141414" fill-rule="evenodd" d="M12 12H28V28H12ZM12.5 12.5H27.5V27.5H12.5Z"/>
            <path fill="#fff" d="M19.8 11H20.2V29H19.8ZM11 19.8H29V20.2H11Z"/></svg>"##;
        let design = json!({"source": {"kind": "svg", "svg": svg}, "settings": {"mode": "freeform"}});
        let report = client.call("check_stencil", json!({"design": design})).await["structuredContent"].clone();
        let plate = &report["plates"][0];
        let found = ["islands", "thin_webs", "weakly_held"].map(|kind| plate[kind]["count"].as_u64().unwrap());
        assert_eq!(found, [0, 0, 1], "{report}");
        let warnings = report["warnings"].to_string();
        assert!(warnings.contains("1 piece is held only by webs thinner than 0.6 mm and may break off"), "{warnings}");
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn bridges_are_numbered_with_their_ends_and_where_they_came_from() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let report = client.call("check_stencil", json!({"design": letter()})).await["structuredContent"].clone();
        assert_eq!(
            *bridges(&report),
            vec![
                json!({"id": 1, "ends_mm": [[25.0, 33.7], [25.0, 45.5]], "source": "suggested", "span_mm": 0.0,
                    "gap_mm": 8.6, "foot_flares_mm": [0.8, 0.8]}),
                json!({"id": 2, "ends_mm": [[25.0, 6.9], [25.0, 18.8]], "source": "suggested", "span_mm": 0.0,
                    "gap_mm": 8.7, "foot_flares_mm": [0.8, 0.8]}),
                json!({"id": 3, "ends_mm": ORIGINAL, "source": "suggested", "span_mm": 0.0,
                    "gap_mm": 10.1, "foot_flares_mm": [0.8, 0.8]}),
            ]
        );
        // Without supports there is no list; with flat bridges there is one too.
        let plain = json!({"source": {"kind": "text", "text": "O"}});
        let report = client.call("check_stencil", json!({"design": plain})).await["structuredContent"].clone();
        assert!(report["plates"][0].get("bridges").is_none());
        let flat = json!({"source": {"kind": "text", "text": "O"}, "settings": {"freeform": {"bridge_width_mm": 1.2}}});
        let report = client.call("check_stencil", json!({"design": flat})).await["structuredContent"].clone();
        assert!(bridges(&report).len() > 1);
        assert!(bridges(&report).iter().all(|b| b.get("gap_mm").is_none() && b.get("foot_flares_mm").is_none()));
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn removing_moving_adding_and_restoring_survive_saving_and_opening_again() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let edit = |design: &Value, changes: Value, path: &str| {
            json!({"design": design, "plate": 1, "changes": changes, "path": path})
        };

        // Removing a suggestion remembers it.
        let result = client.call("edit_bridges", edit(&letter(), json!([{"remove": 3}]), "removed.stencilator")).await;
        let result = &result["structuredContent"];
        assert_eq!(result["applied"], true);
        assert_eq!(result["changes"], json!([{"index": 0, "ok": true}]));
        assert_eq!(result["written"], json!(["removed.stencilator"]));
        assert_eq!(bridges(&result["report"]).len(), 2);
        assert_eq!(
            saved_edits(temp.path(), "removed.stencilator"),
            json!([{"paint": "#000000", "kind": "raised", "original": [[6900, 26250], [20200, 26250]]}])
        );
        let again = client.call("check_stencil", json!({"design": project("removed.stencilator")})).await;
        let again = &again["structuredContent"];
        assert_eq!(bridges(again).len(), 2);
        assert_eq!(bridges(again)[1]["id"], 2);

        // Moving a suggestion stores where it was; moving it back drops the edit.
        let moved = json!([{"move": 3, "ends_mm": [[8.5, 26.25], [18.6, 26.25]]}]);
        client.call("edit_bridges", edit(&letter(), moved, "moved.stencilator")).await;
        assert_eq!(
            saved_edits(temp.path(), "moved.stencilator"),
            json!([{"paint": "#000000", "kind": "raised",
                    "original": [[6900, 26250], [20200, 26250]], "ends": [[8500, 26250], [18600, 26250]]}])
        );
        let again = client.call("check_stencil", json!({"design": project("moved.stencilator")})).await;
        let moved_bridge = &bridges(&again["structuredContent"])[0];
        assert_eq!(moved_bridge["source"], "edited");
        assert_eq!(moved_bridge["ends_mm"], json!([[8.5, 26.25], [18.6, 26.25]]));
        let back = json!([{"move": 1, "ends_mm": ORIGINAL}]);
        client.call("edit_bridges", edit(&project("moved.stencilator"), back, "back.stencilator")).await;
        assert_eq!(saved_edits(temp.path(), "back.stencilator"), json!([]));

        // An addition stores only its ends, and removing it forgets it.
        let added = json!([{"add": {"ends_mm": [[8.7, 27.0], [18.4, 27.0]]}}]);
        client.call("edit_bridges", edit(&letter(), added, "added.stencilator")).await;
        assert_eq!(
            saved_edits(temp.path(), "added.stencilator"),
            json!([{"paint": "#000000", "kind": "raised", "ends": [[8700, 27000], [18400, 27000]]}])
        );
        let again = client.call("check_stencil", json!({"design": project("added.stencilator")})).await;
        let added_bridge = &bridges(&again["structuredContent"])[0];
        assert_eq!((added_bridge["id"].clone(), added_bridge["source"].clone()), (json!(1), json!("added")));
        client
            .call("edit_bridges", edit(&project("added.stencilator"), json!([{"remove": 1}]), "forgotten.stencilator"))
            .await;
        assert_eq!(saved_edits(temp.path(), "forgotten.stencilator"), json!([]));

        // A connector's own dimensions are stored against the project's.
        let beam = json!([{"resize": 2, "beam_mm": 1.5, "roof": "teardrop"}]);
        client.call("edit_bridges", edit(&letter(), beam, "resized.stencilator")).await;
        assert_eq!(
            saved_edits(temp.path(), "resized.stencilator"),
            json!([{"paint": "#000000", "kind": "raised", "original": [[25000, 6900], [25000, 18800]],
                    "ends": [[25000, 6900], [25000, 18800]], "raised": {"beam_mm": 1.5, "roof": "teardrop"}}])
        );
        let again = client.call("check_stencil", json!({"design": project("resized.stencilator")})).await;
        let resized = &bridges(&again["structuredContent"])[0];
        assert_eq!(
            resized["raised"],
            json!({"width_mm": 1.6, "clearance_mm": 5.0, "beam_mm": 1.5, "roof": "teardrop"})
        );
        assert_eq!(bridges(&again["structuredContent"]).len(), 3);

        // Several changes at once, then restoring every suggestion.
        let several = json!([
            {"remove": 1},
            {"move": 3, "ends_mm": [[8.5, 26.25], [18.6, 26.25]]},
            {"add": {"ends_mm": [[8.7, 28.0], [18.4, 28.0]]}}
        ]);
        client.call("edit_bridges", edit(&letter(), several, "several.stencilator")).await;
        assert_eq!(saved_edits(temp.path(), "several.stencilator").as_array().unwrap().len(), 3);
        let restored = client
            .call("edit_bridges", edit(&project("several.stencilator"), json!([{"restore": true}]), "restored.stencilator"))
            .await;
        assert_eq!(saved_edits(temp.path(), "restored.stencilator"), json!([]));
        let restored = &restored["structuredContent"]["report"];
        assert!(bridges(restored).iter().all(|bridge| bridge["source"] == "suggested"));
        assert_eq!(bridges(restored).len(), 3);
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn a_placement_the_plate_cannot_take_says_why_and_writes_nothing() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let changes = json!([{"remove": 3}, {"move": 1, "ends_mm": [[20.0, 10.0], [20.0, 12.0]]}]);
        let result = client
            .call(
                "edit_bridges",
                json!({"design": letter(), "plate": 1, "changes": changes, "path": "refused.stencilator"}),
            )
            .await;
        let result = &result["structuredContent"];
        assert_eq!(result["applied"], false);
        assert_eq!(result["written"], json!([]));
        assert_eq!(result["changes"][0], json!({"index": 0, "ok": true}));
        assert_eq!(result["changes"][1]["ok"], false);
        assert_eq!(result["changes"][1]["issue"], "span");
        assert_eq!(
            result["changes"][1]["message"],
            "The support must reach across an opening, with room for a whole foot on each side."
        );
        // The design is reported as it was given.
        assert_eq!(bridges(&result["report"]).len(), 3);
        assert!(fs::read_dir(temp.path()).unwrap().next().is_none());

        // A mistake later in the request does not hide an earlier change that fails.
        let changes = json!([{"move": 1, "ends_mm": [[20.0, 10.0], [20.0, 12.0]]}, {"remove": 9}]);
        let result = client.call("edit_bridges", json!({"design": letter(), "plate": 1, "changes": changes})).await;
        let reported = result["structuredContent"]["changes"].as_array().unwrap();
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert_eq!(reported[0]["issue"], "span");

        // Mistakes in the request are changes that fail, too; nothing is written.
        for (change, mentions) in [
            (json!({"remove": 9}), "no bridge 9"),
            (json!({"move": 1}), "ends_mm"),
            (json!({"move": 1, "ends_mm": [[1.0, 1.0], [200.0, 2.0]]}), "lie on the plate"),
            (json!({"remove": 1, "restore": true}), "exactly one"),
            (json!({"resize": 1, "beam_mm": 0.1}), "thickness of 0.4 to 5 mm"),
        ] {
            let result = client
                .call(
                    "edit_bridges",
                    json!({"design": letter(), "plate": 1, "changes": [change], "path": "x.stencilator"}),
                )
                .await;
            let message = result["structuredContent"]["changes"][0]["message"].as_str().unwrap().to_owned();
            assert!(message.contains(mentions), "{message}");
        }
        let twice = json!([{"remove": 1}, {"move": 1, "ends_mm": [[25.0, 35.5], [25.0, 43.7]]}]);
        let result = client.call("edit_bridges", json!({"design": letter(), "plate": 1, "changes": twice})).await;
        assert!(
            result["structuredContent"]["changes"][1]["message"].as_str().unwrap().contains("one change per bridge")
        );
        assert!(fs::read_dir(temp.path()).unwrap().next().is_none());

        // Whole requests that cannot be made are errors.
        let message = client
            .refused("edit_bridges", json!({"design": letter(), "plate": 4, "changes": [{"restore": true}]}))
            .await;
        assert!(message.contains("There is no plate 4"), "{message}");
        let picture = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
        fs::write(temp.path().join("pixel.png"), STANDARD.decode(picture).unwrap()).unwrap();
        let tiles = json!({"source": {"kind": "file", "path": "pixel.png"}});
        let message =
            client.refused("edit_bridges", json!({"design": tiles, "plate": 1, "changes": [{"restore": true}]})).await;
        assert!(message.contains("free-form"), "{message}");
        let plain = json!({"source": {"kind": "text", "text": "O"}});
        let message =
            client.refused("edit_bridges", json!({"design": plain, "plate": 1, "changes": [{"restore": true}]})).await;
        assert!(message.contains("no bridges to edit"), "{message}");
        client.finish().await;
    })
    .await;
}

fn size_of(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let read = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (read(16), read(20))
}

#[tokio::test]
async fn a_plate_picture_is_the_requested_size_and_the_same_every_time() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        for size_px in [256, 800, 1600] {
            let arguments = json!({"design": letter(), "plate": 1, "size_px": size_px});
            let first = client.call("preview_plate", arguments.clone()).await;
            let second = client.call("preview_plate", arguments).await;
            assert!(first.get("structuredContent").is_none());
            assert_eq!(first["content"][0]["type"], "image");
            assert_eq!(first["content"][0]["mimeType"], "image/png");
            assert_eq!(first["content"][0]["data"], second["content"][0]["data"]);
            let png = STANDARD.decode(first["content"][0]["data"].as_str().unwrap()).unwrap();
            let (width, height) = size_of(&png);
            assert_eq!(width.max(height), size_px);
            let text: Value = serde_json::from_str(first["content"][1]["text"].as_str().unwrap()).unwrap();
            assert_eq!(text["plate"], 1);
            assert_eq!(text["colour"], "#000000");
            assert_eq!((text["width_mm"].clone(), text["height_mm"].clone()), (json!(50.0), json!(52.4)));
            assert_eq!(text["origin"], "bottom-left, y up");
            assert_eq!(text["bridges"].as_array().unwrap().len(), 3);
            assert!(text["px_per_mm"].as_f64().unwrap() > 0.0);
        }
        let hidden = json!({"design": letter(), "plate": 1, "show": ["islands"]});
        let without = client.call("preview_plate", hidden).await;
        let with = client.call("preview_plate", json!({"design": letter(), "plate": 1})).await;
        assert_ne!(without["content"][0]["data"], with["content"][0]["data"]);
        let message = client.refused("preview_plate", json!({"design": letter(), "plate": 1, "size_px": 100})).await;
        assert!(message.contains("between 256 and 1600"), "{message}");
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn a_3d_preview_can_orbit_and_focus_without_saving() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let mut design = letter();
        design["settings"]["freeform"]["raised_connectors"]["roof"] = json!("teardrop");
        let check = client.call("check_stencil", json!({"design": design})).await;
        let plate = &check["structuredContent"]["plates"][0];
        assert_eq!(plate["bridges"][0]["span_mm"], 0.0);
        assert!(plate["bridges"][0]["gap_mm"].as_f64().unwrap() > 0.0);
        assert_eq!(plate["bridges"][0]["foot_flares_mm"].as_array().unwrap().len(), 2);
        let args = json!({"design": design, "plate": 1, "view": "3d", "size_px": 480});
        let overview = client.call("preview_plate", args.clone()).await;
        let again = client.call("preview_plate", args.clone()).await;
        assert_eq!(overview["content"], again["content"]);
        assert_eq!(overview["content"][0]["mimeType"], "image/png");
        let png = STANDARD.decode(overview["content"][0]["data"].as_str().unwrap()).unwrap();
        let (w, h) = size_of(&png);
        assert_eq!(w.max(h), 480);
        let text =
            |value: &Value| -> Value { serde_json::from_str(value["content"][1]["text"].as_str().unwrap()).unwrap() };
        let overview_text = text(&overview);
        assert_eq!(overview_text["view"], "3d");
        assert_eq!(overview_text["mesh_height_mm"], plate["height_with_supports_mm"]);
        assert_eq!(overview_text["bridges"], plate["bridges"]);
        assert!(overview_text["focused_bridge"].is_null());

        let mut orbit_args = args.clone();
        orbit_args["azimuth_deg"] = json!(70);
        orbit_args["elevation_deg"] = json!(15);
        let rotated = client.call("preview_plate", orbit_args.clone()).await;
        assert_ne!(rotated["content"][0]["data"], overview["content"][0]["data"]);
        orbit_args["bridge"] = json!(1);
        let detail = client.call("preview_plate", orbit_args.clone()).await;
        assert_ne!(detail["content"][0]["data"], rotated["content"][0]["data"]);
        assert_eq!(text(&detail)["focused_bridge"], 1);
        assert_eq!(text(&detail)["azimuth_deg"], 70.0);
        orbit_args["bridge"] = json!(99);
        assert!(client.refused("preview_plate", orbit_args).await.contains("There is no bridge 99"));

        let mut invalid = args;
        invalid["elevation_deg"] = json!(3);
        assert!(client.refused("preview_plate", invalid).await.contains("between 10 and 85"));
        assert!(fs::read_dir(temp.path()).unwrap().next().is_none());
        client.finish().await;
    })
    .await;
}

#[tokio::test]
async fn an_edit_can_return_the_picture_of_the_edited_plate() {
    within(async {
        let temp = tempfile::tempdir().unwrap();
        let mut client = Client::start(temp.path()).await;
        let result = client
            .call("edit_bridges", json!({"design": letter(), "plate": 1, "changes": [{"remove": 3}], "preview": true}))
            .await;
        assert!(result.get("structuredContent").is_none());
        assert_eq!(result["content"][1]["type"], "image");
        let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text["applied"], true);
        assert_eq!(text["written"], json!([]));
        assert_eq!(bridges(&text["report"]).len(), 2);
        assert!(fs::read_dir(temp.path()).unwrap().next().is_none());
        client.finish().await;
    })
    .await;
}
