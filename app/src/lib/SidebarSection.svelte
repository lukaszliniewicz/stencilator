<script lang="ts">
  import type { Snippet } from 'svelte';
  import { text } from './text';

  let {
    title,
    help,
    compact = false,
    open = $bindable(false),
    heading = $bindable<HTMLButtonElement>(),
    summary,
    children
  }: {
    title: string;
    help?: string | undefined;
    compact?: boolean;
    open?: boolean;
    heading?: HTMLButtonElement | undefined;
    summary?: Snippet;
    children: Snippet;
  } = $props();

  const id = $props.id();
  let explaining = $state(false);
</script>

<section aria-labelledby={id} class:compact>
  <div class="heading">
    <h2 class:label={compact} class:group={!compact}>
      <button
        type="button"
        {id}
        bind:this={heading}
        aria-controls={id + '-body'}
        aria-expanded={open}
        onclick={() => {
          open = !open;
        }}
      >
        <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
          <path d="m4 2 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.5" />
        </svg>
        {title}
      </button>
    </h2>
    {#if help}
      <button
        type="button"
        class="help"
        aria-label={text.help.about(title)}
        aria-controls={id + '-help'}
        aria-expanded={explaining}
        onclick={() => {
          explaining = !explaining;
        }}
      >
        ?
      </button>
    {/if}
    {#if summary && !open}
      <span class="summary">{@render summary()}</span>
    {/if}
  </div>
  {#if help}
    <p id={id + '-help'} hidden={!explaining} class="note help-copy">{help}</p>
  {/if}
  <div id={id + '-body'} hidden={!open} class="body">{@render children()}</div>
</section>

<style>
  section {
    padding: 4px 14px;
    border-bottom: 1px solid var(--line);
  }

  .heading {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  h2 {
    min-width: 0;
  }

  h2 button {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 0;
    min-height: 40px;
    border: 0;
    background: none;
    font: inherit;
    color: inherit;
    text-align: start;
    text-transform: inherit;
    letter-spacing: inherit;
  }

  .compact h2 button {
    min-height: 34px;
  }

  h2 button:hover,
  .help:hover,
  .help[aria-expanded='true'] {
    color: var(--tint-text);
  }

  h2 svg {
    flex: none;
    color: var(--text-3);
  }

  h2 button[aria-expanded='true'] svg {
    transform: rotate(90deg);
  }

  .help {
    flex: none;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    background: var(--panel);
    color: var(--text-2);
    font-size: 12px;
    font-weight: 650;
  }

  .help-copy {
    padding: 0 0 10px 20px;
  }

  .summary {
    min-width: 0;
    max-width: 45%;
    margin-inline-start: auto;
    color: var(--text-3);
    font-size: 10px;
    text-align: end;
    text-overflow: ellipsis;
    white-space: nowrap;
    overflow: hidden;
  }

  .body:not([hidden]) {
    display: grid;
    gap: 12px;
    padding: 4px 0 12px;
  }

  @media (pointer: coarse) {
    h2 button,
    .compact h2 button {
      min-height: 44px;
    }

    .help {
      position: relative;
      width: 44px;
      height: 44px;
      border-color: transparent;
      background: transparent;
    }

    .help::before {
      content: '';
      position: absolute;
      inset: 8px;
      border: 1px solid var(--line-strong);
      border-radius: 50%;
    }
  }
</style>
