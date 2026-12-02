<script lang="ts">
  import { CAPTION_SPACE } from './bench-space';
  import PaintedResult from './PaintedResult.svelte';
  import Raster from './Raster.svelte';
  import { text } from './text';
  import Viewport from './Viewport.svelte';
  import type { Workbench } from './workbench.svelte';

  let { bench }: { bench: Workbench } = $props();
  const words = text.freeform;
  const PAIR_GAP = 24;
  let room: DOMRectReadOnly | undefined = $state();
  const width = $derived(room?.width ?? 0);
  const summary = $derived(bench.freeform);
  const faded = $derived(!bench.current || !bench.valid || bench.opening);
  const originalAspect = $derived.by(() => {
    // A drawing keeps its own shape, which its pixel-art grid can differ from slightly.
    const original = bench.artwork?.kind === 'picture' ? undefined : summary?.artwork;
    if (original) return original.width / original.height;
    return bench.source ? bench.source.width / bench.source.height : 1;
  });
  const stage = $derived(bench.progress === 'plates' ? words.building : words.finding);
  function fittedWidth(aspect: number, availableWidth: number, extra = 0): number {
    const height = (room?.height ?? 0) - CAPTION_SPACE - extra;
    return Math.max(0, Math.floor(Math.min(availableWidth, height * aspect)));
  }
</script>

{#snippet artwork(available: number)}
  {@const width = fittedWidth(originalAspect, available)}
  <figure class="figure" class:faded={faded && !bench.pictureUrl}>
    <figcaption class="label">{words.artwork}</figcaption>
    <div
      class="picture"
      style:width="{width}px"
      style:height="{width / originalAspect}px"
      style:background={bench.settings.background}
    >
      {#if bench.pictureUrl}
        <img src={bench.pictureUrl} alt={text.picture.alt} />
      {:else if summary?.artwork}
        <Raster preview={summary.artwork} label={words.artworkAlt} />
      {/if}
    </div>
  </figure>
{/snippet}

{#snippet paints(available: number)}
  {#if summary}
    {@const aspect = summary.widthMm / summary.heightMm}
    {@const width = fittedWidth(aspect, available)}
    <figure class="figure" class:faded>
      <figcaption class="label">
        {words.views.chart} · {words.artworkSize(summary.widthMm, summary.heightMm)}
      </figcaption>
      <div class="picture" style:width="{width}px" style:height="{width / aspect}px">
        <Raster preview={summary.painted} label={words.painted} />
      </div>
    </figure>
  {/if}
{/snippet}

{#snippet paintedResult(available: number)}
  {#if summary}
    <PaintedResult
      {summary}
      coats={bench.coatPaths}
      width={fittedWidth(summary.widthMm / summary.heightMm, available, 98)}
      {faded}
    />
  {/if}
{/snippet}

<div class="bench">
  <Viewport bind:room frameKey={[bench.artworkVersion, bench.view].join('-')}>
    {#if bench.view === 'result' && summary}
      {@render paintedResult(width)}
    {:else if bench.view === 'both' && summary}
      {@const half = (width - PAIR_GAP) / 2}
      <div class="pair">
        {@render artwork(half)}
        {@render paints(half)}
      </div>
    {:else if bench.view === 'picture' || !summary}
      {#if bench.pictureUrl || summary?.artwork}
        {@render artwork(width)}
      {:else if bench.progress}
        <p class="note">{stage}</p>
      {/if}
    {:else}
      {@render paints(width)}
    {/if}
  </Viewport>

  <p class="status" role="status">
    {#if bench.opening}
      {text.project.opening}
    {:else if bench.progress}
      {stage}
    {:else if summary}
      {words.summary(
        summary.widthMm,
        summary.heightMm,
        summary.counts.length,
        summary.plates.length,
        summary.cellMm
      )}
    {:else}
      {text.project.freeformNote}
    {/if}
  </p>
</div>

<style>
  .bench {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background-color: var(--surface);
    background-image:
      linear-gradient(var(--grid) 1px, transparent 1px),
      linear-gradient(90deg, var(--grid) 1px, transparent 1px);
    background-size: 20px 20px;
  }

  .pair {
    display: flex;
    justify-content: center;
    gap: 24px;
    align-items: flex-start;
  }

  .figure {
    margin: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    transition: opacity 0.2s 0.15s;
  }

  .figure .label {
    line-height: 18px;
  }

  .picture {
    box-shadow: 0 0 0 1px var(--line);
  }

  .picture img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .faded {
    opacity: 0.4;
  }

  .status {
    padding: 8px 16px;
    border-top: 1px solid var(--line);
    background: var(--panel);
    color: var(--text-2);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
</style>
