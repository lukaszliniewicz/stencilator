# Stencilator

Turn a drawing, a photo or a few words into painting stencils you can
3D-print. You get a stencil for each paint you choose. Lay the first one on
your work, paint through the holes, then swap it for the next colour.

[Open Stencilator in your browser](https://stencilator.liniewicz.eu) or
[download the command-line tool or Claude Desktop bundle](https://github.com/lukaszliniewicz/stencilator/releases).
There’s nothing to install to use the web app, and it never uploads your artwork.

## Make your first stencil

1. **Start a project.** Pick **Pixel art** for one tile per pixel or
   **Tile grid** to fit a grid of squares within a canvas. Try the fox or
   open a PNG, JPEG, WebP or an SVG drawn as pixel art. Pick **Free-form** for
   openings that follow the artwork, then try the badge, open an SVG or
   picture, or choose **Type text**.
2. **Set the size and pick your paints.** For pixel art, **Fit to bed** keeps
   the original grid and adjusts the tile size to fit it, grid lines included.
   Pixel art that was enlarged, even at an odd size, as a JPEG or with a crop
   or thin border, keeps the grid it was drawn on.
   Choose **Per pixel** to set the tile size yourself or **Resample** to fit a
   new grid to a canvas. In Free-form, set the artwork size or fit it to the
   bed, leaving room for the margins and keyed frame. Untick paints that need
   no stencil, such as the colour of the surface itself. An off-white
   background within a few levels of the canvas colour counts as the canvas.
3. **Check the print bed.** Use **Change bed…** to pick a printer profile or
   enter the usable width and depth from your slicer. Check which parts need
   a quarter-turn. Use the view widget in the canvas to switch between **3D** and
   **Top** and inspect the plate.
   Free-form plates also mark loose and weakly held pieces, thin webs and narrow
   openings.
4. **Open Export.** Tiles gives you a chart and an STL for each paint. Print
   the PDF chart at actual size (100%). Free-form gives you a 3MF with the
   whole set or separate STLs. Check each plate at actual size in your
   slicer and lay it flat on the bed.

Projects save in your current browser. To come back to an unchanged fox or
badge sample, select **Keep project** before leaving it. Use **Download project**
in **Projects** or **Export** for a `.stencilator` file you can open in the
app, on the command line or through MCP. To back up projects, printer profiles
and preferences, choose **Back up or restore…** in **Projects**. Keep
every numbered file and check the list of excluded items. Download excluded
projects individually, including any over 32 MiB.

### Keep the middle of an O in place

The centre of an O is an *island*: there's nothing to hold that part of the
stencil once you lift it off the print bed. Under **Bridges**, try
**Flat** for bars that sit against the work and leave unpainted lines, or
**Raised** for beams that give spray room to reach underneath. In **Top** or
**3D** view you can move, add or remove bridges: point at one and drag either end,
or click it for its editor. The suggestions hold each island
from two sides where they can: a second bridge from another side, one to a
neighbouring island, or, on an island too small for two feet, one beam on a
single pillar reaching across to both sides.

Each raised bridge fits the room it has: 1.6 mm wide where it can be, and down to
1.2 mm between tight openings. Its feet stand up to 1.5 mm back from the opening, so
spray reaches the edge under the beam, and spread out where they meet the plate to
hold better. A bridge that is all that holds an island is made wider still where it
fits, unless you set its width. Raised bridges have a triangular roof, which prints
without a flat span over the opening; a teardrop or a lower flat beam is there too.

You can place a bridge anywhere that both its feet rest on solid plate and it crosses
an opening: over several openings at once, or between two parts of the same piece, to
stiffen a long tongue or a corner where two openings meet. For lettering, you can also try the built-in **Allerta Stencil** font,
which has bridges drawn into the letters.

### Line up the colours

Choose **Add keyed frame** from the plus button on the print bed, or enable it
under **Plate & registration**, or under **Stencils** for tiles, where it comes with a
solid margin round the grid. The key seats each plate the same way round.
Adjust the rim width or its height above the plate there. With **Fit to bed**,
a wider rim makes the artwork smaller to keep the frame inside the bed. Keep
the frame still on the work and seat each plate against the same corner. The
frame comes with the plates in the 3MF or STL ZIP.

A tile stencil's margin also carries its number, or a RAL code, and is worth having
without a frame: it is easier to hold and tape down.

To protect the work around the frame, choose how to use **Masking film**
(`--film` on the command line). Film or foil both do.

- **Under frame** cuts one groove into the rim. Lay the film on the frame, cut it
  along the groove and lift out the middle. Put the film on the work, then the
  frame on top, which holds the film's edge down.
- **Clipped on top** cuts two grooves and adds a clip to print. Lay the film over
  the work and the frame, press it into the outer groove with the clip, then run a
  knife round the inner groove and lift out the middle. The clip prints flat and
  turns over to go on; the corners are left open, so a fingernail lifts it off.

The clip's fit depends on your printer. If it is loose or won't go in, change
**Clip clearance per side** (`--clip-clearance`) and print only the clip again.
Film needs a wider rim than usual (at least 6.7 mm under the frame, 10.2 mm for
the clip), and the clip a frame at least 2.4 mm high. Choosing it makes the room.

Coats go on lightest first, so each darker coat covers the edges of the
lighter ones; change the order in the paint list and check **Spray preview**
for the shapes the coats will cover, including gaps from flat bridges. This
preview uses the openings against the work; it doesn't simulate spray angle or
bleed. To cover those lines, tick **Add a fill plate for the gaps** under
**Bridges** (`--fill-plates` on the command line). Each plate with flat bridges
then gets a fill plate, solid except for windows over the strips its bridges
cross, to spray straight after it. Each plate's margin carries its coat number,
large, then `P` and its plate number; a fill plate's adds `F`. Under **Detail &
finishing**, you can widen the spray side of the openings, overlap neighbouring
coats so lighter paint tucks under darker, add an approximate RAL paint code to
the mark, or change the mark. **Add the colour’s name** (`--mark-name`) cuts
the name after the numbers: the RAL name when the mark is the RAL code or
paints are matched to RAL, otherwise an everyday one such as `NAVY`. A name too
long for the margin is left off, and the plate's check says so.

The raised connector dimensions, frame clearance and film clip's fit are starting points.
Print and spray a small sample to check strength, fit and coverage before
making a full set.

## Use the command line

Extract the standalone ZIP for Linux x86-64 (glibc 2.35 or newer), macOS
Apple Silicon or Windows x86-64. Run these commands from the extracted
folder. In Windows PowerShell, use `.\stencilator.exe` in place of `./stencilator`.

Make an 80 mm-wide stencil from text, with flat bridges to hold the centres:

```sh
./stencilator freeform --text "HELLO" --width 80 --flat-bridges --fill-plates --3mf hello.3mf --save hello.stencilator
```

Make a chart with up to six paints and a ZIP of stencils from your own picture:

```sh
./stencilator tiles picture.png --canvas 180x180 --tile 5 --line 0.8 --colours 6 --chart chart.pdf --stencils stencils.zip
```

All sizes are in millimetres. Use `--pixels` instead of `--canvas` for
one tile per pixel, or `--fit-to-bed --bed 220x220` without `--tile` to
fit the original grid to a bed. An SVG drawn as pixel art works too, with
one tile per square under `--pixels` or `--fit-to-bed`; see
[pixel art in SVG](docs/svg-paints.md#pixel-art). Without any of the three,
artwork is sized as the web app sizes it: pixel art gets a tile per pixel,
fitted to the bed, and a photo fills the canvas. Use `--merge` to combine
paints and `--skip` to leave one out. Give `--stencils` a folder name to get
individual STL files. Add `--registration` for a keyed frame, or `--margin 10` for just
a numbered margin round each grid.

Make a set with a keyed frame from an SVG drawing:

```sh
./stencilator freeform drawing.svg --registration --3mf drawing.3mf
```

Use one solid colour per intended paint in your SVG. See
[how to mark the paints](docs/svg-paints.md) for examples.

Leave out the output options (`--3mf`, `--stencils`, `--chart`, `--save`)
to check a design without writing files. Add `--json` for a report another
program can read. Run `./stencilator tiles --help` or
`./stencilator freeform --help` for all the options.

## With an AI assistant

With Claude Desktop, install the `.mcpb` for your system and choose a folder
for your artwork and exports. Other local MCP clients can run
`stencilator mcp --workspace /path/to/artwork`. Ask your assistant to check a
design, look at a plate and adjust its bridges, make print files or save an
editable project you can open in the app.
The [setup guide](docs/mcp.md) has commands for Claude Code, Codex and OpenCode.

## Development

Build the command from a source checkout with Rust 1.88 or newer:

```sh
cargo build --release --locked -p stencilator-cli
```

The executable is in `target/release/`. The command line, MCP server and
browser app share the Rust engine in `crates/stencilator-core`. `make check`
runs the Rust tests, lints and dependency checks. It needs the
`wasm32-unknown-unknown` Rust target, `cargo-deny` and `cargo-machete`.
`make parity` compares the files written by the native and browser builds.

For the Svelte app, install Node 24, pnpm 11.9.0, `wasm-bindgen-cli` 0.2.130
and binaryen. Run `make wasm`, then `pnpm install` and `pnpm dev` in `app/`.
Run `pnpm check` and `pnpm e2e` there before opening a PR. The first browser
test run needs `pnpm exec playwright install chromium`.

See the [project file guide](docs/projects.md) for the saved JSON format.

## Licence

MIT; see [LICENSE](LICENSE). This software is based in part on the work of the
Independent JPEG Group, through the `jpeg-encoder` crate that writes JPEG charts. The
built-in fonts are under the SIL Open Font License 1.1; see [fonts/](fonts/README.md).
