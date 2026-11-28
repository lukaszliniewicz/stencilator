<script lang="ts">
  import { tick } from 'svelte';
  import { text } from './text';
  import type { Workspace } from './workspace.svelte';

  let { workspace, onRecovered }: { workspace: Workspace; onRecovered: () => void } = $props();
  const words = text.workspace;
  let retrying = $state(false);
  const status = $derived(retrying && workspace.status === 'saving' ? 'failed' : workspace.status);
  const missing = $derived(!workspace.remote);
  const title = $derived(status === 'conflict' && missing ? words.removed : words[status]);

  /**
   * Runs a recovery action without losing keyboard focus: it returns to the button while the
   * notice stays, or moves to the project once the notice has gone. Focus moved elsewhere in
   * the meantime stays where it is.
   */
  async function recover(button: HTMLButtonElement, action: () => Promise<unknown>): Promise<void> {
    const wasFocused = document.activeElement === button;
    try {
      await action();
    } finally {
      await tick();
      const active = document.activeElement;
      if (wasFocused && (active === button || active === document.body || active === null)) {
        if (button.isConnected) button.focus();
        else onRecovered();
      }
    }
  }

  function retry(button: HTMLButtonElement): Promise<void> {
    if (retrying || workspace.busy) return Promise.resolve();
    retrying = true;
    return recover(button, async () => {
      try {
        await workspace.flush();
      } finally {
        retrying = false;
      }
    });
  }
</script>

{#if status === 'failed' || status === 'conflict' || status === 'upgrade'}
  <section class="recovery notice" aria-label={title}>
    <div>
      <p><strong>{title}</strong></p>
      <p>
        {status === 'failed'
          ? words.failedHelp
          : status === 'upgrade'
            ? words.upgradeHelp
            : missing
              ? words.removedHelp
              : words.conflictHelp}
      </p>
      {#if status === 'failed' && workspace.saveProblem}
        <p>{workspace.saveProblem}</p>
      {/if}
    </div>
    <div class="button-row">
      {#if status === 'failed'}
        <button
          type="button"
          class="button"
          aria-disabled={workspace.busy || retrying}
          onclick={(event) => void retry(event.currentTarget)}
        >
          {words.retry}
        </button>
      {:else if status === 'conflict'}
        {#if !missing}
          <button
            type="button"
            class="button"
            disabled={workspace.busy}
            onclick={(event) => void recover(event.currentTarget, workspace.loadRemote)}
          >
            {words.loadNewer}
          </button>
        {/if}
        <button
          type="button"
          class="button primary"
          disabled={workspace.busy}
          onclick={(event) => void recover(event.currentTarget, () => workspace.copy(true))}
        >
          {words.keepCopy}
        </button>
      {:else}
        <button
          type="button"
          class="button"
          onclick={() => {
            window.location.reload();
          }}
        >
          {words.reload}
        </button>
      {/if}
      {#if workspace.id}
        <button
          type="button"
          class="quiet"
          disabled={workspace.busy || !workspace.bench.canSaveProject}
          onclick={() => void workspace.download()}
        >
          {text.project.save}
        </button>
      {/if}
    </div>
  </section>
{/if}

<style>
  .recovery {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 16px;
    border-inline: 0;
    padding-inline: 12px;
  }

  strong {
    font-size: 13px;
  }
</style>
