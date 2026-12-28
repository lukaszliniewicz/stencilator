<script lang="ts">
  import { onMount } from 'svelte';
  import { text } from './text';

  interface Props {
    /** Where the bridge is on the screen. */
    anchor: () => DOMRectReadOnly;
  }

  let { anchor }: Props = $props();
  let hint = $state<HTMLParagraphElement>();
  const GAP = 10;

  // In the top layer, so that the canvas neither clips it nor scales it.
  onMount(() => {
    if (!hint) return;
    hint.showPopover();
    const at = anchor();
    const { width, height } = hint.getBoundingClientRect();
    const left = at.left + (at.width - width) / 2;
    const above = at.top - height - GAP;
    hint.style.left = `${String(Math.max(GAP, Math.min(left, window.innerWidth - width - GAP)))}px`;
    hint.style.top = `${String(above >= GAP ? above : at.bottom + GAP)}px`;
  });
</script>

<!-- For the pointer only: the keyboard moves ends with Move ends in the bridge's editor. -->
<p class="hint" popover="manual" aria-hidden="true" bind:this={hint}>{text.supports.hoverHint}</p>

<style>
  .hint {
    inset: auto;
    margin: 0;
    padding: 4px 8px;
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    font-size: 12px;
    pointer-events: none;
    animation: appear 120ms 250ms backwards;
  }

  @keyframes appear {
    from {
      opacity: 0;
    }
  }
</style>
