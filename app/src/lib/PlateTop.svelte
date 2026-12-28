<script lang="ts">
  import type { Ends, PlateDrawing, PlateReport, Point, SupportDrawing } from '../engine/client';
  import BridgeHint from './BridgeHint.svelte';
  import BridgePopover from './BridgePopover.svelte';
  import {
    feet,
    type Foot,
    GRIP_RADIUS_PX,
    GRIP_SHARE,
    landingDepth,
    LONE_END_RADIUS_PX,
    Material,
    withinDragSlop
  } from './landing';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  interface Props {
    bench: Workbench;
    drawing: PlateDrawing;
    plate: PlateReport;
    mmPerScreenPixel: number;
  }

  let { bench, drawing, plate, mmPerScreenPixel }: Props = $props();
  /** Micrometres from the bottom-left to millimetres in the drawing, y down. */
  const millimetres = (point: Point): Point => [
    point[0] / 1000,
    drawing.height_mm - point[1] / 1000
  ];
  let svg: SVGSVGElement | undefined = $state();
  let previewWidth = $state<number>();
  /** The bridge under a mouse or pen. */
  let hovered = $state.raw<SupportDrawing>();
  /** An end being dragged: of a bridge, or of the draft if `support` is unset. */
  let drag = $state.raw<{
    end: 0 | 1;
    start: Ends;
    ends: Ends;
    pointer: number;
    offset: Point;
    pressedAt: Point;
    tapToPlace: boolean;
    moved: boolean;
    support: SupportDrawing | undefined;
  }>();
  /** Where a bridge was dropped on this drawing. */
  let settling = $state.raw<{ support: SupportDrawing; ends: Ends; on: PlateDrawing }>();
  const selected = $derived(bench.selectedSupport);
  const supports = $derived(bench.supportKind === 'none' ? [] : (drawing.supports ?? []));
  const index = $derived(selected ? supports.indexOf(selected) : -1);
  const draft = $derived(bench.supportDraft);
  const raised = $derived(bench.supportKind === 'raised');
  const draftWidth = $derived(draft?.support?.raised?.width_mm ?? bench.settings.connectorWidthMm);
  const canSelect = $derived(bench.ready && !draft && !bench.checkingSupport);
  const placedEnds = $derived(draft?.ends.filter((point) => point.every(Number.isFinite)) ?? []);
  const material = $derived(new Material(drawing.landing ?? drawing.plate, drawing.height_mm));
  const bridgeWidth = (support: SupportDrawing | undefined): number =>
    raised
      ? (support?.raised?.width_mm ?? bench.settings.connectorWidthMm)
      : bench.settings.bridgeWidthMm;
  /** The drag, while what it moves is still on show. */
  const dragging = $derived(
    drag && (drag.support ? canMove(drag.support) : !!draft && !bench.checkingSupport)
      ? drag
      : undefined
  );
  /** A hovered bridge offers its ends without its editor, unless another one is open. */
  const offered = $derived(!drag && !selected && hovered && canMove(hovered) ? hovered : undefined);
  /** The bridge whose ends can be dragged. */
  const movable = $derived(selected ?? dragging?.support ?? offered);
  const held = $derived(!!dragging);
  /** A bridge being moved, and where to: while dragged, checked, and the plate rebuilt. */
  const shifted = $derived.by(() => {
    if (draft) return;
    if (dragging?.support) return { support: dragging.support, ends: dragging.ends };
    if (settling?.on === drawing && (bench.checkingSupport || !bench.current)) return settling;
    return;
  });
  const shiftedFeet = $derived(
    shifted ? landings(shifted.ends, bridgeWidth(shifted.support)) : undefined
  );
  const draftFeet = $derived(
    draft && placedEnds.length === 2 ? landings(draft.ends, bridgeWidth(draft.support)) : undefined
  );
  const movableFeet = $derived(
    movable &&
      feet(
        movable.ends,
        bridgeWidth(movable),
        landingDepth(bridgeWidth(movable), raised),
        movable.foot_flares_mm
      )
  );

  function canMove(support: SupportDrawing): boolean {
    return (
      canSelect &&
      !support.issue &&
      supports.includes(support) &&
      (!selected || selected === support)
    );
  }

  /** One event for whatever is now under the pointer, so the ends do not flicker between two. */
  function hover(event: PointerEvent): void {
    if (drag) return;
    const over =
      event.pointerType !== 'touch' && event.target instanceof Element
        ? event.target.closest('[data-support]')
        : undefined;
    hovered = over ? supports[Number(over.getAttribute('data-support'))] : undefined;
  }

  function landings(ends: Ends, widthMm: number): { foot: Foot; holds: boolean }[] | undefined {
    return feet(ends, widthMm, landingDepth(widthMm, raised))?.map((foot) => ({
      foot,
      holds: material.holds(foot)
    }));
  }

  /** A foot as a path in the drawing's millimetres. */
  function footPath(foot: Foot): string {
    return `M${foot.map(([x, y]) => `${String(x)},${String(drawing.height_mm - y)}`).join('L')}Z`;
  }

  function pointAt(event: MouseEvent): Point | undefined {
    const matrix = svg?.getScreenCTM();
    if (!matrix) return;
    const { x, y } = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
    return [Math.round(x * 1000), Math.round((drawing.height_mm - y) * 1000)];
  }

  function place(event: MouseEvent): void {
    const point = pointAt(event);
    if (
      point &&
      point[0] >= 0 &&
      point[1] >= 0 &&
      point[0] <= drawing.width_mm * 1000 &&
      point[1] <= drawing.height_mm * 1000
    )
      bench.setSupportEnd(point);
  }

  // A drag whose bridge has been closed, or replaced by an undo, ends there.
  $effect(() => {
    if (drag && !dragging) stopDrag();
  });

  // Escape puts a dragged end back, before the bridge editor or placement can take it.
  $effect(() => {
    if (!held) return;
    const escape = (event: KeyboardEvent): void => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      cancelDrag();
    };
    window.addEventListener('keydown', escape, true);
    return () => {
      window.removeEventListener('keydown', escape, true);
    };
  });

  function grab(
    event: PointerEvent,
    end: 0 | 1,
    ends: Ends,
    support: SupportDrawing | undefined
  ): void {
    if (!event.isPrimary || event.button !== 0 || !svg || drag || bench.checkingSupport) return;
    const at = pointAt(event);
    if (!at) return;
    // Keep the press from panning the canvas or closing the bridge editor.
    event.stopPropagation();
    event.preventDefault();
    // The plate keeps the pointer, as the handle may be redrawn while it moves.
    svg.setPointerCapture(event.pointerId);
    drag = {
      end,
      start: ends,
      ends,
      pointer: event.pointerId,
      moved: false,
      support,
      pressedAt: [event.clientX, event.clientY],
      tapToPlace:
        event.target instanceof Element && event.target.classList.contains('lone-end-target'),
      offset: [ends[end][0] - at[0], ends[end][1] - at[1]]
    };
  }

  function pull(event: PointerEvent): void {
    const current = dragging;
    if (current?.pointer !== event.pointerId) return;
    // A press on a bridge that is not selected yet may turn out to be a click.
    const mayClick = current.tapToPlace || (current.support && current.support !== selected);
    if (mayClick && !current.moved && withinDragSlop(event, current.pressedAt)) return;
    const point = pointAt(event);
    if (!point) return;
    point[0] += current.offset[0];
    point[1] += current.offset[1];
    const previous = current.ends[current.end];
    if (point[0] === previous[0] && point[1] === previous[1]) return;
    const ends: Ends = [...current.ends];
    ends[current.end] = point;
    drag = { ...current, ends, moved: true };
    if (!current.support) bench.setSupportEndAt(current.end, point);
  }

  function release(event: PointerEvent): void {
    pull(event);
    const current = dragging;
    if (current?.pointer !== event.pointerId) return;
    stopDrag();
    if (!current.moved && current.tapToPlace) {
      place(event);
      return;
    }
    const { support, ends, moved } = current;
    if (!support) return;
    if (!moved) {
      if (support !== selected) bench.selectSupport(support);
      return;
    }
    settling = { support, ends, on: drawing };
    void bench.moveSupport(support, ends).finally(() => {
      // A refused move goes back at once; a kept one stays until the plate is redrawn.
      if (settling?.ends === ends && bench.current) settling = undefined;
    });
  }

  /** Ends a drag without keeping it: a dragged end of the draft goes back where it was. */
  function cancelDrag(): void {
    const current = dragging;
    stopDrag();
    if (current?.moved && !current.support) {
      bench.setSupportEndAt(current.end, current.start[current.end]);
    }
  }

  function stopDrag(): void {
    const pointer = drag?.pointer;
    drag = undefined;
    if (pointer !== undefined && svg?.hasPointerCapture(pointer)) {
      svg.releasePointerCapture(pointer);
    }
  }

  function anchor(support: SupportDrawing): DOMRectReadOnly {
    return (
      svg
        ?.querySelector(`.support[data-support="${String(supports.indexOf(support))}"]`)
        ?.getBoundingClientRect() ??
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

{#snippet handle(
  point: Point,
  end: 0 | 1,
  ends: Ends,
  support: SupportDrawing | undefined,
  landing?: { foot: Foot; holds?: boolean }
)}
  {@const [x, y] = millimetres(point)}
  <g
    class="handle"
    class:invalid={landing?.holds === false}
    class:dragging={dragging?.end === end}
    data-support={support && supports.indexOf(support)}
    aria-hidden="true"
    onpointerdown={(event) => {
      // Beside the end itself, a finger pans the plate.
      const beside = event.target instanceof Element && event.target.classList.contains('grip');
      if (!beside || event.pointerType !== 'touch') grab(event, end, ends, support);
    }}
  >
    {#if support}
      {@const length = Math.hypot(ends[1][0] - ends[0][0], ends[1][1] - ends[0][1]) / 1000}
      <circle
        class="grip"
        cx={x}
        cy={y}
        r={Math.min(GRIP_RADIUS_PX * mmPerScreenPixel, GRIP_SHARE * length)}
      />
    {/if}
    {#if landing}
      <path class="knob" d={footPath(landing.foot)} data-no-pan />
    {:else}
      <!-- Until the second end is placed there is no bridge direction. -->
      {#if draft && placedEnds.length === 1}
        {@const radius = LONE_END_RADIUS_PX * mmPerScreenPixel}
        <rect
          class="lone-end-target"
          x={x - radius}
          y={y - radius}
          width={2 * radius}
          height={2 * radius}
          fill="transparent"
          pointer-events="all"
          data-no-pan
        />
      {/if}
      <rect class="knob" x={x - 0.4} y={y - 0.4} width="0.8" height="0.8" data-no-pan />
    {/if}
  </g>
{/snippet}

<svg
  class="plate"
  bind:this={svg}
  viewBox="0 0 {drawing.width_mm} {drawing.height_mm}"
  role={supports.length ? 'group' : 'img'}
  aria-label={text.freeform.plateFor(plate.paint, plate.colour)}
  onpointerover={hover}
  onpointerleave={() => {
    hovered = undefined;
  }}
  onpointerdown={() => {
    // The canvas may be about to move under the hint.
    hovered = undefined;
  }}
  onpointermove={pull}
  onpointerup={release}
  onpointercancel={(event) => {
    if (drag?.pointer === event.pointerId) cancelDrag();
  }}
  onlostpointercapture={(event) => {
    if (drag?.pointer === event.pointerId) cancelDrag();
  }}
>
  <path class="material" d={drawing.plate} fill-rule="evenodd" />
  {#if drawing.chamfer}<path class="chamfer" d={drawing.chamfer} fill-rule="evenodd" />{/if}
  {#if drawing.mark}<path class="mark" d={drawing.mark} fill-rule="evenodd" />{/if}
  {#if bench.highlights.islands}<path
      class="islands"
      d={drawing.islands}
      fill-rule="evenodd"
    />{/if}
  {#if bench.highlights.weak && drawing.weakly_held}
    <path class="weak" d={drawing.weakly_held} fill-rule="evenodd" />
  {/if}
  {#if bench.highlights.webs}<path class="webs" d={drawing.thin_webs} fill-rule="evenodd" />{/if}
  {#if bench.highlights.openings}
    <path class="openings" d={drawing.narrow_openings} fill-rule="evenodd" />
  {/if}

  {#each supports as support, i (support)}
    {@const [a, b] = support.ends.map(millimetres) as [Point, Point]}
    {@const editing = selected === support}
    <g
      role="button"
      data-support={i}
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
      class:faint={support === shifted?.support}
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
        font-size={11 * mmPerScreenPixel}
        text-anchor="middle"
        dominant-baseline="central"
        aria-hidden="true"
      >
        {i + 1}
      </text>
    </g>
  {/each}

  {#if shifted}
    {@const [a, b] = shifted.ends.map(millimetres) as [Point, Point]}
    <line class="draft" x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} />
    {#each shiftedFeet ?? [] as { foot, holds }, i (i)}
      <path class="landing" class:invalid={!holds} d={footPath(foot)} />
    {/each}
  {/if}

  {#if draft}
    <rect
      class="target"
      role="presentation"
      width={drawing.width_mm}
      height={drawing.height_mm}
      onclick={place}
    />
    {#if placedEnds.length === 2}
      {@const [a, b] = placedEnds.map(millimetres) as [Point, Point]}
      <line class="draft" x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} />
      {#if raised}<path class="guide" d={guide(a, b, draftWidth)} />{/if}
      {#each draftFeet ?? [] as { foot, holds }, i (i)}
        <path class="landing" class:invalid={!holds} d={footPath(foot)} />
      {/each}
    {/if}
    {#each draft.ends as point, end (end)}
      {#if point.every(Number.isFinite)}
        {@render handle(point, end as 0 | 1, draft.ends, undefined, draftFeet?.[end])}
      {/if}
    {/each}
  {:else if movable && canMove(movable)}
    {@const ends = dragging?.ends ?? movable.ends}
    {#each ends as point, end (end)}
      {@const foot = movableFeet?.[end]}
      {@render handle(
        point,
        end as 0 | 1,
        ends,
        movable,
        shiftedFeet?.[end] ?? (foot ? { foot } : undefined)
      )}
    {/each}
  {/if}
</svg>

{#if offered}
  {#key [offered, mmPerScreenPixel]}
    {@const support = offered}
    <BridgeHint anchor={() => anchor(support)} />
  {/key}
{/if}

{#if selected && index >= 0 && !draft}
  {#key selected}
    {@const support = selected}
    <BridgePopover
      {bench}
      {support}
      {index}
      anchor={() => anchor(support)}
      dimmed={held}
      returnTo={() => svg?.closest<HTMLElement>('[role="application"]')}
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
    overflow: visible;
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

  .weak {
    fill: light-dark(#a21caf, #e879f9);
  }

  .openings {
    fill: light-dark(#2563eb, #60a5fa);
  }

  .support {
    cursor: pointer;
  }

  .support.faint {
    opacity: 0.35;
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

  .landing {
    fill: color-mix(in srgb, var(--tint-text) 45%, transparent);
    stroke: var(--tint-text);
    stroke-width: 1.5px;
    vector-effect: non-scaling-stroke;
    pointer-events: none;
  }

  .landing.invalid {
    fill: light-dark(rgb(220 38 38 / 45%), rgb(255 98 98 / 45%));
    stroke: light-dark(#b91c1c, #fca5a5);
    stroke-width: 2px;
    stroke-dasharray: 4px 3px;
  }

  /* Lines only: a handle whose foot misses the plate must stay draggable. */
  line.invalid,
  .draft {
    stroke: var(--tint-text);
    vector-effect: non-scaling-stroke;
    stroke-width: 2px;
    stroke-dasharray: 4px 3px;
    pointer-events: none;
  }

  line.invalid {
    stroke: light-dark(#a16207, #fbbf24);
  }

  .hit {
    stroke: transparent;
    stroke-width: 14px;
    vector-effect: non-scaling-stroke;
  }

  .handle {
    cursor: grab;
    touch-action: none;
  }

  .handle.dragging {
    cursor: grabbing;
  }

  .knob {
    fill: color-mix(in srgb, var(--tint-text) 60%, var(--panel));
    stroke: var(--tint-text);
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }

  .handle > :is(.knob, .grip) {
    pointer-events: all;
  }

  .grip {
    fill: none;
  }

  .handle:hover .knob,
  .handle.dragging .knob {
    fill: var(--tint-text);
  }

  .handle.invalid .knob {
    stroke: light-dark(#b91c1c, #fca5a5);
  }

  .target {
    fill: transparent;
    cursor: crosshair;
  }
</style>
