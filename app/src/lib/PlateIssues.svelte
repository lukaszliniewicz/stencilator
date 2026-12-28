<script lang="ts">
  import type { PlateReport } from '../engine/client';
  import { text } from './text';

  let {
    plate,
    includeFit = true,
    fill = false
  }: { plate: PlateReport; includeFit?: boolean; fill?: boolean } = $props();
  const words = text.freeform;
  const flat = $derived(plate.flat_bridges);
  const raised = $derived(plate.raised_connectors);
  const singlyHeld = $derived(flat?.single_bridge_islands.length ?? 0);
  const singleConnector = $derived(raised?.single_support_islands.length ?? 0);
  const issues = $derived([
    ...(plate.islands.length ? [words.islands(plate.islands.length)] : []),
    ...(singlyHeld ? [words.singleBridgeIslands(singlyHeld)] : []),
    ...(singleConnector ? [text.supports.single(singleConnector)] : []),
    ...(raised?.long_spans ? [text.supports.long(raised.long_spans)] : []),
    ...(plate.unplaced_supports ? [text.supports.unplaced(plate.unplaced_supports)] : []),
    ...(plate.unmatched_suggestions ? [text.supports.unmatched(plate.unmatched_suggestions)] : []),
    ...(plate.thin_webs.length ? [words.thinWebs(plate.thin_webs.length)] : []),
    ...(plate.weakly_held.length ? [words.weaklyHeld(plate.weakly_held.length)] : []),
    ...(plate.narrow_openings.length ? [words.narrowOpenings(plate.narrow_openings.length)] : []),
    ...(plate.mark && !plate.mark.applied ? [text.finishing.markSkipped(plate.mark.text)] : []),
    ...(plate.mark?.name_left_off ? [text.finishing.markSkipped(plate.mark.name_left_off)] : []),
    ...(plate.chamfer_limited ? [text.finishing.chamferLimited] : []),
    ...(plate.overlap_limited ? [fill ? words.fillLimited : text.finishing.overlapLimited] : []),
    ...(includeFit && plate.bed_fit !== 'as-drawn' ? [text.bed.fit[plate.bed_fit]] : [])
  ]);
</script>

{#if flat?.count}
  <p class="note">
    {(plate.fill ? words.flatBridgesFilled : words.flatBridgesAdded)(flat.count, flat.covered_mm2)}
  </p>
{/if}
{#if raised?.count}
  <p class="note">{text.supports.count(raised.count)}</p>
{/if}
{#if issues.length}
  <ul class="issues">
    {#each issues as issue (issue)}
      <li>{issue}</li>
    {/each}
  </ul>
{:else if includeFit}
  <p class="note">{words.noWarnings}</p>
{/if}

<style>
  .issues {
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    list-style: none;
  }

  .issues li {
    padding: 2px 6px;
    border: 1px solid var(--warn-line);
    background: var(--warn);
    color: var(--warn-text);
    font-size: 11px;
  }
</style>
