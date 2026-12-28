<script lang="ts">
  // The keyed frame of the current mode's stencils, and film round it.
  import NumberField from './NumberField.svelte';
  import Segmented from './Segmented.svelte';
  import type { FrameSettings } from './settings';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  let { bench }: { bench: Workbench } = $props();
  const words = text.registration;
  const frame = $derived(bench.frameSettings);
  const set =
    (key: keyof FrameSettings) =>
    (value: number): void => {
      bench.setFrame({ [key]: value });
    };
  const films = (['none', 'under', 'clip'] as const).map((value) => ({
    value,
    label: words.films[value]
  }));
</script>

<label class="check-option">
  <input
    type="checkbox"
    checked={frame.registrationClearanceMm !== null}
    onchange={bench.toggleFrame}
  />
  {words.enable}
</label>
{#if frame.registrationClearanceMm !== null}
  <NumberField
    label={words.clearance}
    value={frame.registrationClearanceMm}
    step={0.05}
    onchange={set('registrationClearanceMm')}
  />
  <div class="pair">
    <NumberField
      label={words.rim}
      value={frame.registrationRimMm}
      step={0.5}
      onchange={set('registrationRimMm')}
    />
    <NumberField
      label={words.extraHeight}
      value={frame.registrationExtraHeightMm ?? 0}
      step={0.1}
      onchange={set('registrationExtraHeightMm')}
    />
  </div>
  <p class="note">{words.dimensionsNote}</p>
  <h2 class="label">{words.film}</h2>
  <Segmented
    label={words.film}
    options={films}
    value={frame.film}
    onpick={bench.setFilm}
    stretch
    wrap
  />
  {#if frame.film !== 'none'}
    <p class="note">{words.filmUse[frame.film]}</p>
  {/if}
  {#if frame.film === 'clip'}
    <NumberField
      label={words.clipClearance}
      value={frame.clipClearanceMm}
      step={0.05}
      signed
      onchange={set('clipClearanceMm')}
    />
    <p class="note">{words.clipClearanceNote}</p>
  {/if}
{/if}

<style>
  .pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
    align-items: end;
  }

  .check-option {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .check-option input {
    accent-color: var(--tint-text);
  }
</style>
