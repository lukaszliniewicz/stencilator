<script lang="ts">
  import { text } from './text';
  import ToolbarIcon from './ToolbarIcon.svelte';
  import type { Workbench } from './workbench.svelte';

  let { bench, busy }: { bench: Workbench; busy: boolean } = $props();
  const unavailable = $derived(busy || bench.opening);
</script>

<div class="toolbar">
  <button
    type="button"
    class="icon-button"
    aria-label={text.toolbar.undo}
    title={text.toolbar.undo}
    disabled={!bench.canUndo || unavailable}
    onclick={bench.undo}
  >
    <ToolbarIcon name="undo" />
  </button>
  <button
    type="button"
    class="icon-button"
    aria-label={text.toolbar.redo}
    title={text.toolbar.redo}
    disabled={!bench.canRedo || unavailable}
    onclick={bench.redo}
  >
    <ToolbarIcon name="redo" />
  </button>
</div>

<style>
  .toolbar {
    display: flex;
    gap: 2px;
  }
</style>
