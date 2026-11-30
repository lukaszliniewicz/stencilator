<script lang="ts" generics="T extends string">
  import type { Snippet } from 'svelte';
  // A row of buttons of which exactly one is pressed.
  interface Option {
    value: T;
    label: string;
    disabled?: boolean;
    description?: string;
  }

  interface Props {
    label: string;
    options: readonly Option[];
    value: T;
    onpick: (value: T) => void;
    /** Share the width equally, as in the settings panel. */
    stretch?: boolean;
    wrap?: boolean;
    content?: Snippet<[T, string]>;
  }

  let { label, options, value, onpick, stretch = false, wrap = false, content }: Props = $props();
</script>

<div
  class="segmented"
  class:stretch
  class:wrap
  class:icons={!!content}
  role="group"
  aria-label={label}
>
  {#each options as option (option.value)}
    <button
      type="button"
      aria-pressed={option.value === value}
      aria-label={content ? option.label : undefined}
      title={option.description}
      disabled={option.disabled ?? false}
      onclick={() => {
        onpick(option.value);
      }}
    >
      {#if content}{@render content(option.value, option.label)}{:else}{option.label}{/if}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    border: 1px solid var(--line-strong);
  }

  .stretch {
    display: flex;
  }

  .wrap {
    flex-wrap: wrap;
    gap: 3px;
    border: 0;
  }

  button {
    min-height: 32px;
    padding: 0 12px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .stretch button {
    flex: 1;
    min-height: 36px;
    padding: 0 6px;
  }

  .icons button {
    display: inline-grid;
    place-items: center;
    min-width: 0;
  }

  .icons button:first-child {
    flex: 0 0 auto;
  }

  @media (pointer: coarse) {
    .icons button {
      min-height: 44px;
    }
  }

  button + button {
    border-left: 1px solid var(--line-strong);
  }

  .wrap button {
    padding-inline: 8px;
    border: 1px solid var(--line);
    font-size: 10px;
  }

  button:hover:not(:disabled) {
    color: var(--text);
  }

  button[aria-pressed='true'] {
    background: var(--tint);
    color: var(--tint-text);
    box-shadow: inset 0 0 0 1px var(--tint-line);
  }

  button:disabled {
    color: var(--text-3);
    opacity: 0.5;
  }
</style>
