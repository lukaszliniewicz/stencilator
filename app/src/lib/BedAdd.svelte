<script lang="ts">
  import { text } from './text';

  let {
    bridge,
    frame,
    busy,
    addBridge,
    addFrame,
    editFrame
  }: {
    bridge: boolean;
    frame: boolean;
    busy: boolean;
    addBridge: () => void;
    addFrame: () => void;
    editFrame: () => void;
  } = $props();
  const id = $props.id();
  let root: HTMLDivElement;
  let trigger: HTMLButtonElement;
  let hovered = $state(false);
  let pinned = $state(false);
  const open = $derived(hovered || pinned);

  function close(): void {
    hovered = false;
    pinned = false;
  }

  function choose(action: () => void): void {
    close();
    trigger.focus({ preventScroll: true });
    action();
  }
</script>

<svelte:window
  onpointerdown={(event: PointerEvent) => {
    if (open && !event.composedPath().includes(root)) close();
  }}
  onkeydown={(event: KeyboardEvent) => {
    if (!open || event.key !== 'Escape' || event.defaultPrevented) return;
    if (root.contains(document.activeElement)) {
      event.preventDefault();
      trigger.focus({ preventScroll: true });
    }
    close();
  }}
/>

<div
  class="add"
  role="group"
  aria-label={text.bed.addToPlate}
  bind:this={root}
  onpointerenter={(event) => {
    if (event.pointerType === 'mouse') hovered = true;
  }}
  onpointerleave={() => {
    // Keep the choices visible if the keyboard is moving through them.
    if (root.contains(document.activeElement) && document.activeElement !== trigger) pinned = true;
    hovered = false;
  }}
  onfocusout={(event) => {
    if (!(event.relatedTarget instanceof Node) || !root.contains(event.relatedTarget)) close();
  }}
>
  <button
    type="button"
    class="trigger"
    data-add-print
    bind:this={trigger}
    aria-label={text.bed.addToPlate}
    title={text.bed.addToPlate}
    aria-expanded={open}
    aria-controls={id}
    onclick={() => {
      if (pinned) close();
      else pinned = true;
    }}
  >
    <svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true">
      <path d="M8 3v10M3 8h10" />
    </svg>
  </button>
  <div class="drop" {id} hidden={!open}>
    <div class="choices">
      {#if bridge}
        <button
          type="button"
          disabled={busy}
          onclick={() => {
            choose(addBridge);
          }}
        >
          {text.supports.add}
        </button>
      {/if}
      <button
        type="button"
        disabled={!frame && busy}
        onclick={() => {
          choose(frame ? editFrame : addFrame);
        }}
      >
        {frame ? text.bed.frameSettings : text.bed.addFrame}
      </button>
    </div>
  </div>
</div>

<style>
  .add {
    position: relative;
    align-self: flex-start;
  }
  .trigger {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 1px solid var(--tint-line);
    color: var(--tint-text);
    background: var(--panel);
    box-shadow: 0 2px 10px rgb(0 0 0 / 12%);
  }
  .trigger[aria-expanded='true'] {
    background: var(--tint);
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
  }
  .drop {
    position: absolute;
    inset: 100% auto auto 0;
    padding-block-start: 4px;
    min-width: max-content;
  }
  .choices {
    display: grid;
    border: 1px solid var(--line-strong);
    background: var(--panel);
    box-shadow: 0 4px 14px rgb(0 0 0 / 15%);
  }
  .choices button {
    min-height: 36px;
    padding: 4px 12px;
    border: 0;
    background: transparent;
    font-size: 13px;
    text-align: start;
  }
  .choices button + button {
    border-top: 1px solid var(--line);
  }
  .choices button:hover:not(:disabled),
  .choices button:focus-visible {
    background: var(--tint);
    color: var(--tint-text);
  }
  @media (pointer: coarse) {
    .trigger {
      width: 44px;
    }
    .trigger,
    .choices button {
      min-height: 44px;
    }
  }
</style>
