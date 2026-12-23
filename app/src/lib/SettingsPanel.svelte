<script lang="ts">
  // The right column: the mode and the settings that shape its results.
  import type { Settings, SizeMode } from './settings';
  import ColourField from './ColourField.svelte';
  import NumberField from './NumberField.svelte';
  import Segmented from './Segmented.svelte';
  import SidebarSection from './SidebarSection.svelte';
  import SupportControls from './SupportControls.svelte';
  import { text } from './text';
  import ToolbarIcon from './ToolbarIcon.svelte';
  import type { Workbench } from './workbench.svelte';

  interface Props {
    bench: Workbench;
    sizeHeading?: HTMLButtonElement | undefined;
    sizeOpen?: boolean;
    frameHeading?: HTMLButtonElement | undefined;
    frameOpen?: boolean;
    placeSupport: () => void;
  }

  let {
    bench,
    sizeHeading = $bindable(),
    sizeOpen = $bindable(false),
    frameHeading = $bindable(),
    frameOpen = $bindable(false),
    placeSupport
  }: Props = $props();

  const s = $derived(bench.settings);
  const set =
    <K extends keyof Settings>(key: K) =>
    (value: Settings[K]): void => {
      bench.change(key, value);
    };
  const chart = $derived(bench.chart);
  const result = $derived(bench.isFreeform ? bench.freeform : chart);
  const source = $derived(bench.source);
  const free = text.freeform;
  const marks = (['none', 'coat', 'number', 'ral'] as const).map((value) => ({
    value,
    label: text.finishing.marks[value]
  }));
  const films = (['none', 'under', 'clip'] as const).map((value) => ({
    value,
    label: text.registration.films[value]
  }));
  const projectModes = $derived([
    {
      value: 'tiles' as const,
      label: text.project.modes.tiles,
      disabled: !!bench.artwork && !source
    },
    { value: 'freeform' as const, label: text.project.modes.freeform }
  ]);
  const sizes = $derived(
    (['natural', 'width', 'height', 'within', 'bed'] as const).map((value: SizeMode) => ({
      value,
      label: free.sizes[value],
      description: `${free.sizes[value]}: ${free.sizeDescriptions[value]}`,
      disabled: value === 'natural' && bench.artwork?.kind === 'picture'
    }))
  );
  const SIZINGS = (['bed', 'pixels', 'canvas'] as const).map((value) => ({
    value,
    label: text.settings.sizings[value]
  }));
</script>

<div class="panel">
  <SidebarSection title={text.project.mode} help={text.help.artwork}>
    {#snippet summary()}{text.project.modes[s.projectMode]}{/snippet}
    <Segmented
      label={text.project.mode}
      options={projectModes}
      value={s.projectMode}
      onpick={bench.chooseMode}
      stretch
    />
    <p class="note">
      {bench.artwork && !source
        ? (bench.notPixelArt ?? text.project.tilesNeedPicture)
        : bench.isFreeform
          ? bench.artwork?.kind === 'svg'
            ? text.project.pixelArtNote
            : text.project.freeformNote
          : text.project.tilesNote}
    </p>
  </SidebarSection>

  {#if bench.isFreeform}
    <SidebarSection title={free.size} bind:heading={sizeHeading} bind:open={sizeOpen}>
      {#snippet summary()}{free.sizes[s.sizeMode]}{/snippet}
      <Segmented
        label={free.size}
        options={sizes}
        value={s.sizeMode}
        onpick={set('sizeMode')}
        stretch
      >
        {#snippet content(value: SizeMode, label: string)}
          {#if value === 'natural'}{label}{:else}<ToolbarIcon name={`size-${value}`} />{/if}
        {/snippet}
      </Segmented>
      {#if s.sizeMode === 'natural'}
        <p class="note">{free.naturalSize}</p>
      {:else if s.sizeMode === 'bed'}
        <p class="note">{text.help.freeformBed}</p>
      {:else}
        <div class="pair">
          {#if s.sizeMode !== 'height'}
            <NumberField
              label={text.settings.width}
              value={s.artWidthMm}
              onchange={set('artWidthMm')}
            />
          {/if}
          {#if s.sizeMode !== 'width'}
            <NumberField
              label={text.settings.height}
              value={s.artHeightMm}
              onchange={set('artHeightMm')}
            />
          {/if}
        </div>
        {#if s.sizeMode === 'within'}
          <p class="note">{free.sizeDescriptions.within}</p>
        {/if}
      {/if}
      {#if bench.valid && result}
        <p class="note" class:pending={!bench.current}>
          {text.help.resulting(result.widthMm, result.heightMm)}
        </p>
      {/if}
    </SidebarSection>
  {:else}
    <SidebarSection
      title={text.help.sizing}
      help={text.help[s.sizing] + ' ' + text.help.web}
      bind:heading={sizeHeading}
      bind:open={sizeOpen}
    >
      {#snippet summary()}{text.settings.sizings[s.sizing]}{/snippet}
      <Segmented
        label={text.settings.sizing}
        options={SIZINGS}
        value={s.sizing}
        stretch
        onpick={bench.pickSizing}
      />
      {#if s.sizing === 'canvas'}
        <div class="pair">
          <NumberField
            label={text.settings.width}
            value={s.canvasWidthMm}
            onchange={set('canvasWidthMm')}
          />
          <NumberField
            label={text.settings.height}
            value={s.canvasHeightMm}
            onchange={set('canvasHeightMm')}
          />
        </div>
      {:else if s.sizing === 'pixels'}
        <p class="note">
          {source
            ? text.settings.pixelNote(source.pixelsX, source.pixelsY)
            : text.settings.pixelNoteEmpty}
        </p>
      {/if}
      <div class="pair">
        {#if s.sizing !== 'bed'}
          <NumberField
            label={text.settings.tile}
            value={s.tileMm}
            step={0.5}
            onchange={set('tileMm')}
          />
        {/if}
        <NumberField
          label={text.settings.line}
          value={s.lineMm}
          step={0.1}
          onchange={set('lineMm')}
        />
      </div>
      {#if s.sizing === 'bed' && bench.current && bench.valid && chart}
        <p class="note">{text.settings.fittedTile(chart.tileMm)}</p>
      {/if}
      {#if bench.current && bench.valid && result}
        <p class="note">{text.help.resulting(result.widthMm, result.heightMm)}</p>
      {/if}
      {#if chart}
        <p class="note">{text.settings.rounded(Math.round(s.dpi), chart.tileMm, chart.lineMm)}</p>
        {#if chart.linePx === 0}
          <p class="notice">{text.settings.noLines}</p>
        {:else if chart.lineMm < bench.minWebMm}
          <p class="notice">{text.settings.thinLines(bench.minWebMm)}</p>
        {/if}
        {#if chart.tileMm < bench.minTileMm}
          <p class="notice">
            {s.sizing === 'bed'
              ? text.settings.smallFittedTiles(bench.minTileMm)
              : text.settings.smallTiles(bench.minTileMm)}
          </p>
        {/if}
      {/if}
    </SidebarSection>
  {/if}

  {#if bench.isFreeform}
    <SidebarSection title={text.supports.heading} help={text.help.supports}>
      {#snippet summary()}{text.supports.kinds[bench.supportKind]}{/snippet}
      <SupportControls {bench} {placeSupport} />
    </SidebarSection>
  {/if}

  <SidebarSection
    title={bench.isFreeform ? text.help.plateDetails : text.settings.stencils}
    help={bench.isFreeform ? text.help.frame : undefined}
    bind:heading={frameHeading}
    bind:open={frameOpen}
  >
    <div class="pair">
      <NumberField
        label={text.settings.thickness}
        value={s.thicknessMm}
        step={0.1}
        onchange={set('thicknessMm')}
      />
      {#if bench.isFreeform}
        <NumberField label={free.margin} value={s.marginMm} step={0.5} onchange={set('marginMm')} />
      {/if}
    </div>
    {#if bench.isFreeform}
      <label class="check-option">
        <input
          type="checkbox"
          checked={s.registrationClearanceMm !== null}
          onchange={bench.toggleFrame}
        />
        {text.registration.enable}
      </label>
      {#if s.registrationClearanceMm !== null}
        <NumberField
          label={text.registration.clearance}
          value={s.registrationClearanceMm}
          step={0.05}
          onchange={set('registrationClearanceMm')}
        />
        <div class="pair">
          <NumberField
            label={text.registration.rim}
            value={s.registrationRimMm}
            step={0.5}
            onchange={set('registrationRimMm')}
          />
          <NumberField
            label={text.registration.extraHeight}
            value={s.registrationExtraHeightMm ?? 0}
            step={0.1}
            onchange={set('registrationExtraHeightMm')}
          />
        </div>
        <p class="note">{text.registration.dimensionsNote}</p>
        <h2 class="label">{text.registration.film}</h2>
        <Segmented
          label={text.registration.film}
          options={films}
          value={s.film}
          onpick={bench.setFilm}
          stretch
          wrap
        />
        {#if s.film !== 'none'}
          <p class="note">{text.registration.filmUse[s.film]}</p>
        {/if}
        {#if s.film === 'clip'}
          <NumberField
            label={text.registration.clipClearance}
            value={s.clipClearanceMm}
            step={0.05}
            signed
            onchange={set('clipClearanceMm')}
          />
          <p class="note">{text.registration.clipClearanceNote}</p>
        {/if}
      {/if}
    {/if}
  </SidebarSection>

  {#if bench.isFreeform}
    <SidebarSection title={text.help.finishDetails}>
      <h2 class="label">{free.detail}</h2>
      <div class="pair">
        <NumberField label={free.cell} value={s.cellMm} step={0.01} onchange={set('cellMm')} />
        <NumberField
          label={free.patch}
          value={s.minPatchMm2}
          step={0.1}
          onchange={set('minPatchMm2')}
        />
      </div>
      <p class="note">{free.detailNote}</p>
      <h2 class="label">{free.checks}</h2>
      <div class="pair">
        <NumberField label={free.minWeb} value={s.minWebMm} step={0.1} onchange={set('minWebMm')} />
        <NumberField
          label={free.minOpening}
          value={s.minOpeningMm}
          step={0.1}
          onchange={set('minOpeningMm')}
        />
      </div>
      <h2 class="label">{text.finishing.heading}</h2>
      <Segmented
        label={text.finishing.mark}
        options={marks}
        value={s.mark}
        onpick={set('mark')}
        stretch
        wrap
      />
      {#if s.mark !== 'none'}
        <label class="check-option">
          <input
            type="checkbox"
            checked={s.markName}
            onchange={(event) => {
              bench.change('markName', event.currentTarget.checked);
            }}
          />
          {text.finishing.markName}
        </label>
        {#if s.markName}<p class="note">{text.finishing.markNameNote}</p>{/if}
      {/if}
      <div class="pair">
        <NumberField
          label={text.finishing.chamfer}
          step={0.1}
          value={s.chamferMm}
          onchange={set('chamferMm')}
        />
        <NumberField
          label={text.finishing.overlap}
          step={0.1}
          value={s.overlapMm}
          onchange={set('overlapMm')}
        />
      </div>
      <p class="note">{text.finishing.note}</p>
    </SidebarSection>
  {:else}
    <SidebarSection title={text.help.chartDetails}>
      <div class="pair">
        <NumberField label={text.settings.dpi} value={s.dpi} step={50} onchange={set('dpi')} />
      </div>
      <ColourField
        label={text.settings.lineColour}
        value={s.gridColour}
        onchange={set('gridColour')}
      />
    </SidebarSection>
  {/if}
</div>

<style>
  .pending {
    color: var(--text-3);
  }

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
