/** Room taken by a sheet's caption, and by its rulers, in CSS pixels. */
export const CAPTION_SPACE = 28;
export const RULER_SPACE = 26;

/** The floating zoom and reset buttons' actions, for a canvas that moves itself, such as the 3D view. */
export interface CanvasActions {
  zoomIn: () => void;
  zoomOut: () => void;
  reset: () => void;
  disabled: boolean;
}
