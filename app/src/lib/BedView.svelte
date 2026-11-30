<script lang="ts">
  import { text } from './text';

  type View = 'top' | '3d';
  let { view, pick }: { view: View; pick: (view: View) => void } = $props();
  const words = text.printPreview;
</script>

<div class="view" role="group" aria-label={text.bed.orientation}>
  <button
    type="button"
    aria-pressed={view === 'top'}
    title={words.viewDescriptions.top}
    onclick={() => {
      pick('top');
    }}
  >
    <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
      <path class="face" d="M4 8h12v12H4z" />
      <path class="x" d="M4 20h17m-3-2 3 2-3 2" />
      <path class="y" d="M4 20V3m-2 3 2-3 2 3" />
    </svg>
    {words.views.top}
  </button>
  <button
    type="button"
    aria-pressed={view === '3d'}
    title={words.viewDescriptions['3d']}
    onclick={() => {
      pick('3d');
    }}
  >
    <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
      <path class="face" d="m12 4 7 4v8l-7 4-7-4V8z" />
      <path d="m5 8 7 4 7-4" />
      <path class="z" d="M12 12V1" />
      <path class="x" d="m12 20 10-6" />
      <path class="y" d="m12 20-10-6" />
      <path d="M12 12v8" />
    </svg>
    {words.views['3d']}
  </button>
</div>

<style>
  .view {
    display: flex;
    border: 1px solid var(--line-strong);
    background: var(--panel);
    box-shadow: 0 2px 10px rgb(0 0 0 / 12%);
  }
  button {
    display: grid;
    justify-items: center;
    gap: 2px;
    min-width: 42px;
    min-height: 44px;
    padding: 4px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: 11px;
    line-height: 1;
  }
  button + button {
    border-inline-start: 1px solid var(--line);
  }
  button:hover,
  button[aria-pressed='true'] {
    color: var(--tint-text);
  }
  button[aria-pressed='true'] {
    background: var(--tint);
    box-shadow: inset 0 -2px var(--tint-text);
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.3;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .face {
    fill: var(--surface);
  }
  .x {
    stroke: light-dark(#b03c40, #f28187);
  }
  .y {
    stroke: light-dark(#437b52, #88c496);
  }
  .z {
    stroke: light-dark(#2b66ad, #74a9ea);
  }
  @media (pointer: coarse) {
    button {
      min-width: 44px;
    }
  }
</style>
