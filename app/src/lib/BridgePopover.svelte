<script lang="ts">
  import { untrack } from 'svelte';
  import type { RaisedDimensions, SupportDrawing } from '../engine/client';
  import NumberField from './NumberField.svelte';
  import { raisedDimensions } from './settings';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  let {
    bench,
    support,
    index,
    anchor,
    follow,
    dimmed = false,
    preview,
    returnTo,
    keepsOpen
  }: {
    bench: Workbench;
    support: SupportDrawing;
    index: number;
    anchor: () => DOMRectReadOnly;
    /** Calls `place` whenever the bridge moves on the screen, as the 3D view turns. */
    follow?: (place: () => void) => (() => void) | undefined;
    /** Steps out of the way while one of the bridge's ends is dragged. */
    dimmed?: boolean;
    /** Shows a new width on the plate before it is applied. */
    preview?: (width: number) => void;
    /** Where focus goes as the editor closes, when the control that opened it is gone. */
    returnTo?: () => HTMLElement | null | undefined;
    /** Whether a press outside leaves the editor open, as turning the 3D view does. */
    keepsOpen?: (target: Node) => boolean;
  } = $props();

  const words = text.supports;
  const id = $props.id();
  const roofs = ['flat', 'triangular', 'teardrop'] as const;
  const defaults = $derived(raisedDimensions(bench.settings));
  const initial = $derived({
    ...defaults,
    ...support.raised,
    roof: support.raised?.roof ?? 'flat'
  });
  let changes = $state<Partial<RaisedDimensions>>({});
  const values = $derived({ ...initial, ...changes });
  const custom = $derived(
    support.edit !== undefined && !!bench.settings.supportEdits[support.edit]?.raised
  );
  let popover: HTMLDivElement | undefined = $state();
  let heading: HTMLHeadingElement | undefined = $state();

  function place(): void {
    const node = popover;
    if (!node?.matches(':popover-open')) return;
    const bridge = anchor();
    const width = node.getBoundingClientRect().width;
    const gap = 10;
    const { clientWidth, clientHeight } = document.documentElement;
    const onRight = bridge.right + width + 2 * gap <= clientWidth;
    const onLeft = bridge.left - width - 2 * gap >= 0;
    const above = bridge.top - 2 * gap;
    const below = clientHeight - bridge.bottom - 2 * gap;
    let left: number;
    let top: number;

    if (!onRight && !onLeft && Math.max(above, below) >= 140) {
      // Keep the selected feet visible on a narrow display, scrolling the
      // form if it needs more room than there is above or below the bridge.
      const placeBelow = below >= above;
      node.style.maxHeight = `${String(placeBelow ? below : above)}px`;
      left = (bridge.left + bridge.right - width) / 2;
      top = placeBelow
        ? bridge.bottom + gap
        : bridge.top - node.getBoundingClientRect().height - gap;
    } else {
      node.style.removeProperty('max-height');
      const height = node.getBoundingClientRect().height;
      left = Math.max(
        gap,
        Math.min(
          onRight ? bridge.right + gap : bridge.left - width - gap,
          clientWidth - width - gap
        )
      );
      // Beside the bridge, stay above the canvas's zoom buttons rather than cover them.
      const buttons = document.querySelector('[data-canvas-controls]')?.getBoundingClientRect();
      const level = buttons && left < buttons.right && left + width > buttons.left;
      const floor = level ? buttons.top - gap : clientHeight - gap;
      top = Math.min(bridge.top, floor - height);
    }
    left = Math.max(gap, Math.min(left, clientWidth - width - gap));
    top = Math.max(gap, top);
    node.style.left = `${String(left)}px`;
    node.style.top = `${String(top)}px`;
  }

  $effect(() => {
    if (!popover || !heading) return;
    const node = popover;
    const active = document.activeElement;
    const opener =
      (active instanceof HTMLElement || active instanceof SVGElement) && active !== document.body
        ? active
        : undefined;
    node.showPopover();
    untrack(place);
    // Reopening by itself after a move leaves focus wherever the person has put it.
    if (bench.supportChosen || !opener) heading.focus({ preventScroll: true });
    const observer = new ResizeObserver(place);
    observer.observe(node);
    // A manual popover, so that dragging this bridge's feet on the plate keeps it open:
    // the handles stop their own presses. Any other press outside, or Escape, closes it.
    let pressedOutside = false;
    const outside = (event: PointerEvent): void => {
      const target = event.target;
      if (!(target instanceof Node) || node.contains(target) || keepsOpen?.(target)) return;
      pressedOutside = true;
      if (node.matches(':popover-open')) node.hidePopover();
    };
    const escape = (event: KeyboardEvent): void => {
      if (event.key !== 'Escape' || !node.matches(':popover-open')) return;
      event.preventDefault();
      node.hidePopover();
    };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', escape);
    const unfollow = untrack(() => follow?.(place));
    return () => {
      unfollow?.();
      observer.disconnect();
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('keydown', escape);
      // A manual popover does not give focus back by itself. A press outside has put it
      // where the person wanted; otherwise focus left in the editor, or lost with it, goes
      // back to the control that opened it, or to the canvas if the plate is being redrawn.
      const now = document.activeElement;
      if (pressedOutside || (now && now !== document.body && !node.contains(now))) return;
      const back =
        bench.ready && opener?.isConnected && !node.contains(opener) ? opener : returnTo?.();
      back?.focus({ preventScroll: true });
    };
  });

  function keydown(event: KeyboardEvent): void {
    const target = event.target;
    if (
      (event.key !== 'Delete' && event.key !== 'Backspace') ||
      bench.checkingSupport ||
      target instanceof HTMLInputElement ||
      target instanceof HTMLSelectElement
    )
      return;
    event.preventDefault();
    bench.removeSupport(support);
  }

  $effect(() => {
    preview?.(values.width_mm);
  });
</script>

<svelte:window onresize={place} />

<!-- Delete or Backspace, anywhere in the editor but its fields, removes the bridge. -->
<div
  class="bridge-popover quiet-scroll"
  class:dimmed
  role="dialog"
  tabindex="-1"
  aria-labelledby={id}
  popover="manual"
  bind:this={popover}
  onkeydown={keydown}
  ontoggle={(event: ToggleEvent) => {
    if (event.newState === 'closed' && bench.selectedSupport === support) bench.closeSupport();
  }}
>
  <header>
    <h2 {id} tabindex="-1" bind:this={heading}>
      {words.item(index, bench.supportKind === 'raised')}
    </h2>
    <button
      class="icon-button"
      type="button"
      aria-label={text.workspace.close}
      onclick={() => popover?.hidePopover()}
    >
      <span aria-hidden="true">×</span>
    </button>
  </header>
  {#if support.issue}
    <p class="notice">{words.issues[support.issue]}</p>
  {:else if support.span_mm}
    <p class="note">{words.span(support.span_mm)} · {words.dragHint}</p>
  {/if}
  {#if support.raised}
    <div class="dimensions" role="group" aria-label={words.dimensions}>
      <NumberField
        label={words.width}
        value={values.width_mm}
        step={0.1}
        disabled={bench.checkingSupport}
        onchange={(width_mm: number) => {
          changes.width_mm = width_mm;
        }}
      />
      <NumberField
        label={words.clearance}
        value={values.clearance_mm}
        step={0.1}
        disabled={bench.checkingSupport}
        onchange={(clearance_mm: number) => {
          changes.clearance_mm = clearance_mm;
        }}
      />
      <NumberField
        label={words.beam}
        value={values.beam_mm}
        step={0.1}
        disabled={bench.checkingSupport}
        onchange={(beam_mm: number) => {
          changes.beam_mm = beam_mm;
        }}
      />
      <label class="roof">
        <span class="label">{words.roof}</span>
        <select
          class="field-input"
          disabled={bench.checkingSupport}
          value={values.roof}
          onchange={(event) => {
            changes.roof = event.currentTarget.value as RaisedDimensions['roof'];
          }}
        >
          {#each roofs as roof (roof)}<option value={roof}>{words.roofs[roof]}</option>{/each}
        </select>
      </label>
    </div>
    {#if values.roof !== 'flat'}<p class="note">{words.roofNote}</p>{/if}
    {#if custom}
      <button
        type="button"
        class="quiet defaults"
        disabled={bench.checkingSupport}
        onclick={() => {
          changes = defaults;
        }}
      >
        {words.useDefaults}
      </button>
    {/if}
    <div class="button-row">
      <button
        type="button"
        class="button primary"
        disabled={bench.checkingSupport}
        onclick={() => void bench.resizeSupport(support, values, false)}
      >
        {bench.checkingSupport ? words.checking : words.applyThis}
      </button>
      <button
        type="button"
        class="button"
        disabled={bench.checkingSupport}
        title={words.allHelp}
        onclick={() => void bench.resizeSupport(support, values, true)}
      >
        {words.applyAll}
      </button>
    </div>
  {/if}
  {#if bench.supportProblem}
    <p class="notice" role="alert">{bench.supportProblem}</p>
  {/if}
  <div class="bridge-actions">
    {#if support.issue !== 'suggestion'}
      <button
        type="button"
        class="quiet"
        disabled={bench.checkingSupport}
        onclick={() => {
          bench.editSupport(support);
        }}
      >
        {words.move}
      </button>
    {/if}
    <button
      type="button"
      class="quiet remove"
      disabled={bench.checkingSupport}
      title={support.issue === 'suggestion' ? undefined : words.removeKey}
      onclick={() => {
        bench.removeSupport(support);
      }}
    >
      {support.issue === 'suggestion' ? words.discardRemoval : words.remove}
    </button>
  </div>
</div>

<style>
  .bridge-popover {
    position: fixed;
    inset: 0 auto auto 0;
    margin: 0;
    width: min(318px, calc(100% - 20px));
    max-height: calc(100dvh - 20px);
    overflow: auto;
    padding: 12px;
    border: 1px solid var(--line-strong);
    background: var(--panel);
    color: var(--text);
    box-shadow: 0 8px 26px rgb(0 0 0 / 25%);
  }

  .bridge-popover:popover-open {
    display: grid;
    gap: 10px;
  }

  .bridge-popover.dimmed {
    opacity: 0.2;
    pointer-events: none;
    transition: opacity 0.12s;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  h2 {
    font: 19px/1.2 var(--serif);
  }

  header .icon-button {
    width: 30px;
    height: 30px;
    font-size: 23px;
  }

  .dimensions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 10px;
    align-items: end;
  }

  .roof {
    display: grid;
    gap: 6px;
  }

  .roof select {
    padding-inline: 5px;
    min-height: 40px;
  }

  .bridge-actions {
    display: flex;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px;
    border-top: 1px solid var(--line);
    padding-top: 8px;
  }

  .defaults {
    justify-self: start;
  }

  .button,
  .quiet {
    min-height: 34px;
    font-size: 11px;
  }

  .remove {
    margin-inline-start: auto;
    color: var(--error-text);
  }

  @media (pointer: coarse) {
    header .icon-button {
      width: 44px;
      height: 44px;
    }

    .button,
    .quiet {
      min-height: 44px;
    }
  }
</style>
