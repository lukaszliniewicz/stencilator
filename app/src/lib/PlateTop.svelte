<script lang="ts">
  import type { PlateDrawing, PlateReport, Point, SupportDrawing } from '../engine/client';
  import BridgePopover from './BridgePopover.svelte';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  interface Props {
    bench: Workbench;
    drawing: PlateDrawing;
    plate: PlateReport;
    islands: boolean;
    webs: boolean;
    openings: boolean;
    width: number;
  }

  let { bench, drawing, plate, islands, webs, openings, width }: Props = $props();
  const millimetres = (point: Point): Point => [
    point[0] / 1000,
    drawing.height_mm - point[1] / 1000
  ];
  let svg: SVGSVGElement | undefined = $state();
  let previewWidth = $state<number>();
  const selected = $derived(bench.selectedSupport);
  const supports = $derived(drawing.supports ?? []);
  const index = $derived(selected ? supports.indexOf(selected) : -1);
  const draft = $derived(bench.supportDraft);
  const raised = $derived(bench.supportKind === 'raised');
  const draftWidth = $derived(draft?.support?.raised?.width_mm ?? bench.settings.connectorWidthMm);
  const canSelect = $derived(bench.ready && !draft && !bench.checkingSupport);
  const labelSize = $derived((11 * drawing.width_mm) / Math.max(1, width));
  const placedEnds = $derived(draft?.ends.filter((point) => point.every(Number.isFinite)) ?? []);

  function place(event: MouseEvent & { currentTarget: SVGRectElement }): void {
    const matrix = event.currentTarget.getScreenCTM();
    if (!matrix) return;
    const { x, y } = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
    bench.setSupportEnd([Math.round(x * 1000), Math.round((drawing.height_mm - y) * 1000)]);
  }

  function anchor(): DOMRectReadOnly {
    return (
      svg?.querySelector('.support.selected')?.getBoundingClientRect() ??
      new DOMRectReadOnly(window.innerWidth / 2, window.innerHeight / 2)
    );
  }

  /** Draft guides. The placed footprints come from the engine's actual geometry. */
  function guide(a: Point, b: Point, width: number): string {
    const distance = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (!Number.isFinite(width) || width <= 0 || distance === 0) return '';
    const x = (b[0] - a[0]) / distance;
    const y = (b[1] - a[1]) / distance;
    const half = width / 2;
    return [a, b]
      .map(([px, py], i) => {
        const length = i === 0 ? width : -width;
        const start = [px - y * half, py + x * half];
        const along = [x * length, y * length];
        const across = [y * width, -x * width];
        return `M${start.join(',')}l${along.join(',')}l${across.join(',')}l${along.map((v) => -v).join(',')}Z`;
      })
      .join(' ');
  }

  function keySelect(event: KeyboardEvent, support: SupportDrawing): void {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      bench.selectSupport(support);
    }
  }
</script>

<svg
  class="plate"
  bind:this={svg}
  viewBox="0 0 {drawing.width_mm} {drawing.height_mm}"
  role={drawing.supports?.length ? 'group' : 'img'}
  aria-label={text.freeform.plateFor(plate.paint, plate.colour)}
>
  <path class="material" d={drawing.plate} fill-rule="evenodd" />
  {#if drawing.chamfer}<path class="chamfer" d={drawing.chamfer} fill-rule="evenodd" />{/if}
  {#if drawing.mark}<path class="mark" d={drawing.mark} fill-rule="evenodd" />{/if}
  {#if islands}<path class="islands" d={drawing.islands} fill-rule="evenodd" />{/if}
  {#if webs}<path class="webs" d={drawing.thin_webs} fill-rule="evenodd" />{/if}
  {#if openings}<path class="openings" d={drawing.narrow_openings} fill-rule="evenodd" />{/if}

  {#each supports as support, i (support)}
    {@const [a, b] = support.ends.map(millimetres) as [Point, Point]}
    {@const editing = selected === support}
    <g
      role="button"
      tabindex={canSelect ? 0 : -1}
      aria-label={text.supports.item(i, bench.supportKind === 'raised')}
      aria-haspopup="dialog"
      aria-expanded={editing}
      aria-disabled={!canSelect}
      onclick={() => {
        bench.selectSupport(support);
      }}
      onkeydown={(event) => {
        keySelect(event, support);
      }}
      class="support"
      class:raised
      class:selected={editing}
    >
      {#if support.issue}
        <line class="invalid" x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} />
      {:else}
        <path class="beam" d={support.path} />
        {#if support.feet_path}<path class="feet" d={support.feet_path} />{/if}
      {/if}
      {#if editing && previewWidth !== undefined && previewWidth !== support.raised?.width_mm && raised}
        <path class="guide" d={guide(a, b, previewWidth)} />
      {/if}
      <line class="hit" x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} />
      <text
        x={(a[0] + b[0]) / 2}
        y={(a[1] + b[1]) / 2}
        font-size={labelSize}
        text-anchor="middle"
        dominant-baseline="central"
        aria-hidden="true"
      >
        {i + 1}
      </text>
    </g>
  {/each}

  {#if draft}
    {#if placedEnds.length === 2}
      {@const [a, b] = placedEnds.map(millimetres) as [Point, Point]}
      <line class="draft" x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} />
      {#if raised}<path class="guide" d={guide(a, b, draftWidth)} />{/if}
    {/if}
    {#each placedEnds as point (point)}
      {@const [x, y] = millimetres(point)}
      <circle class="end" cx={x} cy={y} r={labelSize * 0.45} />
    {/each}
    <rect
      class="target"
      role="presentation"
      width={drawing.width_mm}
      height={drawing.height_mm}
      onclick={place}
    />
  {/if}
</svg>

{#if selected && index >= 0 && !draft}
  {#key selected}
    {@const support = selected}
    <BridgePopover
      {bench}
      {support}
      {index}
      {anchor}
      preview={(width: number) => {
        previewWidth = width;
      }}
    />
  {/key}
{/if}

<style>
  .plate {
    display: block;
    width: 100%;
    height: 100%;
  }

  .material {
    fill: light-dark(#404040, #7a7a7a);
  }

  .chamfer {
    fill: light-dark(#a7a7a7, #474747);
  }

  .mark {
    fill: light-dark(#c8c8c8, #2d2d2d);
  }

  .islands {
    fill: light-dark(#d97706, #f4aa44);
  }

  .webs {
    fill: light-dark(#dc2626, #ff6262);
  }

  .openings {
    fill: light-dark(#2563eb, #60a5fa);
  }

  .support {
    cursor: pointer;
  }

  .support text {
    fill: white;
    stroke: #172554;
    stroke-width: 3px;
    paint-order: stroke;
    vector-effect: non-scaling-stroke;
    font-weight: 700;
    pointer-events: none;
  }

  .beam,
  .feet,
  .guide {
    stroke: var(--tint-text);
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }

  .beam {
    fill: light-dark(#888888, #525252);
  }

  .raised .beam {
    fill: color-mix(in srgb, var(--tint-text) 22%, transparent);
    stroke-dasharray: 4px 3px;
  }

  .feet {
    fill: var(--tint-text);
    stroke: light-dark(#1e3a8a, #bfdbfe);
  }

  .support:is(:hover, :focus-visible, .selected) :is(.beam, .feet) {
    stroke-width: 2px;
  }

  .guide {
    fill: color-mix(in srgb, var(--tint-text) 34%, transparent);
    stroke-dasharray: 3px 2px;
    stroke-width: 2px;
    pointer-events: none;
  }

  .invalid,
  .draft {
    stroke: var(--tint-text);
    vector-effect: non-scaling-stroke;
    stroke-width: 2px;
    stroke-dasharray: 4px 3px;
  }

  .invalid {
    stroke: light-dark(#a16207, #fbbf24);
  }

  .hit {
    stroke: transparent;
    stroke-width: 14px;
    vector-effect: non-scaling-stroke;
  }

  .end {
    fill: var(--panel);
    stroke: var(--tint-text);
    stroke-width: 2px;
    vector-effect: non-scaling-stroke;
  }

  .target {
    fill: transparent;
    cursor: crosshair;
  }
</style>
