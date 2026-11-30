<script lang="ts">
  // What the canvas shows and the tools for it: the views, the part on show and, for a
  // free-form plate, how to look at it, what to mark on it and where to add a bridge.
  import { text } from './text';
  import type { View, Workbench } from './workbench.svelte';

  let { bench }: { bench: Workbench } = $props();
  const unavailable = $derived(bench.opening);

  const views = $derived.by((): { value: View; label: string; disabled: boolean }[] => {
    const labels = bench.isFreeform ? text.freeform.views : text.toolbar.views;
    const options: { value: View; label: string; disabled: boolean }[] = [
      { value: 'picture', label: labels.picture, disabled: !bench.artwork },
      { value: 'chart', label: labels.chart, disabled: !bench.canShowFiles },
      { value: 'both', label: labels.both, disabled: !bench.canShowFiles }
    ];
    if (bench.isFreeform) {
      options.push({
        value: 'result',
        label: text.freeform.views.result,
        disabled: !bench.canShowFiles
      });
    }
    return [
      ...options,
      { value: 'stencil', label: text.bed.title, disabled: !bench.stencilsPossible }
    ];
  });

  const plate = $derived(bench.isFreeform ? bench.selectedPlate : undefined);
  const plateTools = $derived(bench.isFreeform && bench.view === 'stencil' && !!bench.freeform);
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

  {#if plateTools && !(bench.bedPart === 'frame' && bench.freeform?.frame)}
    <div class="tools">
      <label class="toggle alongside">
        <input type="checkbox" bind:checked={bench.comparePaint} disabled={unavailable} />
        {text.coating.alongside}
      </label>

      {#if bench.supportKind !== 'none' && plate}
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

  .views {
    display: inline-flex;
    flex-wrap: wrap;
    border: 1px solid var(--line-strong);
  }

  .views button {
    min-height: 30px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: 12px;
    white-space: nowrap;
  }

  .views button + button {
    border-left: 1px solid var(--line);
  }

  .views button:hover:not(:disabled) {
    color: var(--text);
  }

  .views button[aria-pressed='true'] {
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

  .toggle:has(input:checked) {
    border-color: var(--line-strong);
    color: var(--text);
  }

  .toggle input {
    margin: 0;
  }

  .toggle input {
    accent-color: var(--tint-text);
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
  }

  @media (pointer: coarse) {
    .views button,
    .toggle,
    .add {
      min-height: 40px;
    }
  }
</style>
