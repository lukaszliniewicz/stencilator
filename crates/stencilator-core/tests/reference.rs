//! The engine against reference results in `fixtures/reference`, computed
//! independently with NumPy and Pillow, and plate meshes as trimesh measures them.

#![allow(clippy::disallowed_methods, clippy::unwrap_used, reason = "tests read their fixtures from disk")]

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use stencilator_core::chart::{ChartSettings, build_chart, render, sample_tiles};
use stencilator_core::colour::{lab_to_srgb, srgb_to_lab};
use stencilator_core::layout::fit_layout;
use stencilator_core::quantise::{ColourMode, quantise};

#[derive(Deserialize)]
struct File<T> {
    cases: T,
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference").join(name)
}

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let path = fixture_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str::<File<T>>(&text).unwrap().cases
}

#[derive(Deserialize)]
struct LayoutCase {
    name: String,
    image_size: (u32, u32),
    canvas_mm: (f64, f64),
    tile_mm: f64,
    line_mm: f64,
    dpi: u32,
    error: Option<String>,
    layout: Option<ExpectedLayout>,
}

#[derive(Deserialize)]
struct ExpectedLayout {
    tiles_x: u32,
    tiles_y: u32,
    tile_px: u32,
    line_px: u32,
    pitch_px: u64,
    width_px: u64,
    height_px: u64,
    width_mm: f64,
    height_mm: f64,
    tile_mm: f64,
    line_mm: f64,
}

#[test]
fn layouts_match() {
    let cases: Vec<LayoutCase> = fixture("layout.json");
    assert_eq!(cases.len(), 13);
    for case in cases {
        let got = fit_layout(case.image_size, case.canvas_mm, case.tile_mm, case.line_mm, case.dpi);
        match (got, case.error, case.layout) {
            (Err(error), Some(message), None) => assert_eq!(error.message(), message, "{}", case.name),
            (Ok(g), None, Some(e)) => {
                let name = &case.name;
                assert_eq!(
                    (g.tiles_x, g.tiles_y, g.tile_px, g.line_px),
                    (e.tiles_x, e.tiles_y, e.tile_px, e.line_px),
                    "{name}"
                );
                assert_eq!(
                    (g.pitch_px(), g.width_px(), g.height_px()),
                    (e.pitch_px, e.width_px, e.height_px),
                    "{name}"
                );
                // Same formula, same order of operations: the same bits.
                assert_eq!(
                    [g.width_mm(), g.height_mm(), g.tile_mm(), g.line_mm()],
                    [e.width_mm, e.height_mm, e.tile_mm, e.line_mm],
                    "{name}"
                );
            }
            (got, error, layout) => panic!("{}: got {got:?}, expected {error:?} / {:?}", case.name, layout.is_some()),
        }
    }
}

#[derive(Deserialize)]
struct ColourCases {
    rgb: Vec<[u8; 3]>,
    lab: Vec<[f64; 3]>,
    rgb_from_lab: Vec<[u8; 3]>,
}

#[test]
fn colour_conversion_matches() {
    let cases: ColourCases = fixture("colour.json");
    assert_eq!(cases.rgb.len(), 127);
    for ((rgb, lab), back) in cases.rgb.iter().zip(&cases.lab).zip(&cases.rgb_from_lab) {
        let got = srgb_to_lab(*rgb);
        for d in 0..3 {
            assert!((got[d] - lab[d]).abs() < 1e-12, "{rgb:?}: {got:?} against {lab:?}");
        }
        assert_eq!(lab_to_srgb(*lab), *back, "{lab:?}");
    }
}

#[derive(Deserialize)]
struct PaletteCase {
    name: String,
    mode: String,
    n_colours: usize,
    rgb: Vec<[u8; 3]>,
    palette: Vec<[u8; 3]>,
    labels: Vec<u32>,
}

#[test]
fn exact_palettes_match() {
    let cases: Vec<PaletteCase> = fixture("palettes.json");
    assert_eq!(cases.len(), 7);
    for case in cases {
        let mode: ColourMode = case.mode.parse().unwrap();
        let got = quantise(&case.rgb, mode, case.n_colours, 0).unwrap();
        assert_eq!(got.colours, case.palette, "{}", case.name);
        assert_eq!(got.labels, case.labels, "{}", case.name);
    }
}

#[derive(Deserialize)]
struct ChartCase {
    name: String,
    image: String,
    settings: Settings,
    tiles: (u32, u32),
    palette: Vec<[u8; 3]>,
    labels: Vec<Vec<u32>>,
    render: Render,
    stencils: Vec<StencilStats>,
    pdf: PdfParts,
    pdf_tiles_only: PdfParts,
}

#[derive(Deserialize)]
struct StencilStats {
    colour: [u8; 3],
    triangles: usize,
    volume_mm3: f64,
    min_mm: [f64; 3],
    max_mm: [f64; 3],
}

#[derive(Deserialize, Debug, PartialEq)]
struct PdfParts {
    media_box: String,
    content: String,
}

#[derive(Deserialize)]
struct Settings {
    canvas_mm: (f64, f64),
    tile_mm: f64,
    line_mm: f64,
    dpi: u32,
    mode: String,
    n_colours: usize,
    background: [u8; 3],
}

#[derive(Deserialize)]
struct Render {
    grid_colour: [u8; 3],
    size: (u32, u32),
    sha256: String,
}

fn load_chart(case: &ChartCase) -> stencilator_core::chart::TileChart {
    let bytes = std::fs::read(fixture_path(&case.image)).unwrap();
    let image = stencilator_core::source::decode(&bytes).unwrap();
    let s = &case.settings;
    let settings = ChartSettings {
        sizing: stencilator_core::chart::Sizing::Canvas,
        canvas_mm: s.canvas_mm,
        surround_mm: (0.0, 0.0),
        tile_mm: s.tile_mm,
        line_mm: s.line_mm,
        dpi: s.dpi,
        mode: s.mode.parse().unwrap(),
        n_colours: s.n_colours,
        background: s.background,
        seed: 0,
    };
    build_chart(&image, &settings).unwrap()
}

#[test]
fn charts_match_to_the_pixel() {
    let cases: Vec<ChartCase> = fixture("charts.json");
    assert_eq!(cases.len(), 4);
    for case in cases {
        let chart = load_chart(&case);
        let name = &case.name;
        assert_eq!((chart.layout.tiles_x, chart.layout.tiles_y), case.tiles, "{name}");
        assert_eq!(chart.palette, case.palette, "{name}");
        assert_eq!(chart.labels, case.labels.concat(), "{name}");
        let image = render(&chart, case.render.grid_colour, case.settings.line_mm > 0.0).unwrap();
        assert_eq!((image.width, image.height), case.render.size, "{name}");
        let digest = Sha256::digest(&image.rgb).iter().fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        });
        assert_eq!(digest, case.render.sha256, "{name}");
    }
}

#[derive(Deserialize)]
struct Resamples {
    image: String,
    cases: Vec<ResampleCase>,
}

#[derive(Deserialize)]
struct ResampleCase {
    size: (u32, u32),
    background: [u8; 3],
    rgb: Vec<[u8; 3]>,
}

#[test]
fn box_filter_and_compositing_match_pillow() {
    let resamples: Resamples = fixture("resample.json");
    let bytes = std::fs::read(fixture_path(&resamples.image)).unwrap();
    let image = stencilator_core::source::decode(&bytes).unwrap();
    assert_eq!(resamples.cases.len(), 16);
    for case in resamples.cases {
        let got = sample_tiles(&image, case.size.0, case.size.1, case.background);
        assert_eq!(got, case.rgb, "{:?} on {:?}", case.size, case.background);
    }
}

#[derive(Deserialize)]
struct Bilinear {
    image: String,
    cases: Vec<ResampleCase>,
}

#[test]
fn bilinear_filter_and_compositing_match_pillow() {
    let resamples: Bilinear = fixture("bilinear.json");
    let bytes = std::fs::read(fixture_path(&resamples.image)).unwrap();
    let image = stencilator_core::source::decode(&bytes).unwrap();
    assert_eq!(resamples.cases.len(), 16);
    for case in resamples.cases {
        let got = stencilator_core::artwork::sample_cells(&image, case.size.0, case.size.1, case.background);
        assert_eq!(got, case.rgb, "{:?} on {:?}", case.size, case.background);
    }
}

fn pdf_parts(pdf: &[u8]) -> PdfParts {
    let text = String::from_utf8_lossy(pdf);
    let start = text.find("/MediaBox [").unwrap() + "/MediaBox [".len();
    let media_box = text[start..start + text[start..].find(']').unwrap()].to_owned();
    let find = |needle: &[u8]| pdf.windows(needle.len()).position(|w| w == needle).unwrap();
    let (from, to) = (find(b"stream\n") + 7, find(b"\nendstream"));
    let content = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[from..to]).unwrap();
    PdfParts { media_box, content: String::from_utf8(content).unwrap() }
}

#[test]
fn pdf_drawing_commands_match() {
    use stencilator_core::export::chart_pdf;
    let cases: Vec<ChartCase> = fixture("charts.json");
    for case in &cases {
        let chart = load_chart(case);
        let grid = case.render.grid_colour;
        assert_eq!(
            pdf_parts(&chart_pdf(&chart, grid, case.settings.line_mm > 0.0).unwrap()),
            case.pdf,
            "{}",
            case.name
        );
        assert_eq!(pdf_parts(&chart_pdf(&chart, grid, false).unwrap()), case.pdf_tiles_only, "{}", case.name);
    }
}

#[test]
fn stencils_match() {
    use stencilator_core::stencil::stencil_triangles;
    let cases: Vec<ChartCase> = fixture("charts.json");
    let mut checked = 0;
    for case in &cases {
        let chart = load_chart(case);
        for (index, expected) in (0..).zip(&case.stencils) {
            let holes: Vec<bool> = chart.labels.iter().map(|&l| l == index).collect();
            let triangles = stencil_triangles(&holes, &chart.layout, 1.2).unwrap();
            let name = format!("{}, {:?}", case.name, expected.colour);
            assert_eq!(chart.palette[index as usize], expected.colour, "{name}");
            assert_eq!(triangles.len(), expected.triangles, "{name}");
            let volume: f64 = triangles
                .iter()
                .map(|[a, b, c]| {
                    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                        + a[2] * (b[0] * c[1] - b[1] * c[0])
                })
                .sum::<f64>()
                / 6.0;
            assert!((volume - expected.volume_mm3).abs() < 1e-9, "{name}: {volume} against {}", expected.volume_mm3);
            let corners = triangles.iter().flatten();
            let min = corners.clone().fold([f64::INFINITY; 3], |m, p| [0, 1, 2].map(|d| m[d].min(p[d])));
            let max = corners.fold([f64::NEG_INFINITY; 3], |m, p| [0, 1, 2].map(|d| m[d].max(p[d])));
            assert_eq!((min, max), (expected.min_mm, expected.max_mm), "{name}");
            checked += 1;
        }
    }
    assert_eq!(checked, 15);
}

#[derive(Deserialize)]
struct PlateCase {
    name: String,
    kind: String,
    source: String,
    font_mm: Option<f64>,
    width_mm: Option<f64>,
    cell_mm: f64,
    colours: usize,
    skip: Vec<String>,
    plates: Vec<MeasuredPlate>,
    lib3mf: Read3mf,
}

/// What lib3mf read from the case's 3MF file, in strict mode.
#[derive(Deserialize)]
struct Read3mf {
    warnings: u32,
    objects: Vec<Read3mfObject>,
    positions_mm: Vec<[f64; 3]>,
}

#[derive(Deserialize)]
struct Read3mfObject {
    name: String,
    colour: String,
    vertices: usize,
    triangles: usize,
    manifold_and_oriented: bool,
}

/// What trimesh found in a plate's STL.
#[derive(Deserialize)]
struct MeasuredPlate {
    file: String,
    triangles: usize,
    watertight: bool,
    winding_consistent: bool,
    volume_mm3: f64,
    bodies: usize,
    euler: i64,
    bounds: [[f64; 3]; 2],
}

#[test]
fn plates_match_trimesh_and_lib3mf() {
    use stencilator_core::artwork::{ArtworkSettings, Size, label_drawing, label_picture};
    use stencilator_core::drawing::{parse_svg, text_drawing};
    use stencilator_core::mesh::inspect;
    use stencilator_core::plate::{CoatOrder, FinishSettings, PlateSettings, build_plates, check_plate};
    use stencilator_core::source::decode;

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| std::fs::read(root.join(path)).unwrap();
    let font = read("fonts/NotoSans-Bold.ttf");
    let cases: Vec<PlateCase> = fixture("plates.json");
    let referenced =
        PlateSettings { coat_order: CoatOrder::Darkest, finish: FinishSettings::BARE, ..PlateSettings::default() };
    let mut checked = 0;
    for case in &cases {
        let settings = ArtworkSettings {
            size: case.width_mm.map_or(Size::Natural, Size::Width),
            cell_mm: case.cell_mm,
            n_colours: case.colours,
            ..ArtworkSettings::default()
        };
        let map = match case.kind.as_str() {
            "svg" => label_drawing(&parse_svg(&read(&case.source), &[&font]).unwrap(), &settings),
            "picture" => label_picture(&decode(&read(&case.source)).unwrap(), &settings),
            "text" => {
                label_drawing(&text_drawing(&case.source, &[&font], case.font_mm.unwrap(), [0; 3]).unwrap(), &settings)
            }
            other => panic!("unknown kind {other}"),
        }
        .unwrap();
        let skip: Vec<[u8; 3]> =
            case.skip.iter().map(|hex| [1, 3, 5].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())).collect();
        // The references are darkest first with bare margins, as plates were made then.
        let plates = build_plates(&map, &referenced, &skip).unwrap();
        let names: Vec<String> = plates.iter().map(stencilator_core::plate::Plate::file_name).collect();
        let expected_names: Vec<&str> = case.plates.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(names, expected_names, "{}", case.name);
        let model = &case.lib3mf;
        assert_eq!((model.warnings, model.objects.len(), model.positions_mm.len()), (0, plates.len(), plates.len()));
        for ((plate, expected), object) in plates.iter().zip(&case.plates).zip(&model.objects) {
            let name = format!("{}, {}", case.name, expected.file);
            let mesh = plate.mesh(1.2).unwrap();
            let [r, g, b] = plate.colour;
            assert_eq!(
                (object.name.as_str(), object.colour.as_str()),
                (plate.name().as_str(), format!("#{r:02x}{g:02x}{b:02x}").as_str())
            );
            assert_eq!((object.vertices, object.triangles), (mesh.vertices.len(), mesh.triangles.len()), "{name}");
            assert!(object.manifold_and_oriented, "{name}: lib3mf finds it open");
            let report = inspect(&mesh);
            assert!(expected.watertight && expected.winding_consistent, "{name}: trimesh finds it open");
            assert!(report.is_closed(), "{name}: {report:?}");
            assert_eq!(report.triangles, expected.triangles, "{name}");
            assert_eq!(report.pieces, expected.bodies, "{name}");
            assert_eq!(plate.solid.len(), expected.bodies, "{name}");
            assert_eq!(report.euler, expected.euler, "{name}");
            // STL stores single precision.
            assert!((report.volume_mm3 / expected.volume_mm3 - 1.0).abs() < 1e-6, "{name}: {}", report.volume_mm3);
            for (ours, theirs) in [report.min_mm, report.max_mm].iter().zip(&expected.bounds) {
                assert!(ours.iter().zip(theirs).all(|(a, b)| (a - b).abs() < 1e-5), "{name}: {ours:?} {theirs:?}");
            }
            checked += 1;
        }
        if case.name == "text" {
            // A, O and 8 have four counters.
            assert_eq!(check_plate(&plates[0], &referenced).unwrap().islands.len(), 4);
        }
    }
    assert_eq!(checked, 13);
}
