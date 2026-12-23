/**
 * Which part of a set lies on the bed: a plate by its paint, its fill plate, the
 * registration frame or its film clip, or in tile mode a stencil by its paint.
 */
export type PartId = number | 'frame' | 'clip' | `fill-${string}`;

/** The fill plate of the plate for `paint`. */
export function fillPartId(paint: number): `fill-${string}` {
  return `fill-${String(paint)}`;
}

/** The paint whose plate a fill plate follows. */
export function fillPartPaint(part: `fill-${string}`): number {
  return Number(part.slice('fill-'.length));
}

/** A part id read back from a form control's value. */
export function parsePartId(value: string): PartId {
  if (value === 'frame' || value === 'clip') return value;
  if (value.startsWith('fill-')) return fillPartId(Number(value.slice('fill-'.length)));
  return Number(value);
}
