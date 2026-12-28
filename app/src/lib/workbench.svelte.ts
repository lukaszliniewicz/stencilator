/** The open project, live previews, editing history and downloads. */
import { untrack } from 'svelte';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import {
  Engine,
  type ArtworkEdits,
  type ArtworkSource,
  type BedSize,
  type ChartFormat,
  type ChartSummary,
  type Coat,
  type Ends,
  type FileKind,
  type FontSelection,
  type FreeformStage,
  type FreeformSummary,
  type OpenedProject,
  type PlateDrawing,
  type PlateReport,
  type Point,
  type ProjectFont,
  type ProjectMode,
  type RaisedDimensions,
  type RaisedOverrides,
  type SupportDrawing,
  type SupportEdit,
  type SupportKind,
  type TypedText
} from '../engine/client';
import badgeUrl from '../../../fixtures/svg/badge.svg?no-inline';
import { hexToNumber, rgbToHex } from './colour';
import { save } from './download';
import { History } from './history';
import { latest } from './latest';
import { fillPartId, fillPartPaint, type PartId } from './part-id';
import {
  baseName,
  chartFileName,
  platesFileName,
  projectFileName,
  stencilFileName,
  stencilsZipName
} from './names';
import {
  equalSettings,
  fromProjectSettings,
  guessSizing,
  isSkipped,
  newMargin,
  normaliseDefaults,
  raisedDimensions,
  raisedDimensionsFit,
  resizedOverrides,
  sanitise,
  toggledFrame,
  toggledStencil,
  toProjectSettings,
  withFilm,
  type FrameSettings,
  type Settings,
  type TileMargin
} from './settings';
import { readStored } from './storage';
import { text } from './text';
import {
  sameOrigin,
  sameView,
  type PrinterProfile,
  type ProjectView,
  type SavedProject
} from './workspace-store';

export type View = ProjectView['view'];
export type Screen = 'bench' | 'files';
export type Preset = 'pixel' | 'tile' | 'freeform';

interface SupportDraft {
  plate: PlateReport;
  support: SupportDrawing | undefined;
  ends: Ends;
  next: 0 | 1;
}

export interface PrintMeshes {
  plate: Uint8Array;
  frame: Uint8Array | undefined;
  insetMm: number;
}

const SETTINGS_KEY = 'stencilator.settings';
/** Changes closer together than this become one step of undo. */
const RECORD_AFTER_MS = 400;
const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp'];
const TYPES: Record<ChartFormat, string> = {
  png: 'image/png',
  jpeg: 'image/jpeg',
  pdf: 'application/pdf'
};

interface Edit {
  settings: Settings;
  /** The person picked the sizing in Tile sizing, so it stays when the picture is replaced. */
  sizingPicked: boolean;
  typed: TypedText | undefined;
  fonts: FontSelection;
  profileId: string | null;
}

interface Build extends Edit {
  artwork: ArtworkSource;
  serial: number;
}

interface Loaded {
  project: OpenedProject;
  file?: File;
  kind?: FileKind;
}

interface LoadOptions {
  defaults?: Settings;
  preset?: Preset;
  /** The person picked the preset, rather than meeting the suggested one. */
  presetChosen?: boolean;
  replace?: boolean;
  profileId: string | null;
  resume?: { record: SavedProject; profiles: readonly PrinterProfile[] };
}

interface SavedHistory {
  record: Omit<SavedProject, 'file'>;
  history: History<Edit>;
  edit: Edit;
}

const message = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

const sameEnds = (a: Ends | undefined, b: Ends | undefined): boolean =>
  !!a && !!b && ([0, 1] as const).every((i) => a[i][0] === b[i][0] && a[i][1] === b[i][1]);

const sameEdit = (a: Edit, b: Edit): boolean =>
  equalSettings(a.settings, b.settings) &&
  a.sizingPicked === b.sizingPicked &&
  a.typed === b.typed &&
  a.fonts === b.fonts &&
  a.profileId === b.profileId;

const fittedToArtwork = ({ settings, fonts }: Edit): boolean =>
  fonts.files.length > 0 ||
  settings.merges.length > 0 ||
  settings.skipped.length > 0 ||
  settings.stencilCanvasColour ||
  settings.registrationClearanceMm !== null ||
  settings.tileMargin.on ||
  settings.paintOrder.length > 0 ||
  settings.supportEdits.length > 0;

export class Workbench {
  readonly #engine = new Engine();
  readonly #build = latest(async (input: Build) => {
    // An open may have replaced the project while this build was waiting.
    if (this.opening || input.artwork !== this.artwork) return;
    const settings = toProjectSettings(input.settings);
    if (settings.mode === 'tiles') {
      return { mode: settings.mode, summary: await this.#engine.chart(settings) };
    }
    const summary = await this.#engine.freeform(settings, this.#edits(input), (stage) => {
      if (this.#waitingFor(input)) this.progress = stage;
    });
    return { mode: settings.mode, summary };
  });
  readonly #draw = latest((index: number) => this.#engine.plateDrawing(index));
  readonly #drawFill = latest((index: number) => this.#engine.plateDrawing(index, true));
  readonly #paths = latest<undefined, Coat[]>(() => this.#engine.paintPaths());
  #history: History<Edit>;
  readonly #histories = new SvelteMap<string, SavedHistory>();
  #recordTimer: ReturnType<typeof setTimeout> | undefined;
  #buildSerial = 0;
  #nextFontRevision = 0;
  #follow: string | undefined;
  #sizingPicked = false;
  #rememberedColour = $state<string | null>(null);
  #buildProblem = $state('');
  #actionProblem = $state('');
  #drawn = $state.raw<{
    forPlate: PlateReport;
    kind: Settings['supportKind'];
    drawing: PlateDrawing;
  }>();
  #fillDrawn = $state.raw<{ forPlate: PlateReport; drawing: PlateDrawing }>();
  #paintedPaths = $state.raw<{ forBuild: FreeformSummary; coats: Coat[] }>();

  settings: Settings = $state(sanitise(readStored(SETTINGS_KEY)));
  artwork = $state.raw<ArtworkSource>();
  typed = $state.raw<TypedText>();
  fonts: FontSelection = $state.raw({ revision: 0, files: [] });
  profileId = $state<string | null>(null);
  editVersion = $state(0);
  artworkVersion = $state(0);
  pictureUrl = $state('');
  chart = $state.raw<ChartSummary>();
  freeform = $state.raw<FreeformSummary>();
  /** Whether the newest settings have been answered, with a build or a problem. */
  current = $state(false);
  /** Whether the displayed build is the engine's newest and can be exported. */
  valid = $state(false);
  opening = $state(false);
  progress = $state<FreeformStage>();
  saving = $state('');
  view: View = $state('chart');
  plateView = $state<'top' | '3d'>('3d');
  comparePaint = $state(false);
  /** Which printability issues the Top view marks on the plate. */
  highlights = $state({ islands: true, webs: true, weak: true, openings: true });
  /** The plate seated in its frame, or lifted above it, in the 3D view. */
  assembly = $state<'seated' | 'exploded'>('seated');
  /** The frame, its film clip or the selected plate's fill plate on the bed, not the plate itself. */
  bedPart = $state<ProjectView['bedPart']>(null);
  screen: Screen = $state('bench');
  selected = $state(0);
  #support = $state.raw<SupportDrawing>();
  /** A bridge that was just moved, to select again once the plate has been redrawn. */
  #reselect: { plate: string; ends: Ends } | undefined;
  /** Whether the person chose the selected bridge, rather than it being selected again. */
  #chosen = false;
  supportDraft = $state.raw<SupportDraft>();
  supportProblem = $state('');
  checkingSupport = $state(false);
  #supportCheck: Promise<void> | undefined;
  #supportRequest = 0;
  canUndo = $state(false);
  canRedo = $state(false);
  version = $state('');
  minWebMm = $state(0.6);
  minTileMm = $state(2);

  readonly isFreeform = $derived(this.settings.projectMode === 'freeform');
  /** The picture's pixels, or a pixel-art drawing's squares: what tile mode lays tiles on. */
  readonly source = $derived(this.artwork?.kind === 'text' ? undefined : this.artwork?.info);
  /** Why a drawing cannot use tile mode, in the engine's words. */
  readonly notPixelArt = $derived(
    this.artwork?.kind === 'svg' ? this.artwork.notPixelArt : undefined
  );
  readonly fileName = $derived(this.artwork?.kind === 'text' ? '' : (this.artwork?.name ?? ''));
  readonly base = $derived(baseName(this.fileName));
  readonly projectView: ProjectView = $derived({
    view: this.view,
    plateView: this.plateView,
    comparePaint: this.comparePaint,
    selectedColour: this.#rememberedColour,
    bedPart: this.bedPart
  });
  readonly problem = $derived(this.#actionProblem || this.#buildProblem);
  readonly canShowFiles = $derived((this.isFreeform ? this.freeform : this.chart) !== undefined);
  readonly canOpen = $derived(!this.opening && !this.saving);
  readonly ready = $derived(this.canShowFiles && this.current && this.valid && this.canOpen);
  readonly canSaveProject = $derived(this.artwork !== undefined && this.canOpen);
  readonly stencilsPossible = $derived(
    this.isFreeform
      ? this.freeform !== undefined
      : this.chart !== undefined && this.chart.linePx > 0
  );
  readonly colours = $derived(paletteHex(this.isFreeform ? this.freeform : this.chart));
  /** Paints that get no stencil, in either mode. */
  readonly unstencilled = $derived(
    this.colours.filter((colour) => isSkipped(this.settings, colour))
  );
  readonly stencilCount = $derived(this.colours.length - this.unstencilled.length);
  readonly selectedPlate = $derived.by(() => {
    if (!this.isFreeform || this.unstencilled.includes(this.colours[this.selected] ?? '')) return;
    return this.freeform?.plates.find((plate) => plate.paint === this.selected);
  });
  readonly drawing = $derived(
    this.#drawn?.forPlate === this.selectedPlate ? this.#drawn?.drawing : undefined
  );
  readonly fillDrawing = $derived(
    this.#fillDrawn && this.#fillDrawn.forPlate === this.selectedPlate?.fill
      ? this.#fillDrawn.drawing
      : undefined
  );
  /** The part on the bed: the frame, its clip, the selected plate's fill plate, or that plate. */
  readonly bedPartId = $derived<PartId>(
    this.bedPart === 'frame' || this.bedPart === 'clip'
      ? this.bedPart
      : this.bedPart === 'fill' && this.selectedPlate?.fill
        ? fillPartId(this.selected)
        : this.selected
  );
  /** Keep the sidebar list in place while a new drawing for this paint and bridge kind is prepared. */
  readonly supportListDrawing = $derived(
    this.#drawn?.kind === this.settings.supportKind &&
      this.#drawn.forPlate.colour === this.selectedPlate?.colour
      ? this.#drawn.drawing
      : undefined
  );
  readonly coatPaths = $derived(
    this.#paintedPaths?.forBuild === this.freeform ? this.#paintedPaths?.coats : undefined
  );
  readonly supportKind = $derived(this.settings.supportKind);
  /** The frame made for the stencils of the current mode. */
  readonly frame = $derived(this.isFreeform ? this.freeform?.frame : this.chart?.margin?.frame);
  /** What the current mode asks of its frame: tile stencils have one only with a margin. */
  readonly frameSettings = $derived<FrameSettings>(
    this.isFreeform
      ? this.settings
      : this.settings.tileMargin.on
        ? this.settings.tileMargin
        : { ...this.settings.tileMargin, registrationClearanceMm: null }
  );
  readonly supportEndsSet = $derived(
    this.supportDraft?.ends.flat().every((v) => Number.isInteger(v) && Math.abs(v) <= 2 ** 30) ??
      false
  );
  readonly selectedSupport = $derived(
    this.#support && this.drawing?.supports?.includes(this.#support) ? this.#support : undefined
  );

  /** The drawing of a selected plate or of its fill plate, once the engine has drawn it. */
  drawingFor(plate: PlateReport | undefined): PlateDrawing | undefined {
    if (!plate) return;
    if (plate === this.selectedPlate) return this.drawing;
    return plate === this.selectedPlate?.fill ? this.fillDrawing : undefined;
  }

  /** Where a plate or fill plate is among the built plates. */
  #locate(plate: PlateReport): { index: number; fill: boolean } | undefined {
    const plates = this.freeform?.plates ?? [];
    const index = plates.findIndex((built) => built === plate || built.fill === plate);
    return index < 0 ? undefined : { index, fill: plates[index] !== plate };
  }

  constructor() {
    this.#history = new History(this.#snapshot(), sameEdit);
    void this.#engine.about().then(
      (about) => {
        this.version = about.version;
        this.minWebMm = about.minWebMm;
        this.minTileMm = about.minTileMm;
      },
      (error: unknown) => {
        this.#actionProblem = message(error);
      }
    );

    $effect(() => {
      const now = this.#snapshot();
      if (!this.artwork || this.opening) return;
      clearTimeout(this.#recordTimer);
      this.#recordTimer = setTimeout(() => {
        this.#recordTimer = undefined;
        this.#history.record(now);
        this.#syncHistory();
      }, RECORD_AFTER_MS);
    });

    $effect(() => {
      const artwork = this.artwork;
      if (!artwork || this.opening) return;
      const edit = this.#snapshot();
      // A failed open leaves any finished build intact.
      if (untrack(() => this.current)) return;
      const input: Build = { ...edit, artwork, serial: ++this.#buildSerial };
      this.progress = input.settings.projectMode === 'freeform' ? 'paints' : undefined;
      void this.#build(input).then(
        (outcome) => {
          if (outcome.superseded || !outcome.result || !this.#waitingFor(input)) return;
          const { mode, summary } = outcome.result;
          const colour = this.#follow ?? this.#rememberedColour ?? this.colours[this.selected];
          this.#follow = undefined;
          if (mode === 'tiles') this.chart = summary;
          else this.freeform = summary;
          const match = colour ? this.colours.indexOf(colour) : -1;
          if (match >= 0) this.selected = match;
          else {
            const previous = Math.min(this.selected, this.colours.length - 1);
            this.selected =
              mode === 'freeform' && !summary.plates.some((plate) => plate.paint === previous)
                ? (summary.plates[0]?.paint ?? previous)
                : previous;
          }
          this.#rememberedColour = this.colours[this.selected] ?? null;
          this.#buildProblem = '';
          this.progress = undefined;
          this.valid = true;
          this.current = true;
        },
        (error: unknown) => {
          if (!this.#waitingFor(input)) return;
          // Keep the last drawing or chart in view, faded, while the person corrects it.
          this.#buildProblem = message(error);
          this.progress = undefined;
          this.valid = false;
          this.current = true;
        }
      );
    });

    $effect(() => {
      const build = this.freeform;
      if (
        !this.isFreeform ||
        !build ||
        this.coatPaths ||
        !this.ready ||
        this.screen !== 'bench' ||
        !(this.view === 'result' || (this.view === 'stencil' && this.comparePaint))
      )
        return;
      void this.#paths(undefined).then(
        (outcome) => {
          if (!outcome.superseded && this.freeform === build && this.ready) {
            this.#paintedPaths = { forBuild: build, coats: outcome.result };
          }
        },
        (error: unknown) => {
          if (this.freeform === build && this.ready) this.#actionProblem = message(error);
        }
      );
    });

    $effect(() => {
      const plate = this.selectedPlate;
      const kind = this.supportKind;
      if (
        !plate ||
        this.drawing ||
        (kind === 'none' && this.view !== 'stencil') ||
        this.screen !== 'bench' ||
        this.opening ||
        !this.current ||
        !this.valid
      )
        return;
      const index = this.freeform?.plates.indexOf(plate) ?? -1;
      if (index < 0) return;
      void this.#draw(index).then(
        (outcome) => {
          if (!outcome.superseded && this.selectedPlate === plate) {
            this.#drawn = { forPlate: plate, kind, drawing: outcome.result };
            const moved = this.#reselect;
            this.#reselect = undefined;
            if (moved?.plate === plate.colour && !this.supportDraft && !this.checkingSupport) {
              this.#chosen = false;
              this.#support = outcome.result.supports?.find(
                (support) => !support.issue && sameEnds(support.ends, moved.ends)
              );
            }
          }
        },
        (error: unknown) => {
          if (this.current && this.valid && this.selectedPlate === plate && !this.opening) {
            this.#actionProblem = message(error);
          }
        }
      );
    });

    $effect(() => {
      this.#drawFillPlate();
    });
  }

  #drawFillPlate(): void {
    const plate = this.selectedPlate;
    const fill = plate?.fill;
    if (
      !plate ||
      !fill ||
      this.fillDrawing ||
      this.bedPart !== 'fill' ||
      this.view !== 'stencil' ||
      this.screen !== 'bench' ||
      this.opening ||
      !this.current ||
      !this.valid
    )
      return;
    const index = this.freeform?.plates.indexOf(plate) ?? -1;
    if (index < 0) return;
    void this.#drawFill(index).then(
      (outcome) => {
        if (!outcome.superseded && this.selectedPlate?.fill === fill) {
          this.#fillDrawn = { forPlate: fill, drawing: outcome.result };
        }
      },
      (error: unknown) => {
        if (this.current && this.valid && this.selectedPlate?.fill === fill && !this.opening) {
          this.#actionProblem = message(error);
        }
      }
    );
  }

  #snapshot(): Edit {
    return {
      settings: $state.snapshot(this.settings),
      sizingPicked: this.#sizingPicked,
      typed: this.typed,
      fonts: this.fonts,
      profileId: this.profileId
    };
  }

  #edits(edit: Edit): ArtworkEdits {
    return edit.typed ? { typed: edit.typed, fonts: edit.fonts } : { fonts: edit.fonts };
  }

  #waitingFor(input: Build): boolean {
    return !this.opening && this.artwork === input.artwork && this.#buildSerial === input.serial;
  }

  #changing(): void {
    this.#actionProblem = '';
    this.current = false;
    this.#buildSerial++;
    this.editVersion++;
    this.#dropSupport();
  }

  change = <K extends keyof Settings>(key: K, value: Settings[K]): void => {
    if (Object.is(this.settings[key], value)) return;
    this.#changing();
    this.settings[key] = value;
    if (this.#bedPartGone()) this.bedPart = null;
  };

  /** Whether the frame or clip on the bed no longer exists. A fill plate falls back by itself. */
  #bedPartGone(): boolean {
    if (this.bedPart !== 'frame' && this.bedPart !== 'clip') return false;
    const frame = this.frameSettings;
    return (
      frame.registrationClearanceMm === null || (this.bedPart === 'clip' && frame.film !== 'clip')
    );
  }

  pickSizing = (sizing: Settings['sizing']): void => {
    if (sizing === this.settings.sizing) return;
    this.#sizingPicked = true;
    this.change('sizing', sizing);
  };

  chooseMode = (mode: ProjectMode): void => {
    if (mode === 'tiles' && this.artwork && !this.source) return;
    this.change('projectMode', mode);
    if (mode === 'tiles' && this.view === 'result') this.view = 'chart';
  };

  applyBed = (width: number, depth: number, profileId: string | null): void => {
    if (
      width === this.settings.bedWidthMm &&
      depth === this.settings.bedDepthMm &&
      profileId === this.profileId
    )
      return;
    this.#changing();
    this.settings.bedWidthMm = width;
    this.settings.bedDepthMm = depth;
    this.profileId = profileId;
  };

  /** Changes the frame of the current mode. One for tile stencils brings a margin with it. */
  setFrame = (changes: Partial<FrameSettings>): void => {
    if (this.isFreeform) {
      const keys = Object.keys(changes) as (keyof FrameSettings)[];
      if (keys.every((key) => Object.is(this.settings[key], changes[key]))) return;
      this.#changing();
      Object.assign(this.settings, changes);
      if (this.#bedPartGone()) this.bedPart = null;
    } else this.setMargin({ ...changes, on: true });
    // A clip's clearance suits the printer, so it is the same in both modes.
    const { clipClearanceMm } = changes;
    if (clipClearanceMm === undefined) return;
    if (this.isFreeform)
      this.settings.tileMargin = { ...this.settings.tileMargin, clipClearanceMm };
    else this.settings.clipClearanceMm = clipClearanceMm;
  };

  setMargin = (changes: Partial<TileMargin>): void => {
    this.change('tileMargin', { ...this.settings.tileMargin, ...changes });
  };

  toggleFrame = (): void => {
    this.setFrame(toggledFrame(this.frameSettings));
  };

  /** Film needs a wider rim and may need more height, so make room for it as it is chosen. */
  setFilm = (film: FrameSettings['film']): void => {
    if (this.frameSettings.film === film) return;
    this.setFrame(withFilm(this.frameSettings, film, this.settings.thicknessMm));
  };

  setSupportKind = (kind: 'none' | SupportKind): void => {
    if (this.supportKind === kind) return;
    this.#changing();
    this.settings.supportKind = kind;
    if (kind === 'raised' && Number.isFinite(this.settings.thicknessMm)) {
      this.settings.connectorClearanceMm = Math.max(
        this.settings.connectorClearanceMm,
        Math.ceil(this.settings.thicknessMm * 10 + 2) / 10
      );
    }
  };

  changeText = <K extends keyof TypedText>(key: K, value: TypedText[K]): void => {
    if (!this.typed || Object.is(this.typed[key], value)) return;
    this.#changing();
    this.typed = { ...this.typed, [key]: value };
  };

  builtinFont = (name: string): void => {
    const [current] = this.fonts.files;
    if (current?.name === name && !current.data) return;
    this.#replaceFonts([{ name }]);
  };

  addFont = (file: File): void => {
    const fonts =
      this.artwork?.kind === 'svg' ? this.fonts.files.filter(({ name }) => name !== file.name) : [];
    this.#replaceFonts([...fonts, { name: file.name, data: file }]);
  };

  clearFonts = (): void => {
    this.#replaceFonts([]);
  };

  #replaceFonts(files: readonly ProjectFont[]): void {
    this.#changing();
    this.fonts = { revision: ++this.#nextFontRevision, files };
  }

  select = (index: number): void => {
    if (this.selected !== index) this.cancelSupport();
    this.selected = index;
    this.#rememberedColour = this.colours[index] ?? null;
    this.bedPart = null;
  };

  show = (view: View): void => {
    if (view !== 'stencil') this.cancelSupport();
    this.view = view;
  };

  /** Both plate views can select and place bridges, so a draft carries over. */
  showPlate = (view: 'top' | '3d'): void => {
    this.plateView = view;
  };

  go = (screen: Screen): void => {
    if (screen !== 'bench') this.cancelSupport();
    this.screen = screen;
  };

  moveCoat = (offset: -1 | 1): void => {
    if (!this.ready || !this.isFreeform || !this.selectedPlate) return;
    const order = this.freeform?.plates.map((plate) => plate.colour) ?? [];
    const i = order.indexOf(this.selectedPlate.colour);
    const j = i + offset;
    const other = order[j];
    if (i < 0 || other === undefined) return;
    order[j] = this.selectedPlate.colour;
    order[i] = other;
    // A skipped paint can be switched back on later.
    this.change(
      'paintOrder',
      [...order, ...this.settings.paintOrder.filter((c) => !order.includes(c))].slice(0, 256)
    );
  };

  /** Every coat lightest first, the order that covers best, in one step. */
  resetCoats = (): void => {
    if (!this.settings.paintOrder.length && this.settings.coatOrder === 'lightest') return;
    this.#changing();
    this.settings.paintOrder = [];
    this.settings.coatOrder = 'lightest';
  };

  selectSupport = (support: SupportDrawing): void => {
    if (!this.ready || this.supportDraft || this.checkingSupport) return;
    this.screen = 'bench';
    this.view = 'stencil';
    this.bedPart = null;
    this.supportProblem = '';
    this.#chosen = true;
    this.#support = support;
  };

  /** Whether the bridge editor takes focus as it opens: not when it reopens by itself. */
  get supportChosen(): boolean {
    return this.#chosen;
  }

  /** Closes the bridge editor, which also keeps a bridge being moved from reopening it. */
  closeSupport = (): void => {
    this.#reselect = undefined;
    this.#deselect();
  };

  #deselect(): void {
    this.#support = undefined;
    // A check that is still running finishes and reports on the plate instead.
    if (!this.checkingSupport) this.supportProblem = '';
  }

  editSupport = (support?: SupportDrawing): void => {
    const plate = this.selectedPlate;
    if (!this.ready || !plate || this.supportKind === 'none' || this.checkingSupport) return;
    this.screen = 'bench';
    this.view = 'stencil';
    this.bedPart = null;
    this.supportProblem = '';
    this.closeSupport();
    this.supportDraft = {
      plate,
      support,
      ends: support?.ends ?? [
        [NaN, NaN],
        [NaN, NaN]
      ],
      next: 0
    };
  };

  setSupportEnd = (point: Point): void => {
    const draft = this.supportDraft;
    if (!draft || this.checkingSupport) return;
    const ends: Ends = [...draft.ends];
    ends[draft.next] = point;
    this.supportProblem = '';
    this.supportDraft = { ...draft, ends, next: draft.next === 0 ? 1 : 0 };
  };

  /** Puts one end of the draft where it was dragged. */
  setSupportEndAt = (end: 0 | 1, point: Point): void => {
    const draft = this.supportDraft;
    if (!draft || this.checkingSupport) return;
    const ends: Ends = [...draft.ends];
    ends[end] = point;
    const other = end === 0 ? 1 : 0;
    this.supportProblem = '';
    this.supportDraft = {
      ...draft,
      ends,
      next: ends[other].every(Number.isFinite) ? draft.next : other
    };
  };

  setSupportCoordinate = (end: 0 | 1, axis: 0 | 1, mm: number): void => {
    const draft = this.supportDraft;
    if (!draft || this.checkingSupport) return;
    const ends: Ends = [...draft.ends];
    ends[end] = [...ends[end]];
    ends[end][axis] = Math.round(mm * 1000);
    const [first, second] = ends.map((point) => point.every(Number.isFinite));
    this.supportProblem = '';
    this.supportDraft = { ...draft, ends, next: first === second ? draft.next : first ? 1 : 0 };
  };

  cancelSupport = (): void => {
    this.#reselect = undefined;
    this.#dropSupport();
  };

  /** Stops placing or checking a bridge, but still selects a moved one once it is redrawn. */
  #dropSupport(): void {
    this.#supportRequest++;
    this.#deselect();
    this.supportDraft = undefined;
    this.supportProblem = '';
    this.checkingSupport = false;
  }

  applySupport = async (): Promise<void> => {
    const draft = this.supportDraft;
    if (!draft || !this.ready || this.checkingSupport || this.selectedPlate !== draft.plate) return;
    if (!this.supportEndsSet) {
      this.supportProblem = text.supports.bothEnds;
      return;
    }
    const local =
      draft.support?.edit === undefined
        ? undefined
        : this.settings.supportEdits[draft.support.edit]?.raised;
    await this.#startSupportCheck(draft.plate, draft.support, draft.ends, local);
  };

  /**
   * Checks and keeps new ends for a bridge, as dragged on the plate. The selected bridge
   * stays selected; one dragged without its editor open leaves it closed.
   */
  moveSupport = async (support: SupportDrawing, ends: Ends): Promise<void> => {
    const plate = this.selectedPlate;
    if (
      !this.ready ||
      !plate ||
      support.issue ||
      !this.drawing?.supports?.includes(support) ||
      (this.selectedSupport && this.selectedSupport !== support) ||
      this.supportDraft ||
      this.checkingSupport ||
      sameEnds(support.ends, ends)
    )
      return;
    this.supportProblem = '';
    const local =
      support.edit === undefined ? undefined : this.settings.supportEdits[support.edit]?.raised;
    // Plain numbers, since reactive state from a component cannot be posted to the worker.
    const plain: Ends = [
      [ends[0][0], ends[0][1]],
      [ends[1][0], ends[1][1]]
    ];
    if (this.selectedSupport) this.#reselect = { plate: plate.colour, ends: plain };
    await this.#startSupportCheck(plate, support, plain, local);
  };

  resizeSupport = async (
    support: SupportDrawing,
    dimensions: RaisedDimensions,
    all: boolean
  ): Promise<void> => {
    const plate = this.selectedPlate;
    if (
      !this.ready ||
      !plate ||
      !support.raised ||
      this.selectedSupport !== support ||
      this.checkingSupport
    )
      return;
    this.supportProblem = '';
    if (!raisedDimensionsFit(dimensions, this.settings.thicknessMm)) {
      this.supportProblem = text.supports.dimensionRange;
      return;
    }
    const defaults = raisedDimensions(this.settings);
    const saved =
      support.edit === undefined ? undefined : this.settings.supportEdits[support.edit]?.raised;
    if (all) {
      const edits = $state.snapshot(this.settings.supportEdits).flatMap((edit) => {
        if (!edit.raised) return [edit];
        if (sameEnds(edit.ends, edit.original)) return [];
        delete edit.raised;
        return [edit];
      });
      // A width left as drawn on a widened bridge is not one to give every bridge.
      const width =
        dimensions.width_mm === support.raised.width_mm
          ? (saved?.width_mm ?? defaults.width_mm)
          : dimensions.width_mm;
      this.#commitSupportEdits(edits, { ...dimensions, width_mm: width });
      return;
    }
    const local = resizedOverrides(dimensions, support.raised.width_mm, saved, defaults);
    await this.#startSupportCheck(plate, support, support.ends, local);
  };

  #startSupportCheck(
    plate: PlateReport,
    support: SupportDrawing | undefined,
    ends: Ends,
    raised: RaisedOverrides | undefined
  ): Promise<void> | undefined {
    const index = this.freeform?.plates.indexOf(plate) ?? -1;
    if (index < 0) return;
    this.checkingSupport = true;
    this.#supportCheck = this.#checkSupport(++this.#supportRequest, index, support, ends, raised);
    return this.#supportCheck;
  }

  /** Lets a support check that is still running add its edit, so leaving can save it. */
  async settleSupport(): Promise<void> {
    await this.#supportCheck;
  }

  async #checkSupport(
    request: number,
    index: number,
    support: SupportDrawing | undefined,
    ends: Ends,
    raised: RaisedOverrides | undefined
  ): Promise<void> {
    try {
      const issue = await this.#engine.supportIssue(
        index,
        ends,
        support?.edit,
        raised && { ...raised }
      );
      if (this.#supportRequest !== request) return;
      if (issue) this.#refuseSupport(support, text.supports.issues[issue]);
      else this.#storeSupport(support, ends, raised);
    } catch (error) {
      if (this.#supportRequest === request) this.#refuseSupport(support, message(error));
    } finally {
      if (this.#supportRequest === request) this.checkingSupport = false;
    }
  }

  /** Says why a check failed, naming the bridge if its editor was closed in the meantime. */
  #refuseSupport(support: SupportDrawing | undefined, problem: string): void {
    this.#reselect = undefined;
    this.supportProblem = problem;
    if (!support || this.supportDraft || this.selectedSupport === support) return;
    const index = this.drawing?.supports?.indexOf(support) ?? -1;
    if (index >= 0) {
      this.supportProblem = text.supports.unchanged(index, support.raised !== undefined, problem);
    }
  }

  removeSupport = (support: SupportDrawing): void => {
    if (this.ready && this.drawing?.supports?.includes(support)) this.#storeSupport(support);
  };

  restoreSupports = (): void => {
    const paint = this.selectedPlate?.colour;
    if (!this.ready || !paint) return;
    this.#commitSupportEdits(
      this.settings.supportEdits.filter(
        (edit) => edit.paint !== paint || edit.kind !== this.supportKind
      )
    );
  };

  #storeSupport(support: SupportDrawing | undefined, ends?: Ends, raised?: RaisedOverrides): void {
    const paint = this.selectedPlate?.colour;
    const kind = this.supportKind;
    if (!paint || kind === 'none') return;
    const edits = $state.snapshot(this.settings.supportEdits);
    const i = support?.edit;
    const previous = i === undefined ? undefined : edits[i];
    if (support?.issue === 'suggestion' && i !== undefined && previous) {
      const kept = previous.ends
        ? [
            {
              paint,
              kind,
              ends: previous.ends,
              ...(previous.raised ? { raised: previous.raised } : {})
            }
          ]
        : [];
      edits.splice(i, 1, ...kept);
      this.#commitSupportEdits(edits);
      return;
    }
    const original = i === undefined ? support?.ends : previous?.original;
    const next: SupportEdit = {
      paint,
      kind,
      ...(original ? { original } : {}),
      ...(ends ? { ends } : {}),
      ...(ends && raised ? { raised } : {})
    };
    const redundant = !raised && sameEnds(original, ends);
    if (i !== undefined) edits.splice(i, 1, ...(!redundant && (original || ends) ? [next] : []));
    else if (!redundant) edits.push(next);
    else {
      this.cancelSupport();
      return;
    }
    if (edits.length > 512) {
      this.supportProblem = text.supports.tooMany;
      return;
    }
    this.#commitSupportEdits(edits);
  }

  #commitSupportEdits(edits: SupportEdit[], dimensions?: RaisedDimensions): void {
    this.#flush();
    this.#history.record(this.#snapshot());
    this.#changing();
    this.settings.supportEdits = edits;
    if (dimensions) {
      this.settings.connectorWidthMm = dimensions.width_mm;
      this.settings.connectorClearanceMm = dimensions.clearance_mm;
      this.settings.beamMm = dimensions.beam_mm;
      this.settings.connectorRoof = dimensions.roof;
    }
    this.#history.record(this.#snapshot());
    this.#syncHistory();
  }

  merge = (from: string, to: string): void => {
    this.#follow = to;
    this.change('merges', [...this.settings.merges, [from, to]]);
  };

  unmerge = (index: number): void => {
    this.#follow = this.settings.merges[index]?.[0];
    this.change(
      'merges',
      this.settings.merges.filter((_, i) => i !== index)
    );
  };

  toggleStencil = (colour: string): void => {
    this.#changing();
    Object.assign(this.settings, toggledStencil(this.settings, colour));
  };

  open = (file: File, options: LoadOptions): Promise<boolean> => {
    const kind = fileKind(file);
    if (!kind) {
      this.#actionProblem = text.errors.notArtwork;
      return Promise.resolve(false);
    }
    return this.#openSource(
      async () => ({ project: await this.#engine.open(file, kind), file, kind }),
      options
    );
  };

  typeText = (options: LoadOptions): Promise<boolean> =>
    this.#openSource(
      async () => ({ project: await this.#engine.typeText(text.freeform.initialText) }),
      options
    );

  openExample = (options: LoadOptions): Promise<boolean> =>
    this.#openSource(async () => {
      const kind = options.preset === 'freeform' ? 'svg' : 'picture';
      const response = await fetch(kind === 'svg' ? badgeUrl : './examples/fox.png');
      if (!response.ok) throw new Error(text.errors.example);
      const file = new File([await response.blob()], kind === 'svg' ? 'badge.svg' : 'fox.png');
      return { project: await this.#engine.open(file, kind), file, kind };
    }, options);

  rememberHistory(project: SavedProject): void {
    this.#flush();
    const { id, revision, title, editedAt, digest, mode, view, profileId, origin } = project;
    this.#histories.delete(id);
    this.#histories.set(id, {
      record: {
        id,
        revision,
        title,
        editedAt,
        digest,
        mode,
        view,
        profileId,
        ...(origin ? { origin } : {})
      },
      history: this.#history.copy(),
      edit: this.#snapshot()
    });
    // History is only for this session; cap how many inactive artwork/font sets it can hold.
    if (this.#histories.size > 12) {
      const oldest = this.#histories.keys().next().value;
      if (oldest !== undefined) this.#histories.delete(oldest);
    }
  }

  forgetHistory(id: string): void {
    this.#histories.delete(id);
  }

  unlinkDeletedProfiles(ids: ReadonlySet<string>): void {
    if (!ids.size) return;
    const unlink = (edit: Edit): Edit =>
      edit.profileId !== null && ids.has(edit.profileId) ? { ...edit, profileId: null } : edit;
    this.#history.reconcile(unlink);
    if (this.profileId !== null && ids.has(this.profileId)) this.profileId = null;
    for (const saved of this.#histories.values()) {
      saved.history.reconcile(unlink);
      saved.edit = unlink(saved.edit);
    }
    this.#syncHistory();
  }

  #takeHistory({ record, profiles }: NonNullable<LoadOptions['resume']>): SavedHistory | undefined {
    const cached = this.#histories.get(record.id);
    if (!cached) return;
    const previous = cached.record;
    // Removing a printer advances the affected project's revision and clears the link.
    // Keep its edits only if the linked printer is gone and the rest of the record agrees.
    const removedPrinter = previous.profileId;
    const unlinked =
      previous.revision < record.revision &&
      removedPrinter !== null &&
      record.profileId === null &&
      previous.digest === record.digest &&
      previous.editedAt === record.editedAt &&
      previous.title === record.title &&
      previous.mode === record.mode &&
      sameView(previous.view, record.view) &&
      sameOrigin(previous.origin, record.origin) &&
      !profiles.some(({ id }) => id === removedPrinter);
    if (unlinked) this.unlinkDeletedProfiles(new SvelteSet([removedPrinter]));
    this.#histories.delete(record.id);
    return unlinked || previous.revision === record.revision ? cached : undefined;
  }

  async #openSource(load: () => Promise<Loaded>, options: LoadOptions): Promise<boolean> {
    if (!this.canOpen) {
      this.#actionProblem = text.project.openBusy;
      return false;
    }

    this.opening = true;
    this.cancelSupport();
    this.#actionProblem = '';
    try {
      const { project, file, kind } = await load();
      const { source, pictureBytes, fonts } = project;
      const { resume, replace, preset } = options;
      // What tile mode laid tiles on before a replacement, to see whether its kind changes.
      const previous = replace ? this.source : undefined;
      const cached = resume && this.#takeHistory(resume);
      const view = resume?.record.view ?? (replace ? this.projectView : undefined);
      let keepHistory = false;
      if (replace && kind === 'picture' && this.artwork?.kind === 'picture') {
        this.#flush();
        // Undo leaves the replacement picture in place. Even an undone edit must
        // not bring back paint choices, a fitted frame or supports for the old picture.
        keepHistory = !this.#history.some(fittedToArtwork);
      }

      if (this.pictureUrl) URL.revokeObjectURL(this.pictureUrl);
      // A pixel-art drawing is shown as itself; an image needs its type to show an SVG.
      const info = source.kind === 'text' ? undefined : source.info;
      const type = source.kind === 'svg' ? { type: 'image/svg+xml' } : undefined;
      const picture = pictureBytes ? new Blob([pictureBytes.slice()], type) : file;
      this.pictureUrl = info && picture ? URL.createObjectURL(picture) : '';
      this.chart = undefined;
      this.freeform = undefined;
      this.#drawn = undefined;
      this.#paintedPaths = undefined;
      this.#support = undefined;
      this.valid = false;
      this.current = false;
      this.selected = 0;
      this.#rememberedColour = view?.selectedColour ?? null;
      this.#follow = undefined;
      this.#buildProblem = '';
      this.screen = 'bench';
      this.plateView = view?.plateView ?? '3d';
      this.comparePaint = view?.comparePaint ?? false;
      this.bedPart = view?.bedPart ?? null;
      this.view = view?.view === 'bed' ? 'stencil' : (view?.view ?? 'chart');

      if (kind === 'project') this.settings = fromProjectSettings(project.settings);
      else {
        if (!replace && options.defaults) this.settings = { ...options.defaults };
        this.settings.merges = [];
        this.settings.skipped = [];
        this.settings.stencilCanvasColour = false;
        this.settings.registrationClearanceMm = null;
        this.settings.registrationRimMm = 5;
        this.settings.registrationExtraHeightMm = null;
        this.settings.film = 'none';
        this.settings.tileMargin = newMargin(this.settings);
        this.settings.paintOrder = [];
        this.settings.supportEdits = [];
        if (source.kind !== 'picture' && this.settings.sizeMode !== 'bed')
          this.settings.sizeMode = 'natural';
        // A few rectangles are on a grid too, so a drawing follows a preset only when the
        // person picked it, not when it was merely suggested.
        const chosen = source.kind === 'picture' || options.presetChosen ? preset : undefined;
        if (!info) {
          this.settings.projectMode = 'freeform';
          if (source.kind === 'svg' && source.notPixelArt && chosen && chosen !== 'freeform')
            this.#actionProblem = text.project.openedFreeform(source.notPixelArt);
        } else if (!replace) {
          this.settings.sizing =
            chosen === 'pixel'
              ? this.settings.sizing === 'pixels'
                ? 'pixels'
                : 'bed'
              : chosen === 'tile'
                ? 'canvas'
                : guessSizing(info, this.settings);
          if (chosen) this.settings.projectMode = chosen === 'freeform' ? 'freeform' : 'tiles';
          else if (source.kind === 'svg') this.settings.projectMode = 'freeform';
        } else if (
          previous &&
          !this.#sizingPicked &&
          guessSizing(previous, this.settings) !== guessSizing(info, this.settings)
        ) {
          // Pixel art replaced by a photo, or the other way round, gets the sizing of its
          // kind. A sizing picked in Tile sizing stays, and so does one for the same kind.
          this.settings.sizing = guessSizing(info, this.settings);
        }
        if (source.kind === 'text') {
          this.settings.mode = 'colour';
          this.settings.colours = Math.max(2, this.settings.colours);
        }
        // A preset can change the sizing, so check the settings that will actually seed it.
        if (!replace && options.defaults) this.settings = normaliseDefaults(this.settings);
      }
      if (this.settings.projectMode === 'tiles' && this.view === 'result') this.view = 'chart';

      this.artwork = source;
      this.artworkVersion++;
      this.editVersion++;
      if (cached) this.settings = { ...cached.edit.settings };
      if (!replace) this.#sizingPicked = cached?.edit.sizingPicked ?? false;
      if (this.#bedPartGone()) this.bedPart = null;
      if (source.kind === 'picture' && this.settings.sizeMode === 'natural')
        this.settings.sizeMode = 'width';
      this.typed = cached ? cached.edit.typed : source.kind === 'text' ? source.style : undefined;
      if (!keepHistory) this.fonts = cached?.edit.fonts ?? { revision: 0, files: fonts };
      this.profileId = options.profileId;
      if (cached) {
        clearTimeout(this.#recordTimer);
        this.#recordTimer = undefined;
        this.#history = cached.history;
        this.#syncHistory();
      } else if (!keepHistory) this.resetHistory();
      return true;
    } catch (error) {
      this.#actionProblem = message(error);
      return false;
    } finally {
      this.opening = false;
    }
  }

  undo = (): void => {
    if (this.opening || !this.artwork) return;
    this.#flush();
    this.#restore(this.#history.undo());
  };

  resetHistory(): void {
    clearTimeout(this.#recordTimer);
    this.#recordTimer = undefined;
    this.#history = new History(this.#snapshot(), sameEdit);
    this.#syncHistory();
  }

  redo = (): void => {
    if (this.opening || !this.artwork) return;
    this.#flush();
    this.#restore(this.#history.redo());
  };

  #restore(edit: Edit | undefined): void {
    if (edit) {
      this.#changing();
      this.settings = { ...edit.settings };
      this.#sizingPicked = edit.sizingPicked;
      if (this.#bedPartGone()) this.bedPart = null;
      if (this.settings.projectMode === 'tiles' && this.view === 'result') this.view = 'chart';
      this.typed = edit.typed;
      this.fonts = edit.fonts;
      this.profileId = edit.profileId;
    }
    this.#syncHistory();
  }

  /** Records a change still waiting for its pause, so that undo starts from it. */
  #flush(): void {
    if (this.#recordTimer === undefined) return;
    clearTimeout(this.#recordTimer);
    this.#recordTimer = undefined;
    this.#history.record(this.#snapshot());
    this.#syncHistory();
  }

  #syncHistory(): void {
    this.canUndo = this.#history.canUndo;
    this.canRedo = this.#history.canRedo;
  }

  saveChart = (format: ChartFormat, withLines: boolean): Promise<void> => {
    if (!this.ready || this.isFreeform) return Promise.resolve();
    const name = chartFileName(this.base, format, withLines);
    const grid = hexToNumber(this.settings.gridColour);
    return this.#save(name, TYPES[format], () => this.#engine.chartFile(format, grid, withLines));
  };

  saveStencil = (index: number): Promise<void> => {
    const engineName = this.chart?.stencilNames[index];
    if (!this.ready || this.isFreeform || !engineName) return Promise.resolve();
    return this.#save(stencilFileName(this.base, engineName), 'model/stl', () =>
      this.#engine.stencil(index, this.settings.thicknessMm)
    );
  };

  saveStencils = (): Promise<void> => {
    if (!this.ready || this.isFreeform) return Promise.resolve();
    const skip = this.unstencilled.map(hexToNumber);
    return this.#save(stencilsZipName(this.base), 'application/zip', () =>
      this.#engine.stencilsZip(this.settings.thicknessMm, skip)
    );
  };

  savePlates = (format: '3mf' | 'zip'): Promise<void> => {
    if (!this.ready || !this.isFreeform || !this.freeform?.plates.length) return Promise.resolve();
    const threeMf = format === '3mf';
    return this.#save(
      platesFileName(this.base, format),
      threeMf ? 'model/3mf' : 'application/zip',
      () => (threeMf ? this.#engine.threeMf() : this.#engine.platesZip())
    );
  };

  /** Saves a plate, or with `fill` its fill plate, as STL. */
  savePlate = (index: number, fill = false): Promise<void> => {
    const built = this.freeform?.plates[index];
    const plate = fill ? built?.fill : built;
    if (!this.ready || !this.isFreeform || !plate) return Promise.resolve();
    return this.#save(stencilFileName(this.base, plate.stencil), 'model/stl', () =>
      this.#engine.plateFile(index, fill)
    );
  };

  saveFrame = (): Promise<void> => {
    const frame = this.frame;
    if (!this.ready || !frame) return Promise.resolve();
    return this.#save(stencilFileName(this.base, frame.file), 'model/stl', () =>
      this.#engine.frameFile()
    );
  };

  saveClip = (): Promise<void> => {
    const clip = this.frame?.film?.clip;
    if (!this.ready || !clip) return Promise.resolve();
    return this.#save(stencilFileName(this.base, clip.file), 'model/stl', () =>
      this.#engine.clipFile()
    );
  };

  async printMeshes(plate: PlateReport): Promise<PrintMeshes | undefined> {
    const build = this.freeform;
    if (!this.ready || !build) return;
    const found = this.#locate(plate);
    if (!found) return;
    const serial = this.#buildSerial;
    const [mesh, frame] = await Promise.all([
      this.#engine.plateFile(found.index, found.fill),
      build.frame ? this.#engine.frameFile() : undefined
    ]);
    if (serial !== this.#buildSerial || this.opening) return;
    return {
      plate: mesh,
      frame,
      insetMm: build.frame ? (build.frame.width_mm - plate.width_mm) / 2 : 0
    };
  }

  showBedPart = (part: PartId): void => {
    if (part === 'frame' || part === 'clip') {
      this.cancelSupport();
      this.bedPart = part;
      // The list shows the last build's parts, so one may be on its way out.
      if (this.#bedPartGone()) this.bedPart = null;
    } else if (typeof part === 'string') {
      // A fill plate has no bridges, so none of its plate's stays chosen.
      this.cancelSupport();
      this.select(fillPartPaint(part));
      this.bedPart = 'fill';
    } else this.select(part);
  };

  async bedMesh(part: PartId): Promise<Uint8Array | undefined> {
    if (!this.ready) return;
    const serial = this.#buildSerial;
    let mesh: Uint8Array | undefined;
    if (part === 'frame') mesh = await this.#engine.frameFile();
    else if (part === 'clip') mesh = await this.#engine.clipFile();
    else if (!this.isFreeform) {
      mesh = await this.#engine.stencil(Number(part), this.settings.thicknessMm);
    } else {
      const paint = typeof part === 'string' ? fillPartPaint(part) : part;
      const index = this.freeform?.plates.findIndex((plate) => plate.paint === paint) ?? -1;
      if (index >= 0) mesh = await this.#engine.plateFile(index, typeof part === 'string');
    }
    return !this.opening && serial === this.#buildSerial ? mesh : undefined;
  }

  validateProject = (file: Blob): Promise<ProjectMode | null> => this.#engine.validateProject(file);

  async projectBytes(strict: boolean, savedBed?: BedSize): Promise<Blob> {
    const edit = this.#snapshot();
    const bytes = await this.#engine.projectFile(
      toProjectSettings(edit.settings),
      this.#edits(edit),
      strict,
      savedBed
    );
    return new Blob([bytes.slice()], { type: 'application/json' });
  }

  saveProject = (title: string, file?: Blob, savedBed?: BedSize): Promise<void> => {
    if (!this.canSaveProject) return Promise.resolve();
    return this.#save(
      projectFileName(title),
      'application/json',
      () => file ?? this.projectBytes(false, savedBed)
    );
  };

  async #save(
    name: string,
    type: string,
    task: () => Blob | Promise<Uint8Array | Blob>
  ): Promise<void> {
    this.saving = name;
    this.#actionProblem = '';
    try {
      save(await task(), name, type);
    } catch (error) {
      this.#actionProblem = message(error);
    } finally {
      this.saving = '';
    }
  }
}

export function fileKind(file: File): FileKind | undefined {
  const name = file.name.toLowerCase();
  if (name.endsWith('.stencilator')) return 'project';
  if (name.endsWith('.svg') || file.type === 'image/svg+xml') return 'svg';
  if (IMAGE_TYPES.includes(file.type) || /\.(png|jpe?g|webp)$/.test(name)) return 'picture';
  return file.type === '' ? 'picture' : undefined;
}

function paletteHex(summary: ChartSummary | FreeformSummary | undefined): string[] {
  if (!summary) return [];
  const { palette } = summary;
  return Array.from({ length: palette.length / 3 }, (_, i) =>
    rgbToHex(palette[3 * i] ?? 0, palette[3 * i + 1] ?? 0, palette[3 * i + 2] ?? 0)
  );
}
