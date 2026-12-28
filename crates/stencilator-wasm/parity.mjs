// Runs the browser build under Node and the command line on the same work, and checks
// that every file they write is identical, byte for byte: tile charts and stencils for
// the reference charts, pixel art with merged and skipped paints or a margin, frame and
// film clip, pixel art resampled to
// an odd size as a JPEG, and a photo with a 64-bit seed; free-form plates, 3MF files, reports and projects for SVG, text and pictures.
// Usage: node parity.mjs <wasm-pkg-dir> <stencilator-binary> <repo-root>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";

const [pkg, cli, root] = process.argv.slice(2);
const engine = await import(pathToFileURL(join(pkg, "stencilator_wasm.js")).href);
engine.initSync({ module: readFileSync(join(pkg, "stencilator_wasm_bg.wasm")) });

const hex = ([r, g, b]) => [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("");
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex").slice(0, 16);
const GRID = [0, 0, 0];

const reference = JSON.parse(readFileSync(join(root, "fixtures/reference/charts.json"), "utf8")).cases;
const cases = [
  ...reference.map((c) => ({ ...c, image: join(root, "fixtures/reference", c.image), merges: [], skip: [] })),
  {
    name: "fox, one tile per pixel",
    image: join(root, "fixtures/pixel-art/fox.png"),
    settings: { sizing: "pixels", tile_mm: 10, line_mm: 0.8, dpi: 300, mode: "colour", n_colours: 16, background: [255, 255, 255] },
    merges: [[[0x9c, 0x3d, 0x17], [0xe8, 0x77, 0x2e]]],
    skip: [[255, 255, 255]],
  },
  {
    name: "fox drawn as an SVG",
    image: join(root, "fixtures/pixel-art/fox.svg"),
    settings: { sizing: "pixels", tile_mm: 10, line_mm: 0.8, dpi: 300, mode: "colour", n_colours: 16, background: [255, 255, 255] },
    merges: [[[0x9c, 0x3d, 0x17], [0xe8, 0x77, 0x2e]]],
    skip: [[255, 255, 255]],
  },
  {
    name: "fox fitted to a narrow bed",
    image: join(root, "fixtures/pixel-art/fox.png"),
    settings: { sizing: "bed", tile_mm: 5, line_mm: 0.8, dpi: 300, mode: "colour", n_colours: 16, background: [255, 255, 255] },
    bed: [73.12, 116.34],
    merges: [],
    skip: [[255, 255, 255]],
  },
  {
    name: "fox with a margin, frame and clip",
    image: join(root, "fixtures/pixel-art/fox.png"),
    settings: { sizing: "bed", tile_mm: 5, line_mm: 0.8, dpi: 300, mode: "colour", n_colours: 16, background: [255, 255, 255] },
    bed: [150, 180],
    margin: {
      width_mm: 7, registration_clearance_mm: 0.25, registration_rim_mm: 10.2, registration_extra_height_mm: 1.2,
      registration_film: "clip", mark: "ral", mark_name: true,
    },
    options: ["--margin", "7", "--registration=0.25", "--film", "clip", "--mark", "ral", "--mark-name"],
    merges: [],
    skip: [[255, 255, 255]],
  },
  {
    name: "fox resampled as a JPEG",
    image: join(root, "fixtures/pixel-art/fox-resampled.jpg"),
    settings: { sizing: "bed", tile_mm: 5, line_mm: 0.8, dpi: 300, mode: "colour", n_colours: 16, background: [255, 255, 255] },
    bed: [256, 256],
    merges: [],
    skip: [[255, 255, 255]],
  },
  {
    name: "photo with a 64-bit seed",
    image: join(root, "fixtures/reference/plates-photo.png"),
    settings: { ...reference[0].settings, n_colours: 7 },
    seed: "18446744073709551615",
    merges: [],
    skip: [],
  },
];
// The built-in fonts, as every shell gives them to the engine.
const fonts = new engine.Fonts();
for (const name of engine.Fonts.builtIn()) fonts.add(name, readFileSync(join(root, "fonts", name)));

const work = mkdtempSync(join(tmpdir(), "stencilator-parity-"));
let failures = 0;
const number = (colour) => parseInt(hex(colour), 16);
const colour = (rgb) => `#${hex(rgb)}`;

for (const [n, fixture] of cases.entries()) {
  const s = fixture.settings;
  const image = fixture.image;
  const pixels = s.sizing === "pixels";
  const bed = s.sizing === "bed";
  const bytes = readFileSync(image);
  const drawn = image.endsWith(".svg");
  let project = (drawn ? engine.Project.svg : engine.Project.picture)(basename(image), bytes);
  if (fixture.seed) {
    const saved = new TextDecoder().decode(project.file()).replace(/"seed": \d+/, `"seed": ${fixture.seed}`);
    project.free();
    project = engine.Project.open(new TextEncoder().encode(saved));
  }
  project.setSettings(JSON.stringify({
    mode: "tiles",
    colours: { mode: s.mode, count: s.n_colours, background: colour(s.background) },
    tiles: {
      sizing: s.sizing ?? "canvas", canvas_mm: s.canvas_mm, tile_mm: s.tile_mm, line_mm: s.line_mm,
      dpi: s.dpi, grid_colour: colour(GRID), ...(fixture.margin ? { margin: fixture.margin } : {}),
    },
    stencils: {
      merges: fixture.merges.map((pair) => pair.map(colour)), skipped: fixture.skip.map(colour),
      stencil_canvas_colour: true,
      bed_mm: fixture.bed,
    },
  }), true);
  // A drawing's pixel art, one pixel per square, stands in for a picture.
  const source = drawn ? engine.Source.fromProject(project, fonts) : new engine.Source(bytes);
  const chart = project.tileChart(source);

  const browser = { "project.stencilator": project.file() };
  for (const format of ["png", "jpeg", "pdf"]) {
    browser[`chart.${format}`] = chart.chartFile(format, number(GRID), true);
    browser[`tiles.${format}`] = chart.chartFile(format, number(GRID), false);
  }
  const stencils = s.line_mm > 0;
  if (stencils) {
    browser["stencils.zip"] = chart.stencilsZip(1.2, Uint32Array.from(fixture.skip.map(number)));
    // The first and last stencils that are not skipped.
    const names = chart.stencilNames();
    const skipped = new Set(fixture.skip.map(hex));
    const painted = names.map((name, i) => [name, i]).filter(([name]) => !skipped.has(name.slice(-10, -4)));
    for (const [name, i] of [painted[0], painted.at(-1)]) browser[`stencils/${name}`] = chart.stencil(i, 1.2);
    if (fixture.margin) {
      browser["stencils/registration-frame.stl"] = chart.frameStl();
      browser["stencils/film-clip.stl"] = chart.clipStl();
    }
  }

  const dir = join(work, String(n));
  mkdirSync(dir);
  // The browser is given its skip list in full, so the command line is told not to add
  // the canvas colour to it.
  const common = [
    "tiles", image, "--stencil-canvas-colour",
    ...(bed ? ["--fit-to-bed", "--bed", fixture.bed.join("x")] : pixels ? ["--pixels"] : ["--canvas", s.canvas_mm.join("x")]),
    ...(bed ? [] : ["--tile", String(s.tile_mm)]), "--line", String(s.line_mm), "--dpi", String(s.dpi),
    "--mode", s.mode, "--colours", String(s.n_colours),
    "--background", hex(s.background), "--grid-colour", hex(GRID),
    ...(fixture.seed ? ["--seed", fixture.seed] : []),
    ...(fixture.options ?? []),
    ...fixture.merges.flatMap(([from, to]) => ["--merge", `${hex(from)}=${hex(to)}`]),
    ...fixture.skip.flatMap((colour) => ["--skip", hex(colour)]),
  ];
  for (const format of ["png", "jpeg", "pdf"]) {
    const extra = stencils && format === "png" ? ["--stencils", join(dir, "stencils.zip")] : [];
    const folder = stencils && format === "pdf" ? ["--stencils", join(dir, "stencils")] : [];
    const saved = format === "png" ? ["--save", join(dir, "project.stencilator")] : [];
    execFileSync(cli, [...common, "--chart", join(dir, `chart.${format}`), "--tiles", join(dir, `tiles.${format}`), ...extra, ...folder, ...saved], {
      stdio: ["ignore", "ignore", "inherit"],
    });
  }

  for (const [name, bytes] of Object.entries(browser)) {
    const native = readFileSync(join(dir, name));
    const same = Buffer.compare(Buffer.from(bytes), native) === 0;
    if (!same) failures += 1;
    console.log(`${same ? "same" : "DIFFERENT"}  ${fixture.name.padEnd(28)} ${name.padEnd(48)} ${digest(native)}`);
  }
  chart.free();
  source.free();
  project.free();
}

// Free-form: each case makes a project in the browser build and the same with the
// command line's options.
// Raised connectors as the command line made them before they fitted their room.
const earlier = ["--raised-connectors=1.2", "--beam-thickness", "1", "--fit-to-room=false"];
const badge = join(root, "fixtures/svg/badge.svg");
const FOX = readFileSync(join(root, "fixtures/pixel-art/fox.png"));
const freeform = [
  {
    name: "badge drawing",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    args: [badge],
  },
  {
    name: "badge with flat bridges",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: { freeform: { bridge_width_mm: 1.2 } },
    args: [badge, "--flat-bridges"],
  },
  {
    name: "badge with registration",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: { freeform: { bridge_width_mm: 1.2, registration_clearance_mm: 0.35 } },
    args: [badge, "--flat-bridges", "--registration=0.35"],
  },
  {
    name: "badge with fill plates",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: { freeform: { bridge_width_mm: 1.2, fill_overlap_mm: 1.5, finish: { chamfer_mm: 0.4, overlap_mm: 0.4 } } },
    args: [badge, "--flat-bridges", "--fill-plates=1.5", "--chamfer", "0.4", "--overlap", "0.4"],
  },
  {
    name: "badge with a film clip and everyday names",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: {
      freeform: {
        registration_clearance_mm: 0.3, registration_rim_mm: 10.2,
        registration_extra_height_mm: 1.2, registration_film: "clip", registration_clip_clearance_mm: -0.1,
        finish: { mark_name: true },
      },
    },
    args: [badge, "--registration", "--film", "clip", "--clip-clearance", "-0.1", "--mark-name"],
  },
  {
    name: "badge with film cut on the frame",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: { freeform: { registration_clearance_mm: 0.3, registration_rim_mm: 8, registration_film: "under" } },
    args: [badge, "--registration", "--film", "under"],
  },
  {
    name: "badge with RAL names",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: { freeform: { bridge_width_mm: 1.2, fill_overlap_mm: 1, finish: { match_ral: true, mark_name: true } } },
    args: [badge, "--flat-bridges", "--fill-plates", "--match-ral", "--mark-name"],
  },
  {
    name: "raised O with finishing",
    project: () => engine.Project.text("O"),
    settings: {
      freeform: {
        raised_connectors: { width_mm: 1.2, beam_mm: 1, clearance_mm: 4.2, chamfer_feet: true, normal_roof: true, smooth_joins: true },
        registration_clearance_mm: 0.3,
        finish: { chamfer_mm: 0.4, mark: "ral", match_ral: true },
      },
    },
    args: ["--text", "O", ...earlier, "--connector-roof", "flat", "--connector-clearance", "4.2", "--registration", "--chamfer", "0.4", "--mark", "ral", "--match-ral"],
  },
  {
    name: "text with limited chamfer",
    project: () => {
      const project = engine.Project.text("");
      project.setText("Stencilator", 10, 0);
      return project;
    },
    settings: { freeform: { finish: { chamfer_mm: 0.7 } } },
    args: ["--text", "Stencilator", "--font-size", "10", "--chamfer", "0.7"],
  },
  {
    name: "saved manual support edit",
    project: () => engine.Project.text("O"),
    settings: {
      freeform: {
        raised_connectors: { width_mm: 1.2, beam_mm: 1 },
        support_edits: [{
          paint: "#000000", kind: "raised",
          original: [[20200, 26983], [20200, 33400]],
          ends: [[20220, 26983], [20200, 33400]],
        }],
      },
    },
    fromProject: true,
  },
  {
    name: "raised O with triangular roofs",
    project: () => engine.Project.text("O"),
    settings: { freeform: { raised_connectors: { width_mm: 1.2, beam_mm: 1, roof: "triangular", chamfer_feet: true, normal_roof: true, smooth_joins: true } } },
    args: ["--text", "O", ...earlier, "--connector-roof", "triangular"],
  },
  {
    name: "smooth vertical-thickness triangles",
    project: () => engine.Project.text("O"),
    settings: { freeform: { raised_connectors: { width_mm: 1.2, beam_mm: 1, roof: "triangular", smooth_joins: true } } },
    fromProject: true,
  },
  {
    name: "mixed roofs with a diagonal teardrop",
    project: () => engine.Project.text("O"),
    settings: {
      freeform: {
        raised_connectors: { width_mm: 1.2, beam_mm: 1 },
        support_edits: [{
          paint: "#000000", kind: "raised",
          original: [[20200, 26983], [20200, 33400]],
          ends: [[20220, 26983], [20200, 33400]],
          raised: { width_mm: 1.1, roof: "teardrop" },
        }],
      },
    },
    fromProject: true,
  },
  {
    name: "raised O with normal-thickness teardrop roofs",
    project: () => engine.Project.text("O"),
    settings: { freeform: { raised_connectors: { width_mm: 1.2, beam_mm: 1, roof: "teardrop", chamfer_feet: true, normal_roof: true, smooth_joins: true } } },
    args: ["--text", "O", ...earlier, "--connector-roof", "teardrop"],
  },
  {
    name: "raised O with format-6 stepped feet and roof shoulders",
    project: () => engine.Project.text("O"),
    settings: { freeform: { raised_connectors: { width_mm: 1.2, beam_mm: 1, roof: "teardrop", chamfer_feet: true, normal_roof: true } } },
    args: ["--text", "O", ...earlier, "--connector-roof", "teardrop", "--smooth-joins=false"],
  },
  {
    name: "small islands with raised connectors fitted to their room",
    project: () => {
      const project = engine.Project.text("");
      project.setText("Bag 8", 20, 0);
      return project;
    },
    settings: {
      freeform: {
        raised_connectors: { roof: "triangular", chamfer_feet: true, normal_roof: true, smooth_joins: true, fit_to_room: true },
      },
    },
    args: ["--text", "Bag 8", "--font-size", "20", "--raised-connectors"],
  },
  {
    name: "bed-fitted keyed badge",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: {
      freeform: { size: "bed", registration_clearance_mm: 0.35, margin_mm: 4 },
      stencils: { bed_mm: [81.33, 70.49] },
    },
    args: [badge, "--fit-to-bed", "--bed", "81.33x70.49", "--registration=0.35", "--margin", "4"],
  },
  {
    name: "bed-fitted badge with custom frame dimensions",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: {
      freeform: {
        size: "bed", registration_clearance_mm: 0.35, registration_rim_mm: 7.5,
        registration_extra_height_mm: 0.6, margin_mm: 4,
      },
      stencils: { bed_mm: [81.33, 70.49] },
    },
    fromProject: true,
  },
  {
    name: "badge in reverse coat order",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: {
      freeform: {
        paint_order: ["#ef7d2d", "#1d2f5c"],
        finish: { overlap_mm: 0.3, mark: "number" },
      },
    },
    args: [badge, "--paint-order", "ef7d2d,1d2f5c", "--overlap", "0.3", "--mark", "number"],
  },
  {
    name: "badge, every paint skipped",
    project: () => engine.Project.svg("badge.svg", readFileSync(badge)),
    settings: { stencils: { skipped: ["#1d2f5c", "#ef7d2d"] } },
    args: [badge, "--skip", "1d2f5c", "--skip", "ef7d2d"],
  },
  {
    name: "two lines of text",
    project: () => {
      const project = engine.Project.text("");
      project.setText("PAINT\nCLUB", 20, 0x1d2f5c);
      return project;
    },
    args: ["--text", "PAINT", "--text", "CLUB", "--font-size", "20", "--text-colour", "1d2f5c"],
  },
  {
    name: "text in the stencil font",
    project: () => {
      const project = engine.Project.text("");
      project.setText("ABBA 80", 25, 0);
      project.addBuiltInFont("AllertaStencil-Regular.ttf");
      return project;
    },
    args: ["--text", "ABBA 80", "--font-size", "25", "--font", "Allerta Stencil"],
  },
  {
    name: "fox picture, merged",
    project: () => engine.Project.picture("fox.png", FOX),
    // Labelled once without the merge and once with it, so that the second labelling
    // comes from the cells the first one left.
    before: { mode: "freeform", freeform: { size: { width_mm: 110 }, cell_mm: 0.25 } },
    settings: {
      mode: "freeform",
      freeform: { size: { width_mm: 110 }, cell_mm: 0.25 },
      stencils: { merges: [["#9c3d17", "#e8772e"]], skipped: ["#ffffff"], stencil_canvas_colour: true },
    },
    args: [
      join(root, "fixtures/pixel-art/fox.png"),
      "--width", "110", "--cell", "0.25", "--merge", "9c3d17=e8772e", "--skip", "ffffff", "--stencil-canvas-colour",
    ],
  },
];

for (const [n, fixture] of freeform.entries()) {
  const project = fixture.project();
  if (fixture.before) project.setSettings(JSON.stringify(fixture.before));
  const artwork = new engine.Artwork(project, fonts);
  if (fixture.before) artwork.labels(project).free();
  if (fixture.settings) project.setSettings(JSON.stringify(fixture.settings));
  const labels = artwork.labels(project);
  const plates = labels.plates(project);
  const names = plates.names();
  const frameJson = plates.frameReport(project);
  const frame = frameJson ? JSON.parse(frameJson) : undefined;
  const browser = { "project.stencilator": project.file() };
  if (names.length) {
    Object.assign(browser, {
      "plates.3mf": plates.threeMf(project),
      "plates.zip": plates.zip(project),
      [`plates/${names[0]}`]: plates.stl(0, project),
      [`plates/${names.at(-1)}`]: plates.stl(names.length - 1, project),
    });
  }
  for (const [i, plate] of JSON.parse(plates.report()).entries()) {
    if (plate.fill) browser[`plates/${plate.fill.stencil}`] = plates.stl(i, project, true);
  }
  if (frame) {
    browser[frame.file] = plates.frameStl(project);
    browser[`plates/${frame.file}`] = browser[frame.file];
    const clip = frame.film?.clip;
    if (clip) browser[`plates/${clip.file}`] = plates.clipStl();
  }

  const dir = join(work, `freeform-${n}`);
  mkdirSync(dir);
  const input = join(dir, "input.stencilator");
  if (fixture.fromProject) writeFileSync(input, browser["project.stencilator"]);
  // Its warnings are the report's, compared below; a failure still shows them.
  const args = fixture.fromProject ? [input] : fixture.args;
  const run = (extra) => execFileSync(cli, ["freeform", ...args, ...extra], { stdio: ["ignore", "pipe", "pipe"] });
  const printFiles = names.length ? ["--3mf", join(dir, "plates.3mf"), "--stencils", join(dir, "plates.zip")] : [];
  const frameFile = frame ? ["--frame", join(dir, frame.file)] : [];
  const report = JSON.parse(run([...printFiles, ...frameFile, "--save", join(dir, "project.stencilator"), "--json"]));
  if (names.length) run(["--stencils", join(dir, "plates")]);

  // The same paints and plates, and the same report.
  const palette = [...labels.palette()];
  const counts = [...labels.cellCounts()];
  const paints = report.palette.map((p) => [p.colour, p.cells]);
  const own = counts.map((cells, i) => [`#${hex(palette.slice(3 * i, 3 * i + 3))}`, cells]);
  const reports = isDeepStrictEqual(JSON.parse(plates.report()), report.plates)
    && isDeepStrictEqual(frame, report.frame);
  const opened = engine.Project.open(readFileSync(join(dir, "project.stencilator")));
  browser["project.stencilator, opened and saved"] = opened.file();
  for (const [what, same] of [["paints", JSON.stringify(paints) === JSON.stringify(own)], ["report", reports]]) {
    if (!same) failures += 1;
    console.log(`${same ? "same" : "DIFFERENT"}  ${fixture.name.padEnd(28)} ${what}`);
  }
  for (const [name, bytes] of Object.entries(browser)) {
    const native = readFileSync(join(dir, name.split(",")[0]));
    const same = Buffer.compare(Buffer.from(bytes), native) === 0;
    if (!same) failures += 1;
    console.log(`${same ? "same" : "DIFFERENT"}  ${fixture.name.padEnd(28)} ${name.padEnd(48)} ${digest(native)}`);
  }
  for (const object of [opened, plates, labels, artwork, project]) object.free();
}

rmSync(work, { recursive: true, force: true });
if (failures > 0) {
  console.error(`${failures} file(s) differ between the browser build and the command line`);
  process.exit(1);
}
console.log("browser build and command line agree on every file");
