<script lang="ts">
  import { onMount, tick } from 'svelte';
  import BackupDialog from './lib/BackupDialog.svelte';
  import Bench from './lib/Bench.svelte';
  import CanvasBar from './lib/CanvasBar.svelte';
  import Files from './lib/Files.svelte';
  import FreeformBench from './lib/FreeformBench.svelte';
  import FreeformFiles from './lib/FreeformFiles.svelte';
  import Modal from './lib/Modal.svelte';
  import NewProject from './lib/NewProject.svelte';
  import PrintBed from './lib/PrintBed.svelte';
  import PrinterDialog from './lib/PrinterDialog.svelte';
  import ProjectBar from './lib/ProjectBar.svelte';
  import ProjectFiles from './lib/ProjectFiles.svelte';
  import SaveNotice from './lib/SaveNotice.svelte';
  import SettingsPanel from './lib/SettingsPanel.svelte';
  import Sidebar from './lib/Sidebar.svelte';
  import { text } from './lib/text';
  import { Theme, type ThemeChoice } from './lib/theme.svelte';
  import ToolbarIcon from './lib/ToolbarIcon.svelte';
  import { fileKind, type Preset, Workbench } from './lib/workbench.svelte';
  import {
    type ReplacementTarget,
    suggestedTitle,
    TITLE_LIMIT,
    Workspace
  } from './lib/workspace.svelte';
  import type { SavedProject } from './lib/workspace-store';

  type Panel = 'canvas' | 'artwork' | 'settings';
  type PickerUse = 'new' | 'replace' | 'incoming';
  type Popup =
    | 'projects'
    | 'rename'
    | 'remove'
    | 'incoming'
    | 'replace-text'
    | 'printer'
    | 'profiles'
    | 'backup';

  const theme = new Theme();
  const bench = new Workbench();
  const workspace = new Workspace(bench);
  const words = text.workspace;
  const rasterTypes = 'image/png,image/jpeg,image/webp';
  const artworkTypes = `${rasterTypes},image/svg+xml,.svg`;
  const panels = ['canvas', 'artwork', 'settings'] as const;

  let picker: HTMLInputElement | undefined = $state();
  let projectPicker: HTMLInputElement | undefined = $state();
  let pickUse: PickerUse = 'incoming';
  let pickerTarget: ReplacementTarget | undefined;
  let dragging = $state(false);
  let chosenPreset = $state<Preset>();
  const preset = $derived(chosenPreset ?? workspace.suggestedPreset);
  let panel = $state<Panel>('canvas');
  let sidebarOpen = $state(true);
  const toggleLabel = $derived(sidebarOpen ? words.collapseSidebar : words.expandSidebar);
  let modal = $state<Popup>();
  let incoming = $state.raw<File>();
  let replaceTarget = $state.raw<ReplacementTarget>();
  const replacementChanged = $derived(!workspace.canReplace(replaceTarget));
  const replacementProblem = $derived(workspace.message || bench.problem);
  let search = $state('');
  let rename = $state('');
  let renameFrom = $state.raw<{ id: string; title: string }>();
  let renameNotice = $state('');
  let removeProject = $state.raw<SavedProject>();
  let main: HTMLElement | undefined = $state();
  let projectButton: HTMLButtonElement | undefined = $state();
  const focusProject = (): void => projectButton?.focus();
  let sizeHeading: HTMLButtonElement | undefined = $state();
  let sizeOpen = $state(false);
  let frameHeading: HTMLButtonElement | undefined = $state();
  let frameOpen = $state(false);
  const active = $derived(!!workspace.id && !workspace.starting);
  const artworkId = $props.id();
  const projects = $derived(
    workspace.projects.filter(({ title }) =>
      title.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase())
    )
  );

  onMount(() => {
    void workspace.initialise();
    return () => {
      workspace.dispose();
    };
  });

  $effect(() => {
    const choice = workspace.themeChoice;
    if (choice) theme.pick(choice);
  });

  $effect(() => {
    if (bench.artworkVersion) panel = 'canvas';
  });

  $effect(() => {
    if (!active) frameOpen = false;
  });

  function pickTheme(choice: ThemeChoice): void {
    void workspace.setTheme(choice);
  }

  function show(which: Popup): void {
    if (which === 'remove') {
      const candidate = workspace.removable;
      if (!candidate) return;
      removeProject = candidate;
    }
    modal = which;
    workspace.message = '';
    if (which === 'projects') search = '';
    if (which === 'rename') {
      renameFrom = { id: workspace.id, title: workspace.title };
      rename = renameFrom.title;
      renameNotice = '';
    }
    if (which === 'incoming' || which === 'replace-text')
      replaceTarget = workspace.replacementTarget;
  }

  function dismiss(): void {
    modal = undefined;
    incoming = undefined;
    replaceTarget = undefined;
    renameFrom = undefined;
    removeProject = undefined;
  }

  function submitRename(event: SubmitEvent): void {
    event.preventDefault();
    if (workspace.id !== renameFrom?.id || workspace.busy) return;
    if (workspace.title !== renameFrom.title) {
      renameFrom = { id: workspace.id, title: workspace.title };
      renameNotice = words.renameChanged(renameFrom.title);
      return;
    }
    workspace.rename(rename);
    dismiss();
  }

  function choose(use: PickerUse): void {
    if (!picker || !workspace.checkCanOpen()) return;
    pickerTarget = use === 'replace' ? workspace.replacementTarget : undefined;
    if (use === 'replace' && !pickerTarget) {
      workspace.message = words.replaceChanged;
      return;
    }
    pickUse = use;
    picker.accept = use === 'incoming' ? `${artworkTypes},.stencilator` : artworkTypes;
    picker.click();
  }

  async function chooseProject(): Promise<void> {
    if (!workspace.checkCanOpen()) return;
    dismiss();
    await tick();
    projectPicker?.click();
  }

  function receive(file: File, use: PickerUse): void {
    if (!workspace.checkCanOpen()) return;
    const kind = fileKind(file);
    if (use === 'replace') {
      if (kind === 'project') workspace.message = words.replaceChooseArtwork;
      else if (!kind) workspace.message = text.errors.notArtwork;
      else if (pickerTarget) void workspace.replace(file, pickerTarget);
    } else if (kind === 'project' || !kind) {
      void workspace.startFile(file);
    } else if (use === 'incoming' && workspace.id && !workspace.starting) {
      incoming = file;
      show('incoming');
    } else {
      // Choosing artwork under a preset, or after picking one, is a choice of that preset;
      // a file dropped on the start screen only meets the suggested one.
      const chosen = use === 'new' || chosenPreset !== undefined;
      void workspace.startFile(file, workspace.starting ? preset : undefined, chosen);
    }
  }

  async function chooseIncoming(target?: ReplacementTarget): Promise<void> {
    const file = incoming;
    if (!file) return;
    const opened = await (target ? workspace.replace(file, target) : workspace.startFile(file));
    if (opened) dismiss();
  }

  function openFiles(): void {
    bench.go('files');
    panel = 'canvas';
    void focusCanvas();
  }

  async function focusCanvas(): Promise<void> {
    panel = 'canvas';
    await tick();
    main?.focus();
  }

  function backToCanvas(): void {
    bench.go('bench');
    void focusCanvas();
  }

  async function editSize(): Promise<void> {
    bench.go('bench');
    panel = 'settings';
    sidebarOpen = true;
    sizeOpen = true;
    await tick();
    sizeHeading?.focus();
    sizeHeading?.scrollIntoView({ block: 'nearest' });
  }

  async function editFrame(): Promise<void> {
    panel = 'settings';
    sidebarOpen = true;
    frameOpen = true;
    await tick();
    frameHeading?.focus();
    frameHeading?.scrollIntoView({ block: 'nearest' });
  }

  const carriesFiles = (event: DragEvent): boolean =>
    event.dataTransfer?.types.includes('Files') ?? false;

  function paste(event: ClipboardEvent): void {
    if (
      modal ||
      event.defaultPrevented ||
      event.target instanceof HTMLInputElement ||
      event.target instanceof HTMLTextAreaElement
    )
      return;
    const file = event.clipboardData?.files[0];
    if (file) {
      event.preventDefault();
      receive(file, 'incoming');
    }
  }

  function drop(event: DragEvent): void {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    dragging = false;
    const file = event.dataTransfer?.files[0];
    if (!modal && file) receive(file, 'incoming');
  }

  function keydown(event: KeyboardEvent): void {
    if (event.defaultPrevented) return;
    const shortcut = (event.ctrlKey || event.metaKey) && !event.altKey;
    const key = event.key.toLowerCase();
    if (shortcut && key === 'o') {
      event.preventDefault();
      if (modal === 'projects') void chooseProject();
      else if (!modal) choose('incoming');
      return;
    }
    if (modal || workspace.busy) return;
    if (event.key === 'Escape' && bench.supportDraft) {
      if (document.querySelector(':popover-open')) return;
      event.preventDefault();
      bench.cancelSupport();
      return;
    }
    if (!shortcut) return;
    switch (key) {
      case 'z':
        if (workspace.starting || event.target instanceof HTMLTextAreaElement) return;
        event.preventDefault();
        if (event.shiftKey) bench.redo();
        else bench.undo();
        break;
      case 'y':
        if (workspace.starting || event.target instanceof HTMLTextAreaElement) return;
        event.preventDefault();
        bench.redo();
        break;
    }
  }
</script>

<svelte:window
  onkeydown={keydown}
  onpaste={paste}
  onfocus={() => void workspace.refresh()}
  ondragenter={(event: DragEvent) => {
    if (!modal && carriesFiles(event)) dragging = true;
  }}
  ondragover={(event: DragEvent) => {
    if (carriesFiles(event)) event.preventDefault();
  }}
  ondragleave={(event: DragEvent) => {
    if (event.relatedTarget === null) dragging = false;
  }}
  ondrop={drop}
/>

<input
  bind:this={picker}
  type="file"
  accept={artworkTypes}
  aria-label={text.picture.fileLabel}
  hidden
  onchange={(event) => {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (file) receive(file, pickUse);
    pickUse = 'incoming';
    pickerTarget = undefined;
  }}
/>
<input
  bind:this={projectPicker}
  type="file"
  accept=".stencilator"
  aria-label={text.project.fileLabel}
  hidden
  onchange={(event) => {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (file) {
      if (fileKind(file) === 'project') void workspace.startFile(file);
      else workspace.message = text.project.wrongFile;
    }
  }}
/>

<div class="app">
  <ProjectBar
    {workspace}
    {theme}
    {pickTheme}
    bind:projectButton
    projects={() => {
      show('projects');
    }}
    files={openFiles}
    printer={() => {
      show('printer');
    }}
    back={backToCanvas}
  />

  {#if workspace.message}<p class="problem" role="alert">{workspace.message}</p>{/if}
  {#if bench.problem}<p class="problem" role="alert">{bench.problem}</p>{/if}
  {#if workspace.starting}
    {#if workspace.storageProblem && !workspace.upgrade}
      <p class="problem" role="alert">{workspace.storageProblem}</p>
    {/if}
    {#if workspace.id || workspace.upgrade}<SaveNotice
        {workspace}
        onRecovered={focusProject}
      />{/if}
    <NewProject
      {workspace}
      {preset}
      choosePreset={(choice: Preset) => {
        chosenPreset = choice;
      }}
      pick={() => {
        choose('new');
      }}
      openSaved={() => {
        show('projects');
      }}
      importProject={() => void chooseProject()}
      onStarted={() => void focusCanvas()}
      resume={() => {
        workspace.starting = false;
        void focusCanvas();
      }}
    />
  {:else}
    <SaveNotice {workspace} onRecovered={focusProject} />
    <div
      class="workspace"
      data-panel={panel}
      class:files={bench.screen === 'files'}
      class:sidebar-closed={!sidebarOpen}
      inert={workspace.busy || bench.opening}
    >
      {#if bench.screen === 'bench'}
        <nav class="narrow-nav" aria-label={words.panelLabel}>
          {#each panels as name (name)}
            <button
              type="button"
              aria-pressed={name === panel}
              aria-controls={`${artworkId}-${name}`}
              onclick={() => {
                panel = name;
              }}
            >
              {words.panels[name]}
            </button>
          {/each}
        </nav>
      {/if}

      <aside class="workspace-sidebar" aria-label={words.sidebar}>
        <div class="panel-switch">
          {#if sidebarOpen}<h2 class="label">{words.panels.artwork}</h2>{/if}
          <button
            type="button"
            class="icon-button"
            aria-label={toggleLabel}
            title={toggleLabel}
            aria-expanded={sidebarOpen}
            aria-controls={`${artworkId}-sidebar`}
            onclick={() => {
              sidebarOpen = !sidebarOpen;
            }}
          >
            <ToolbarIcon name="left-panel" />
          </button>
        </div>
        <div class="sidebar-content quiet-scroll" id={`${artworkId}-sidebar`}>
          <section class="artwork" id={`${artworkId}-artwork`} aria-label={words.panels.artwork}>
            <Sidebar
              {bench}
              dark={theme.dark}
              choose={() => {
                choose('replace');
              }}
              typeText={() => {
                show('replace-text');
              }}
            />
          </section>
          <section class="settings" id={`${artworkId}-settings`} aria-label={words.panels.settings}>
            <h2 class="label">{words.panels.settings}</h2>
            <SettingsPanel
              {bench}
              bind:sizeHeading
              bind:sizeOpen
              bind:frameHeading
              bind:frameOpen
              placeSupport={() => {
                panel = 'canvas';
              }}
            />
          </section>
          {#if bench.version}<p class="engine-version note">{text.engine(bench.version)}</p>{/if}
        </div>
      </aside>

      <main
        class="work quiet-scroll"
        id={`${artworkId}-canvas`}
        aria-label={words.panels.canvas}
        tabindex="-1"
        bind:this={main}
      >
        {#if bench.screen === 'files' && bench.canShowFiles}
          {#snippet sharedFiles()}
            <ProjectFiles
              {workspace}
              changeBed={() => {
                show('printer');
              }}
              changeSize={() => void editSize()}
            />
          {/snippet}
          {#if bench.isFreeform}
            <FreeformFiles {bench} shared={sharedFiles} />
          {:else}
            <Files {bench} dark={theme.dark} shared={sharedFiles} />
          {/if}
        {:else}
          <CanvasBar {bench} />
          {#if bench.view === 'stencil'}
            <PrintBed
              {bench}
              dark={theme.dark}
              download={workspace.download}
              changeBed={() => {
                show('printer');
              }}
              changeSize={() => void editSize()}
              editFrame={() => void editFrame()}
            />
          {:else if bench.isFreeform}
            <FreeformBench {bench} />
          {:else}
            <Bench {bench} />
          {/if}
        {/if}
      </main>
    </div>
  {/if}
</div>

{#if dragging}<div class="drop" aria-hidden="true">{text.freeform.dropping}</div>{/if}

{#if modal === 'projects' || modal === 'rename' || (modal === 'remove' && removeProject)}
  <Modal
    title={modal === 'rename'
      ? words.renameTitle
      : modal === 'remove'
        ? words.removeTitle
        : words.projects}
    {dismiss}
    busy={workspace.busy}
  >
    {#if modal === 'projects'}
      <div class="project-start">
        <button
          type="button"
          class="button primary"
          disabled={workspace.busy || workspace.initialising}
          onclick={() => {
            dismiss();
            workspace.goNew();
          }}
        >
          {words.newProject}
        </button>
        <button
          type="button"
          class="quiet"
          disabled={workspace.busy}
          onclick={() => void chooseProject()}
        >
          {text.project.open}
        </button>
      </div>

      {#if active}
        <div class="current-project">
          <p class="label">{words.current}</p>
          <p><strong>{workspace.title}</strong></p>
          {#if workspace.sample}<p class="note">{words.temporarySample}</p>{/if}
          <div class="button-row">
            {#if workspace.sample}
              <button
                type="button"
                class="quiet"
                disabled={workspace.busy}
                onclick={workspace.keep}
              >
                {words.keep}
              </button>
            {/if}
            <button
              type="button"
              class="quiet"
              disabled={!bench.canSaveProject || workspace.busy}
              onclick={() => {
                dismiss();
                void workspace.download();
              }}
            >
              {text.project.save}
            </button>
            <button
              type="button"
              class="quiet"
              disabled={workspace.busy}
              onclick={() => {
                show('rename');
              }}
            >
              {words.rename}
            </button>
            <button
              type="button"
              class="quiet"
              disabled={workspace.busy || workspace.upgrade || workspace.conflict}
              onclick={async () => {
                if (await workspace.copy()) {
                  dismiss();
                  await focusCanvas();
                }
              }}
            >
              {words.duplicate}
            </button>
            <button
              type="button"
              class="quiet"
              disabled={!workspace.removable || workspace.busy}
              onclick={() => {
                show('remove');
              }}
            >
              {words.remove}
            </button>
          </div>
        </div>
      {/if}

      {#if workspace.projects.length}
        <input
          type="search"
          class="field-input"
          aria-label={words.search}
          placeholder={words.search}
          bind:value={search}
          disabled={workspace.busy}
        />
      {/if}
      {#if projects.length}
        <ul class="project-list quiet-scroll">
          {#each projects as project (project.id)}
            <li>
              <button
                type="button"
                disabled={workspace.busy}
                aria-current={project.id === workspace.id ? 'true' : undefined}
                onclick={async () => {
                  if (await workspace.openSaved(project.id)) {
                    dismiss();
                    await focusCanvas();
                  }
                }}
              >
                <strong>{project.title}</strong>
                <span class="note">
                  {words.edited(text.project.modes[project.mode], project.editedAt)}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {:else if search.trim() || !active || !workspace.sample}
        <p class="note">{search.trim() ? words.noMatches : words.noProjects}</p>
      {/if}
      <div class="button-row">
        <button
          type="button"
          class="quiet"
          disabled={workspace.busy}
          onclick={() => {
            show('backup');
          }}
        >
          {text.backup.open}
        </button>
      </div>
      <p class="note">{words.local}</p>
      {#if workspace.message || bench.problem}
        <p class="notice" role="alert">{workspace.message || bench.problem}</p>
      {/if}
    {:else if modal === 'rename'}
      <form class="dialog-form" onsubmit={submitRename}>
        <label class="dialog-field">
          <span class="label">{words.nameLabel}</span>
          <input
            type="text"
            class="field-input"
            required
            maxlength={TITLE_LIMIT}
            bind:value={rename}
          />
        </label>
        {#if renameNotice}<p class="notice" role="alert">{renameNotice}</p>{/if}
        <div class="button-row">
          <button
            type="submit"
            class="button primary"
            disabled={!rename.trim() || workspace.busy || workspace.id !== renameFrom?.id}
          >
            {words.saveName}
          </button>
          <button
            type="button"
            class="quiet"
            onclick={() => {
              show('projects');
            }}
          >
            {words.cancel}
          </button>
        </div>
      </form>
    {:else if removeProject}
      {@const current = workspace.removable === removeProject}
      <p>{words.removeConfirm(removeProject.title)}</p>
      <div class="button-row">
        <button
          type="button"
          class="button primary"
          disabled={workspace.busy || !current}
          onclick={async () => {
            if (removeProject && (await workspace.remove(removeProject))) dismiss();
          }}
        >
          {words.removeButton}
        </button>
        <button
          type="button"
          class="quiet"
          disabled={workspace.busy}
          onclick={() => {
            show('projects');
          }}
        >
          {words.cancel}
        </button>
      </div>
      {#if !current}
        <p class="notice" role="alert">{words.removeChanged}</p>
      {:else if workspace.message}
        <p class="notice" role="alert">{workspace.message}</p>
      {/if}
    {/if}
  </Modal>
{:else if modal === 'incoming' && incoming}
  <Modal title={words.broughtIn(suggestedTitle(incoming))} {dismiss} busy={workspace.busy}>
    <p>{words.incomingHelp(workspace.title)}</p>
    <div class="button-row">
      <button
        type="button"
        class="button primary"
        disabled={workspace.busy}
        onclick={() => void chooseIncoming()}
      >
        {words.separate}
      </button>
      <button
        type="button"
        class="button"
        disabled={!workspace.canOpen || replacementChanged}
        onclick={() => {
          if (replaceTarget) void chooseIncoming(replaceTarget);
        }}
      >
        {words.replaceNow}
      </button>
      <button type="button" class="quiet" disabled={workspace.busy} onclick={dismiss}>
        {words.cancel}
      </button>
    </div>
    {#if replacementChanged}<p class="notice" role="alert">{words.replaceChanged}</p>{/if}
    {#if replacementProblem && (!replacementChanged || replacementProblem !== words.replaceChanged)}
      <p class="notice" role="alert">{replacementProblem}</p>
    {/if}
  </Modal>
{:else if modal === 'replace-text'}
  <Modal title={text.freeform.type} {dismiss} busy={workspace.busy}>
    <p>{words.replaceText(workspace.title)}</p>
    <div class="button-row">
      <button
        type="button"
        class="button primary"
        disabled={!workspace.canOpen || replacementChanged}
        onclick={async () => {
          if (replaceTarget && (await workspace.startText(replaceTarget))) dismiss();
        }}
      >
        {words.replaceNow}
      </button>
      <button type="button" class="quiet" disabled={workspace.busy} onclick={dismiss}>
        {words.cancel}
      </button>
    </div>
    {#if replacementChanged}<p class="notice" role="alert">{words.replaceChanged}</p>{/if}
    {#if replacementProblem && (!replacementChanged || replacementProblem !== words.replaceChanged)}
      <p class="notice" role="alert">{replacementProblem}</p>
    {/if}
  </Modal>
{:else if modal === 'printer' || modal === 'profiles'}
  <PrinterDialog {workspace} {dismiss} profilesFirst={modal === 'profiles'} />
{:else if modal === 'backup'}
  <BackupDialog {workspace} {dismiss} />
{/if}

<style>
  .app {
    min-height: 100dvh;
    height: 100dvh;
    display: flex;
    flex-direction: column;
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    --sidebar-width: 280px;
    grid-template: 'sidebar work' minmax(0, 1fr) / var(--sidebar-width) minmax(0, 1fr);
  }

  .workspace.sidebar-closed {
    --sidebar-width: 46px;
  }

  .workspace-sidebar,
  .work {
    min-width: 0;
    min-height: 0;
  }
  .workspace-sidebar {
    grid-area: sidebar;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--line);
  }
  .sidebar-content {
    overflow-y: auto;
    flex: 1;
  }
  .panel-switch {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 41px;
    padding: 2px 5px 2px 14px;
    border-bottom: 1px solid var(--line-strong);
    background: var(--surface);
  }
  .workspace-sidebar h2 {
    margin: 0;
  }
  .panel-switch h2,
  .settings > h2 {
    color: var(--text);
    font-size: 11px;
    letter-spacing: 0.12em;
  }
  .settings > h2 {
    padding: 11px 14px 10px;
    border-block: 1px solid var(--line-strong);
    background: var(--surface);
  }
  .engine-version {
    padding: 10px 14px;
    color: var(--text-3);
  }
  .sidebar-closed .panel-switch {
    justify-content: center;
    padding-inline: 0;
  }
  @media (min-width: 961px) {
    .sidebar-closed .sidebar-content {
      display: none;
    }
  }
  .work {
    grid-area: work;
    display: flex;
    flex-direction: column;
    overflow: auto;
  }
  .files .settings {
    display: none;
  }

  .narrow-nav {
    display: none;
  }
  .problem {
    padding: 7px 16px;
    border-bottom: 1px solid var(--error-line);
    background: var(--error);
    color: var(--error-text);
    font-size: 13px;
  }

  .drop {
    position: fixed;
    z-index: 2;
    inset: 12px;
    display: grid;
    place-items: center;
    border: 2px dashed var(--tint-text);
    background: color-mix(in srgb, var(--tint) 90%, transparent);
    color: var(--tint-text);
    font: 400 28px/1.2 var(--serif);
    text-align: center;
    pointer-events: none;
  }

  .project-start {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .current-project {
    display: grid;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .project-list {
    margin: 0;
    padding: 0 3px;
    list-style: none;
    max-height: min(46dvh, 410px);
    overflow-y: auto;
  }

  .project-list button {
    display: flex;
    width: 100%;
    justify-content: space-between;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 3px 12px;
    padding: 9px 0;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .project-list button:hover {
    color: var(--tint-text);
  }

  @media (max-width: 960px) {
    .panel-switch,
    .workspace-sidebar h2 {
      display: none;
    }
    .workspace {
      grid-template: 'nav' auto 'panel' minmax(0, 1fr) / minmax(0, 1fr);
    }
    .workspace.files {
      grid-template: 'panel' minmax(0, 1fr) / minmax(0, 1fr);
    }
    .narrow-nav {
      grid-area: nav;
      display: flex;
      flex-wrap: wrap;
      gap: 4px;
      padding: 4px 10px;
      border-bottom: 1px solid var(--line);
    }
    .narrow-nav button {
      min-height: 38px;
      padding: 0 8px;
      background: var(--panel);
      border: 1px solid var(--line);
      font-size: 12px;
    }
    .narrow-nav button[aria-pressed='true'] {
      color: var(--tint-text);
      background: var(--tint);
      border-color: var(--tint-line);
    }
    .workspace-sidebar,
    .work {
      grid-area: panel;
      border: 0;
    }
    .workspace-sidebar {
      width: min(100%, 620px);
      justify-self: center;
    }
    .workspace:not([data-panel='artwork']) .artwork,
    .workspace:not([data-panel='settings']) .settings,
    .workspace[data-panel='canvas'] .workspace-sidebar,
    .workspace:not([data-panel='canvas']) .work,
    .files .workspace-sidebar {
      display: none;
    }
  }
</style>
