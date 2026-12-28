/** Messages between the interface and the engine's Web Worker. */

export type Mode = 'colour' | 'greyscale' | 'black-white';
/** One tile for each of the picture's own pixels, or the picture fitted to a canvas. */
export type Sizing = 'pixels' | 'canvas' | 'bed';
export type ChartFormat = 'png' | 'jpeg' | 'pdf';
export type ProjectMode = 'tiles' | 'freeform';
export type BedFit = 'as-drawn' | 'quarter-turn' | 'too-large';
export type BedSize = [widthMm: number, depthMm: number];
export type SupportKind = 'flat' | 'raised';
export type Mark = 'coat' | 'none' | 'number' | 'ral';
/** The order of coats the paint order leaves out. */
export type CoatOrder = 'lightest' | 'darkest';
export type SupportIssue = 'landings' | 'span' | 'conflict' | 'clearance' | 'suggestion';
export type Point = [number, number];
/** Whole micrometres from the plate's bottom-left. */
export type Ends = [Point, Point];

export interface SupportEdit {
  paint: string;
  kind: SupportKind;
  original?: Ends;
  ends?: Ends;
  raised?: RaisedOverrides;
}

export type RoofProfile = 'flat' | 'triangular' | 'teardrop';

export interface RaisedDimensions {
  width_mm: number;
  clearance_mm: number;
  beam_mm: number;
  roof: RoofProfile;
}

export type RaisedOverrides = Partial<RaisedDimensions>;

interface RaisedSettings extends Omit<RaisedDimensions, 'roof'> {
  roof?: RoofProfile;
  warn_mm: number;
  normal_roof?: boolean;
  chamfer_feet?: boolean;
  smooth_joins?: boolean;
  fit_to_room?: boolean;
}

export type ArtworkSize =
  | 'natural'
  | 'bed'
  | { width_mm: number }
  | { height_mm: number }
  | { within_mm: [number, number] };

/** A keyed frame, in either mode. */
export interface ProjectFrame {
  registration_clearance_mm?: number;
  registration_rim_mm?: number;
  registration_extra_height_mm?: number;
  /** Where film that covers the work around the frame goes, which cuts grooves for it. */
  registration_film?: 'under' | 'clip';
  /** Gap from the film clip's tongue to each wall of its groove. */
  registration_clip_clearance_mm?: number;
}

/** The editable settings, in the project file's form. The engine keeps the seed. */
export interface ProjectSettings {
  mode: ProjectMode;
  colours: { mode: Mode; count: number; background: string };
  tiles: {
    sizing: Sizing;
    canvas_mm: [number, number];
    tile_mm: number;
    line_mm: number;
    dpi: number;
    grid_colour: string;
    /** A solid margin round each stencil's grid, for a keyed frame and a mark. */
    margin?: {
      width_mm: number;
      mark: 'none' | 'number' | 'ral';
      mark_name?: boolean;
    } & ProjectFrame;
  };
  freeform: {
    size: ArtworkSize;
    cell_mm: number;
    min_patch_mm2: number;
    margin_mm: number;
    min_web_mm: number;
    min_opening_mm: number;
    bridge_width_mm?: number;
    raised_connectors?: RaisedSettings;
    /** Fill plates for plates with flat bridges: how far each window reaches beyond its bridge. */
    fill_overlap_mm?: number;
    inactive_bridge_width_mm?: number;
    inactive_raised_connectors?: RaisedSettings;
    support_edits?: SupportEdit[];
    paint_order?: string[];
    coat_order?: CoatOrder;
    spread_supports?: boolean;
    finish?: {
      chamfer_mm: number;
      overlap_mm: number;
      mark: Mark;
      match_ral: boolean;
      mark_name?: boolean;
    };
  } & ProjectFrame;
  stencils: {
    thickness_mm: number;
    bed_mm: BedSize;
    merges: [string, string][];
    skipped: string[];
    stencil_canvas_colour: boolean;
  };
}

/** The engine's version, the thinnest web between holes and the smallest tile it recommends. */
export interface About {
  version: string;
  minWebMm: number;
  minTileMm: number;
}

export interface SourceInfo {
  width: number;
  height: number;
  /** The picture's own pixels, where a block of one colour drawn larger counts as one. */
  pixelsX: number;
  pixelsY: number;
}

export interface TypedText {
  value: string;
  fontMm: number;
  colour: string;
}

export type ArtworkSource =
  | { kind: 'picture'; name: string; info: SourceInfo }
  /**
   * A drawing has `info` when it is pixel art, which tile mode can use one square to a
   * tile, and otherwise the engine's reason why it is not.
   */
  | { kind: 'svg'; name: string; info?: SourceInfo; notPixelArt?: string }
  | { kind: 'text'; style: TypedText };

export interface ProjectFont {
  name: string;
  /** A built-in font needs only its name. */
  data?: Blob;
}

export interface FontSelection {
  revision: number;
  files: readonly ProjectFont[];
}

export interface OpenedProject {
  source: ArtworkSource;
  settings: ProjectSettings;
  fonts: ProjectFont[];
  /** Only sent when a project file supplied the picture, or a pixel-art drawing. */
  pictureBytes?: Uint8Array;
}

export interface ArtworkEdits {
  typed?: TypedText;
  fonts: FontSelection;
}

/** A built chart, as the interface draws and describes it. */
export interface ChartSummary {
  tilesX: number;
  tilesY: number;
  tilePx: number;
  linePx: number;
  tileMm: number;
  lineMm: number;
  widthMm: number;
  heightMm: number;
  bedFit: BedFit | undefined;
  widthPx: number;
  heightPx: number;
  /** RGB triples, darkest first. */
  palette: Uint8Array;
  /** The palette index of every tile, row by row from the top. */
  labels: Uint32Array;
  /** Tiles of each palette colour. */
  counts: Uint32Array;
  /** The file name of each colour's stencil. */
  stencilNames: string[];
  /** What a margin makes of the stencils, when they have one. */
  margin?: MarginReport;
}

export interface MarginReport {
  /** Size of a stencil with its margin and any key. */
  width_mm: number;
  height_mm: number;
  bed_fit: BedFit;
  frame?: FrameReport;
  /** Each colour's mark, when one is asked for. */
  marks: ({ text: string; applied: boolean; name_left_off?: string } | null)[];
}

export interface RasterPreview {
  width: number;
  height: number;
  rgba: Uint8Array;
}

interface Spot {
  x_mm: number;
  y_mm: number;
  width_mm: number;
  height_mm: number;
  area_mm2: number;
}

export interface PlateReport {
  paint: number;
  colour: string;
  /** What a person would call the colour: its RAL name when `ral` is given. */
  colour_name: string;
  width_mm: number;
  height_mm: number;
  openings: number;
  paint_mm2: number;
  opening_mm2: number;
  islands: Spot[];
  thin_webs: Spot[];
  /** Pieces that only thin webs hold, however short those are. */
  weakly_held: Spot[];
  narrow_openings: Spot[];
  fits_bed: boolean;
  bed_fit: BedFit;
  flat_bridges?: { count: number; covered_mm2: number; single_bridge_islands: Spot[] };
  raised_connectors?: { count: number; single_support_islands: Spot[]; long_spans: number };
  height_with_supports_mm?: number;
  unplaced_supports?: number;
  unmatched_suggestions?: number;
  mark?: {
    text: string;
    applied: boolean;
    /** The colour's name, when it was wanted in the mark but did not fit. */
    name_left_off?: string;
  };
  ral?: { code: number; name: string; colour: string };
  /** The plate's place in the coat order, from 1: which to spray first. */
  coat: number;
  chamfer_limited?: boolean;
  /** On a fill plate: some windows keep to their bridge's width so as not to cut material loose. */
  overlap_limited?: boolean;
  stencil: string;
  /** The plate that fills the strips this plate's flat bridges cover, sprayed straight after it. */
  fill?: PlateReport;
}

export interface PlateDrawing {
  width_mm: number;
  height_mm: number;
  plate: string;
  islands: string;
  thin_webs: string;
  weakly_held?: string;
  narrow_openings: string;
  chamfer?: string;
  mark?: string;
  /** Where a new support's feet must rest, when that is not `plate`. */
  landing?: string;
  supports?: SupportDrawing[];
}

export interface SupportDrawing {
  ends: Ends;
  path: string;
  feet_path?: string;
  foot_flares_mm?: [number, number];
  span_mm: number;
  edit?: number;
  issue?: SupportIssue;
  raised?: RaisedSettings;
}

export interface Coat {
  paint: number;
  /** A fill plate's windows, sprayed straight after its plate. */
  fill?: boolean;
  colour: string;
  path: string;
}

export interface FrameReport {
  width_mm: number;
  height_mm: number;
  thickness_mm?: number;
  clearance_mm: number;
  /** How it helps with film around the work, when requested. The clip is as wide and deep. */
  film?: {
    mode: 'under' | 'clip';
    depth_mm: number;
    clip?: { clearance_mm: number; thickness_mm: number; file: string };
  };
  fits_bed: boolean;
  bed_fit: BedFit;
  file: string;
}

export interface FreeformSummary {
  widthMm: number;
  heightMm: number;
  cellMm: number;
  thicknessMm: number;
  background: string;
  palette: Uint8Array;
  counts: Uint32Array;
  artwork?: RasterPreview;
  painted: RasterPreview;
  plates: PlateReport[];
  frame?: FrameReport;
}

export type FileKind = 'picture' | 'svg' | 'project';
export type FreeformStage = 'paints' | 'plates';

export type Request =
  | { kind: 'about' }
  | { kind: 'open'; file: FileKind; name: string; bytes: ArrayBuffer }
  | { kind: 'typeText'; value: string }
  | { kind: 'chart'; settings: ProjectSettings }
  | { kind: 'chartFile'; format: ChartFormat; gridColour: number; withLines: boolean }
  | { kind: 'stencil'; index: number; thicknessMm: number }
  | { kind: 'stencilsZip'; thicknessMm: number; skip: number[] }
  | { kind: 'freeform'; settings: ProjectSettings; edits: ArtworkEdits }
  | { kind: 'plateDrawing'; index: number; fill?: boolean }
  | {
      kind: 'supportIssue';
      index: number;
      ends: Ends;
      edit: number | undefined;
      raised?: RaisedOverrides;
    }
  | { kind: 'paintPaths' }
  | { kind: 'plateFile'; index: number; fill?: boolean }
  | { kind: 'frameFile' }
  | { kind: 'clipFile' }
  | { kind: 'platesZip' }
  | { kind: 'threeMf' }
  | {
      kind: 'projectFile';
      settings: ProjectSettings;
      edits: ArtworkEdits;
      strict?: boolean;
      savedBed?: BedSize;
    }
  | { kind: 'validateProject'; bytes: ArrayBuffer };

/** What each kind of request answers with. */
export interface Replies {
  about: About;
  open: OpenedProject;
  typeText: OpenedProject;
  chart: ChartSummary;
  chartFile: Uint8Array;
  stencil: Uint8Array;
  stencilsZip: Uint8Array;
  freeform: FreeformSummary;
  plateDrawing: PlateDrawing;
  supportIssue: SupportIssue | undefined;
  paintPaths: Coat[];
  plateFile: Uint8Array;
  frameFile: Uint8Array;
  clipFile: Uint8Array;
  platesZip: Uint8Array;
  threeMf: Uint8Array;
  projectFile: Uint8Array;
  validateProject: ProjectMode | null;
}

export type Kind = Request['kind'];
export type RequestOf<K extends Kind> = Extract<Request, { kind: K }>;

export interface Envelope {
  id: number;
  request: Request;
}

export type ProjectSaveProblem =
  | { kind: 'settings' }
  | { kind: 'inactive-settings'; mode: ProjectMode }
  | { kind: 'artwork' }
  | { kind: 'file' };

export class ProjectSaveError extends Error {
  constructor(
    readonly problem: ProjectSaveProblem,
    options?: ErrorOptions
  ) {
    super(problem.kind, options);
    this.name = 'ProjectSaveError';
  }
}

export type Reply =
  | { id: number; ok: true; value: Replies[Kind] }
  | { id: number; ok: false; saveProblem: ProjectSaveProblem }
  | { id: number; ok: false; message: string }
  | { id: number; stage: FreeformStage };
