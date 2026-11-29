<script lang="ts">
  // The floating zoom, reset and help buttons in a corner of a canvas.
  import { text } from './text';

  let {
    zoomIn,
    zoomOut,
    reset,
    resetLabel = text.viewport.reset,
    disabled = false,
    help,
    helpId
  }: {
    zoomIn?: () => void;
    zoomOut?: () => void;
    reset: () => void;
    resetLabel?: string;
    disabled?: boolean;
    /** How to work the canvas, shown on request and read as its description. */
    help: string;
    /** The id the canvas refers to with aria-describedby. */
    helpId: string;
  } = $props();
  let explaining = $state(false);
</script>

<div class="canvas-controls" role="group" aria-label={text.viewport.controls} data-canvas-controls>
  {#if zoomOut}
    <button
      type="button"
      class="control"
      aria-label={text.viewport.zoomOut}
      title={text.viewport.zoomOut}
      {disabled}
      onclick={zoomOut}
    >
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M3 8h10" /></svg>
    </button>
  {/if}
  {#if zoomIn}
    <button
      type="button"
      class="control"
      aria-label={text.viewport.zoomIn}
      title={text.viewport.zoomIn}
      {disabled}
      onclick={zoomIn}
    >
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
        <path d="M3 8h10M8 3v10" />
      </svg>
    </button>
  {/if}
  <button type="button" class="control reset" {disabled} onclick={reset}>{resetLabel}</button>
  <button
    type="button"
    class="control"
    aria-label={text.viewport.helpLabel}
    title={text.viewport.helpLabel}
    aria-expanded={explaining}
    aria-controls={helpId}
    onclick={() => {
      explaining = !explaining;
    }}
    onkeydown={(event) => {
      if (event.key === 'Escape' && explaining) {
        event.stopPropagation();
        explaining = false;
      }
    }}
  >
    ?
  </button>
  <p id={helpId} class="help note" hidden={!explaining}>{help}</p>
</div>

<style>
  .canvas-controls {
    position: relative;
    margin-inline-start: auto;
    display: flex;
    align-items: stretch;
    border: 1px solid var(--line-strong);
    background: var(--panel);
    box-shadow: 0 2px 10px rgb(0 0 0 / 12%);
  }

  .control {
    min-width: 32px;
    min-height: 32px;
    padding: 0 8px;
    display: inline-grid;
    place-items: center;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: 12px;
    font-weight: 650;
  }

  .control + .control {
    border-left: 1px solid var(--line);
  }

  .control:hover:not(:disabled),
  .control[aria-expanded='true'] {
    color: var(--tint-text);
  }

  .control:disabled {
    opacity: 0.45;
  }

  .reset {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
  }

  .help {
    position: absolute;
    right: -1px;
    bottom: calc(100% + 6px);
    width: min(320px, calc(100vw - 40px));
    padding: 9px 11px;
    border: 1px solid var(--line-strong);
    background: var(--panel);
    box-shadow: 0 4px 16px rgb(0 0 0 / 16%);
    white-space: pre-line;
  }

  @media (pointer: coarse) {
    .control {
      min-width: 44px;
      min-height: 44px;
    }
  }
</style>
