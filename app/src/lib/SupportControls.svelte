<script lang="ts">
  import NumberField from './NumberField.svelte';
  import Segmented from './Segmented.svelte';
  import type { Settings } from './settings';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  let { bench, placeSupport }: { bench: Workbench; placeSupport: () => void } = $props();
  const words = text.supports;
  const choices = (['none', 'flat', 'raised'] as const).map((value) => ({
    value,
    label: words.kinds[value]
  }));
  const roofs = ['flat', 'triangular', 'teardrop'] as const;
  const kind = $derived(bench.supportKind);
  const raised = $derived(kind === 'raised');
  const plate = $derived(bench.selectedPlate);
  const list = $derived(bench.supportListDrawing);
  const supports = $derived(list?.supports ?? []);
  const editing = $derived(!!bench.supportDraft || bench.checkingSupport);
  const hasEdits = $derived(
    bench.settings.supportEdits.some((edit) => edit.paint === plate?.colour && edit.kind === kind)
  );
  const missingPaintEdits = $derived(
    bench.settings.supportEdits.filter(
      (edit) => edit.kind === kind && !bench.freeform?.plates.some((p) => p.colour === edit.paint)
    ).length
  );
  const set =
    <K extends keyof Settings>(key: K) =>
    (value: Settings[K]): void => {
      bench.change(key, value);
    };
</script>

<Segmented
  label={words.heading}
  options={choices}
  value={kind}
  onpick={bench.setSupportKind}
  stretch
/>
{#if kind !== 'none'}
  <p class="note">{words.note}</p>
  <label class="connector-option">
    <input
      type="checkbox"
      checked={bench.settings.spreadSupports}
      onchange={(event) => {
        bench.change('spreadSupports', event.currentTarget.checked);
      }}
    />
    {words.spread}
  </label>
  {#if !bench.settings.spreadSupports}<p class="note">{words.legacySpreadNote}</p>{/if}
  {#if raised}
    <details>
      <summary>{words.beamSettings}</summary>
      <div class="fields">
        <NumberField
          label={bench.settings.fitToRoom ? words.widthUpTo : words.width}
          value={bench.settings.connectorWidthMm}
          step={0.1}
          onchange={set('connectorWidthMm')}
        />
        <NumberField
          label={words.clearance}
          value={bench.settings.connectorClearanceMm}
          step={0.1}
          onchange={set('connectorClearanceMm')}
        />
        <NumberField
          label={words.beam}
          value={bench.settings.beamMm}
          step={0.1}
          onchange={set('beamMm')}
        />
        <NumberField
          label={words.warn}
          value={bench.settings.warnSpanMm}
          onchange={set('warnSpanMm')}
        />
        <label class="roof">
          <span class="label">{words.roof}</span>
          <select
            class="field-input"
            value={bench.settings.connectorRoof}
            onchange={(event) => {
              bench.change('connectorRoof', event.currentTarget.value as Settings['connectorRoof']);
            }}
          >
            {#each roofs as roof (roof)}<option value={roof}>{words.roofs[roof]}</option>{/each}
          </select>
        </label>
      </div>
      {#if bench.settings.connectorRoof !== 'flat'}<p class="note">{words.roofNote}</p>{/if}
      <label class="connector-option">
        <input
          type="checkbox"
          checked={bench.settings.fitToRoom}
          onchange={(event) => {
            bench.change('fitToRoom', event.currentTarget.checked);
          }}
        />
        {words.fitToRoom}
      </label>
      <p class="note">{bench.settings.fitToRoom ? words.fitToRoomNote : words.oneSizeNote}</p>
      <label class="connector-option">
        <input
          type="checkbox"
          checked={bench.settings.normalRoof}
          onchange={(event) => {
            bench.change('normalRoof', event.currentTarget.checked);
          }}
        />
        {words.normalRoof}
      </label>
      {#if !bench.settings.normalRoof}<p class="note">{words.legacyRoofNote}</p>{/if}
      <label class="connector-option">
        <input
          type="checkbox"
          checked={bench.settings.smoothJoins}
          onchange={(event) => {
            bench.change('smoothJoins', event.currentTarget.checked);
          }}
        />
        {words.smoothJoins}
      </label>
      {#if !bench.settings.smoothJoins}<p class="note">{words.legacyJoinsNote}</p>{/if}
    </details>
    <label class="connector-option">
      <input
        type="checkbox"
        checked={bench.settings.chamferFeet}
        onchange={(event) => {
          bench.change('chamferFeet', event.currentTarget.checked);
        }}
      />
      {words.chamferFeet}
    </label>
    <p class="note">{words.chamferFeetNote}</p>
    <p class="note">{words.trial}</p>
  {:else}
    <NumberField
      label={words.width}
      value={bench.settings.bridgeWidthMm}
      step={0.1}
      onchange={set('bridgeWidthMm')}
    />
    <label class="connector-option">
      <input
        type="checkbox"
        checked={bench.settings.fillPlates}
        onchange={(event) => {
          bench.change('fillPlates', event.currentTarget.checked);
        }}
      />
      {words.fill}
    </label>
    {#if bench.settings.fillPlates}
      <NumberField
        label={words.fillOverlap}
        value={bench.settings.fillOverlapMm}
        step={0.1}
        onchange={set('fillOverlapMm')}
      />
      <p class="note">{words.fillNote}</p>
    {/if}
  {/if}
  {#if bench.current && missingPaintEdits}
    <p class="notice">{words.missingPaints(missingPaintEdits)}</p>
  {/if}
  {#if plate}
    <div class="editor">
      <h3 class="label">{words.onPlate(plate.paint)}</h3>
      {#if supports.length}
        <ul class="quiet-scroll">
          {#each supports as support, i (i)}
            <li>
              <button
                type="button"
                class="support"
                disabled={!bench.ready || !bench.drawing || editing}
                aria-haspopup="dialog"
                onclick={() => {
                  bench.selectSupport(support);
                  placeSupport();
                }}
              >
                <strong>{words.item(i, raised)}</strong>
                <span class:invalid={!!support.issue} class="note">
                  {support.issue === 'suggestion'
                    ? words.oldRemoval
                    : support.issue
                      ? words.unplaced(1)
                      : support.raised?.roof
                        ? words.roofs[support.raised.roof]
                        : words.span(support.span_mm)}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {:else if list}
        <p class="note">{words.none}</p>
      {/if}
      <div class="button-row">
        <button
          type="button"
          class="button primary"
          disabled={!bench.ready || editing}
          onclick={() => {
            bench.editSupport();
            placeSupport();
          }}
        >
          {words.add}
        </button>
        {#if hasEdits}
          <button
            type="button"
            class="button"
            disabled={!bench.ready || editing}
            onclick={bench.restoreSupports}
          >
            {words.restore}
          </button>
        {/if}
      </div>
    </div>
  {/if}
{/if}

<style>
  .connector-option {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .editor {
    border-top: 1px solid var(--line);
    padding-top: 12px;
    display: grid;
    gap: 8px;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    align-items: end;
  }

  .roof {
    display: grid;
    grid-column: span 2;
    gap: 6px;
  }

  summary {
    cursor: pointer;
    font-size: 13px;
  }

  details[open] .fields,
  details[open] .connector-option,
  details[open] .note {
    margin-top: 8px;
  }

  ul {
    display: grid;
    gap: 4px;
    max-height: 198px;
    overflow: auto;
    list-style: none;
    margin: 0;
    padding: 2px;
  }

  .support {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 4px 8px;
    width: 100%;
    text-align: left;
    padding: 7px 8px;
    border: 1px solid var(--line);
    background: var(--surface);
    font-size: 12px;
  }

  .support:hover:not(:disabled) {
    background: var(--tint);
    border-color: var(--tint-line);
  }

  .invalid {
    color: var(--warn-text);
  }

  .button {
    min-height: 34px;
    padding-inline: 8px;
    font-size: 11px;
  }
</style>
