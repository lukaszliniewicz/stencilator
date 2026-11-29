<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import NumberField from './NumberField.svelte';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  let {
    bench,
    fallback
  }: {
    bench: Workbench;
    /** Where focus goes afterwards if the control that started placing has gone. */
    fallback: () => HTMLElement | undefined;
  } = $props();
  const words = text.supports;
  const draft = $derived(bench.supportDraft);
  const indices = [0, 1] as const;
  let instructions: HTMLParagraphElement | undefined = $state();
  $effect(() => {
    instructions?.focus({ preventScroll: true });
  });

  // Placing takes the place of the control that started it. When it ends, by Cancel,
  // Escape or Apply, hand focus back unless it has already moved somewhere else.
  const opener = document.activeElement === document.body ? null : document.activeElement;
  onDestroy(() => {
    void tick().then(() => {
      if (document.activeElement && document.activeElement !== document.body) return;
      const back = opener instanceof HTMLElement && usable(opener) ? opener : fallback();
      back?.focus();
    });
  });

  function usable(element: HTMLElement): boolean {
    return (
      element.isConnected && element.getClientRects().length > 0 && !element.matches(':disabled')
    );
  }
</script>

{#if draft}
  <div class="placement">
    <p class="note" tabindex="-1" bind:this={instructions}>{words.placement}</p>
    {#if bench.supportProblem}<p class="notice" role="alert">{bench.supportProblem}</p>{/if}
    <div class="controls">
      <button
        type="button"
        class="button primary"
        disabled={bench.checkingSupport || !bench.ready}
        onclick={bench.applySupport}
      >
        {bench.checkingSupport ? words.checking : words.apply}
      </button>
      <button type="button" class="button" onclick={bench.cancelSupport}>{words.cancel}</button>
      <details>
        <summary>{words.coordinates}</summary>
        <div class="coordinates">
          {#each indices as end (end)}
            {#each indices as axis (axis)}
              <NumberField
                label={words.coordinate(end, axis ? 'Y' : 'X')}
                value={draft.ends[end][axis] / 1000}
                step={0.1}
                disabled={bench.checkingSupport}
                onchange={(value: number) => {
                  bench.setSupportCoordinate(end, axis, value);
                }}
              />
            {/each}
          {/each}
        </div>
      </details>
    </div>
  </div>
{/if}

<style>
  .placement {
    display: grid;
    gap: 6px;
    padding: 8px 12px;
    background: var(--panel);
    border-top: 1px solid var(--line);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: start;
    gap: 6px;
  }

  .controls button {
    min-height: 34px;
    font-size: 11px;
  }

  summary {
    cursor: pointer;
    padding: 7px;
    font-size: 12px;
  }

  .coordinates {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 125px));
    gap: 8px;
    padding: 6px;
  }
</style>
