# Marking paint layers in SVG

Give each paint a distinct solid, opaque colour. Use the hex code as the
paint's identifier in the drawing, project and print report. For example:

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="70mm" height="45mm" viewBox="0 0 70 45">
  <g id="paint-1d2f5c" fill="#1d2f5c">
    <title>Navy</title>
    <path d="M5 40 L30 12 L58 40 Z"/>
  </g>
  <g id="paint-ef7d2d" fill="#ef7d2d">
    <title>Orange</title>
    <circle cx="52" cy="12" r="8"/>
  </g>
</svg>
```

Group IDs and titles help you label the layers in your drawing program. The
visible SVG fills and strokes determine the paints, so two groups with the
same hex code share a plate. An element hidden behind another contributes no
visible area there. The SVG stack decides what is visible; the project's
**Spray order** sets the sequence for applying the coats, lightest first
unless you change it.

- Set the SVG's width and height in `mm` for its default physical size.
- Leave unpainted areas transparent. They take the project's canvas colour,
  which by default has no stencil. A fill within 8 levels of the canvas colour
  in every channel, such as `#fdfdfe` on white, counts as the canvas too.
- Use Colour mode and a paint limit at least as high as the number of paints
  including the canvas where it shows. Gradients, opacity, masks and embedded
  pictures can mix colours, so Stencilator reduces them to a palette.
- Keep strokes and small details wide enough for tracing and printing. Check
  the plates for narrow openings and unsupported islands before export.
- Convert text to paths if it needs an exact typeface. Stencilator uses its
  bundled fonts and any fonts you supply in the project. External image links
  are ignored; embed images you need.

In the command line or MCP, `#ef7d2d` identifies the orange paint regardless of
the SVG title. RAL Classic matches are approximate suggestions; the source
paint code still identifies the plate.

## Pixel art

An SVG made only of filled squares on one grid can also use tile mode. Choose
**Pixel art** when you start the project or switch an open drawing to
**Tiles**: **Fit to bed** and **Per pixel** give one tile per square, while
**Resample** fits the drawing to a grid of your choosing, as it does a
picture. On the command line, pass the SVG to `stencilator tiles` with
`--pixels` or `--fit-to-bed` for one tile per square; `--canvas` resamples.
A drawing qualifies when:

- every shape is a `<rect>` or a path with only horizontal and vertical edges,
  filled with one solid, opaque colour;
- all of the edges lie on one square grid. The squares can be any size and
  start anywhere, and runs of squares can be one shape;
- it has no outlines (strokes), curves, slanted edges, text, gradients,
  transparency or embedded pictures. Clipping is allowed.

The grid covers the whole of the SVG's canvas, so a square with no shape in it
still becomes a tile, left transparent and given the canvas colour. To drop
empty rows or columns at the edges, crop the canvas with `width`, `height` or
`viewBox`. A square whose centre lies outside the canvas is left out. When a drawing doesn't qualify,
Stencilator says why, and free-form mode still makes plates from it.
