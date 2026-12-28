//! The `stencilator` command, run as a user would run it.

#![allow(clippy::unwrap_used, reason = "a failed setup should stop the test")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn reference_image() -> PathBuf {
    fixture("reference/chart-0.png")
}

/// An empty folder holding a copy of the reference image as `in.png`.
fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stencilator-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::copy(reference_image(), dir.join("in.png")).unwrap();
    dir
}

fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(path)
}

/// Runs the command in `dir`; whether it succeeded, the report and the messages.
fn run(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_stencilator")).current_dir(dir).args(args).output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (output.status.success(), text(&output.stdout), text(&output.stderr))
}

/// `stencilator tiles in.png` with these options.
fn stencilator(dir: &Path, args: &[&str]) -> (bool, String) {
    let (ok, _, stderr) = run(dir, &[&["tiles", "in.png"][..], args].concat());
    (ok, stderr)
}

/// The JSON report of a successful run.
fn report(dir: &Path, args: &[&str]) -> serde_json::Value {
    let (ok, stdout, stderr) = run(dir, &[args, &["--json"][..]].concat());
    assert!(ok, "{args:?}: {stderr}");
    serde_json::from_str(&stdout).unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn writes_the_chart_and_one_stencil_per_colour() {
    let dir = workspace("ok");
    let (ok, stderr) = stencilator(&dir, &["--canvas", "47x40", "--chart", "chart.pdf", "--stencils", "plates/a"]);
    assert!(ok, "{stderr}");
    assert!(fs::read(dir.join("chart.pdf")).unwrap().starts_with(b"%PDF"));
    let plates = names(&dir.join("plates/a"));
    assert!(
        !plates.is_empty()
            && plates.iter().all(|n| n.starts_with("stencil-") && Path::new(n).extension().is_some_and(|e| e == "stl"))
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stencils_can_go_into_one_zip() {
    let dir = workspace("zip");
    let (ok, stderr) = stencilator(&dir, &["--canvas", "47x40", "--stencils", "plates.zip"]);
    assert!(ok, "{stderr}");
    let archive = fs::read(dir.join("plates.zip")).unwrap();
    assert!(archive.starts_with(b"PK\x03\x04"));
    assert_eq!(names(&dir), ["in.png", "plates.zip"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn clashing_outputs_change_nothing() {
    let dir = workspace("clash");
    fs::write(dir.join("out.png"), b"keep me").unwrap();
    let (ok, stderr) = stencilator(&dir, &["--chart", "out.png", "--tiles", "./out.png"]);
    assert!(!ok);
    assert!(stderr.contains("--tiles and --chart would both be"), "{stderr}");
    let (ok, stderr) = stencilator(&dir, &["--chart", "in.png"]);
    assert!(!ok);
    assert!(stderr.contains("--chart and the input file would both be"), "{stderr}");
    assert_eq!(fs::read(dir.join("out.png")).unwrap(), b"keep me");
    assert_eq!(fs::read(dir.join("in.png")).unwrap(), fs::read(reference_image()).unwrap());
    assert_eq!(names(&dir), ["in.png", "out.png"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_write_leaves_no_trace() {
    let dir = workspace("fail");
    // A folder where the tiles should go makes the last move fail.
    fs::create_dir(dir.join("tiles.png")).unwrap();
    let (ok, _) = stencilator(
        &dir,
        &["--canvas", "47x40", "--chart", "chart.png", "--stencils", "new/plates", "--tiles", "tiles.png"],
    );
    assert!(!ok);
    assert_eq!(names(&dir), ["in.png", "tiles.png"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn settings_out_of_range_are_refused_before_reading_the_image() {
    let dir = workspace("range");
    fs::remove_file(dir.join("in.png")).unwrap();
    for (args, message) in [
        (&["--canvas=-1e18x200"][..], "The canvas width must be between"),
        (&["--dpi", "70000"], "The resolution must be between"),
        (&["--stencils", "plates", "--thickness", "1e300"], "The stencil thickness must be between"),
    ] {
        let (ok, stderr) = stencilator(&dir, args);
        assert!(!ok && stderr.contains(message), "{args:?}: {stderr}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_saved_bed_grid_needs_an_explicit_sizing_change_to_set_the_tile_side() {
    let dir = workspace("bed-tile");
    let (ok, stderr) = stencilator(&dir, &["--fit-to-bed", "--save", "fitted.stencilator"]);
    assert!(ok, "{stderr}");
    for tile in ["6", "1000"] {
        let (ok, _, stderr) =
            run(&dir, &["tiles", "fitted.stencilator", "--tile", tile, "--save", "refused.stencilator"]);
        assert!(!ok && stderr.contains("Use --pixels or --canvas to set --tile"), "{stderr}");
        assert!(!dir.join("refused.stencilator").exists());
    }
    // 254 DPI keeps the reported tile size exact at 10 pixels/mm.
    let pixels = report(&dir, &["tiles", "fitted.stencilator", "--pixels", "--tile", "6", "--dpi", "254"]);
    assert_eq!(pixels["tile_mm"], 6.0);
    let canvas = report(&dir, &["tiles", "fitted.stencilator", "--canvas", "120x90", "--tile", "6", "--dpi", "254"]);
    assert_eq!(canvas["tile_mm"], 6.0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pixel_art_gets_one_tile_per_pixel_with_merges_and_skips() {
    let dir = workspace("pixels");
    let fox = fixture("pixel-art/fox.png");
    // White is the canvas colour, so it has no stencil unless asked for.
    let fox = fox.to_str().unwrap();
    let summary =
        report(&dir, &["tiles", fox, "--pixels", "--tile", "10", "--merge", "9c3d17=e8772e", "--stencils", "plates"]);
    assert_eq!(summary["tiles"], serde_json::json!([22, 22]));
    let palette: Vec<(String, u64, Option<String>)> = summary["palette"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["colour"].as_str().unwrap().to_owned(),
                p["tiles"].as_u64().unwrap(),
                p["stencil"].as_str().map(String::from),
            )
        })
        .collect();
    assert_eq!(
        palette,
        [
            ("#2b2320".to_owned(), 16, Some("stencil-01-2b2320.stl".to_owned())),
            ("#e8772e".to_owned(), 210, Some("stencil-02-e8772e.stl".to_owned())),
            ("#ffffff".to_owned(), 258, None),
        ]
    );
    assert_eq!(names(&dir.join("plates")), ["stencil-01-2b2320.stl", "stencil-02-e8772e.stl"]);

    // The fox drawn as squares in an SVG makes the same stencils, byte for byte.
    let drawn = fixture("pixel-art/fox.svg");
    let args = ["--pixels", "--tile", "10", "--merge", "9c3d17=e8772e", "--stencils", "drawn"];
    let drawn_summary = report(&dir, &[&["tiles", drawn.to_str().unwrap()][..], &args].concat());
    assert_eq!(drawn_summary["palette"], summary["palette"]);
    for name in names(&dir.join("plates")) {
        assert_eq!(fs::read(dir.join("drawn").join(&name)).unwrap(), fs::read(dir.join("plates").join(&name)).unwrap());
    }

    let (ok, stderr) = stencilator(&dir, &["--pixels", "--canvas", "100x100"]);
    assert!(!ok && stderr.contains("--canvas"), "{stderr}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_drawing_that_is_not_pixel_art_is_refused_by_tiles_and_cut_by_freeform() {
    let dir = workspace("drawing");
    let badge = fixture("svg/badge.svg");
    let badge = badge.to_str().unwrap();
    let (ok, _, stderr) = run(&dir, &["tiles", badge]);
    assert!(
        !ok && stderr.contains("not pixel art: it has curves or slanted edges")
            && stderr.contains("Use stencilator freeform for this drawing."),
        "{stderr}"
    );
    let (ok, _, stderr) = run(&dir, &["freeform", "--text", "Hi", "--save", "hi.stencilator"]);
    assert!(ok, "{stderr}");
    let (ok, _, stderr) = run(&dir, &["tiles", "hi.stencilator"]);
    assert!(!ok && stderr.contains("use stencilator freeform for typed text"), "{stderr}");
    let (ok, _, stderr) = run(&dir, &["freeform", badge, "--font-size", "20"]);
    assert!(!ok && stderr.contains("--font-size and --text-colour are for typed text"), "{stderr}");

    let summary = report(&dir, &["freeform", badge, "--stencils", "plates", "--3mf", "badge.3mf"]);
    assert_eq!(summary["mode"], "freeform");
    assert_eq!(summary["size_mm"], serde_json::json!([70.0, 70.0]));
    let stencils: Vec<&str> =
        summary["plates"].as_array().unwrap().iter().map(|p| p["stencil"].as_str().unwrap()).collect();
    // Listed in coat order, lightest first; the files keep their palette numbers.
    assert_eq!(stencils, ["plate-02-ef7d2d.stl", "plate-01-1d2f5c.stl"]);
    let coats: Vec<_> = summary["plates"].as_array().unwrap().iter().map(|p| p["coat"].as_u64().unwrap()).collect();
    assert_eq!(coats, [1, 2]);
    assert_eq!(names(&dir.join("plates")), ["plate-01-1d2f5c.stl", "plate-02-ef7d2d.stl"]);
    let darkest = report(&dir, &["freeform", badge, "--coat-order", "darkest"]);
    let first = &darkest["plates"][0];
    assert_eq!((first["stencil"].as_str(), first["coat"].as_u64()), (Some("plate-01-1d2f5c.stl"), Some(1)));
    assert!(fs::read(dir.join("badge.3mf")).unwrap().starts_with(b"PK\x03\x04"));
    // The canvas colour is a paint, but has no plate.
    assert_eq!(summary["palette"][2]["colour"], "#ffffff");
    assert!(summary["palette"][2]["stencil"].is_null());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn typed_text_is_saved_as_a_project_that_opens_again() {
    let dir = workspace("text");
    let first = report(&dir, &["freeform", "--text", "AO", "--font-size", "20", "--save", "ao.stencilator"]);
    let plates = first["plates"].as_array().unwrap();
    assert_eq!(plates.len(), 1);
    // The middles of the A and the O.
    assert_eq!(plates[0]["islands"].as_array().unwrap().len(), 2);
    assert!(first["warnings"][0].as_str().unwrap().contains("2 islands fall out"));

    // The project holds the text and its settings, and names the built-in font.
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("ao.stencilator")).unwrap()).unwrap();
    assert_eq!(saved["source"]["text"], "AO");
    assert_eq!(saved["fonts"][0]["name"], "NotoSans-Bold.ttf");
    let again = report(&dir, &["freeform", "ao.stencilator"]);
    assert_eq!(again["plates"], first["plates"]);

    // Saving over the project it came from is fine; writing anything else over it is not.
    let finer = report(&dir, &["freeform", "ao.stencilator", "--cell", "0.05", "--save", "ao.stencilator"]);
    assert_eq!(finer["cell_mm"], 0.05);
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("ao.stencilator")).unwrap()).unwrap();
    assert_eq!(saved["freeform"]["cell_mm"], 0.05);
    let (ok, _, stderr) = run(&dir, &["freeform", "ao.stencilator", "--3mf", "ao.stencilator"]);
    assert!(!ok && stderr.contains("--3mf and the input project would both be"), "{stderr}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn supports_are_spread_unless_the_project_keeps_the_original_placement() {
    let dir = workspace("spread");
    let stl = |folder: &str| fs::read(dir.join(folder).join("plate-01-000000.stl")).unwrap();
    let raised = ["freeform", "--text", "O", "--raised-connectors"];
    report(&dir, &[&raised[..], &["--stencils", "spread", "--save", "spread.stencilator"]].concat());
    let original = ["--spread-supports=false", "--stencils", "original", "--save", "original.stencilator"];
    report(&dir, &[&raised[..], &original[..]].concat());
    let saved =
        |name: &str| -> serde_json::Value { serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap() };
    assert!(saved("spread.stencilator")["freeform"].get("spread_supports").is_none());
    assert_eq!(saved("spread.stencilator")["stencilator"], 13);
    assert_eq!(saved("original.stencilator")["freeform"]["spread_supports"], false);
    assert_ne!(stl("spread"), stl("original"));
    // Reopened, a project keeps its placement until told otherwise.
    report(&dir, &["freeform", "original.stencilator", "--stencils", "again"]);
    assert_eq!(stl("again"), stl("original"));
    report(&dir, &["freeform", "original.stencilator", "--spread-supports", "--stencils", "opted-in"]);
    assert_eq!(stl("opted-in"), stl("spread"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn raised_connectors_fit_their_room_unless_told_otherwise() {
    let dir = workspace("room");
    let saved = |args: &[&str]| -> serde_json::Value {
        report(&dir, &[args, &["--save", "saved.stencilator"]].concat());
        let project: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("saved.stencilator")).unwrap()).unwrap();
        project["freeform"]["raised_connectors"].clone()
    };
    let new = saved(&["freeform", "--text", "O", "--raised-connectors"]);
    assert_eq!((&new["width_mm"], &new["beam_mm"], &new["roof"]), (&1.6.into(), &1.4.into(), &"triangular".into()));
    assert_eq!(new["fit_to_room"], true);
    // A project keeps the choice until told otherwise.
    let fixed = saved(&["freeform", "saved.stencilator", "--fit-to-room=false", "--connector-roof", "flat"]);
    assert!(fixed.get("fit_to_room").is_none() && fixed.get("roof").is_none());
    assert_eq!(saved(&["freeform", "saved.stencilator", "--raised-connectors=2"]).get("fit_to_room"), None);
    assert_eq!(saved(&["freeform", "saved.stencilator", "--fit-to-room"])["fit_to_room"], true);
    let (ok, _, stderr) = run(&dir, &["freeform", "--text", "O", "--fit-to-room"]);
    assert!(!ok && stderr.contains("Add --raised-connectors"), "{stderr}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn flat_bridges_survive_project_save_and_can_be_turned_off() {
    let dir = workspace("flat-bridges");
    let original = report(&dir, &["freeform", "--text", "O", "--3mf", "original.3mf"]);
    assert_eq!(original["plates"][0]["islands"].as_array().unwrap().len(), 1);
    let bridged = report(
        &dir,
        &["freeform", "--text", "O", "--flat-bridges", "--3mf", "bridged.3mf", "--save", "bridged.stencilator"],
    );
    let plate = &bridged["plates"][0];
    assert_eq!(plate["islands"], serde_json::json!([]));
    assert_eq!(plate["flat_bridges"]["count"], 2);
    assert!(bridged["warnings"].as_array().unwrap().iter().all(|w| !w.as_str().unwrap().contains("could be traced")));
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("bridged.stencilator")).unwrap()).unwrap();
    assert_eq!(saved["stencilator"], 10);
    assert_eq!(saved["freeform"]["bridge_width_mm"], 1.2);
    let again = report(&dir, &["freeform", "bridged.stencilator", "--3mf", "reopened.3mf"]);
    let print = |name| fs::read(dir.join(name)).unwrap();
    assert_eq!(again["plates"], bridged["plates"]);
    assert_eq!(print("reopened.3mf"), print("bridged.3mf"));
    assert_ne!(print("bridged.3mf"), print("original.3mf"));

    let plain = report(
        &dir,
        &["freeform", "bridged.stencilator", "--flat-bridges=0", "--3mf", "plain.3mf", "--save", "plain.stencilator"],
    );
    let saved: serde_json::Value = serde_json::from_slice(&print("plain.stencilator")).unwrap();
    assert_eq!(saved["stencilator"], 10);
    assert_eq!(plain["plates"], original["plates"]);
    assert_eq!(print("plain.3mf"), print("original.3mf"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn custom_support_dimensions_survive_switching_off_and_back_on() {
    let dir = workspace("support-dimensions");
    let saved = |name| serde_json::from_slice::<serde_json::Value>(&fs::read(dir.join(name)).unwrap()).unwrap();
    report(
        &dir,
        &[
            "freeform",
            "--text",
            "O",
            "--raised-connectors=1.4",
            "--beam-thickness",
            "0.9",
            "--save",
            "raised.stencilator",
        ],
    );
    report(&dir, &["freeform", "raised.stencilator", "--flat-bridges=1.6", "--save", "flat.stencilator"]);
    assert_eq!(saved("flat.stencilator")["freeform"]["bridge_width_mm"], 1.6);
    assert_eq!(saved("flat.stencilator")["freeform"]["inactive_raised_connectors"]["beam_mm"], 0.9);
    let plain = report(&dir, &["freeform", "flat.stencilator", "--flat-bridges=0", "--save", "plain.stencilator"]);
    assert!(plain["plates"][0].get("flat_bridges").is_none());
    assert!(plain["plates"][0].get("raised_connectors").is_none());
    report(&dir, &["freeform", "plain.stencilator", "--flat-bridges", "--save", "flat-again.stencilator"]);
    assert_eq!(saved("flat-again.stencilator")["freeform"], saved("flat.stencilator")["freeform"]);
    report(&dir, &["freeform", "flat-again.stencilator", "--raised-connectors", "--save", "raised-again.stencilator"]);
    assert_eq!(
        saved("raised-again.stencilator")["freeform"]["raised_connectors"],
        saved("raised.stencilator")["freeform"]["raised_connectors"]
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fill_plates_follow_flat_bridges_and_keep_their_overlap() {
    let dir = workspace("fill-plates");
    let filled = report(
        &dir,
        &[
            "freeform",
            "--text",
            "O",
            "--flat-bridges",
            "--fill-plates",
            "--stencils",
            "plates",
            "--save",
            "filled.stencilator",
        ],
    );
    let plate = &filled["plates"][0];
    assert_eq!(plate["stencil"], "plate-01-000000.stl");
    assert_eq!(plate["fill"]["stencil"], "plate-01-000000-fill.stl");
    assert!(plate["fill"]["openings"].as_u64().unwrap() > 0);
    assert_eq!(names(&dir.join("plates")), ["plate-01-000000-fill.stl", "plate-01-000000.stl"]);

    let saved: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("filled.stencilator")).unwrap()).unwrap();
    assert_eq!(saved["stencilator"], 11);
    assert_eq!(saved["freeform"]["fill_overlap_mm"], 1.0);
    let again = report(&dir, &["freeform", "filled.stencilator", "--stencils", "again"]);
    assert_eq!(again["plates"], filled["plates"]);
    assert_eq!(names(&dir.join("again")), names(&dir.join("plates")));

    let (ok, stdout, stderr) = run(&dir, &["freeform", "--text", "O", "--flat-bridges", "--fill-plates"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("filled by the next plate") && stdout.contains("fill, plate 1"), "{stdout}");

    let (ok, _, stderr) = run(&dir, &["freeform", "--text", "O", "--fill-plates"]);
    assert!(!ok && stderr.contains("Fill plates need flat bridges: add --flat-bridges."), "{stderr}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn keyed_plates_and_their_frame_export_and_reopen_together() {
    let dir = workspace("registration");
    let badge = fixture("svg/badge.svg");
    let badge = badge.to_str().unwrap();
    let plain = report(&dir, &["freeform", badge, "--flat-bridges", "--3mf", "plain.3mf"]);
    let keyed = report(
        &dir,
        &[
            "freeform",
            badge,
            "--flat-bridges",
            "--registration",
            "--bed",
            "95x96",
            "--3mf",
            "set.3mf",
            "--stencils",
            "plates",
            "--frame",
            "frame.stl",
            "--save",
            "keyed.stencilator",
        ],
    );
    assert_eq!(
        keyed["frame"],
        serde_json::json!({
            "width_mm": 100.6, "height_mm": 103.6, "clearance_mm": 0.3,
            "fits_bed": false, "bed_fit": "too-large", "file": "registration-frame.stl"
        })
    );
    for plate in keyed["plates"].as_array().unwrap() {
        assert_eq!(plate["height_mm"], 93.0);
        assert_eq!(plate["fits_bed"], true);
        assert_eq!(plate["bed_fit"], "as-drawn");
    }
    assert!(keyed["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("frame, 100.6")));
    let file = |name| fs::read(dir.join(name)).unwrap();
    assert_eq!(file("frame.stl"), file("plates/registration-frame.stl"));
    let saved: serde_json::Value = serde_json::from_slice(&file("keyed.stencilator")).unwrap();
    assert_eq!(saved["stencilator"], 10);
    assert_eq!(saved["freeform"]["registration_clearance_mm"], 0.3);
    let again = report(&dir, &["freeform", "keyed.stencilator", "--3mf", "again.3mf"]);
    assert_eq!(again["frame"], keyed["frame"]);
    assert_eq!(file("again.3mf"), file("set.3mf"));
    let disabled = report(
        &dir,
        &[
            "freeform",
            "keyed.stencilator",
            "--registration=0",
            "--3mf",
            "disabled.3mf",
            "--save",
            "disabled.stencilator",
        ],
    );
    assert!(disabled.get("frame").is_none());
    assert_eq!(disabled["plates"], plain["plates"]);
    assert_eq!(file("disabled.3mf"), file("plain.3mf"));
    let saved: serde_json::Value = serde_json::from_slice(&file("disabled.stencilator")).unwrap();
    assert_eq!(saved["stencilator"], 10);

    let frame = file("frame.stl");
    let absolute = dir.join("new/registration-frame.stl");
    let (ok, _, stderr) = run(
        &dir,
        &[
            "freeform",
            "keyed.stencilator",
            "--stencils",
            "new",
            "--frame",
            absolute.to_str().unwrap(),
            "--save",
            "clash.stencilator",
        ],
    );
    assert!(!ok && stderr.contains("the registration frame and --frame would both be"), "{stderr}");
    assert!(!dir.join("new").exists());
    assert!(!dir.join("clash.stencilator").exists());
    let (ok, _, stderr) = run(&dir, &["freeform", "disabled.stencilator", "--frame", "frame.stl"]);
    assert!(!ok && stderr.contains("Add --registration"), "{stderr}");
    assert_eq!(file("frame.stl"), frame);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn film_gets_room_on_the_frame_and_a_clip_and_marks_can_name_the_colour() {
    let dir = workspace("film");
    let badge = fixture("svg/badge.svg");
    let badge = badge.to_str().unwrap();
    let saved =
        |name: &str| -> serde_json::Value { serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap() };
    let size = |report: &serde_json::Value| {
        (report["frame"]["width_mm"].as_f64().unwrap(), report["frame"]["thickness_mm"].as_f64())
    };
    let clipped = report(
        &dir,
        &[
            "freeform",
            badge,
            "--registration",
            "--film",
            "clip",
            "--clip-clearance",
            "-0.1",
            "--mark-name",
            "--clip",
            "clip.stl",
            "--stencils",
            "plates",
            "--save",
            "clipped.stencilator",
        ],
    );
    assert_eq!(
        clipped["frame"]["film"],
        serde_json::json!({
            "mode": "clip", "depth_mm": 1.8,
            "clip": { "clearance_mm": -0.1, "thickness_mm": 2.6, "file": "film-clip.stl" }
        })
    );
    assert_eq!(size(&clipped), (111.0, Some(2.4)));
    assert_eq!(fs::read(dir.join("clip.stl")).unwrap(), fs::read(dir.join("plates/film-clip.stl")).unwrap());
    let marks: Vec<_> = clipped["plates"].as_array().unwrap().iter().map(|p| p["mark"]["text"].clone()).collect();
    assert_eq!(marks, ["1 P2 ORANGE", "2 P1 NAVY"]);
    let project = saved("clipped.stencilator");
    assert_eq!(project["stencilator"], 12);
    assert_eq!(project["freeform"]["registration_rim_mm"], 10.2);

    // Under the frame, film needs no more height than the plates have, and no clip.
    let under = report(&dir, &["freeform", badge, "--registration", "--film", "under", "--stencils", "flush"]);
    assert_eq!(under["frame"]["film"], serde_json::json!({ "mode": "under", "depth_mm": 0.6 }));
    assert_eq!(size(&under), (106.6, None));
    assert!(dir.join("flush/registration-frame.stl").exists() && !dir.join("flush/film-clip.stl").exists());

    // Matched to RAL, the marks take its names. Without film the frame keeps its size.
    let plain = report(&dir, &["freeform", "clipped.stencilator", "--film", "none", "--match-ral"]);
    assert!(plain["frame"].get("film").is_none());
    assert_eq!(size(&plain), size(&clipped));
    for plate in plain["plates"].as_array().unwrap() {
        let name = plate["ral"]["name"].as_str().unwrap();
        assert_eq!(plate["colour_name"], name);
        assert!(plate["mark"]["text"].as_str().unwrap().ends_with(&name.to_uppercase()), "{plate}");
    }

    // Without the frame the clip waits, and comes back with it.
    let off = report(&dir, &["freeform", "clipped.stencilator", "--registration=0", "--save", "off.stencilator"]);
    assert!(off.get("frame").is_none());
    assert_eq!(saved("off.stencilator")["freeform"]["registration_film"], "clip");
    let on = report(&dir, &["freeform", "off.stencilator", "--registration"]);
    assert_eq!(on["frame"], clipped["frame"]);

    for (args, message) in [
        (&["--film", "clip"][..], "add --registration"),
        (&["--registration", "--clip-clearance", "0.1"], "add --film clip"),
        (&["--registration", "--film", "under", "--clip", "x.stl"], "Add --registration and --film clip"),
    ] {
        let (ok, _, stderr) = run(&dir, &[&["freeform", badge], args].concat());
        assert!(!ok && stderr.contains(message), "{stderr}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_project_saved_without_an_extension_can_be_reopened() {
    let dir = workspace("project-name");
    let first = report(&dir, &["freeform", "--text", "AO", "--save", "design"]);
    let again = report(&dir, &["freeform", "design"]);
    assert_eq!(again["plates"], first["plates"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_project_can_keep_all_paints_without_making_any_plates() {
    let dir = workspace("skipped");
    let first = report(&dir, &["freeform", "--text", "AO", "--skip", "000000", "--save", "project.stencilator"]);
    assert_eq!(first["plates"], serde_json::json!([]));
    let palette = first["palette"].as_array().unwrap();
    assert_eq!(palette.len(), 2);
    assert!(palette.iter().all(|paint| paint["stencil"].is_null()));
    let again = report(&dir, &["freeform", "project.stencilator", "--save", "copy.stencilator"]);
    assert_eq!(again["palette"], first["palette"]);
    for (flag, path) in [("--3mf", "plates.3mf"), ("--stencils", "plates"), ("--stencils", "plates.zip")] {
        let (ok, _, stderr) =
            run(&dir, &["freeform", "project.stencilator", flag, path, "--save", "another.stencilator"]);
        assert!(!ok && stderr.contains("Every paint is skipped"), "{stderr}");
    }
    assert_eq!(names(&dir), ["copy.stencilator", "in.png", "project.stencilator"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn adding_a_font_to_a_drawing_keeps_its_embedded_font() {
    let dir = workspace("drawing-fonts");
    fs::write(
        dir.join("word.svg"),
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20">
        <text x="5" y="15" font-family="Allerta Stencil" font-size="12">AO</text></svg>"#,
    )
    .unwrap();
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fonts/AllertaStencil-Regular.ttf");
    let first =
        report(&dir, &["freeform", "word.svg", "--font", font.to_str().unwrap(), "--save", "first.stencilator"]);
    let again =
        report(&dir, &["freeform", "first.stencilator", "--font", "Noto Sans Bold", "--save", "added.stencilator"]);
    let project =
        |name: &str| -> serde_json::Value { serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap() };
    let original = project("first.stencilator");
    let added = project("added.stencilator");
    assert!(original["fonts"][0]["data"].is_string());
    assert_eq!(added["fonts"][0]["name"], original["fonts"][0]["name"]);
    assert!(added["fonts"][0]["data"] == original["fonts"][0]["data"], "the embedded font changed");
    assert_eq!(added["fonts"][1]["name"], "NotoSans-Bold.ttf");
    assert_eq!(again["plates"], first["plates"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn freeform_settings_out_of_range_are_refused_before_reading_the_file() {
    let dir = workspace("freeform-range");
    for (args, message) in [
        (&["missing.svg", "--cell", "1"][..], "The cell size must be between"),
        (&["missing.svg", "--margin", "0.5"], "The margin must be between"),
        (&["missing.svg", "--flat-bridges=0.2"], "The flat bridge width must be between"),
        (&["missing.svg", "--registration=1"], "The registration clearance must be between"),
        (&["missing.png", "--width", "1e9"], "The width must be between"),
    ] {
        let (ok, _, stderr) = run(&dir, &[&["freeform"][..], args].concat());
        assert!(!ok && stderr.contains(message), "{args:?}: {stderr}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bed_fit_reports_as_drawn_quarter_turn_and_too_large() {
    let dir = workspace("bed-fit");
    let badge = fixture("svg/badge.svg");
    let badge = badge.to_str().unwrap();
    // The keyed frame is 100.5 x 103.5 mm: it fits a 105 mm bed as drawn, needs a
    // quarter-turn on a 104 x 101 mm bed, and is 0.01 mm too wide after turning on
    // a 103.49 x 101 mm bed. The 90 x 93 mm plates fit as drawn on all three.
    for (bed, frame_fit) in [("105x105", "as-drawn"), ("104x101", "quarter-turn"), ("103.49x101", "too-large")] {
        let summary = report(&dir, &["freeform", badge, "--registration=0.25", "--bed", bed]);
        let frame = &summary["frame"];
        assert_eq!(frame["bed_fit"], frame_fit, "frame on a {bed} mm bed");
        assert_eq!(frame["fits_bed"], frame_fit != "too-large");
        for plate in summary["plates"].as_array().unwrap() {
            assert_eq!(plate["bed_fit"], "as-drawn", "plate on a {bed} mm bed");
            assert_eq!(plate["fits_bed"], true);
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tiles_report_bed_fit_alongside_fits_bed() {
    let dir = workspace("tiles-bed-fit");
    let fox = fixture("pixel-art/fox.png");
    let fox = fox.to_str().unwrap();
    let large =
        report(&dir, &["tiles", fox, "--pixels", "--tile", "20", "--bed", "500x500", "--stencils", "large.zip"]);
    assert_eq!(large["bed_fit"], "as-drawn");
    assert_eq!(large["fits_bed"], true);
    let small = report(&dir, &["tiles", fox, "--pixels", "--tile", "20", "--bed", "50x50", "--stencils", "small.zip"]);
    assert_eq!(small["bed_fit"], "too-large");
    assert_eq!(small["fits_bed"], false);
    assert!(small["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("do not fit")));
    assert!(
        fs::read(dir.join("large.zip")).unwrap() == fs::read(dir.join("small.zip")).unwrap(),
        "changing the bed changed the exported stencils"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tile_stencils_take_a_margin_a_frame_and_a_number() {
    let dir = workspace("tile-frame");
    let fox = fixture("pixel-art/fox.png");
    let fox = fox.to_str().unwrap();
    let grid = ["tiles", fox, "--pixels", "--tile", "3"];
    let plain = report(&dir, &grid);
    assert!(plain.get("frame").is_none() && plain.get("margin_mm").is_none());

    // A frame brings the margin, and film the room its grooves need.
    let args =
        ["--registration", "--film", "clip", "--stencils", "set", "--clip", "clip.stl", "--save", "a.stencilator"];
    let framed = report(&dir, &[&grid[..], &args].concat());
    assert_eq!(framed["size_mm"], plain["size_mm"], "the grid stays the same");
    assert_eq!(framed["margin_mm"], 10.0);
    let side = |report: &serde_json::Value, key: &str| report[key][0].as_f64().unwrap();
    assert!((side(&framed, "stencil_mm") - side(&plain, "size_mm") - 20.0).abs() < 0.002);
    assert_eq!(framed["frame"]["film"]["mode"], "clip");
    let files = names(&dir.join("set"));
    assert_eq!(files[..2], ["film-clip.stl", "registration-frame.stl"]);
    assert_eq!(
        files[2..].len(),
        framed["palette"].as_array().unwrap().iter().filter(|p| !p["stencil"].is_null()).count()
    );
    assert!(files[2..].iter().all(|name| name.starts_with("stencil-")));
    assert_eq!(fs::read(dir.join("clip.stl")).unwrap(), fs::read(dir.join("set/film-clip.stl")).unwrap());

    // The project keeps it all, and gives the plain grid back when asked.
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("a.stencilator")).unwrap()).unwrap();
    assert_eq!(saved["stencilator"], 14);
    let reopened = report(&dir, &["tiles", "a.stencilator"]);
    assert_eq!((&reopened["frame"], &reopened["stencil_mm"]), (&framed["frame"], &framed["stencil_mm"]));
    let without = report(&dir, &["tiles", "a.stencilator", "--margin", "0", "--stencils", "without.zip"]);
    assert!(without.get("frame").is_none());
    report(&dir, &[&grid[..], &["--stencils", "plain.zip"]].concat());
    assert_eq!(fs::read(dir.join("without.zip")).unwrap(), fs::read(dir.join("plain.zip")).unwrap());

    // Fitted to the bed, the frame fits too.
    let fitted = report(&dir, &["tiles", fox, "--fit-to-bed", "--bed", "150x150", "--registration", "--margin", "6"]);
    assert_eq!((&fitted["bed_fit"], &fitted["frame"]["bed_fit"]), (&"as-drawn".into(), &"as-drawn".into()));
    assert!(fitted["frame"]["height_mm"].as_f64().unwrap() > 145.0, "{fitted}");

    for (args, problem) in [
        (&["--film", "clip"][..], "add --registration"),
        (&["--margin", "0", "--registration"], "need a margin"),
        (&["--frame", "f.stl", "--margin", "8"], "Add --registration"),
        (&["--margin", "1"], "between 2 and 100"),
        (
            &["--registration", "--frame", "f.stl", "--skip", "2b2320", "--skip", "9c3d17", "--skip", "e8772e"],
            "Every colour is skipped",
        ),
    ] {
        let (ok, _, stderr) = run(&dir, &[&grid[..], args].concat());
        assert!(!ok && stderr.contains(problem), "{args:?}: {stderr}");
    }
    assert!(!dir.join("f.stl").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tiles_too_small_to_paint_through_are_warned_about() {
    let dir = workspace("small-tiles");
    let fox = fixture("pixel-art/fox.png");
    let fox = fox.to_str().unwrap();
    let warnings = |args: &[&str]| -> Vec<String> {
        let summary = report(&dir, &[&["tiles", fox][..], args].concat());
        summary["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap().to_owned()).collect()
    };
    let small = |w: &String| w.starts_with("tiles of ");
    // 22 pixels fitted to a 50 mm bed make tiles of about 1.4 mm.
    let fitted = warnings(&["--fit-to-bed", "--bed", "50x50"]);
    assert!(fitted.iter().any(|w| small(w) && w.contains("1.44 mm") && w.contains("--canvas")), "{fitted:?}");
    assert!(!warnings(&["--fit-to-bed"]).iter().any(small));
    let chosen = warnings(&["--pixels", "--tile", "1"]);
    assert!(chosen.iter().any(|w| small(w) && !w.contains("--canvas")), "{chosen:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_picture_without_a_sizing_option_is_sized_as_the_app_sizes_it() {
    let dir = workspace("guess");
    let fox = fixture("pixel-art/fox.png");
    let fox = fox.to_str().unwrap();
    let colours = |summary: &serde_json::Value| -> Vec<String> {
        summary["palette"].as_array().unwrap().iter().map(|p| p["colour"].as_str().unwrap().to_owned()).collect()
    };
    // Pixel art: a tile per pixel on the bed, in the picture's own colours.
    let guessed = report(&dir, &["tiles", fox]);
    assert_eq!((guessed["sizing"].as_str(), &guessed["tiles"]), (Some("bed"), &serde_json::json!([22, 22])));
    assert_eq!(colours(&guessed), ["#2b2320", "#9c3d17", "#e8772e", "#ffffff"]);
    // A tile size given makes it a tile per pixel of that size.
    let tiled = report(&dir, &["tiles", fox, "--tile", "10", "--dpi", "254"]);
    assert_eq!((tiled["sizing"].as_str(), tiled["tile_mm"].as_f64()), (Some("pixels"), Some(10.0)));
    // A photo, or pixels too many for useful tiles on the bed, fill the canvas.
    let photo = fixture("reference/plates-photo.png");
    assert_eq!(report(&dir, &["tiles", photo.to_str().unwrap()])["sizing"], "canvas");
    assert_eq!(report(&dir, &["tiles", fox, "--bed", "50x50", "--line", "2"])["sizing"], "canvas");
    // An option, or a saved project, decides instead.
    assert_eq!(report(&dir, &["tiles", fox, "--canvas", "200x200"])["tiles"], serde_json::json!([34, 34]));
    let (ok, stderr) = stencilator(&dir, &["--canvas", "100x100", "--save", "canvas.stencilator"]);
    assert!(ok, "{stderr}");
    assert_eq!(report(&dir, &["tiles", "canvas.stencilator"])["sizing"], "canvas");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn resampled_pixel_art_keeps_the_grid_it_was_drawn_on() {
    let dir = workspace("resampled");
    let counts = |summary: &serde_json::Value| -> Vec<u64> {
        summary["palette"].as_array().unwrap().iter().map(|p| p["tiles"].as_u64().unwrap()).collect()
    };
    let fox = fixture("pixel-art/fox.png");
    // The fox at 251 pixels, cells 11.4 pixels wide, saved as a JPEG.
    let resampled = fixture("pixel-art/fox-resampled.jpg");
    let original = report(&dir, &["tiles", fox.to_str().unwrap(), "--pixels"]);
    let read = report(&dir, &["tiles", resampled.to_str().unwrap(), "--pixels"]);
    assert_eq!(read["tiles"], serde_json::json!([22, 22]));
    assert_eq!(counts(&read), counts(&original));
    // The canvas comes through exactly, so it still needs no stencil.
    assert!(read["palette"].as_array().unwrap().iter().any(|p| p["colour"] == "#ffffff" && p["stencil"].is_null()));
    fs::remove_dir_all(&dir).unwrap();
}
