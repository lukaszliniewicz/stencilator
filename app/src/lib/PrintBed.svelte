<script lang="ts">
  import BedAdd from './BedAdd.svelte';
  import BedView from './BedView.svelte';
  import type { CanvasActions } from './bench-space';
  import PaintedResult from './PaintedResult.svelte';
  import PlateIssues from './PlateIssues.svelte';
  import PlateTop from './PlateTop.svelte';
  import { parsePartId } from './part-id';
  import { footprint, printParts } from './print-parts';
  import Segmented from './Segmented.svelte';
  import { THICKNESS_MM } from './settings';
  import SupportPlacement from './SupportPlacement.svelte';
  import { text } from './text';
  import Viewport from './Viewport.svelte';
  import type { Workbench } from './workbench.svelte';

  let {
    bench,
    dark,
    download,
    changeBed,
    changeSize,
    editFrame
  }: {
    bench: Workbench;
    dark: boolean;
    download: () => Promise<void>;
    changeBed: () => void;
    changeSize: () => void;
    editFrame: () => void;
  } = $props();
  const words = text.bed;
  const id = $props.id();
  const poses = (['seated', 'exploded'] as const).map((value) => ({
    value,
    label: text.registration.poses[value]
  }));
  type Frame = 'bed' | 'part';
  let topFrame = $state<Frame>('bed');
  let perspectiveFrame = $state<Frame>('bed');
  let topFitted = $state(true);
  let perspectiveFitted = $state(true);
  let scale = $state(1);
  let topReset = $state(0);
  let perspectiveReset = $state(0);
  let room: DOMRectReadOnly | undefined = $state();
  let actions = $state<CanvasActions>();
  let fallback = $state(false);
  let oldChunk = $state(false);
  let Preview = $state<typeof import('./PrintPreview.svelte').default>();
  let focusBack = $state<{ opener: Element | null }>();
  let verdict: HTMLDivElement | undefined = $state();
  const fromAbove = $derived(fallback || bench.plateView === 'top');
  const fitted = $derived(fromAbove ? topFitted : perspectiveFitted);
  const shownFrame = $derived(fromAbove ? topFrame : perspectiveFrame);
  const parts = $derived(printParts(bench, true));
  const part = $derived(
    parts?.find(({ id }) => id === bench.bedPartId) ??
      parts?.find(({ id }) => id === bench.selected) ??
      parts?.[0]
  );
  const registration = $derived(parts?.find(({ id }) => id === 'frame'));
  /** A fill plate follows its plate's bridges, which are edited on that plate. */
  const fillOf = $derived(typeof part?.id === 'string' ? part.plate?.paint : undefined);
  const assembled = $derived(!!registration && !!part?.plate);
  const footprintPart = $derived(assembled ? registration : part);
  const drawing = $derived(bench.drawingFor(part?.plate));
  const hasBridges = $derived(bench.supportKind !== 'none' && !!drawing?.supports?.length);
  const tray = $derived(bench.comparePaint && !!part?.plate ? bench.freeform : undefined);
  const previewWidth = $derived(Math.max(0, (room?.width ?? 0) * (tray ? 0.64 : 1)));
  const previewHeight = $derived(Math.max(165, Math.floor(room?.height ?? 0)));
  const highlights = $derived(
    part?.plate
      ? ([
          ['islands', text.freeform.islandLayer, part.plate.islands.length],
          ['webs', text.freeform.webLayer, part.plate.thin_webs.length],
          // Rare enough to be offered only where there are some.
          ...(part.plate.weakly_held.length
            ? ([['weak', text.freeform.weakLayer, part.plate.weakly_held.length]] as const)
            : []),
          ['openings', text.freeform.openingLayer, part.plate.narrow_openings.length]
        ] as const)
      : []
  );
  const help = $derived(
    [
      fromAbove ? text.viewport.help : text.printPreview.interaction,
      hasBridges ? text.supports.clickBridge : ''
    ]
      .filter(Boolean)
      .join('\n')
  );
  const [minThickness, maxThickness] = THICKNESS_MM;
  // The setting itself: a frame may stand higher than any plate.
  const invalidThickness = $derived(
    !bench.isFreeform &&
      part !== undefined &&
      !(bench.settings.thicknessMm >= minThickness && bench.settings.thicknessMm <= maxThickness)
  );
  const bedW = $derived(bench.settings.bedWidthMm);
  const bedD = $derived(bench.settings.bedDepthMm);
  const turned = $derived(footprintPart?.fit === 'quarter-turn');
  const over = $derived(footprintPart?.fit === 'too-large');
  const width = $derived((turned ? footprintPart?.depth : footprintPart?.width) ?? 0);
  const depth = $derived((turned ? footprintPart?.width : footprintPart?.depth) ?? 0);
  const offsetX = $derived((bedW - width) / 2);
  const offsetY = $derived((bedD - depth) / 2);
  const space = $derived({ x: bedW - width, y: bedD - depth });
  let shape = $state.raw<{
    part: NonNullable<typeof footprintPart>;
    path: ReturnType<typeof footprint>;
  }>();
  let failed = $state(false);
  const visible = $derived(shape?.part === footprintPart ? shape?.path : undefined);

  const world = $derived.by(() => {
    const placed: [number, number, number, number] = [offsetX, offsetY, width, depth];
    // Include the part even during a rebuild: the old fit verdict may not describe
    // its footprint on the newly applied bed.
    const boxes: [number, number, number, number][] =
      topFrame === 'part' && part ? [placed] : [[0, 0, bedW, bedD], placed];
    const left = Math.min(...boxes.map(([x]) => x));
    const top = Math.min(...boxes.map(([, y]) => y));
    const wProjected = Math.max(...boxes.map(([x, , w]) => x + w)) - left;
    const hProjected = Math.max(...boxes.map(([, y, , d]) => y + d)) - top;
    const margin = topFrame === 'bed' ? 0.14 : 0.07;
    const padX = wProjected * margin;
    const padY = hProjected * margin;
    return [left - padX, top - padY, wProjected + 2 * padX, hProjected + 2 * padY].join(' ');
  });
  const mmPerScreenPixel = $derived.by(() => {
    const [, , w, h] = world.split(' ').map(Number);
    if (!w || !h || !previewWidth || !room?.height) return 1;
    return Math.max(w / previewWidth, h / room.height) / scale;
  });
  const placement = $derived(
    `translate(${[turned ? offsetX + width : offsetX, offsetY].join(' ')})${turned ? ' rotate(90)' : ''}`
  );
  const inset = $derived(
    assembled && part && registration ? (registration.width - part.width) / 2 : 0
  );

  $effect(() => {
    if (!part || fromAbove || invalidThickness || Preview) return;
    let active = true;
    void import('./PrintPreview.svelte').then(
      ({ default: component }) => {
        if (active) Preview = component;
      },
      () => {
        if (active) {
          oldChunk = true;
          fallback = true;
        }
      }
    );
    return () => {
      active = false;
    };
  });

  $effect(() => {
    const selected = footprintPart;
    if (
      !fromAbove ||
      (drawing && !assembled) ||
      !selected ||
      invalidThickness ||
      !bench.ready ||
      shape?.part === selected
    )
      return;
    let active = true;
    failed = false;
    void bench
      .bedMesh(selected.id)
      .then((file) => {
        if (!active) return;
        if (file) shape = { part: selected, path: footprint(file) };
        else failed = true;
      })
      .catch(() => {
        if (active) failed = true;
      });
    return () => {
      active = false;
    };
  });

  $effect(() => {
    if (!focusBack || !bench.ready || bench.checkingSupport) return;
    const back = [focusBack.opener, document.querySelector('[data-add-print]')].find(
      (node): node is HTMLElement =>
        node instanceof HTMLElement &&
        node.isConnected &&
        node.getClientRects().length > 0 &&
        !node.matches(':disabled')
    );
    if (!back) return;
    focusBack = undefined;
    if (document.activeElement === document.body) back.focus();
  });

  function fit(to: Frame): void {
    if (fromAbove) {
      topFrame = to;
      topReset++;
    } else {
      perspectiveFrame = to;
      perspectiveReset++;
    }
  }
</script>

<div class="bed quiet-scroll">
  {#if part && parts && footprintPart}
    <div class="print-head">
      <select
        class="field-input"
        aria-label={words.partSelect}
        value={String(part.id)}
        onchange={(event) => {
          bench.showBedPart(parsePartId(event.currentTarget.value));
        }}
      >
        {#each parts as item (item.id)}
          <option value={String(item.id)}>{item.name}</option>
        {/each}
      </select>
      {#if assembled && !fromAbove}
        <Segmented
          label={text.registration.assembly}
          options={poses}
          value={bench.assembly}
          onpick={(value: 'seated' | 'exploded') => {
            bench.assembly = value;
          }}
        />
      {/if}
    </div>

    <section class="summary" aria-label={words.findings}>
      <div class="verdict" aria-live="polite" tabindex="-1" bind:this={verdict}>
        {#if !bench.current || bench.opening}
          <p class="note">{words.checking}</p>
        {:else if !bench.valid}
          <p class="note">{words.unavailable}</p>
        {:else}
          <p class="result" class:over>{words.fit[footprintPart.fit]}</p>
          {#if assembled}<p class="note">{words.assemblyFit}</p>{/if}
          {#if turned}<p class="note">{words.rotated}</p>{/if}
          {#if over}
            <p class="note">{words.overhang}</p>
            <p class="note">
              {words.asDrawnOver(words.overflow(-space.x, -space.y))}
              {words.turnedOver(
                words.overflow(footprintPart.depth - bedW, footprintPart.width - bedD)
              )}
            </p>
          {:else if turned || Math.min(space.x, space.y) < 0.1}
            <p class="note">{words.clearance(space.x, space.y)}</p>
          {/if}
        {/if}
      </div>
      <dl>
        <div>
          <dt>{words.part}</dt>
          <dd>{words.size(part.width, part.depth)} · {words.height(part.height)}</dd>
        </div>
        {#if assembled}
          <div>
            <dt>{text.registration.heading}</dt>
            <dd>
              {words.size(footprintPart.width, footprintPart.depth)} · {words.height(
                footprintPart.height
              )}
            </dd>
          </div>
        {/if}
        <div>
          <dt>{words.title}</dt>
          <dd>{words.size(bedW, bedD)}</dd>
        </div>
      </dl>
      {#if fillOf !== undefined}
        <p class="note fill-note">{text.freeform.fillShown(fillOf)}</p>
      {/if}
      <div class="button-row">
        {#if over && bench.isFreeform && bench.settings.sizeMode !== 'bed' && bench.ready}
          <button
            class="quiet"
            type="button"
            onclick={() => {
              verdict?.focus({ preventScroll: true });
              bench.change('sizeMode', 'bed');
            }}
          >
            {text.freeform.sizes.bed}
          </button>
        {/if}
        {#if over}<button class="quiet" type="button" onclick={changeSize}>
            {words.resize}
          </button>{/if}
        <button class="quiet" type="button" onclick={changeBed}>{text.printer.change}</button>
      </div>
    </section>

    <Viewport
      bind:room
      bind:scale
      enabled={fromAbove}
      dockOverlay={!!bench.supportDraft}
      controls={actions}
      label={words.title}
      {help}
      helpId={`${id}-help`}
      frameKey={[part.id, world, topReset].join('-')}
      onmanual={() => {
        topFitted = false;
      }}
      onreset={() => {
        topFitted = true;
      }}
    >
      {#snippet corners()}
        <div class="corner">
          {#if !bench.supportDraft}
            <BedAdd
              bridge={!!part.plate &&
                part.plate === bench.selectedPlate &&
                bench.supportKind !== 'none'}
              frame={bench.frameSettings.registrationClearanceMm !== null}
              busy={!bench.ready || bench.checkingSupport}
              addBridge={() => {
                bench.editSupport();
              }}
              addFrame={bench.toggleFrame}
              {editFrame}
            />
          {/if}
        </div>
        {#if !fallback && !invalidThickness}
          <BedView view={bench.plateView} pick={bench.showPlate} />
        {/if}
      {/snippet}
      {#snippet overlay()}
        {#if bench.supportDraft}
          <SupportPlacement
            {bench}
            onclose={(opener: Element | null) => {
              focusBack = { opener };
            }}
          />
        {:else if bench.supportProblem && !bench.selectedSupport}
          <p class="notice canvas-notice" role="alert">{bench.supportProblem}</p>
        {:else if bench.checkingSupport && !bench.selectedSupport}
          <p class="notice canvas-notice" role="status">{text.supports.checking}</p>
        {/if}
      {/snippet}
      {#if invalidThickness}
        <p class="note" role="status">{words.invalidThickness(minThickness, maxThickness)}</p>
      {:else}
        <div class="comparison">
          {#if fromAbove && (visible ?? drawing)}
            <svg
              viewBox={world}
              role={hasBridges || bench.supportDraft ? 'group' : 'img'}
              width={previewWidth}
              height={room?.height ?? 0}
              aria-label={words.drawing(part.name, bedW, bedD, words.fit[footprintPart.fit])}
            >
              <defs>
                <pattern id={`${id}-grid`} width="10" height="10" patternUnits="userSpaceOnUse">
                  <path
                    class="grid-line"
                    d="M10 0H0V10"
                    fill="none"
                    stroke-width="0.6"
                    vector-effect="non-scaling-stroke"
                  />
                </pattern>
                <clipPath id={`${id}-clip`}><rect width={bedW} height={bedD} /></clipPath>
                <path
                  id={`${id}-part`}
                  d={visible?.path}
                  transform={visible ? `translate(${[visible.x, visible.y].join(' ')})` : undefined}
                />
              </defs>
              <g>
                <rect class="surface" width={bedW} height={bedD} />
                <rect fill={`url(#${id}-grid)`} width={bedW} height={bedD} />
                {#if visible && over}
                  <use class="overhang" href={`#${id}-part`} transform={placement} />
                {/if}
                {#if visible}<g clip-path={over ? `url(#${id}-clip)` : undefined}>
                    <use class="on-bed" href={`#${id}-part`} transform={placement} />
                  </g>{/if}
                {#if drawing && part.plate}
                  <g transform={`${placement} translate(${[inset, inset].join(',')})`}>
                    <svg width={drawing.width_mm} height={drawing.height_mm} overflow="visible">
                      <PlateTop {bench} {drawing} plate={part.plate} {mmPerScreenPixel} />
                    </svg>
                  </g>
                {/if}
              </g>
            </svg>
          {:else if fromAbove}
            <p class="note" role="status">
              {failed ? words.unavailable : text.printPreview.loading}
            </p>
          {:else if !Preview}
            <p class="note" role="status">{text.printPreview.loading}</p>
          {/if}
          {#if Preview && !fallback}
            <Preview
              {bench}
              {part}
              active={!fromAbove}
              {turned}
              {over}
              fit={perspectiveFrame}
              resetCount={perspectiveReset}
              width={previewWidth}
              height={previewHeight}
              {dark}
              describedby={`${id}-help`}
              bind:actions
              bind:failed={fallback}
              onmanual={() => {
                perspectiveFitted = false;
              }}
              onreset={() => {
                perspectiveFitted = true;
              }}
            />
          {/if}
          {@render painted()}
        </div>
      {/if}
    </Viewport>

    <div class="fit-controls button-row" role="group" aria-label={words.frame}>
      <button
        type="button"
        class="button"
        aria-pressed={fitted && shownFrame === 'bed'}
        onclick={() => {
          fit('bed');
        }}
      >
        {words.fitBed}
      </button>
      <button
        type="button"
        class="button"
        aria-pressed={fitted && shownFrame === 'part'}
        onclick={() => {
          fit('part');
        }}
      >
        {words.fitPart}
      </button>
      <p class="note">{fromAbove ? words.footprint : words.grid}</p>
    </div>
    {#if highlights.length}
      <div class="marks" role="group" aria-label={text.freeform.highlights}>
        {#each highlights as [key, label, count] (key)}
          <label class={key}>
            <input type="checkbox" bind:checked={bench.highlights[key]} aria-label={label} />
            <span>{label}</span>
            <strong class:warn={count > 0}>{count}</strong>
          </label>
        {/each}
      </div>
    {/if}
    <div class="notes">
      {#if oldChunk}
        <div class="notice">
          <p>{text.workspace.oldViewHelp}</p>
          <div class="button-row">
            <button
              type="button"
              class="quiet"
              disabled={!bench.canSaveProject}
              onclick={() => void download()}
            >
              {text.project.save}
            </button>
            <button
              type="button"
              class="button"
              onclick={() => {
                window.location.reload();
              }}
            >
              {text.workspace.reload}
            </button>
          </div>
        </div>
      {:else if fallback}<p class="note">{text.printPreview.unavailable}</p>{/if}
      <p class="note">{words.fitNote}</p>
      {#if part.plate}
        <PlateIssues plate={part.plate} includeFit={false} fill={fillOf !== undefined} />
        {#if part.plate.raised_connectors?.count}<p class="note">{text.supports.trial}</p>{/if}
      {:else if !bench.isFreeform && bench.chart}
        {#if bench.chart.lineMm < bench.minWebMm}
          <p class="notice">{text.settings.thinLines(bench.minWebMm)}</p>
        {/if}
        {#if bench.chart.tileMm < bench.minTileMm}
          <p class="notice">{text.settings.smallTiles(bench.minTileMm)}</p>
        {/if}
      {/if}
    </div>
  {:else if parts === null}
    <section class="summary" aria-label={words.findings}>
      <p class="notice" role="status">{words.invalidBed}</p>
      <button class="quiet" type="button" onclick={changeBed}>{text.printer.change}</button>
    </section>
  {:else}
    <p class="notice" role="status">
      {bench.current && bench.valid
        ? words.none
        : bench.current
          ? words.unavailable
          : text.printPreview.loading}
    </p>
  {/if}
</div>

{#snippet painted()}
  {#if tray}
    <PaintedResult
      summary={tray}
      coats={bench.coatPaths}
      width={Math.max(
        0,
        Math.min(
          (room?.width ?? 0) - previewWidth - 16,
          ((previewHeight - 98) * tray.widthMm) / tray.heightMm
        )
      )}
      faded={!bench.current || !bench.valid}
    />
  {/if}
{/snippet}

<style>
  .bed {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    background-color: var(--surface);
    background-image: var(--canvas-grid);
    background-size: 20px 20px;
  }

  .bed > :global(.viewport-stage) {
    min-height: 180px;
  }

  .print-head,
  .summary,
  .fit-controls,
  .notes {
    position: relative;
    flex: none;
    padding: 8px 12px;
    background: var(--panel);
    border-bottom: 1px solid var(--line);
  }

  .print-head,
  .summary {
    display: flex;
    align-items: end;
    flex-wrap: wrap;
    gap: 6px 14px;
  }

  .print-head {
    align-items: center;
    justify-content: space-between;
  }
  .print-head select {
    width: auto;
    max-width: 100%;
  }
  .summary {
    align-items: center;
  }
  .verdict {
    flex: 1 1 180px;
  }
  .fill-note {
    flex: 1 1 100%;
    order: 1;
  }
  .result {
    font-weight: 700;
    color: var(--tint-text);
  }
  .result.over {
    color: var(--warn-text);
  }
  dl {
    margin: 0;
    font-size: 12px;
  }
  dl div {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
    font-family: var(--mono);
  }
  .fit-controls .button {
    min-height: 32px;
    padding-inline: 8px;
    font-size: 10px;
  }
  .fit-controls .button[aria-pressed='true'] {
    color: var(--tint-text);
    background: var(--tint);
  }
  .notes {
    display: grid;
    gap: 5px;
  }
  svg {
    display: block;
  }
  .surface {
    fill: light-dark(#d7e0e5, #354452);
    stroke: light-dark(#536570, #8ca1b1);
    stroke-width: 0.45;
  }
  .grid-line {
    stroke: light-dark(#acbac4, #536678);
  }
  .on-bed {
    fill: light-dark(#3e617f, #a6c3da);
  }
  .overhang {
    fill: light-dark(#bd6835, #f0ab75);
  }
  .comparison {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 5px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .marks label {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 3px 6px;
    border: 1px solid var(--line);
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
  }
  .marks input,
  .frame-toggle input {
    margin: 0;
    accent-color: var(--tint-text);
  }
  .islands input {
    accent-color: light-dark(#d97706, #f4aa44);
  }
  .webs input {
    accent-color: light-dark(#dc2626, #ff6262);
  }
  .weak input {
    accent-color: light-dark(#a21caf, #e879f9);
  }
  .marks strong {
    padding-inline: 4px;
    background: var(--surface);
    font-variant-numeric: tabular-nums;
  }
  .marks .warn {
    background: var(--warn);
    color: var(--warn-text);
  }
  .canvas-notice {
    flex: 0 1 auto;
    max-width: 60ch;
  }

  @media (max-width: 600px) {
    .bed > :global(.viewport-stage) {
      min-height: 280px;
    }
  }
</style>
