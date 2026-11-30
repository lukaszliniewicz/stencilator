<script lang="ts">
  // What the canvas shows and the tools for it: the views, the part on show and, for a
  // free-form plate, how to look at it, what to mark on it and where to add a bridge.
  import Segmented from './Segmented.svelte';
  import { text } from './text';
  import type { View, Workbench } from './workbench.svelte';

  let { bench }: { bench: Workbench } = $props();
  const words = text.canvas;
  const unavailable = $derived(bench.opening);
  const plateViews = (['top', '3d'] as const).map((value) => ({
    value,
    label: text.printPreview.views[value]
  }));
  const poses = (['seated', 'exploded'] as const).map((value) => ({
    value,
    label: text.registration.poses[value]
  }));

  const views = $derived.by((): { value: View; label: string; disabled: boolean }[] => {
    const labels = bench.isFreeform ? text.freeform.views : text.toolbar.views;
    const options: { value: View; label: string; disabled: boolean }[] = [
      { value: 'picture', label: labels.picture, disabled: !bench.artwork },
      { value: 'chart', label: labels.chart, disabled: !bench.canShowFiles },
      { value: 'both', label: labels.both, disabled: !bench.canShowFiles },
      { value: 'stencil', label: labels.stencil, disabled: !bench.stencilsPossible }
    ];
    if (bench.isFreeform) {
      options.push({
        value: 'result',
        label: text.freeform.views.result,
        disabled: !bench.canShowFiles
      });
    }
    return [...options, { value: 'bed', label: text.bed.title, disabled: !bench.stencilsPossible }];
  });

  /** The plates, or the tile stencils, that can be shown. */
  const parts = $derived.by(() => {
    if (bench.view !== 'stencil') return [];
    if (bench.isFreeform) {
      return (bench.freeform?.plates ?? []).map((plate) => ({
        index: plate.paint,
        colour: plate.colour,
        label: text.freeform.plateFor(plate.paint, plate.colour)
      }));
    }
    return bench.colours.flatMap((colour, index) =>
      bench.unstencilled.includes(colour)
        ? []
        : [{ index, colour, label: text.bench.stencilCaption(index, colour) }]
    );
  });

  const plate = $derived(bench.isFreeform ? bench.selectedPlate : undefined);
  const plateTools = $derived(bench.isFreeform && bench.view === 'stencil' && !!bench.freeform);
  const highlights = $derived(
    plate
      ? ([
          ['islands', text.freeform.islandLayer, plate.islands.length],
          ['webs', text.freeform.webLayer, plate.thin_webs.length],
          ['openings', text.freeform.openingLayer, plate.narrow_openings.length]
        ] as const)
      : []
  );
</script>

<div class="canvas-bar">
  <div class="views" role="group" aria-label={text.toolbar.view}>
    {#each views as { value, label, disabled } (value)}
      <button
        type="button"
        aria-pressed={bench.view === value}
        disabled={disabled || unavailable}
        onclick={() => {
          bench.show(value);
        }}
      >
        {label}
      </button>
    {/each}
  </div>

  {#if parts.length || plateTools}
    <div class="tools">
      {#if plateTools}
        <Segmented
          label={text.printPreview.view}
          options={plateViews}
          value={bench.plateView}
          onpick={bench.showPlate}
        />
      {/if}

      {#if parts.length > 1}
        <div
          class="parts"
          role="group"
          aria-label={bench.isFreeform ? text.freeform.plates : words.stencils}
        >
          {#each parts as part (part.index)}
            <button
              type="button"
              class="part"
              aria-pressed={bench.selected === part.index}
              aria-label={part.label}
              title={part.label}
              disabled={unavailable}
              onclick={() => {
                bench.select(part.index);
              }}
            >
              <span class="swatch" style:background={part.colour} aria-hidden="true"></span>
              <span aria-hidden="true">{part.index + 1}</span>
            </button>
          {/each}
        </div>
      {/if}

      {#if plateTools && bench.plateView === 'top' && highlights.length}
        <div class="marks" role="group" aria-label={text.freeform.highlights}>
          {#each highlights as [key, label, count] (key)}
            <label class="mark {key}" class:none={!count}>
              <input type="checkbox" bind:checked={bench.highlights[key]} />
              <span class="mark-name">{label}</span>
              <span class="count">{count}</span>
            </label>
          {/each}
        </div>
      {/if}

      {#if plateTools && bench.plateView === '3d' && bench.freeform?.frame}
        <Segmented
          label={text.registration.assembly}
          options={poses}
          value={bench.assembly}
          onpick={(value: 'seated' | 'exploded') => {
            bench.assembly = value;
          }}
        />
      {/if}

      {#if plateTools}
        <label class="toggle alongside">
          <input type="checkbox" bind:checked={bench.comparePaint} disabled={unavailable} />
          {text.coating.alongside}
        </label>
      {/if}

      {#if plateTools && bench.supportKind !== 'none' && plate}
        <button
          type="button"
          class="add"
          data-add-bridge
          disabled={!bench.ready || bench.checkingSupport || !!bench.supportDraft}
          onclick={() => {
            bench.editSupport();
          }}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
            <path d="M8 3v10M3 8h10" />
          </svg>
          {text.supports.add}
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .canvas-bar {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }

  .views,
  .parts {
    display: inline-flex;
    flex-wrap: wrap;
    border: 1px solid var(--line-strong);
  }

  .views button,
  .part {
    min-height: 30px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: 12px;
    white-space: nowrap;
  }

  .views button + button,
  .part + .part {
    border-left: 1px solid var(--line);
  }

  .views button:hover:not(:disabled),
  .part:hover:not(:disabled) {
    color: var(--text);
  }

  .views button[aria-pressed='true'],
  .part[aria-pressed='true'] {
    background: var(--tint);
    color: var(--tint-text);
    box-shadow: inset 0 -2px 0 var(--tint-text);
  }

  .views button:disabled {
    color: var(--text-3);
    opacity: 0.55;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    margin-inline-start: auto;
  }

  .tools :global(.segmented button) {
    min-height: 30px;
    padding: 0 10px;
  }

  .part {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 8px;
    font-variant-numeric: tabular-nums;
  }

  .swatch {
    width: 11px;
    height: 11px;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.25);
  }

  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .mark,
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    padding: 0 8px;
    border: 1px solid var(--line);
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
    white-space: nowrap;
  }

  .mark:has(input:checked),
  .toggle:has(input:checked) {
    border-color: var(--line-strong);
    color: var(--text);
  }

  .mark input,
  .toggle input {
    margin: 0;
  }

  .islands input {
    accent-color: light-dark(#d97706, #f4aa44);
  }

  .webs input {
    accent-color: light-dark(#dc2626, #ff6262);
  }

  .openings input {
    accent-color: light-dark(#2563eb, #60a5fa);
  }

  .toggle input {
    accent-color: var(--tint-text);
  }

  .count {
    min-width: 1.6em;
    padding: 0 4px;
    background: var(--surface);
    color: var(--text);
    font-size: 11px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .mark:not(.none) .count {
    background: var(--warn);
    color: var(--warn-text);
  }

  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 10px;
    border: 1px solid var(--tint-line);
    background: var(--tint);
    color: var(--tint-text);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .add:hover:not(:disabled) {
    border-color: var(--tint-text);
  }

  .add:disabled {
    opacity: 0.45;
  }

  .add svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }

  @media (max-width: 620px) {
    .canvas-bar {
      padding: 6px 8px;
      gap: 6px;
    }

    .views button {
      padding: 0 8px;
    }

    .tools {
      margin-inline-start: 0;
    }

    /* Too narrow to read a plate beside its painted result. */
    .alongside {
      display: none;
    }

    .mark-name {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
  }

  @media (pointer: coarse) {
    .views button,
    .part,
    .mark,
    .toggle,
    .add,
    .tools :global(.segmented button) {
      min-height: 40px;
    }
  }
</style>
