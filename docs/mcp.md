# Stencilator with an MCP client

Stencilator's MCP server runs on your computer over stdio. Choose an existing
workspace folder for the designs and exports, and keep it in place while the
server runs. Tool paths are relative to that folder. Exports go into existing
folders under new file names. The workspace limits what the tools can open;
it is not an operating-system sandbox. Stencilator processes the artwork
locally. Your MCP client receives reports and the paths to the files it asked
Stencilator to create.

## Set up

Download the matching standalone ZIP or Claude Desktop `.mcpb` from the
[releases page](https://github.com/lukaszliniewicz/stencilator/releases). You
can also build the command with `cargo build --release --locked -p stencilator-cli`
or [build a bundle locally](#build-a-bundle). Use absolute paths for the executable
and workspace when configuring the client. Quote paths that contain spaces.

### Claude Code

```sh
claude mcp add --transport stdio stencilator -- \
    "/absolute/path/to/stencilator" mcp --workspace "/absolute/path/to/workspace"
claude mcp list
```

### Claude Desktop

In **Settings → Desktop app**, select **Manage** next to **Extensions**.
Under **Advanced settings → Extension Developer**, choose **Install
Extension…** and select the `.mcpb` for your operating system and architecture.
Choose an existing workspace folder when asked. To check the connection, open
**Connectors** from the **+** menu by the chat box. See [Claude's installation
guide](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop)
for older Settings layouts.

You can also configure a standalone binary in `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "stencilator": {
      "command": "/absolute/path/to/stencilator",
      "args": ["mcp", "--workspace", "/absolute/path/to/workspace"]
    }
  }
}
```

On Windows the command ends in `stencilator.exe`; double each backslash in JSON
paths.

### OpenCode V2

From the project where you want to use the server:

```sh
opencode mcp add stencilator -- \
    "/absolute/path/to/stencilator" mcp --workspace "/absolute/path/to/workspace"
opencode mcp list
```

This writes a local server under `mcp.servers` in the project configuration.
Use `/mcps` in OpenCode to see the connection. See the [OpenCode MCP
guide](https://opencode.ai/docs/mcp-servers) for other configuration options.

If OpenCode 2.4.2 says `No MCP servers configured` after saving the entry, you
can register and connect it for the running OpenCode service using its
[experimental API](https://opencode.ai/docs/api):

```sh
opencode api put /api/experimental/mcp/stencilator --data '{
  "config": {
    "type": "local",
    "command": ["/absolute/path/to/stencilator", "mcp", "--workspace", "/absolute/path/to/workspace"]
  }
}'
opencode api post /api/experimental/mcp/stencilator/connect
opencode mcp list
```

### Local Codex

```sh
codex mcp add stencilator -- \
    "/absolute/path/to/stencilator" mcp --workspace "/absolute/path/to/workspace"
codex mcp list
```

Use `/mcp` in Codex to check the live connection. In the ChatGPT desktop
app's local Codex experience, you can also use **Settings → MCP servers →
Add server**, select **STDIO**, enter the same command and arguments, then
save and select **Restart**. These clients share the [local Codex
configuration](https://learn.chatgpt.com/docs/extend/mcp). Set
`default_tools_approval_mode = "writes"` under `[mcp_servers.stencilator]`
in `~/.codex/config.toml` if you want Codex to ask before exports.

ChatGPT web uses [MCP-backed plugins](https://developers.openai.com/plugins/deploy/connect-chatgpt)
with an HTTPS endpoint or a Secure MCP Tunnel. The standalone binary and
Claude Desktop bundle are for local clients; they do not install a ChatGPT
web plugin.

## Check, then export

`check_stencil` builds the design without writing files. It reports the dimensions,
palette and printability findings of the CLI's `--json`. The report can flag loose
islands, fragile webs, pieces that only such webs hold, narrow openings and a plate or
frame that doesn't fit the chosen bed. The Tiles report and each Free-form plate and
frame carry `bed_fit` (`"as-drawn"`, `"quarter-turn"` or `"too-large"`) alongside the
`fits_bed` boolean.

By default the result is a summary: for each plate, `islands`, `thin_webs`,
`weakly_held`, `narrow_openings` and the single-bridge or single-support islands are a
count and the three largest spots, and `warnings` has one sentence for each plate and
kind of problem, with its count and the largest spot. The plates drop their `stencil`
file names, which the palette has. Ask for `"detail": "full"` to list every spot, as the
CLI's `--json` and the `.json` export do; those have no bridge lists, which only
`check_stencil` and the tools below give. A particularly long full report is shortened
in the tool result and marked `report_truncated`; the bridges are kept. Use your
client's cancel action to stop an export. Stencilator checks for cancellation between
build stages and before installing the file. The current stage can take time to finish,
and a file whose installation is already underway may still appear. Closing the server's
input lets it finish pending requests for up to five seconds before cancelling the
remaining work.

A plate with a fill plate carries its report under `fill`, with the same fields
and its own `stencil` file name. The fill plate's `overlap_limited` means some
windows kept to their bridge's width so as not to cut material loose. Fill
plates need flat bridges and `fill_overlap_mm`.

For example, these are the arguments to `check_stencil` for a 30 mm-wide ring
of text with flat bridges and a keyed frame:

```json
{
  "design": {
    "source": {"kind": "text", "text": "O"},
    "settings": {
      "freeform": {
        "size": {"width_mm": 30},
        "bridge_width_mm": 1.2,
        "registration_clearance_mm": 0.3
      },
      "stencils": {"bed_mm": [180, 180]}
    }
  }
}
```

Use the same `design` with `export_stencil`, plus a new `"path"`, for example
`"ring.3mf"`. Export once per file:

| Extension | What it contains |
| --- | --- |
| `.stencilator` | Editable project, with its artwork embedded, for the app or CLI |
| `.json` | Full check report, including any locations omitted from the tool result |
| `.zip` | One STL per plate, fill plate or tile stencil, plus the registration frame and film clip if present |
| `.3mf` | Free-form print set with named, coloured plates and any frame and film clip |
| `.pdf`, `.png`, `.jpg`, `.jpeg` | Tile-mode paint chart with grid lines |

For a saved design, use `"source": {"kind": "project", "path": "ring.stencilator"}`.
For a PNG, JPEG, WebP, SVG or `.stencilator` file, use `kind: "file"`. A picture
starts in tile mode and a drawing or text in free-form mode. To make free-form
plates from a picture set `"settings": {"mode": "freeform"}`. To make tiles
follow pixel art use `"settings": {"tiles": {"sizing": "pixels"}}`. An SVG
drawn as pixel art, with filled squares on one grid and no curves, outlines or
text, can use tile mode too: set
`"settings": {"mode": "tiles", "tiles": {"sizing": "pixels"}}` and each square
becomes a tile, or use `"sizing": "bed"` to fit those squares to the bed. For a keyed
frame round tile stencils, add
`"margin": {"registration_clearance_mm": 0.3}` to `tiles`. The
default `"canvas"` sizing resamples the drawing to a grid instead.

For SVG supplied directly, use `kind: "svg"` and put the complete drawing in
`svg`. Use [solid paint colours](svg-paints.md) to keep the intended palette.
Source files and editable projects can be up to 128 MiB, inline SVG up to
1 MiB and typed text up to 16 KiB. Text can specify `font_mm`, `colour` and
`font` (`noto-sans-bold` or `allerta-stencil`).

Settings use the [project file's](projects.md) names and units. Omitted fields
keep their saved values or the default for new artwork. Arrays such as `skipped`
and `paint_order` replace the whole list if supplied. Use `null` to clear an
optional value such as `bridge_width_mm` or `registration_clearance_mm`. To
switch from flat to raised supports, clear the flat width and set
`"raised_connectors": {}` for the trial dimensions: triangular roofs, up to 1.6 mm wide
where there is room. To keep a custom flat width
for later when doing this, set `inactive_bridge_width_mm` to that width.

`design.settings` is an open object in the tool list, to keep the list short;
settings are still checked when the design is built, and an unknown name is an
error. `describe_settings` returns the schema of every setting, or of one
`section` (`colours`, `tiles`, `freeform` or `stencils`).

## Refine the bridges

Free-form plates with flat bridges or raised connectors list their bridges in
the check report as `bridges`, in the order the web app numbers them:

```json
{"id": 3, "ends_mm": [[6.9, 26.25], [20.2, 26.25]], "source": "suggested", "span_mm": 0.0,
 "gap_mm": 10.1, "foot_flares_mm": [0.8, 0.8]}
```

Plates are numbered from 1 by their paint, as "Plate N" in the web app, and so
are bridges (`id`). Positions are millimetres from the plate's bottom-left
corner with y up, and the plate includes its margin, so a position on the
artwork is the artwork's position plus the margin. `ends_mm` are the two outside
ends of a bridge, to the micrometre. `source` is `suggested` (placed
automatically), `added` (a saved addition) or `edited` (a suggestion that was
moved or given its own dimensions). `span_mm` is the length of beam with nothing
under it: the gap a flat bridge crosses, less what a long flat raised beam
rises, and 0 under a triangular or teardrop roof, which slopes up from both
feet. Zero is not a guarantee of strength or spray coverage. For placed raised
bridges, `gap_mm` measures between the pillars and `foot_flares_mm` lists the
extra landing at each end, in the same order as `ends_mm`; 0 means plain.
A saved edit that no longer fits has an `issue` code instead of a
`span_mm`. A bridge with its own dimensions has `raised` with the ones it uses:
set by an edit, made narrower for want of room, or widened because it is all that
holds an island and no edit sets its width. Two
suggestions in line that meet on a small island share one pillar there, and so
hold it from both sides. Either can be resized, or turned up to 60 degrees by moving
its far end, and they go on sharing the pillar. A design from a project saved before
format 10 keeps the original placement; set `"freeform": {"spread_supports": true}`
to spread it.

`thin_webs` lists plate material narrower than `min_web_mm` for longer than that, and
`weakly_held` the pieces that would come off if everything narrower than the limit
broke, however short it is. A bridge from such a piece to firm plate holds it.
The spots in a report (islands, thin webs, weakly held pieces, narrow openings)
are in the same frame: `x_mm` and `y_mm` are the bottom-left corner of the spot's
box, and the `warnings` name its centre.

By default `preview_plate` returns a top view of one plate, then a line of JSON with the
plate's size, the picture's scale (`px_per_mm`) and the same bridge list. The PNG has a
10 mm grid labelled along the left and bottom edges, with 0 at the corner the positions
are measured from. It marks the islands (orange), thin webs (red), weakly held pieces
(magenta) and narrow openings (blue) of the report, and the bridges (blue, with their
numbers in white circles); a saved edit that could not be placed is a dashed amber line.
`size_px` (256 to 1600, default 800) is the longest side of the picture and `show` picks
what to mark.

Pass `"fill": true` to picture the plate's fill plate instead, with its own
windows and problems marked. It is solid except where the plate's flat bridges
cover the opening. A fill plate has no bridges, so `bridge` cannot be used with
it.

Set `"view": "3d"` for an angled PNG of the same mesh used for STL and 3MF,
without writing a file or needing a 3D app. Raised bridges are highlighted in blue.
Use `azimuth_deg` (−180 to 180, default −15; zero looks from the plate's bottom
edge) and `elevation_deg` (10 to 85, default 38) to change the angle. To inspect
a foot or roof, pass `"bridge": 3` to zoom in on that placed bridge. The JSON gives
the full plate's `mesh_height_mm` and bridge positions in millimetres on the
plate, not on the picture.
Use the top view for the grid and problem markers; omit `show` in 3D.

`edit_bridges` changes the bridges of one plate, with the web app's rules, and
returns the report of the edited design. Each change is one of:

```json
{"remove": 3}
{"move": 1, "ends_mm": [[8.5, 26.25], [18.6, 26.25]]}
{"add": {"ends_mm": [[8.7, 28.0], [18.4, 28.0]]}}
{"resize": 2, "beam_mm": 1.5, "roof": "triangular"}
{"restore": true}
```

Ids are the numbers in the design as you gave it, and each bridge can be changed
once in a request; the numbers of the edited design come back in the report.
`resize` is for raised connectors and takes any of `width_mm`, `clearance_mm`,
`beam_mm` and `roof`. `restore` drops every saved edit for the plate's paint and
kind of support. A bridge needs both feet on solid plate and an opening to cross. It
may cross several, and may join two parts of the same piece to stiffen it. A flat
bridge holds any island it runs through; a raised one passes over it. Two bridges may
stand on one pillar where one carries on from the other. Otherwise a bridge that
touches another placed by hand is refused, and a suggestion that it touches gives way.
Changes are made in order, and each placement is checked on the
plate as the earlier changes leave it. If one cannot be made, none is: the
result says which one (`"ok": false`), with an `issue` code (`landings`, `span`,
`conflict`, `clearance` or `suggestion`) and the sentence the app shows, and
nothing is written. With `"path"` set to a new `.stencilator` file the edited
design is saved there when every change succeeded; open it with
`"source": {"kind": "project", "path": "..."}` to continue. Without a path
nothing is saved. With `"preview": true` the result is the same JSON as text,
followed by a picture of the edited plate.

### Place bridges for the print and the spray

- Start with the suggestions. Look for broad, solid landings away from tips,
  thin webs and unrelated cutouts. Move a foot back from an opening when that
  leaves more room for the landing or a clearer path for the spray. Leave a
  margin around the full foot where the art allows; a flare that only just fits
  is not necessarily a good landing. Check `foot_flares_mm`, `gap_mm` and the
  clearance afterwards. Prefer a short crossing that still has good landings.
- Spread attachments around a large island instead of clustering them at its
  narrowest gap. Aim for two independent routes to the rim where the artwork
  allows. Use a third only when it helps stability enough to justify another
  obstruction. Recheck loose and single-support islands after moving, adding or
  removing a bridge.
- A raised bridge leaves the work face open, but its roof can still cast a spray
  shadow. Use the 3D view from more than one angle when useful. Wider feet or
  thicker roofs are not always better: check neighbouring details, the available
  spray angle and your printer's tolerances. Propose a test print and spray on
  scrap; a successful preview or a clean report does not prove either will work.
- Use `edit_bridges` without `path` to trial placements, then repeat the chosen
  edits to save a new project. With a saved design, try a new geometry setting
  such as `freeform.raised_connectors.smooth_joins` as a patch first. Reopen a
  saved copy and recheck it before exporting; leave the original intact.

A refinement loop looks like this: `check_stencil` for the plates and bridges,
`preview_plate` to see one, `edit_bridges` with a `path` to move or remove a
bridge or add one where a gap looks weak, `preview_plate` or `edit_bridges` with
`preview` to look again, and `export_stencil` to the format you print from.

## Build a bundle

The [package workflow](https://github.com/lukaszliniewicz/stencilator/blob/main/.github/workflows/package.yml)
builds and tests on Linux x86-64, macOS Apple Silicon and Windows x86-64. It
runs on pull requests that affect the packages and can also be run manually.
It runs both extracted executables before uploading the standalone ZIP,
Claude Desktop `.mcpb` bundle and SHA-256 checksums as build artefacts.
Both archives include the bundled font licences and a third-party licence report.

To package a locally built Linux binary, run this from the repository root
with Python 3.11 or later and `cargo-about` 0.9.3:

```sh
cargo build --release --locked -p stencilator-cli
cargo about generate --locked --fail --manifest-path crates/stencilator-cli/Cargo.toml \
    --config tools/package-licenses.toml -o target/third-party-licenses.txt tools/package-licenses.hbs
python3 tools/package_release.py --target x86_64-unknown-linux-gnu \
    --binary target/release/stencilator --notices target/third-party-licenses.txt \
    --output target/packages
```
