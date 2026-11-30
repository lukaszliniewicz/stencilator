<script lang="ts">
  import { text } from './text';
  import Toolbar from './Toolbar.svelte';
  import ToolbarIcon from './ToolbarIcon.svelte';
  import { THEMES, type Theme, type ThemeChoice } from './theme.svelte';
  import type { Workspace } from './workspace.svelte';

  let {
    workspace,
    theme,
    pickTheme,
    projectButton = $bindable<HTMLButtonElement | undefined>(),
    projects,
    printer,
    files,
    back
  }: {
    workspace: Workspace;
    theme: Theme;
    pickTheme: (theme: ThemeChoice) => void;
    projectButton: HTMLButtonElement | undefined;
    projects: () => void;
    printer: () => void;
    files: () => void;
    back: () => void;
  } = $props();
  const words = text.workspace;
  const themeId = $props.id();
  let themes: HTMLDivElement | undefined = $state();
  const active = $derived(!!workspace.id && !workspace.starting);
  const inFiles = $derived(workspace.bench.screen === 'files');
</script>

<header class:active class:with-panels={active && !inFiles} class="project-bar">
  <div class="identity">
    <p class="brand">
      <svg width="28" height="28" viewBox="0 0 34 34" aria-hidden="true">
        <path fill="var(--text)" d="M1 1h32v32H1z" />
        <path fill="var(--panel)" d="M6 6h9v9H6zM19 19h9v9h-9z" />
        <path fill="var(--tint-text)" d="M19 6h9v9h-9z" />
      </svg>
      <span>{text.wordmark}.</span>
    </p>

    <button
      type="button"
      class="icon-button"
      bind:this={projectButton}
      aria-haspopup="dialog"
      aria-label={words.projects}
      title={words.projects}
      onclick={projects}
      disabled={workspace.initialising || workspace.busy}
    >
      <ToolbarIcon name="projects" />
    </button>
    {#if active}<p class="project" title={workspace.title}>{workspace.title}</p>{/if}
  </div>

  <div class="operations">
    {#if active}
      <span class="note state" aria-live="polite">{words[workspace.status]}</span>
    {/if}
    <div class="actions">
      {#if active}
        {#if !inFiles}
          <Toolbar bench={workspace.bench} busy={workspace.busy} />
        {/if}
      {/if}
      <button
        type="button"
        class="icon-button"
        aria-haspopup="dialog"
        aria-label={text.printer.title}
        title={text.printer.title}
        onclick={printer}
        disabled={workspace.busy || workspace.initialising}
      >
        <ToolbarIcon name="printer" />
      </button>
      {#if active}
        {@const label = inFiles ? text.toolbar.back : text.toolbar.files}
        <button
          type="button"
          class="icon-button export"
          aria-label={label}
          title={label}
          onclick={inFiles ? back : files}
          disabled={!inFiles && (!workspace.bench.canShowFiles || workspace.busy)}
        >
          <ToolbarIcon name={inFiles ? 'back' : 'export'} />
        </button>
      {/if}
      <button
        type="button"
        class="icon-button header-trigger"
        aria-label={text.theme.label}
        title={text.theme[theme.choice]}
        popovertarget={themeId}
      >
        <ToolbarIcon name={theme.choice} />
      </button>
      <div class="header-menu themes" id={themeId} bind:this={themes} popover="auto">
        <p class="label menu-title" aria-hidden="true">
          {text.theme.label} · {text.theme[theme.choice]}
        </p>
        <div class="theme-choices" role="group" aria-label={text.theme.label}>
          {#each THEMES as choice (choice)}
            <button
              type="button"
              class="icon-button"
              aria-label={text.theme[choice]}
              title={text.theme[choice]}
              aria-pressed={choice === theme.choice}
              onclick={() => {
                pickTheme(choice);
                themes?.hidePopover();
              }}
            >
              <ToolbarIcon name={choice} />
            </button>
          {/each}
        </div>
      </div>
    </div>
  </div>
</header>

<style>
  .project-bar,
  .brand,
  .identity,
  .operations,
  .actions {
    display: flex;
    align-items: center;
  }

  .project-bar {
    flex: none;
    min-height: 58px;
    gap: 14px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }

  .brand {
    flex: none;
    gap: 8px;
    white-space: nowrap;
    font: 25px/1 var(--serif);
  }

  .identity,
  .operations,
  .actions {
    gap: 8px;
    min-width: 0;
  }

  .identity {
    gap: 14px;
  }

  .operations {
    flex: 1;
    min-width: 0;
    gap: 8px;
  }

  .actions {
    flex: none;
    margin-inline-start: auto;
  }

  .project {
    min-width: 0;
    font-weight: 620;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions .export:not(:disabled) {
    color: var(--tint-text);
    background: var(--tint);
    border-color: var(--tint-line);
  }

  .state {
    min-width: 0;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }

  .themes {
    padding: 4px;
  }

  .theme-choices {
    display: flex;
    gap: 3px;
  }

  .theme-choices button[aria-pressed='true'] {
    background: var(--tint);
    color: var(--tint-text);
    box-shadow: inset 0 0 0 1px var(--tint-line);
  }

  @media (max-width: 620px) {
    .project-bar {
      flex-wrap: wrap;
      gap: 6px 8px;
      padding: 6px 10px;
    }
    .brand {
      font-size: 22px;
      gap: 6px;
    }
    .brand svg {
      width: 23px;
      height: 23px;
    }
    .identity {
      gap: 8px;
    }
    .active .identity,
    .active .operations {
      flex-basis: 100%;
    }
    .state {
      font-size: 11px;
    }
  }
</style>
