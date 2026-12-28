/** What the person sets, as the interface keeps it, remembers it and undoes it. */
import type {
  ArtworkSize,
  CoatOrder,
  Mark,
  Mode,
  ProjectFrame,
  ProjectMode,
  ProjectSettings,
  RaisedDimensions,
  RaisedOverrides,
  RoofProfile,
  Sizing,
  SourceInfo,
  SupportEdit,
  SupportKind
} from '../engine/client';

export type SizeMode = 'natural' | 'width' | 'height' | 'within' | 'bed';

/** Film round the frame: none, cut to go under it, or clipped on top of it. */
type FilmPlace = 'none' | 'under' | 'clip';

/** A keyed frame for the stencils of either mode. */
export interface FrameSettings {
  /** Gap between the stencils and the frame, which there is only with one. */
  registrationClearanceMm: number | null;
  registrationRimMm: number;
  registrationExtraHeightMm: number | null;
  /** Where film that covers the work around the frame goes. */
  film: FilmPlace;
  /** Gap from the film clip's tongue to each wall of its groove. It suits a printer. */
  clipClearanceMm: number;
}

/** A solid margin round each tile stencil's grid. */
export interface TileMargin extends FrameSettings {
  on: boolean;
  widthMm: number;
  mark: TileMark;
  /** Add the colour's name to the mark. */
  markName: boolean;
}

/** Tile stencils go on in any order, so they have no coat to be marked with. */
export type TileMark = Exclude<Mark, 'coat'>;

export interface Settings extends FrameSettings {
  projectMode: ProjectMode;
  sizing: Sizing;
  canvasWidthMm: number;
  canvasHeightMm: number;
  tileMm: number;
  lineMm: number;
  dpi: number;
  tileMargin: TileMargin;
  mode: Mode;
  colours: number;
  /** `#rrggbb`, the colour of the canvas, which also shows through transparent parts. */
  background: string;
  /** `#rrggbb`, the colour of the grid lines on the chart. */
  gridColour: string;
  sizeMode: SizeMode;
  artWidthMm: number;
  artHeightMm: number;
  cellMm: number;
  minPatchMm2: number;
  marginMm: number;
  minWebMm: number;
  minOpeningMm: number;
  supportKind: SupportKind | 'none';
  bridgeWidthMm: number;
  connectorWidthMm: number;
  connectorClearanceMm: number;
  beamMm: number;
  warnSpanMm: number;
  connectorRoof: RoofProfile;
  normalRoof: boolean;
  chamferFeet: boolean;
  smoothJoins: boolean;
  /** Size each raised bridge to its surroundings; off keeps an older project's one size. */
  fitToRoom: boolean;
  /** Spread suggested bridges round each island; off keeps an older project's placement. */
  spreadSupports: boolean;
  /** A fill plate after each plate with flat bridges, open only where its bridges lie. */
  fillPlates: boolean;
  /** How far each fill plate window reaches beyond its bridge. */
  fillOverlapMm: number;
  supportEdits: SupportEdit[];
  paintOrder: string[];
  /** The order of coats `paintOrder` leaves out: lightest first, or darkest first as made before. */
  coatOrder: CoatOrder;
  mark: Mark;
  /** Add the colour's name to the mark. */
  markName: boolean;
  chamferMm: number;
  overlapMm: number;
  matchRal: boolean;
  thicknessMm: number;
  bedWidthMm: number;
  bedDepthMm: number;
  /** Pairs of `#rrggbb`, applied in order: every tile of the first takes the second. */
  merges: [string, string][];
  /** Paints, as `#rrggbb`, that get no stencil. */
  skipped: string[];
  /** Whether a paint of the canvas colour gets a stencil. It rarely needs one. */
  stencilCanvasColour: boolean;
}

const NO_FRAME: FrameSettings = {
  registrationClearanceMm: null,
  registrationRimMm: 5,
  registrationExtraHeightMm: null,
  film: 'none',
  clipClearanceMm: -0.05
};

/** The engine's own defaults, so the app and the command line agree. */
const DEFAULTS: Readonly<Settings> = {
  projectMode: 'tiles',
  sizing: 'bed',
  canvasWidthMm: 200,
  canvasHeightMm: 200,
  tileMm: 5,
  lineMm: 0.8,
  dpi: 300,
  tileMargin: {
    on: false,
    widthMm: 10,
    ...NO_FRAME,
    mark: 'number',
    markName: false
  },
  mode: 'colour',
  colours: 16,
  background: '#ffffff',
  gridColour: '#000000',
  sizeMode: 'width',
  artWidthMm: 200,
  artHeightMm: 200,
  cellMm: 0.1,
  minPatchMm2: 1,
  marginMm: 10,
  minWebMm: 0.6,
  minOpeningMm: 0.5,
  supportKind: 'none',
  bridgeWidthMm: 1.2,
  connectorWidthMm: 1.6,
  connectorClearanceMm: 5,
  beamMm: 1.4,
  warnSpanMm: 40,
  connectorRoof: 'triangular',
  normalRoof: true,
  chamferFeet: true,
  smoothJoins: true,
  fitToRoom: true,
  spreadSupports: true,
  fillPlates: false,
  fillOverlapMm: 1,
  supportEdits: [],
  ...NO_FRAME,
  paintOrder: [],
  coatOrder: 'lightest',
  mark: 'coat',
  markName: false,
  chamferMm: 0,
  overlapMm: 0,
  matchRal: false,
  thicknessMm: 1.2,
  bedWidthMm: 256,
  bedDepthMm: 256,
  merges: [],
  skipped: [],
  stencilCanvasColour: false
};

/**
 * The smallest tile, fitted to the bed, at which a picture opens as pixel art, a tile per
 * pixel: the engine's `PIXEL_ART_MIN_TILE_MM`.
 */
const PIXEL_ART_MIN_TILE_MM = 1;

const KEYS = Object.keys(DEFAULTS) as (keyof Settings)[];
const MARGIN_KEYS = Object.keys(DEFAULTS.tileMargin) as (keyof TileMargin)[];
const MODES: readonly string[] = ['colour', 'greyscale', 'black-white'] satisfies Mode[];
const SIZINGS: readonly string[] = ['pixels', 'canvas', 'bed'] satisfies Sizing[];
const SIZES: readonly string[] = [
  'natural',
  'width',
  'height',
  'within',
  'bed'
] satisfies SizeMode[];
const HEX = /^#[0-9a-f]{6}$/;

type NumberKey = { [K in keyof Settings]: Settings[K] extends number ? K : never }[keyof Settings];
type ColourKey = 'background' | 'gridColour';

const isHex = (value: unknown): value is string => typeof value === 'string' && HEX.test(value);
const listOf = (value: unknown): unknown[] => (Array.isArray(value) ? (value as unknown[]) : []);
const isPair = (value: unknown): value is [string, string] =>
  Array.isArray(value) && value.length === 2 && isHex(value[0]) && isHex(value[1]);

/**
 * Settings read back from storage. Anything missing or of the wrong kind takes its
 * default; values out of range are left for the engine to explain.
 */
export function sanitise(value: unknown): Settings {
  const stored: Partial<Record<string, unknown>> =
    typeof value === 'object' && value !== null ? value : {};
  const number = (key: NumberKey): number => {
    const v = stored[key];
    return typeof v === 'number' && Number.isFinite(v) ? v : DEFAULTS[key];
  };
  /** Settings remembered from before bridges fitted their room had these sizes by default. */
  const raised = (key: 'connectorWidthMm' | 'beamMm', earlier: number): number =>
    stored.fitToRoom === undefined && stored[key] === earlier ? DEFAULTS[key] : number(key);
  const colour = (key: ColourKey): string => {
    const v = stored[key];
    return isHex(v) ? v : DEFAULTS[key];
  };
  const { mode, sizing, sizeMode, supportKind } = stored;
  // Older local settings represented the choice as a nullable bridge width.
  const savedKind =
    stored.raised === true ? 'raised' : typeof stored.bridgeWidthMm === 'number' ? 'flat' : 'none';
  return {
    projectMode: stored.projectMode === 'freeform' ? 'freeform' : DEFAULTS.projectMode,
    sizing:
      typeof sizing === 'string' && SIZINGS.includes(sizing) ? (sizing as Sizing) : DEFAULTS.sizing,
    canvasWidthMm: number('canvasWidthMm'),
    canvasHeightMm: number('canvasHeightMm'),
    tileMm: number('tileMm'),
    lineMm: number('lineMm'),
    dpi: number('dpi'),
    mode: typeof mode === 'string' && MODES.includes(mode) ? (mode as Mode) : DEFAULTS.mode,
    colours: number('colours'),
    background: colour('background'),
    gridColour: colour('gridColour'),
    sizeMode:
      typeof sizeMode === 'string' && SIZES.includes(sizeMode)
        ? (sizeMode as SizeMode)
        : DEFAULTS.sizeMode,
    artWidthMm: number('artWidthMm'),
    artHeightMm: number('artHeightMm'),
    cellMm: number('cellMm'),
    minPatchMm2: number('minPatchMm2'),
    marginMm: number('marginMm'),
    minWebMm: number('minWebMm'),
    minOpeningMm: number('minOpeningMm'),
    supportKind:
      supportKind === 'none' || supportKind === 'flat' || supportKind === 'raised'
        ? supportKind
        : savedKind,
    bridgeWidthMm: number('bridgeWidthMm'),
    connectorWidthMm: raised('connectorWidthMm', 1.2),
    connectorClearanceMm: number('connectorClearanceMm'),
    beamMm: raised('beamMm', 1),
    warnSpanMm: number('warnSpanMm'),
    connectorRoof:
      stored.connectorRoof === 'triangular' ||
      stored.connectorRoof === 'teardrop' ||
      (stored.connectorRoof === 'flat' && stored.fitToRoom !== undefined)
        ? stored.connectorRoof
        : DEFAULTS.connectorRoof,
    normalRoof: stored.normalRoof !== false,
    chamferFeet: stored.chamferFeet !== false,
    smoothJoins: stored.smoothJoins !== false,
    fitToRoom: stored.fitToRoom !== false,
    spreadSupports: stored.spreadSupports !== false,
    fillPlates: stored.fillPlates === true,
    fillOverlapMm: number('fillOverlapMm'),
    supportEdits: [],
    ...NO_FRAME,
    clipClearanceMm: number('clipClearanceMm'),
    // A margin suits one picture, like a frame, but its clip fits the same printer.
    tileMargin: { ...DEFAULTS.tileMargin, clipClearanceMm: number('clipClearanceMm') },
    paintOrder: [],
    coatOrder: stored.coatOrder === 'darkest' ? 'darkest' : DEFAULTS.coatOrder,
    // Settings remembered before coat marks had no mark by default, not by choice.
    mark:
      stored.mark === 'number' ||
      stored.mark === 'ral' ||
      stored.mark === 'coat' ||
      (stored.mark === 'none' && stored.coatOrder !== undefined)
        ? stored.mark
        : DEFAULTS.mark,
    markName: stored.markName === true,
    chamferMm: number('chamferMm'),
    overlapMm: number('overlapMm'),
    matchRal: stored.matchRal === true,
    thicknessMm: number('thicknessMm'),
    bedWidthMm: number('bedWidthMm'),
    bedDepthMm: number('bedDepthMm'),
    merges: listOf(stored.merges)
      .filter(isPair)
      .map(([from, to]): [string, string] => [from, to]),
    skipped: listOf(stored.skipped).filter(isHex),
    stencilCanvasColour: stored.stencilCanvasColour === true
  };
}

type NumberRange = readonly [number, number];

/** The engine's accepted stencil thickness in millimetres. */
export const THICKNESS_MM = [0.2, 20] as const;

const CONNECTOR_RANGES = {
  connectorWidthMm: [0.6, 5],
  connectorClearanceMm: [0.4, 30],
  beamMm: [0.4, 5]
} as const;

// Match the engine's frame ranges when retaining settings for a disabled frame.
const FRAME_RIM_MM = [4, 20] as const;
const FRAME_EXTRA_HEIGHT_MM = [0, 3] as const;
const CLIP_CLEARANCE_MM = [-0.2, 0.3] as const;
// The engine checks a fill overlap even while flat bridges are off.
const FILL_OVERLAP_MM = [0.1, 3] as const;

/**
 * The engine's accepted settings ranges, which a saved default must meet in every mode.
 * The interface leaves a live out-of-range entry for the engine to explain; a restored or
 * migrated default offered for new projects has no such moment. As storage's `sanitise`
 * does for a missing or malformed value, an unusable range takes the engine's default
 * rather than rejecting the saved preferences, and every valid explicit value is kept.
 *
 * A default seeds projects in any mode and presets may switch sizing or mode, so every
 * field is checked even while its mode is inactive. This is deliberately stricter than a
 * single engine check, which ignores inactive fields: a default is only useful if it stays
 * usable after such a switch. Paint merges and skipped paints are valid lists, not ranges,
 * and are kept exactly as saved, without deduplication or truncation.
 */
const DEFAULT_RANGES: Partial<Record<NumberKey, NumberRange>> = {
  canvasWidthMm: [1, 10_000],
  canvasHeightMm: [1, 10_000],
  tileMm: [0.1, 1_000],
  lineMm: [0, 20],
  artWidthMm: [1, 10_000],
  artHeightMm: [1, 10_000],
  cellMm: [0.05, 0.5],
  minPatchMm2: [0, 100],
  marginMm: [2, 100],
  minWebMm: [0.1, 5],
  minOpeningMm: [0.1, 5],
  bridgeWidthMm: [0.6, 5],
  fillOverlapMm: FILL_OVERLAP_MM,
  clipClearanceMm: CLIP_CLEARANCE_MM,
  ...CONNECTOR_RANGES,
  warnSpanMm: [1, 200],
  thicknessMm: THICKNESS_MM,
  bedWidthMm: [50, 2_000],
  bedDepthMm: [50, 2_000]
};

/** Ranges checked after the engine's rounding of a whole number. */
const DEFAULT_WHOLE_RANGES: Partial<Record<NumberKey, NumberRange>> = {
  colours: [1, 256],
  dpi: [72, 2_400]
};

/** Settings that accept zero, such as no chamfer, or a value within a range. */
const DEFAULT_ZERO_OR_RANGES: Partial<Record<NumberKey, NumberRange>> = {
  chamferMm: [0.1, 2],
  overlapMm: [0.1, 2]
};

const inRange = (value: number, [min, max]: NumberRange): boolean =>
  Number.isFinite(value) && value >= min && value <= max;

/** Match the engine's rounding for device pixels and whole micrometres. */
function roundTiesEven(value: number): number {
  const lower = Math.floor(value);
  const fraction = value - lower;
  if (fraction < 0.5) return lower;
  if (fraction > 0.5) return lower + 1;
  return lower % 2 === 0 ? lower : lower + 1;
}

/** How far a new frame stands above the plates. */
const NEW_FRAME_HEIGHT_MM = 0.6;

/** The least rim and frame height for film, in micrometres, and the rim a narrower one gets. */
const FILM_ROOM = {
  under: { rim: 6_700, height: 1_200, giveRimMm: 8 },
  clip: { rim: 10_200, height: 2_400, giveRimMm: 10.2 }
} as const;

/** No margin yet, for a new picture. Its clip would fit the same printer as the last one. */
export const newMargin = (s: Settings): TileMargin => ({
  ...DEFAULTS.tileMargin,
  clipClearanceMm: (s.projectMode === 'tiles' ? s.tileMargin : s).clipClearanceMm
});

/** The changes that turn a frame on, a little above the stencils, or off. */
export function toggledFrame(frame: FrameSettings): Partial<FrameSettings> {
  const height = frame.registrationExtraHeightMm;
  return frame.registrationClearanceMm === null
    ? {
        registrationClearanceMm: 0.3,
        registrationExtraHeightMm: height ?? NEW_FRAME_HEIGHT_MM
      }
    : { registrationClearanceMm: null, registrationExtraHeightMm: height ?? 0 };
}

/** The changes that put film round a frame: it needs a wider rim and may need more height. */
export function withFilm(
  frame: FrameSettings,
  film: FilmPlace,
  thicknessMm: number
): Partial<FrameSettings> {
  if (film === 'none') return { film };
  const room = FILM_ROOM[film];
  // The thickness is rounded first, as the engine does, or the sum can fall a micrometre short.
  const height = (room.height - micrometres(thicknessMm)) / 1_000;
  const now = frame.registrationExtraHeightMm ?? NEW_FRAME_HEIGHT_MM;
  return {
    film,
    registrationRimMm:
      micrometres(frame.registrationRimMm) < room.rim ? room.giveRimMm : frame.registrationRimMm,
    registrationExtraHeightMm: height > now ? height : now
  };
}

const micrometres = (mm: number): number => roundTiesEven(mm * 1_000);
const MM_PER_INCH = 25.4;

/**
 * Saved defaults with unusable values replaced, so new projects can always be saved.
 * This seeds a project or a set of migrated preferences; live artwork and project edits
 * still go through `sanitise`, which leaves an out-of-range entry for the engine to explain.
 */
export function normaliseDefaults(raw: unknown): Settings {
  const settings = sanitise(raw);
  const fallback = sanitise(undefined);
  for (const [key, range] of Object.entries(DEFAULT_RANGES) as [NumberKey, NumberRange][]) {
    if (!inRange(settings[key], range)) settings[key] = fallback[key];
  }
  for (const [key, range] of Object.entries(DEFAULT_WHOLE_RANGES) as [NumberKey, NumberRange][]) {
    if (!inRange(Math.round(settings[key]), range)) settings[key] = fallback[key];
  }
  for (const [key, range] of Object.entries(DEFAULT_ZERO_OR_RANGES) as [NumberKey, NumberRange][]) {
    if (settings[key] !== 0 && !inRange(settings[key], range)) settings[key] = fallback[key];
  }
  const dpi = Math.round(settings.dpi);
  const pixels = (mm: number): number => (mm / MM_PER_INCH) * dpi;
  if (roundTiesEven(pixels(settings.tileMm)) < 1) settings.tileMm = fallback.tileMm;
  if (settings.sizing === 'canvas') {
    const tile = roundTiesEven(pixels(settings.tileMm));
    const line = settings.lineMm > 0 ? Math.max(1, roundTiesEven(pixels(settings.lineMm))) : 0;
    const minimum = tile + 2 * line;
    for (const axis of ['canvasWidthMm', 'canvasHeightMm'] as const) {
      // The engine rounds the tile and lines but floors the available canvas.
      if (Math.floor(pixels(settings[axis]) + 1e-9) < minimum)
        settings[axis] = Math.max(fallback[axis], (minimum / dpi) * MM_PER_INCH);
    }
  }
  // A raised connector needs 0.2 mm of clearance above the plate itself. Compare whole
  // micrometres, as the engine does, so a value it accepts is never changed by rounding.
  const thickness = micrometres(settings.thicknessMm);
  if (micrometres(settings.connectorClearanceMm) - thickness < 200) {
    settings.connectorClearanceMm = Math.max(
      fallback.connectorClearanceMm,
      (thickness + 200) / 1_000
    );
  }
  // A chamfer must leave 0.2 mm of plate at the work face.
  if (settings.chamferMm !== 0 && thickness - micrometres(settings.chamferMm) < 200) {
    settings.chamferMm = fallback.chamferMm;
  }
  return settings;
}

function same(a: unknown, b: unknown): boolean {
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((item, i) => same(item, b[i]));
  }
  return Object.is(a, b);
}

export function equalSettings(a: Settings, b: Settings): boolean {
  return KEYS.every((key) =>
    key === 'supportEdits'
      ? a.supportEdits.length === b.supportEdits.length &&
        a.supportEdits.every((edit, i) => {
          const other = b.supportEdits[i];
          return (
            edit.paint === other?.paint &&
            edit.kind === other.kind &&
            same(edit.original, other.original) &&
            same(edit.ends, other.ends) &&
            edit.raised?.width_mm === other.raised?.width_mm &&
            edit.raised?.clearance_mm === other.raised?.clearance_mm &&
            edit.raised?.beam_mm === other.raised?.beam_mm &&
            edit.raised?.roof === other.raised?.roof
          );
        })
      : key === 'tileMargin'
        ? MARGIN_KEYS.every((field) => Object.is(a.tileMargin[field], b.tileMargin[field]))
        : same(a[key], b[key])
  );
}

/** An empty input needs a range error from the engine, rather than JSON's null. */
const entered = (value: number): number => (Number.isFinite(value) ? value : -1);

export function raisedDimensions(s: Settings): RaisedDimensions {
  return {
    width_mm: s.connectorWidthMm,
    clearance_mm: s.connectorClearanceMm,
    beam_mm: s.beamMm,
    roof: s.connectorRoof
  };
}

function raisedOverrides(
  value: RaisedDimensions,
  defaults: RaisedDimensions
): RaisedOverrides | undefined {
  const overrides = {
    ...(value.width_mm !== defaults.width_mm ? { width_mm: entered(value.width_mm) } : {}),
    ...(value.clearance_mm !== defaults.clearance_mm
      ? { clearance_mm: entered(value.clearance_mm) }
      : {}),
    ...(value.beam_mm !== defaults.beam_mm ? { beam_mm: entered(value.beam_mm) } : {}),
    ...(value.roof !== defaults.roof ? { roof: value.roof } : {})
  };
  return Object.keys(overrides).length ? overrides : undefined;
}

/**
 * What to save for a bridge drawn `drawnWidthMm` wide, with `saved` as its saved dimensions,
 * when it is given `value`. A width left as drawn keeps what the bridge had, so one widened
 * as an island's only support goes on following the project, while a widened bridge given
 * the project's width keeps that width. The engine follows the same rule.
 */
export function resizedOverrides(
  value: RaisedDimensions,
  drawnWidthMm: number,
  saved: RaisedOverrides | undefined,
  defaults: RaisedDimensions
): RaisedOverrides | undefined {
  const overrides: RaisedOverrides = { ...raisedOverrides(value, defaults) };
  const own = saved?.width_mm;
  if (value.width_mm === drawnWidthMm) {
    delete overrides.width_mm;
    if (own !== undefined) overrides.width_mm = own;
  } else if (drawnWidthMm !== (own ?? defaults.width_mm) && value.width_mm === defaults.width_mm) {
    overrides.width_mm = value.width_mm;
  }
  return Object.keys(overrides).length ? overrides : undefined;
}

export function raisedDimensionsFit(value: RaisedDimensions, thickness: number): boolean {
  return (
    inRange(value.width_mm, CONNECTOR_RANGES.connectorWidthMm) &&
    inRange(value.clearance_mm, CONNECTOR_RANGES.connectorClearanceMm) &&
    inRange(value.beam_mm, CONNECTOR_RANGES.beamMm) &&
    micrometres(value.clearance_mm) - micrometres(thickness) >= 200
  );
}
const whole = (value: number): number => {
  const n = Math.round(value);
  return n >= 0 && n <= 0xffffffff ? n : 0;
};

function artworkSize(settings: Settings): ArtworkSize {
  const w = entered(settings.artWidthMm);
  const h = entered(settings.artHeightMm);
  switch (settings.sizeMode) {
    case 'natural':
      return 'natural';
    case 'bed':
      return 'bed';
    case 'width':
      return { width_mm: w };
    case 'height':
      return { height_mm: h };
    case 'within':
      return { within_mm: [w, h] };
  }
}

function toProjectFrame(s: FrameSettings): ProjectFrame {
  const clearance = s.registrationClearanceMm;
  const on = clearance !== null;
  const height = s.registrationExtraHeightMm;
  // Hidden fields must not block saving. With the frame off, explicit zero remembers a
  // flush frame; an absent height means use the browser default when first enabled.
  const keepRim =
    s.registrationRimMm !== NO_FRAME.registrationRimMm &&
    (on || inRange(s.registrationRimMm, FRAME_RIM_MM));
  const keepHeight =
    height !== null && (on ? height !== 0 : inRange(height, FRAME_EXTRA_HEIGHT_MM));
  const keepClip =
    s.film === 'clip' &&
    s.clipClearanceMm !== NO_FRAME.clipClearanceMm &&
    (on || inRange(s.clipClearanceMm, CLIP_CLEARANCE_MM));
  return {
    ...(on ? { registration_clearance_mm: entered(clearance) } : {}),
    ...(keepRim ? { registration_rim_mm: entered(s.registrationRimMm) } : {}),
    ...(keepHeight ? { registration_extra_height_mm: entered(height) } : {}),
    ...(s.film === 'none' ? {} : { registration_film: s.film }),
    ...(keepClip ? { registration_clip_clearance_mm: entered(s.clipClearanceMm) } : {})
  };
}

function fromProjectFrame(f: ProjectFrame): FrameSettings {
  // A frame in use that says nothing of its height is level with the plate.
  const height = f.registration_clearance_mm === undefined ? null : 0;
  return {
    registrationClearanceMm: f.registration_clearance_mm ?? null,
    registrationRimMm: f.registration_rim_mm ?? NO_FRAME.registrationRimMm,
    registrationExtraHeightMm: f.registration_extra_height_mm ?? height,
    film: f.registration_film ?? 'none',
    clipClearanceMm: f.registration_clip_clearance_mm ?? NO_FRAME.clipClearanceMm
  };
}

export function toProjectSettings(s: Settings): ProjectSettings {
  const raised = {
    width_mm: entered(s.connectorWidthMm),
    clearance_mm: entered(s.connectorClearanceMm),
    beam_mm: entered(s.beamMm),
    warn_mm: entered(s.warnSpanMm),
    ...(s.normalRoof ? { normal_roof: true } : {}),
    ...(s.chamferFeet ? { chamfer_feet: true } : {}),
    ...(s.smoothJoins ? { smooth_joins: true } : {}),
    ...(s.fitToRoom ? { fit_to_room: true } : {}),
    ...(s.connectorRoof !== 'flat' ? { roof: s.connectorRoof } : {})
  };
  const customFlat = Number.isFinite(s.bridgeWidthMm) && s.bridgeWidthMm !== DEFAULTS.bridgeWidthMm;
  const customRaised =
    [s.connectorWidthMm, s.connectorClearanceMm, s.beamMm, s.warnSpanMm].every(Number.isFinite) &&
    (s.connectorWidthMm !== DEFAULTS.connectorWidthMm ||
      s.connectorClearanceMm !== DEFAULTS.connectorClearanceMm ||
      s.beamMm !== DEFAULTS.beamMm ||
      s.warnSpanMm !== DEFAULTS.warnSpanMm ||
      s.connectorRoof !== DEFAULTS.connectorRoof ||
      !s.normalRoof ||
      !s.chamferFeet ||
      !s.smoothJoins ||
      !s.fitToRoom);
  // A hidden fill overlap falls back to the default rather than block other bridges.
  const fillOverlap =
    s.supportKind === 'flat' || inRange(s.fillOverlapMm, FILL_OVERLAP_MM)
      ? entered(s.fillOverlapMm)
      : DEFAULTS.fillOverlapMm;
  return {
    mode: s.projectMode,
    colours: { mode: s.mode, count: whole(s.colours), background: s.background },
    tiles: {
      sizing: s.sizing,
      canvas_mm: [entered(s.canvasWidthMm), entered(s.canvasHeightMm)],
      tile_mm: entered(s.tileMm),
      line_mm: entered(s.lineMm),
      dpi: whole(s.dpi),
      grid_colour: s.gridColour,
      ...(s.tileMargin.on
        ? {
            margin: {
              width_mm: entered(s.tileMargin.widthMm),
              ...toProjectFrame(s.tileMargin),
              mark: s.tileMargin.mark,
              ...(s.tileMargin.markName ? { mark_name: true } : {})
            }
          }
        : {})
    },
    freeform: {
      size: artworkSize(s),
      cell_mm: entered(s.cellMm),
      min_patch_mm2: entered(s.minPatchMm2),
      margin_mm: entered(s.marginMm),
      min_web_mm: entered(s.minWebMm),
      min_opening_mm: entered(s.minOpeningMm),
      ...(s.supportKind === 'flat' ? { bridge_width_mm: entered(s.bridgeWidthMm) } : {}),
      ...(s.supportKind === 'raised' ? { raised_connectors: raised } : {}),
      ...(s.fillPlates ? { fill_overlap_mm: fillOverlap } : {}),
      ...(s.supportKind !== 'flat' && customFlat
        ? { inactive_bridge_width_mm: s.bridgeWidthMm }
        : {}),
      ...(s.supportKind !== 'raised' && customRaised ? { inactive_raised_connectors: raised } : {}),
      ...(s.supportEdits.length ? { support_edits: s.supportEdits } : {}),
      ...toProjectFrame(s),
      ...(s.paintOrder.length ? { paint_order: s.paintOrder } : {}),
      ...(s.coatOrder === DEFAULTS.coatOrder ? {} : { coat_order: s.coatOrder }),
      ...(s.spreadSupports ? {} : { spread_supports: false }),
      ...(s.chamferMm !== 0 ||
      s.overlapMm !== 0 ||
      s.mark !== DEFAULTS.mark ||
      s.matchRal ||
      s.markName
        ? {
            finish: {
              chamfer_mm: entered(s.chamferMm),
              overlap_mm: entered(s.overlapMm),
              mark: s.mark,
              match_ral: s.matchRal,
              ...(s.markName ? { mark_name: true } : {})
            }
          }
        : {})
    },
    stencils: {
      thickness_mm: entered(s.thicknessMm),
      bed_mm: [entered(s.bedWidthMm), entered(s.bedDepthMm)],
      merges: s.merges,
      skipped: s.skipped,
      stencil_canvas_colour: s.stencilCanvasColour
    }
  };
}

/** Settings from a project file have already been normalised and checked by the engine. */
export function fromProjectSettings(p: ProjectSettings): Settings {
  const t = p.tiles;
  const f = p.freeform;
  const s = p.stencils;
  const raised = f.raised_connectors ?? f.inactive_raised_connectors;
  const settings: Settings = {
    ...DEFAULTS,
    projectMode: p.mode,
    sizing: t.sizing,
    canvasWidthMm: t.canvas_mm[0],
    canvasHeightMm: t.canvas_mm[1],
    tileMm: t.tile_mm,
    lineMm: t.line_mm,
    dpi: t.dpi,
    gridColour: t.grid_colour,
    tileMargin: t.margin
      ? {
          on: true,
          widthMm: t.margin.width_mm,
          ...fromProjectFrame(t.margin),
          mark: t.margin.mark,
          markName: t.margin.mark_name ?? false
        }
      : DEFAULTS.tileMargin,
    mode: p.colours.mode,
    colours: p.colours.count,
    background: p.colours.background,
    cellMm: f.cell_mm,
    minPatchMm2: f.min_patch_mm2,
    marginMm: f.margin_mm,
    minWebMm: f.min_web_mm,
    minOpeningMm: f.min_opening_mm,
    supportKind: f.raised_connectors ? 'raised' : f.bridge_width_mm !== undefined ? 'flat' : 'none',
    bridgeWidthMm: f.bridge_width_mm ?? f.inactive_bridge_width_mm ?? DEFAULTS.bridgeWidthMm,
    connectorWidthMm: raised?.width_mm ?? DEFAULTS.connectorWidthMm,
    connectorClearanceMm: raised?.clearance_mm ?? DEFAULTS.connectorClearanceMm,
    beamMm: raised?.beam_mm ?? DEFAULTS.beamMm,
    warnSpanMm: raised?.warn_mm ?? DEFAULTS.warnSpanMm,
    connectorRoof: raised ? (raised.roof ?? 'flat') : DEFAULTS.connectorRoof,
    normalRoof: raised ? raised.normal_roof === true : DEFAULTS.normalRoof,
    chamferFeet: raised ? raised.chamfer_feet === true : DEFAULTS.chamferFeet,
    smoothJoins: raised ? raised.smooth_joins === true : DEFAULTS.smoothJoins,
    fitToRoom: raised ? raised.fit_to_room === true : DEFAULTS.fitToRoom,
    spreadSupports: f.spread_supports ?? DEFAULTS.spreadSupports,
    fillPlates: f.fill_overlap_mm !== undefined,
    fillOverlapMm: f.fill_overlap_mm ?? DEFAULTS.fillOverlapMm,
    supportEdits: f.support_edits ?? [],
    ...fromProjectFrame(f),
    paintOrder: f.paint_order ?? [],
    coatOrder: f.coat_order ?? DEFAULTS.coatOrder,
    mark: f.finish?.mark ?? DEFAULTS.mark,
    markName: f.finish?.mark_name ?? DEFAULTS.markName,
    chamferMm: f.finish?.chamfer_mm ?? DEFAULTS.chamferMm,
    overlapMm: f.finish?.overlap_mm ?? DEFAULTS.overlapMm,
    matchRal: f.finish?.match_ral ?? DEFAULTS.matchRal,
    thicknessMm: s.thickness_mm,
    bedWidthMm: s.bed_mm[0],
    bedDepthMm: s.bed_mm[1],
    merges: s.merges,
    skipped: s.skipped,
    stencilCanvasColour: s.stencil_canvas_colour
  };
  if (f.size === 'natural') settings.sizeMode = 'natural';
  else if (f.size === 'bed') settings.sizeMode = 'bed';
  else if ('width_mm' in f.size) settings.artWidthMm = f.size.width_mm;
  else if ('height_mm' in f.size) {
    settings.sizeMode = 'height';
    settings.artHeightMm = f.size.height_mm;
  } else {
    settings.sizeMode = 'within';
    [settings.artWidthMm, settings.artHeightMm] = f.size.within_mm;
  }
  return settings;
}

type BedSettings = Pick<Settings, 'bedWidthMm' | 'bedDepthMm' | 'lineMm' | 'dpi'>;

/**
 * The tile side Fit to bed gives a picture, worked out as the engine does: in whole
 * device pixels, outer lines included, turned a quarter when that allows larger tiles.
 */
export function bedTileMm(source: SourceInfo, settings: BedSettings): number {
  const dpi = Math.round(settings.dpi);
  const pixels = (mm: number): number => (mm / MM_PER_INCH) * dpi;
  const line = settings.lineMm > 0 ? Math.max(1, roundTiesEven(pixels(settings.lineMm))) : 0;
  const width = Math.floor(pixels(settings.bedWidthMm) + 1e-9) - line;
  const depth = Math.floor(pixels(settings.bedDepthMm) + 1e-9) - line;
  const pitch = (across: number, down: number): number =>
    Math.min(Math.floor(across / source.pixelsX), Math.floor(down / source.pixelsY));
  const tile = Math.max(pitch(width, depth), pitch(depth, width)) - line;
  return (tile / dpi) * MM_PER_INCH;
}

/**
 * Pixel art gets a tile per pixel, fitted to the bed, while its tiles stay large enough to
 * paint; a picture with more pixels than that is fitted to the canvas.
 */
export function guessSizing(source: SourceInfo, settings: BedSettings): Sizing {
  return bedTileMm(source, settings) >= PIXEL_ART_MIN_TILE_MM ? 'bed' : 'canvas';
}

/** Whether a paint goes without a stencil. */
export function isSkipped(settings: Settings, colour: string): boolean {
  return (
    settings.skipped.includes(colour) ||
    (colour === settings.background && !settings.stencilCanvasColour)
  );
}

/** The settings that change when a paint's stencil is turned on or off. */
export function toggledStencil(
  settings: Settings,
  colour: string
): Pick<Settings, 'skipped' | 'stencilCanvasColour'> {
  const skipped = settings.skipped.filter((c) => c !== colour);
  const canvas = colour === settings.background;
  if (isSkipped(settings, colour)) {
    return { skipped, stencilCanvasColour: settings.stencilCanvasColour || canvas };
  }
  return canvas
    ? { skipped, stencilCanvasColour: false }
    : { skipped: [...skipped, colour], stencilCanvasColour: settings.stencilCanvasColour };
}
