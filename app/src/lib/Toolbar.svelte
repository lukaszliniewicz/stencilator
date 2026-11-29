<script lang="ts">
  import { text } from './text';
  import ToolbarIcon from './ToolbarIcon.svelte';
  import type { View, Workbench } from './workbench.svelte';

  let { bench, focusCanvas, busy }: { bench: Workbench; focusCanvas: () => void; busy: boolean } =
    $props();
  const unavailable = $derived(busy || bench.opening);
  let menu: HTMLDivElement | undefined = $state();
  const id = $props.id();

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
</script>

<div class="toolbar">
  <button
    type="button"
    class="icon-button"
    aria-label={text.toolbar.undo}
    title={text.toolbar.undo}
    disabled={!bench.canUndo || unavailable}
    onclick={bench.undo}
  >
    <ToolbarIcon name="undo" />
  </button>
  <button
    type="button"
    class="icon-button"
    aria-label={text.toolbar.redo}
    title={text.toolbar.redo}
    disabled={!bench.canRedo || unavailable}
    onclick={bench.redo}
  >
    <ToolbarIcon name="redo" />
  </button>
  <button
    type="button"
    class="icon-button header-trigger"
    aria-label={text.toolbar.view}
    title={text.toolbar.view}
    disabled={!bench.artwork || unavailable}
    popovertarget={id}
  >
    <ToolbarIcon name="view" />
  </button>

  <div class="header-menu quiet-scroll" {id} bind:this={menu} popover="auto">
    <p class="label menu-title" aria-hidden="true">{text.toolbar.view}</p>
    <div role="group" aria-label={text.toolbar.view}>
      {#each views as { value, label, disabled } (value)}
        <button
          class="view-choice"
          type="button"
          disabled={disabled || unavailable}
          aria-pressed={bench.view === value}
          onclick={() => {
            bench.show(value);
            menu?.hidePopover();
            focusCanvas();
          }}
        >
          {label}
        </button>
      {/each}
    </div>
    {#if bench.isFreeform && bench.view === 'stencil'}
      <div class="plate-options" role="group" aria-label={text.printPreview.view}>
        {#each ['top', '3d'] as const as value (value)}
          <button
            class="view-choice"
            type="button"
            aria-pressed={bench.plateView === value}
            disabled={unavailable}
            onclick={() => {
              bench.showPlate(value);
              menu?.hidePopover();
              focusCanvas();
            }}
          >
            {text.printPreview.views[value]}
          </button>
        {/each}
        <label class="view-choice">
          <input type="checkbox" bind:checked={bench.comparePaint} disabled={unavailable} />
          {text.coating.alongside}
        </label>
      </div>
    {/if}
  </div>
</div>

<style>
  .toolbar {
    display: flex;
    gap: 2px;
  }

  .header-menu {
    width: min(225px, calc(100vw - 24px));
    padding: 4px;
  }

  .view-choice {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    min-height: 33px;
    text-align: start;
    background: transparent;
    border: 0;
    font-size: 13px;
  }

  button.view-choice:hover:not(:disabled),
  .view-choice[aria-pressed='true'] {
    background: var(--tint);
    color: var(--tint-text);
  }

  .view-choice[aria-pressed='true'] {
    box-shadow: inset 2px 0 var(--tint-text);
  }

  .view-choice:disabled {
    opacity: 0.45;
  }

  .plate-options {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }
</style>
