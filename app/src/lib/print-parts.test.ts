import { describe, expect, it } from 'vitest';

import type { BedFit } from '../engine/client';
import type { MarginReport } from '../engine/protocol';
import { printParts } from './print-parts';
import type { Workbench } from './workbench.svelte';

/** Only the fields the Tiles part list reads; the live workbench is not needed here. */
function bench(bedFit: BedFit | undefined, margin?: Partial<MarginReport>): Workbench {
  return {
    current: true,
    valid: true,
    isFreeform: false,
    chart: { bedFit, widthMm: 20, heightMm: 20, margin },
    stencilsPossible: true,
    stencilCount: 1,
    colours: ['#000000'],
    unstencilled: [],
    settings: { thicknessMm: 1.2 }
  } as unknown as Workbench;
}

describe('print parts', () => {
  it('reports an invalid bed when the chart has no fit to place its parts against', () => {
    expect(printParts(bench(undefined))).toBeNull();
    expect(printParts(bench('as-drawn'))).toMatchObject([{ fit: 'as-drawn' }]);
    // The engine calls a margin too large for a bed that makes no sense.
    const margin = { width_mm: 40, height_mm: 40, bed_fit: 'too-large' as const };
    expect(printParts(bench(undefined, margin))).toBeNull();
    expect(printParts(bench('as-drawn', margin))).toMatchObject([{ fit: 'too-large', width: 40 }]);
  });
});
