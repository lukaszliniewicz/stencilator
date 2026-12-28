# Stencilator project files

A `.stencilator` file is UTF-8 JSON. It carries the artwork, settings of both
modes and paint choices, so it can be reopened in the browser, command line
or MCP. Choose **Download project** in the app or use `--save` on the command
line. If you download an unchanged import, the app can keep the original file.
Any settings it omits use the engine's defaults, except those added after the
format it states: one older than format 9 opens darkest coat first and
unmarked, and one older than format 10 keeps the original support placement and
4 mm raised clearance, as the table and the sections below describe.

`stencils.bed_mm` holds the usable bed width and depth applied to the project.
The browser's printer profiles, project list and app preferences are kept
separately. Use **Back up or restore…** for a copy of the workspace.
If it needs more than one backup file, download all the numbered files and
import them one at a time, in any order. Select **Also restore app preferences**
in a restore preview to recover the saved theme, defaults and included default
printer profile. Leave it unchecked to keep this browser’s preferences.
Unusable saved defaults are adjusted for new projects. An unchanged record
already restored from a backup is skipped. Separate projects and printer
profiles are kept even if their contents match.

The dialog lists any projects larger than 32 MiB and records whose restored
form would not fit into a backup file, including projects linked to an excluded
printer profile. The rest of the workspace can still be downloaded. Open each
listed project and choose **Download project** to keep a separate copy. Note the
settings for any excluded printer profile. If your default printer is excluded,
recreate its profile from your notes after restoring all the files, then set it
as the default in **Printer profiles**.

A minimal project that makes plain plates from typed text, with the current defaults:

```json
{
  "stencilator": 10,
  "source": {
    "kind": "text",
    "text": "Hello",
    "font_mm": 30,
    "colour": "#1d2f5c"
  }
}
```

`stencilator` and `source` are required. `source.kind` is `text`, `picture` or
`svg`. An image or drawing has a `name` and base64 `data` containing the source
bytes. A font in `fonts` has a `name` and, unless it is one of the bundled fonts,
base64 `data`. Installed system fonts do not affect the result.

`mode` is `tiles` or `freeform`. Omit it for a new file to use tiles for a
picture and free-form for a drawing or text. `colours`, `tiles`, `freeform`
and `stencils` carry the settings; omitted fields use the defaults. For
example, `freeform.size` can be `"natural"`, `{"width_mm": 100}`,
`{"height_mm": 100}`, `{"within_mm": [100, 80]}` or `"bed"`. Bed sizing leaves
room for the margins and, if enabled, the entire registration frame.
`tiles.sizing: "bed"` preserves the artwork’s pixel grid and sizes the tiles to
fit the printer bed, including the outer lines and any margin and frame.

`tiles.margin` puts a solid margin round each stencil's grid. Its `width_mm` is 10
when omitted (2–100 mm). Its `mark` debosses the margin with the stencil's `number`
(the default) or nearest `ral` code, and `none` leaves it plain; `mark_name` adds the
colour's name. It takes the same `registration_…` settings as `freeform`, below, for a keyed frame and
film. Without `margin`, tile stencils are plain grids.

`freeform.registration_clearance_mm` enables a keyed frame. Optional
`registration_rim_mm` sets its border width (4–20 mm; 5 mm by default), and
`registration_extra_height_mm` raises the rim above the plate (0–3 mm; 0 mm when
absent). These dimensions can be retained when the frame is off; they only
affect sizing and exports when clearance is set. With `"bed"` sizing, a wider
rim leaves less room for artwork. The rim does not rescale artwork set to its
own or a fixed size. `registration_film` helps with film that covers the surrounding
work. `"under"` cuts one groove round the rim, to cut film along before it goes
under the frame; it needs a rim at least 6.7 mm wide, and 8 mm holds more film
down. `"clip"` cuts two and adds a clip as large as the frame: the clip's tongue
presses film laid over the frame into the outer groove, and the inner one guides
the knife that trims it. That needs a rim at least 10.2 mm wide and a frame at
least 2.4 mm high, counting the plate thickness and the extra height (1.2 mm for
`"under"`). `registration_clip_clearance_mm` is the gap from the tongue to each
wall of its groove (−0.2 to 0.3 mm, default −0.05). Below 0 the tongue is wider
than its groove. It changes only the clip. Like the other dimensions, both can be
kept while the frame is off.

Paint lists use hex colours such as `"#1d2f5c"`. `stencils.merges` contains
ordered `[from, to]` pairs and `stencils.skipped` lists paints with no plate.
`freeform.paint_order` puts the listed paints first; the rest follow
`freeform.coat_order`, `"lightest"` (the default) or `"darkest"`. A project saved
before format 9 that leaves `coat_order` out keeps darkest first, as it was made,
and one that leaves out `finish.mark` keeps a plain margin. `finish.mark` is
`"coat"` (the default: the coat number large, then `P` and the plate number, then
the RAL code when `match_ral` is on, as room allows), `"number"`, `"ral"` or
`"none"`. `finish.mark_name` adds the colour's name at the end of the mark when
there is room: the RAL name when `match_ral` is on or the mark is `"ral"`,
otherwise an everyday name. `freeform.spread_supports`, on unless set to `false`, spreads the
suggested supports round each island and sets raised feet back from the openings.
A project saved before format 10 that leaves it out keeps the original placement,
so its plates and the support edits saved with it stay as they were. Manual support edits are
stored in `freeform.support_edits`: each names a `paint`, a `kind` (`"flat"` or
`"raised"`) and the `original` and/or new `ends` of a support. Each pair of ends
is `[[x1, y1], [x2, y2]]` in integer micrometres from the plate's bottom-left
corner, y up. The check report uses millimetres.

`freeform.fill_overlap_mm` adds a fill plate after each plate that has flat
bridges. The fill plate is solid except for windows over the strips its bridges
cover, so spraying the plate and then its fill plate leaves no unpainted lines.
Each window reaches this far beyond its bridge, between 0.1 and 3 mm. Omit the
field for no fill plates. It is kept while bridges are raised or off, and applies
again when they are flat.

For raised connectors, `freeform.raised_connectors.roof` accepts `"flat"`,
`"triangular"` or `"teardrop"`. A file that omits it has flat beams, while the app,
CLI and MCP give new raised connectors triangular roofs. The sloped roofs rise from
the top of the feet at the specified clearance and close at a peak. Set
`freeform.raised_connectors.normal_roof` to `true` to measure `beam_mm` across
the slope rather than vertically, and `chamfer_feet` to `true` to widen each
foot where there is room, away from the opening. Both flags default to
`false` in saved JSON, preserving the geometry of files that omit them.
The app, CLI and MCP enable both for newly added raised connector settings.
`smooth_joins` makes fitted foot bevels continuous rather than stepped, and
carries the sloped roof all the way to the outside of each pillar without a flat
ledge. New raised connectors enable it; older projects keep their saved joins
until you opt in. In the CLI, pass `--smooth-joins` to opt in or
`--smooth-joins=false` to switch back. A foot that lacks room for the full bevel
keeps its plain square base.

`fit_to_room` fits each connector to its surroundings. It makes a connector up to
`width_mm` wide where there is room, and down to 1.2 mm where there isn't. Its feet
stand up to 1.5 mm back from the opening and flare by up to 0.8 mm, and two sloped
roofs can share one pillar on a small island. Without it every connector is
`width_mm` wide, stands up to 1 mm back and flares by 0.4 mm. The app, CLI and MCP
turn it on for new raised connectors; a file that omits it keeps its bridges. In
the CLI, pass `--fit-to-room` to opt in.

`clearance_mm` defaults to 5, `width_mm` to 1.6 and `beam_mm` to 1.4. Older projects
that leave them out keep what they were made with: 4 mm of clearance before format
10, and connectors 1.2 mm wide and 1 mm thick before format 13.

A placed raised support edit can also include a `raised` object with any of
`width_mm`, `clearance_mm`, `beam_mm` and `roof`. Omitted values follow the
project's raised connector settings, and a support whose `width_mm` is left out
may be widened when it is all that holds an island, or narrowed by `fit_to_room`. The CLI sets the project roof with
`--connector-roof`.

| Format | When it is needed                                                                               |
| ------ | ----------------------------------------------------------------------------------------------- |
| 1      | Plain plates and tiles                                                                          |
| 2      | Flat bridges                                                                                    |
| 3      | A registration frame, with or without flat bridges                                              |
| 4      | Raised connectors, manual supports, saved inactive support dimensions, paint order or finishing |
| 5      | Triangular or teardrop roofs, or dimensions set for individual raised connectors                |
| 6      | Fit-to-bed sizing, chamfered connector feet or thickness measured across the roof slope          |
| 7      | Continuous foot bevels and flush sloped-roof shoulders                                             |
| 8      | Custom registration frame rim width or height                                                   |
| 9      | Lightest-first coats or coat marks, the defaults for new projects                               |
| 10     | Spread supports, the default for new projects                                                   |
| 11     | Fill plates                                                                                     |
| 12     | Film round the registration frame, or colour names in marks                                     |
| 13     | Raised connectors fitted to their room, the default for new ones                                |
| 14     | A margin round tile stencils, with or without a frame                                           |

Storing these settings for the inactive mode still counts towards the format.
Stencilator saves the earliest format that represents the whole project.
`written_by` is informational. The CLI can recognise a project with a different
file extension; use `.stencilator` to open it in the browser.
