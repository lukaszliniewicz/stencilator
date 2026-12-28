<script lang="ts">
  // The registration frame and its film clip, to save on their own.
  import { stencilFileName } from './names';
  import { text } from './text';
  import type { Workbench } from './workbench.svelte';

  let { bench, thickness }: { bench: Workbench; thickness: number } = $props();
  const words = text.registration;
  const frame = $derived(bench.frame);
  const clip = $derived(frame?.film?.clip);
</script>

{#if frame}
  {@const name = stencilFileName(bench.base, frame.file)}
  <div class="frame">
    <div class="about">
      <strong>{words.heading}</strong>
      <p class="note">
        {text.freeform.partSize(frame.width_mm, frame.height_mm, frame.thickness_mm ?? thickness)}
        {#if bench.current && bench.valid}
          · {text.bed.fit[frame.bed_fit]}{/if}
      </p>
    </div>
    <button type="button" class="button" disabled={!bench.ready} onclick={bench.saveFrame}>
      {bench.saving === name ? text.files.saving : words.save}
    </button>
  </div>
  {#if clip}
    {@const clipName = stencilFileName(bench.base, clip.file)}
    <div class="frame">
      <div class="about">
        <strong>{words.clip}</strong>
        <p class="note">
          {text.freeform.partSize(frame.width_mm, frame.height_mm, clip.thickness_mm)} · {words.clipFit(
            clip.clearance_mm
          )}
        </p>
      </div>
      <button type="button" class="button" disabled={!bench.ready} onclick={bench.saveClip}>
        {bench.saving === clipName ? text.files.saving : words.saveClip}
      </button>
    </div>
  {/if}
{/if}

<style>
  .frame {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--line);
  }

  .about {
    flex: 1 1 150px;
    min-width: 0;
    display: grid;
    gap: 3px;
  }
</style>
