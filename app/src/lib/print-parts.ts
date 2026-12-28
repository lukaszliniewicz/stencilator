import type { BedFit, FrameReport, PlateReport } from '../engine/client';
import { fillPartId, type PartId } from './part-id';
import { text } from './text';
import type { Workbench } from './workbench.svelte';

export interface PrintPart {
  id: PartId;
  name: string;
  width: number;
  depth: number;
  height: number;
  fit: BedFit;
  plate?: PlateReport;
}

/** Null means there are printable parts, but the bed dimensions cannot be checked. */
export function printParts(bench: Workbench, includeStale = false): PrintPart[] | null {
  if (!includeStale && (!bench.current || !bench.valid)) return [];
  if (bench.isFreeform) {
    const build = bench.freeform;
    if (!build) return [];
    const parts = build.plates.flatMap((plate): PrintPart[] => {
      const part = {
        id: plate.paint,
        name: text.freeform.coatFor(plate.coat, plate.paint, plate.colour),
        width: plate.width_mm,
        depth: plate.height_mm,
        height: plate.height_with_supports_mm ?? build.thicknessMm,
        fit: plate.bed_fit,
        plate
      };
      const fill = plate.fill;
      if (!fill) return [part];
      return [
        part,
        {
          id: fillPartId(plate.paint),
          name: text.freeform.fillFor(fill.coat, fill.paint, fill.colour),
          width: fill.width_mm,
          depth: fill.height_mm,
          height: build.thicknessMm,
          fit: fill.bed_fit,
          plate: fill
        }
      ];
    });
    return [...parts, ...frameParts(build.frame, build.thicknessMm)];
  }

  const chart = bench.chart;
  if (!chart || !bench.stencilsPossible || !bench.stencilCount) return [];
  const { margin } = chart;
  const thickness = bench.settings.thicknessMm;
  // Without a usable bed the chart has no fit, whatever its margin's says.
  if (!chart.bedFit) return null;
  const fit = margin ? margin.bed_fit : chart.bedFit;
  const stencils = bench.colours.flatMap((colour, index) =>
    bench.unstencilled.includes(colour)
      ? []
      : [
          {
            id: index,
            name: text.bed.tilePart(index, colour),
            width: margin?.width_mm ?? chart.widthMm,
            depth: margin?.height_mm ?? chart.heightMm,
            height: thickness,
            fit
          }
        ]
  );
  return [...stencils, ...frameParts(margin?.frame, thickness)];
}

/** The frame and its film clip, which one print of each serves the whole set. */
function frameParts(frame: FrameReport | undefined, thickness: number): PrintPart[] {
  if (!frame) return [];
  const part = { width: frame.width_mm, depth: frame.height_mm, fit: frame.bed_fit };
  const clip = frame.film?.clip;
  return [
    {
      ...part,
      id: 'frame',
      name: text.registration.heading,
      height: frame.thickness_mm ?? thickness
    },
    ...(clip
      ? [{ ...part, id: 'clip' as const, name: text.registration.clip, height: clip.thickness_mm }]
      : [])
  ];
}

/** Top projection of the very mesh that the slicer receives, including the frame key and supports. */
export function footprint(bytes: Uint8Array): { path: string; x: number; y: number } {
  const mesh = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const count = mesh.getUint32(80, true);
  if (!count || 84 + count * 50 !== bytes.byteLength) throw new Error(text.bed.unavailable);
  const triangles: string[] = [];
  let left = Infinity;
  let top = -Infinity;
  for (let offset = 84; offset < bytes.byteLength; offset += 50) {
    const ax = mesh.getFloat32(offset + 12, true);
    const ay = mesh.getFloat32(offset + 16, true);
    const bx = mesh.getFloat32(offset + 24, true);
    const by = mesh.getFloat32(offset + 28, true);
    const cx = mesh.getFloat32(offset + 36, true);
    const cy = mesh.getFloat32(offset + 40, true);
    left = Math.min(left, ax, bx, cx);
    top = Math.max(top, ay, by, cy);
    // Mesh faces visible from above all have the same winding, so overlapping projections fill.
    if ((bx - ax) * (cy - ay) > (by - ay) * (cx - ax)) {
      triangles.push(
        `M${ax.toFixed(4)} ${(-ay).toFixed(4)}L${bx.toFixed(4)} ${(-by).toFixed(4)} ${cx.toFixed(4)} ${(-cy).toFixed(4)}Z`
      );
    }
  }
  if (!triangles.length) throw new Error(text.bed.unavailable);
  return { path: triangles.join(''), x: -left, y: top };
}
