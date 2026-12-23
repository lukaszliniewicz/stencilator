<script lang="ts">
  // The main canvas views and the optional side-by-side spray preview.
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

  const plateTools = $derived(bench.isFreeform && bench.view === 'stencil' && !!bench.freeform);
</script>

<div class="canvas-bar">
  <div class="views" class:freeform={bench.isFreeform} role="group" aria-label={text.toolbar.view}>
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

  {#if plateTools && !((bench.bedPart === 'frame' || bench.bedPart === 'clip') && bench.freeform?.frame)}
    <div class="tools">
      <label class="toggle alongside">
        <input type="checkbox" bind:checked={bench.comparePaint} disabled={unavailable} />
        {text.coating.alongside}
      </label>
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
    accent-color: var(--tint-text);
  }

  @media (max-width: 620px) {
    .canvas-bar {
      padding: 6px 8px;
      gap: 6px;
    }

    .views button {
      padding: 0 8px;
    }

    .views.freeform {
      display: grid;
      grid-template-columns: repeat(6, minmax(0, 1fr));
      width: 100%;
    }

    .views.freeform button {
      grid-column: span 2;
      white-space: normal;
    }

    .views.freeform button:nth-child(n + 4) {
      grid-column: span 3;
      border-top: 1px solid var(--line);
    }

    .views.freeform button:nth-child(4) {
      border-left: 0;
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
    .toggle {
      min-height: 40px;
    }
  }
</style>
