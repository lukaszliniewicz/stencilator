/**
 * Where a bridge's feet land, and a quick look at whether they rest on the plate, for
 * feedback while an end is dragged. The engine's check still decides.
 */
import type { Ends, Point } from '../engine/client';

/** Four corners, in millimetres from the plate's bottom-left. */
export type Foot = [Point, Point, Point, Point];

/** A larger hit area for the lone end, without changing its visible size. */
export const LONE_END_RADIUS_PX = 22;
/** How near the pointer has to be to an end of a built bridge to drag it. */
export const GRIP_RADIUS_PX = 10;
/** The most of a bridge's length that each grip takes, which leaves its middle to click. */
export const GRIP_SHARE = 0.3;
/** A press can drift by up to five screen pixels and still count as a tap. */
export const withinDragSlop = (event: MouseEvent, [x, y]: Point): boolean =>
  Math.hypot(event.clientX - x, event.clientY - y) <= 5;

/** The engine's landing: square for raised bridges, half as deep for flat ones. */
export const landingDepth = (widthMm: number, raised: boolean): number =>
  raised ? widthMm : widthMm / 2;

export const toMm = ([x, y]: Point): Point => [x / 1000, y / 1000];
export const toUm = ([x, y]: Point): Point => [Math.round(x * 1000), Math.round(y * 1000)];

/** The landing at each end, reaching inwards along the bridge. */
export function feet(
  ends: Ends,
  widthMm: number,
  depthMm: number,
  flares?: readonly [number, number]
): [Foot, Foot] | undefined {
  const [a, b] = [toMm(ends[0]), toMm(ends[1])];
  const length = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (!(widthMm > 0 && depthMm > 0 && length > 0)) return;
  const ux = (b[0] - a[0]) / length;
  const uy = (b[1] - a[1]) / length;
  const foot = ([px, py]: Point, inward: 1 | -1, flare = 0): Foot => {
    const nx = -uy * (widthMm / 2 + flare);
    const ny = ux * (widthMm / 2 + flare);
    const ax = ux * inward * (depthMm + flare);
    const ay = uy * inward * (depthMm + flare);
    px -= ux * inward * flare;
    py -= uy * inward * flare;
    return [
      [px + nx, py + ny],
      [px - nx, py - ny],
      [px - nx + ax, py - ny + ay],
      [px + nx + ax, py + ny + ay]
    ];
  };
  return [foot(a, 1, flares?.[0]), foot(b, -1, flares?.[1])];
}

/** Tests points against the material a bridge's feet can rest on, as the engine drew it. */
export class Material {
  readonly #path: Path2D;
  readonly #context: CanvasRenderingContext2D | null;
  readonly #heightMm: number;

  /**
   * `outline` is an SVG path from the plate's drawing, in millimetres from the top-left:
   * its `landing` where it has one, or else the plate itself.
   */
  constructor(outline: string, heightMm: number) {
    this.#path = new Path2D(outline);
    this.#context = document.createElement('canvas').getContext('2d');
    this.#heightMm = heightMm;
  }

  /** Whether a point, in millimetres from the bottom-left, is on that material. */
  solid([x, y]: Point): boolean {
    return this.#context?.isPointInPath(this.#path, x, this.#heightMm - y, 'evenodd') ?? true;
  }

  /** Whether a whole foot rests on material, sampled just inside its edges. */
  holds(foot: Foot): boolean {
    const cx = foot.reduce((sum, [x]) => sum + x, 0) / 4;
    const cy = foot.reduce((sum, [, y]) => sum + y, 0) / 4;
    const inside = ([x, y]: Point, keep: number): Point => [
      cx + (x - cx) * keep,
      cy + (y - cy) * keep
    ];
    const edges = foot.map((corner, i) => {
      const next = foot[(i + 1) % 4] ?? corner;
      return inside([(corner[0] + next[0]) / 2, (corner[1] + next[1]) / 2], 0.94);
    });
    return [[cx, cy] as Point, ...foot.map((corner) => inside(corner, 0.92)), ...edges].every(
      (point) => this.solid(point)
    );
  }
}
