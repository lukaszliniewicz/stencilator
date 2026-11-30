<script lang="ts">
  import { onDestroy } from 'svelte';
  import NumberField from './NumberField.svelte';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  let {
    bench,
    onclose
  }: {
    bench: Workbench;
    /** Called when placing ends, with the control that had focus when it started. */
    onclose: (opener: Element | null) => void;
  } = $props();
  const words = text.supports;
  const draft = $derived(bench.supportDraft);
  const indices = [0, 1] as const;
  let instructions: HTMLParagraphElement | undefined = $state();
  $effect(() => {
    instructions?.focus({ preventScroll: true });
  });

  // Placing takes the place of the control that started it.
  const opener = document.activeElement === document.body ? null : document.activeElement;
  onDestroy(() => {
    onclose(opener);
  });
</script>

{#if draft}
  <div class="placement" role="group" aria-label={draft.support ? words.move : words.add}>
    <p class="note" tabindex="-1" bind:this={instructions}>{words.placement}</p>
    <p class="note" role="status">
      {bench.supportEndsSet ? words.placed : words.placing(draft.next)}
    </p>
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
    flex: 0 1 470px;
    display: grid;
    gap: 6px;
    max-height: calc(100dvh - 160px);
    overflow: auto;
    padding: 10px 12px;
    border: 1px solid var(--line-strong);
    background: var(--panel);
    box-shadow: 0 6px 20px rgb(0 0 0 / 18%);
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

  @media (pointer: coarse) {
    .controls button {
      min-height: 44px;
    }
  }
</style>
