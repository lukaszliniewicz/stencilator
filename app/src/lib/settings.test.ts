import { describe, expect, it } from 'vitest';

import {
  bedTileMm,
  equalSettings,
  fromProjectSettings,
  guessSizing,
  isSkipped,
  normaliseDefaults,
  raisedDimensions,
  resizedOverrides,
  sanitise,
  toProjectSettings,
  toggledFrame,
  toggledStencil,
  withFilm,
  type Settings
} from './settings';

describe('settings', () => {
  const defaults = sanitise(undefined);

  it('starts from the app defaults for a new project', () => {
    expect(defaults).toEqual({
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
        registrationClearanceMm: null,
        registrationRimMm: 5,
        registrationExtraHeightMm: null,
        film: 'none',
        clipClearanceMm: -0.05,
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
      connectorRoof: 'triangular',
      normalRoof: true,
      chamferFeet: true,
      smoothJoins: true,
      fitToRoom: true,
      spreadSupports: true,
      fillPlates: false,
      fillOverlapMm: 1,
      beamMm: 1.4,
      warnSpanMm: 40,
      supportEdits: [],
      registrationClearanceMm: null,
      registrationRimMm: 5,
      registrationExtraHeightMm: null,
      film: 'none',
      clipClearanceMm: -0.05,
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
    });
  });

  it('marks coats lightest first, and keeps an older project darkest first and unmarked', () => {
    expect(toProjectSettings(defaults).freeform).not.toHaveProperty('coat_order');
    expect(toProjectSettings(defaults).freeform).not.toHaveProperty('finish');
    const older = toProjectSettings({ ...defaults, coatOrder: 'darkest', mark: 'none' });
    expect(older.freeform.coat_order).toBe('darkest');
    expect(older.freeform.finish?.mark).toBe('none');
    expect(fromProjectSettings(older)).toMatchObject({ coatOrder: 'darkest', mark: 'none' });
    // Settings remembered before coat marks had no mark only because it was the default.
    expect(sanitise({ mark: 'none' })).toMatchObject({ coatOrder: 'lightest', mark: 'coat' });
    expect(sanitise({ mark: 'none', coatOrder: 'lightest' }).mark).toBe('none');
    expect(sanitise({ mark: 'ral' }).mark).toBe('ral');
  });

  it('spreads bridges, and keeps an older project placed as it was', () => {
    expect(toProjectSettings(defaults).freeform).not.toHaveProperty('spread_supports');
    const older = toProjectSettings({ ...defaults, spreadSupports: false });
    expect(older.freeform.spread_supports).toBe(false);
    expect(fromProjectSettings(older).spreadSupports).toBe(false);
    expect(fromProjectSettings(toProjectSettings(defaults)).spreadSupports).toBe(true);
  });

  it('adds fill plates only when asked, and keeps their overlap while bridges change', () => {
    expect(toProjectSettings(defaults).freeform).not.toHaveProperty('fill_overlap_mm');
    const filled = {
      ...defaults,
      supportKind: 'flat' as const,
      fillPlates: true,
      fillOverlapMm: 1.5
    };
    expect(toProjectSettings(filled).freeform.fill_overlap_mm).toBe(1.5);
    expect(fromProjectSettings(toProjectSettings(filled))).toMatchObject({
      fillPlates: true,
      fillOverlapMm: 1.5
    });
    // The engine keeps them waiting while bridges are raised, so switching back finds them.
    const raised = toProjectSettings({ ...filled, supportKind: 'raised' });
    expect(raised.freeform.fill_overlap_mm).toBe(1.5);
    // Unticked, the overlap stays in the settings for the next time.
    const unticked = { ...filled, fillPlates: false };
    expect(toProjectSettings(unticked).freeform).not.toHaveProperty('fill_overlap_mm');
    expect(sanitise(unticked)).toMatchObject({ fillPlates: false, fillOverlapMm: 1.5 });
    expect(normaliseDefaults({ ...filled, fillOverlapMm: 9 }).fillOverlapMm).toBe(1);
    // A cleared overlap is reported while it shows, and gives way once bridges are raised.
    const cleared = { ...filled, fillOverlapMm: Number.NaN };
    expect(toProjectSettings(cleared).freeform.fill_overlap_mm).toBe(-1);
    for (const supportKind of ['raised', 'none'] as const) {
      expect(toProjectSettings({ ...cleared, supportKind }).freeform.fill_overlap_mm).toBe(1);
      expect(
        toProjectSettings({ ...filled, supportKind, fillOverlapMm: 4 }).freeform.fill_overlap_mm
      ).toBe(1);
    }
  });

  it('lets a widened bridge follow the project until its width is changed', () => {
    const project = raisedDimensions(defaults);
    const higher = { ...project, width_mm: 2, clearance_mm: 6 };
    // Widened to 2 mm, only its clearance changed: the width still follows the project.
    expect(resizedOverrides(higher, 2, undefined, project)).toEqual({ clearance_mm: 6 });
    // Given the project's width, it keeps it, and later changes leave it there.
    const narrow = { ...higher, width_mm: project.width_mm };
    expect(resizedOverrides(narrow, 2, { clearance_mm: 6 }, project)).toEqual({
      clearance_mm: 6,
      width_mm: project.width_mm
    });
    const saved = { clearance_mm: 6, width_mm: project.width_mm };
    expect(
      resizedOverrides({ ...narrow, clearance_mm: 5.5 }, project.width_mm, saved, project)
    ).toEqual({ clearance_mm: 5.5, width_mm: project.width_mm });
    // A bridge that was not widened goes back to the project as before.
    expect(resizedOverrides(project, 2, { width_mm: 2 }, project)).toBeUndefined();
  });

  it('keeps an older frame flush and round-trips custom frame dimensions', () => {
    const legacy = toProjectSettings({ ...defaults, registrationClearanceMm: 0.3 });
    expect(legacy.freeform).not.toHaveProperty('registration_extra_height_mm');
    expect(legacy.freeform).not.toHaveProperty('registration_rim_mm');
    expect(toProjectSettings(fromProjectSettings(legacy))).toEqual(legacy);

    const custom = toProjectSettings({
      ...defaults,
      registrationClearanceMm: 0.3,
      registrationRimMm: 7,
      registrationExtraHeightMm: 0.6
    });
    expect(custom.freeform).toMatchObject({
      registration_rim_mm: 7,
      registration_extra_height_mm: 0.6
    });
    expect(toProjectSettings(fromProjectSettings(custom))).toEqual(custom);
  });

  it.each([0, 1.1])('remembers a disabled frame with %s mm extra height', (height) => {
    const project = toProjectSettings({
      ...defaults,
      projectMode: 'freeform',
      registrationRimMm: 7,
      registrationExtraHeightMm: height
    });
    expect(project.freeform).not.toHaveProperty('registration_clearance_mm');
    expect(project.freeform).toMatchObject({
      registration_rim_mm: 7,
      registration_extra_height_mm: height
    });
    const reopened = fromProjectSettings(project);
    expect(reopened).toMatchObject({
      registrationClearanceMm: null,
      registrationRimMm: 7,
      registrationExtraHeightMm: height
    });
    expect(toProjectSettings(reopened)).toEqual(project);
  });

  it('omits invalid hidden frame dimensions but sends visible ones for validation', () => {
    const noFrame = {
      ...defaults,
      registrationRimMm: 3,
      registrationExtraHeightMm: Number.NaN
    };
    expect(toProjectSettings(noFrame)).toEqual(toProjectSettings(defaults));
    expect(toProjectSettings({ ...noFrame, registrationClearanceMm: 0.3 }).freeform).toMatchObject({
      registration_rim_mm: 3,
      registration_extra_height_mm: -1
    });
  });

  it('makes room for film and keeps what already has it', () => {
    expect(withFilm(defaults, 'under', 1.2)).toEqual({
      film: 'under',
      registrationRimMm: 8,
      registrationExtraHeightMm: 0.6
    });
    expect(withFilm(defaults, 'clip', 1.2)).toEqual({
      film: 'clip',
      registrationRimMm: 10.2,
      registrationExtraHeightMm: 1.2
    });
    // A flush frame stays flush for film under it; a rim that is wide enough stays too.
    const flush = { ...defaults, registrationRimMm: 7, registrationExtraHeightMm: 0 };
    expect(withFilm(flush, 'under', 1.2)).toEqual({
      film: 'under',
      registrationRimMm: 7,
      registrationExtraHeightMm: 0
    });
    // A thickness between micrometres rounds as the engine rounds it.
    expect(withFilm(flush, 'clip', 1.4305)).toEqual({
      film: 'clip',
      registrationRimMm: 10.2,
      registrationExtraHeightMm: 0.97
    });
    // An unfinished entry changes nothing; the engine explains it.
    expect(withFilm({ ...flush, registrationRimMm: Number.NaN }, 'clip', Number.NaN)).toEqual({
      film: 'clip',
      registrationRimMm: Number.NaN,
      registrationExtraHeightMm: 0
    });
  });

  it('reopens a level frame as level, so that film leaves it so', () => {
    const level = { registrationClearanceMm: 0.3, registrationExtraHeightMm: 0 };
    const project = toProjectSettings({
      ...defaults,
      ...level,
      tileMargin: { ...defaults.tileMargin, ...level, on: true }
    });
    const reopened = fromProjectSettings(project);
    expect(reopened).toMatchObject({ ...level, tileMargin: level });
    expect(withFilm(reopened, 'under', 1.2).registrationExtraHeightMm).toBe(0);
    expect(withFilm(reopened.tileMargin, 'under', 1.2).registrationExtraHeightMm).toBe(0);
  });

  it('keeps a margin for tile stencils apart from the free-form frame', () => {
    const margin = { ...defaults.tileMargin, on: true, widthMm: 8, mark: 'ral', markName: true };
    const framed: Settings = {
      ...defaults,
      tileMargin: { ...margin, ...toggledFrame(defaults.tileMargin) } as Settings['tileMargin']
    };
    const project = toProjectSettings(framed);
    expect(project.tiles.margin).toEqual({
      width_mm: 8,
      registration_clearance_mm: 0.3,
      registration_extra_height_mm: 0.6,
      mark: 'ral',
      mark_name: true
    });
    expect(project.freeform).toEqual(toProjectSettings(defaults).freeform);
    expect(fromProjectSettings(project)).toEqual(framed);
    expect(equalSettings(framed, fromProjectSettings(project))).toBe(true);
    expect(equalSettings(framed, defaults)).toBe(false);
    // Turned off, it leaves the project as plain as before, and no new picture inherits it.
    const off = { ...framed, tileMargin: { ...framed.tileMargin, on: false } };
    expect(toProjectSettings(off)).toEqual(toProjectSettings(defaults));
    expect(sanitise({ ...framed, clipClearanceMm: 0.1 }).tileMargin).toEqual({
      ...defaults.tileMargin,
      clipClearanceMm: 0.1
    });
  });

  it('round-trips film and named marks, and drops only a hidden bad clearance', () => {
    const plain = toProjectSettings(defaults);
    expect(plain.freeform).not.toHaveProperty('registration_film');
    expect(plain.freeform).not.toHaveProperty('finish');
    const project = toProjectSettings({
      ...defaults,
      registrationClearanceMm: 0.3,
      film: 'clip',
      clipClearanceMm: 0.1,
      markName: true
    });
    expect(project.freeform).toMatchObject({
      registration_film: 'clip',
      registration_clip_clearance_mm: 0.1,
      finish: { mark_name: true }
    });
    expect(fromProjectSettings(project)).toMatchObject({
      film: 'clip',
      clipClearanceMm: 0.1,
      markName: true
    });
    // The mark and the clip's fit are preferences to carry over; the frame belongs to its project.
    expect(sanitise({ markName: true, film: 'clip', clipClearanceMm: -0.1 })).toMatchObject({
      markName: true,
      film: 'none',
      clipClearanceMm: -0.1
    });
    // Without a clip, a project says nothing of its clearance.
    expect(
      toProjectSettings({ ...defaults, film: 'under', clipClearanceMm: 0.1 }).freeform
    ).not.toHaveProperty('registration_clip_clearance_mm');
    // While the frame is off, a clearance out of range must not block saving.
    const hidden = { ...defaults, film: 'clip' as const, clipClearanceMm: 9 };
    expect(toProjectSettings(hidden).freeform).toMatchObject({ registration_film: 'clip' });
    expect(toProjectSettings(hidden).freeform).not.toHaveProperty('registration_clip_clearance_mm');
    expect(toProjectSettings({ ...hidden, registrationClearanceMm: 0.3 }).freeform).toHaveProperty(
      'registration_clip_clearance_mm',
      9
    );
  });

  it('preserves old roof thickness, feet and joins when a project omits the flags', () => {
    const project = toProjectSettings({
      ...defaults,
      supportKind: 'raised',
      connectorRoof: 'teardrop'
    });
    expect(project.freeform.raised_connectors).toMatchObject({
      normal_roof: true,
      chamfer_feet: true,
      smooth_joins: true,
      fit_to_room: true
    });
    delete project.freeform.raised_connectors?.fit_to_room;
    delete project.freeform.raised_connectors?.normal_roof;
    delete project.freeform.raised_connectors?.chamfer_feet;
    delete project.freeform.raised_connectors?.smooth_joins;
    const restored = fromProjectSettings(project);
    expect(restored).toMatchObject({
      connectorRoof: 'teardrop',
      normalRoof: false,
      chamferFeet: false,
      smoothJoins: false,
      fitToRoom: false
    });
    expect(toProjectSettings(restored)).toEqual(project);
  });

  it('reads a flat beam from a project and keeps it apart from the triangular default', () => {
    const flat = { ...defaults, supportKind: 'raised' as const, connectorRoof: 'flat' as const };
    const project = toProjectSettings(flat);
    expect(project.freeform.raised_connectors).not.toHaveProperty('roof');
    expect(fromProjectSettings(project).connectorRoof).toBe('flat');
    // Turned off, a flat beam is remembered as a choice.
    const off = toProjectSettings({ ...flat, supportKind: 'none' });
    expect(fromProjectSettings(off).connectorRoof).toBe('flat');
  });

  it('gives remembered settings the new bridge sizes unless they were chosen', () => {
    const { fitToRoom, ...rest } = defaults;
    expect(fitToRoom).toBe(true);
    const earlier = { ...rest, connectorWidthMm: 1.2, beamMm: 1, connectorRoof: 'flat' };
    expect(sanitise(earlier)).toEqual(defaults);
    const chosen = { ...rest, connectorWidthMm: 2, beamMm: 0.8, connectorRoof: 'teardrop' };
    expect(sanitise(chosen)).toMatchObject({
      connectorWidthMm: 2,
      beamMm: 0.8,
      connectorRoof: 'teardrop',
      fitToRoom: true
    });
    // Chosen since, the old values stay.
    const since = { ...earlier, fitToRoom: false };
    expect(sanitise(since)).toMatchObject(since);
  });

  it('preserves format-6 joins even when raised bridges are temporarily turned off', () => {
    const project = toProjectSettings({
      ...defaults,
      supportKind: 'raised',
      connectorRoof: 'teardrop'
    });
    delete project.freeform.raised_connectors?.smooth_joins;
    const restored = fromProjectSettings(project);
    const inactive = toProjectSettings({ ...restored, supportKind: 'none' });
    expect(inactive.freeform.inactive_raised_connectors).toEqual(
      project.freeform.raised_connectors
    );
    const reenabled = { ...fromProjectSettings(inactive), supportKind: 'raised' as const };
    expect(toProjectSettings(reenabled)).toEqual(project);
  });

  it('keep what was stored and replace what is broken', () => {
    const read = sanitise({
      canvasWidthMm: 400,
      canvasHeightMm: '300',
      tileMm: null,
      dpi: Number.POSITIVE_INFINITY,
      mode: 'greyscale',
      background: '#123abc',
      gridColour: 'red',
      extra: true
    });
    expect(read.canvasWidthMm).toBe(400);
    expect(read.canvasHeightMm).toBe(200);
    expect(read.tileMm).toBe(5);
    expect(read.dpi).toBe(300);
    expect(read.mode).toBe('greyscale');
    expect(read.background).toBe('#123abc');
    expect(read.gridColour).toBe('#000000');
    expect(read).not.toHaveProperty('extra');
    expect(sanitise({ mode: 'sepia' }).mode).toBe('colour');
    expect(sanitise('nonsense')).toEqual(defaults);
  });

  it('keep only well-formed merges and skipped paints', () => {
    const read = sanitise({
      sizing: 'pixels',
      merges: [['#9c3d17', '#e8772e'], ['#9c3d17'], ['#FFFFFF', '#000000'], 'x'],
      skipped: ['#ffffff', 7, '#abc'],
      stencilCanvasColour: 'yes'
    });
    expect(read.sizing).toBe('pixels');
    expect(read.merges).toEqual([['#9c3d17', '#e8772e']]);
    expect(read.skipped).toEqual(['#ffffff']);
    expect(read.stencilCanvasColour).toBe(false);
    expect(sanitise({ sizing: 'stretch', merges: {} }).sizing).toBe('bed');
  });

  it('leave out-of-range values for the engine to explain', () => {
    expect(sanitise({ canvasWidthMm: -5 }).canvasWidthMm).toBe(-5);
  });

  it('repair saved defaults before they seed a project', () => {
    const repaired = normaliseDefaults({
      cellMm: 3,
      bedWidthMm: 40,
      marginMm: 1,
      thicknessMm: 50,
      connectorClearanceMm: 1,
      chamferMm: 3
    });
    expect(repaired).toMatchObject({
      cellMm: 0.1,
      bedWidthMm: 256,
      marginMm: 10,
      thicknessMm: 1.2,
      connectorClearanceMm: 5,
      chamferMm: 0
    });
    expect(normaliseDefaults(undefined)).toEqual(defaults);
  });

  it('keep valid explicit saved defaults and replace only what is unusable', () => {
    const kept = normaliseDefaults({
      cellMm: 0.2,
      bedWidthMm: 300,
      bedDepthMm: 320,
      tileMm: 12,
      colours: 32,
      marginMm: 25,
      supportKind: 'flat',
      bridgeWidthMm: 1.8,
      skipped: ['#202030']
    });
    expect(kept).toMatchObject({
      cellMm: 0.2,
      bedWidthMm: 300,
      bedDepthMm: 320,
      tileMm: 12,
      colours: 32,
      marginMm: 25,
      supportKind: 'flat',
      bridgeWidthMm: 1.8,
      skipped: ['#202030']
    });
    // Fields left out still take the engine's default.
    expect(kept.canvasWidthMm).toBe(200);
    expect(kept.artWidthMm).toBe(200);
  });

  it.each(['pixels', 'canvas'] as const)('repairs a subpixel tile in %s sizing', (sizing) => {
    expect(normaliseDefaults({ sizing, dpi: 72, tileMm: 0.1 })).toMatchObject({
      sizing,
      dpi: 72,
      tileMm: 5
    });
    expect(normaliseDefaults({ sizing, dpi: 127.6, tileMm: 0.1 }).tileMm).toBe(0.1);
  });

  it('repairs only canvas sides that cannot fit a tile and both quantised lines', () => {
    const settings = {
      dpi: 254,
      tileMm: 1.1,
      lineMm: 0.01,
      canvasWidthMm: 1.29,
      canvasHeightMm: 1.3
    };
    expect(normaliseDefaults({ ...settings, sizing: 'canvas' })).toMatchObject({
      ...settings,
      canvasWidthMm: 200
    });
    expect(normaliseDefaults({ ...settings, sizing: 'pixels' })).toMatchObject(settings);
  });

  it('allows a valid large tile even if the default canvas would still be too small', () => {
    const repaired = normaliseDefaults({
      sizing: 'canvas',
      dpi: 254,
      tileMm: 1_000,
      lineMm: 20,
      canvasWidthMm: 1,
      canvasHeightMm: 1_100
    });
    expect(repaired.canvasWidthMm).toBeCloseTo(1_040, 9);
    expect(repaired.tileMm).toBe(1_000);
    expect(repaired.canvasHeightMm).toBe(1_100);
  });

  it('compare by value, with an empty field equal to itself', () => {
    expect(equalSettings(defaults, { ...defaults })).toBe(true);
    expect(equalSettings(defaults, { ...defaults, lineMm: 0.6 })).toBe(false);
    const empty = { ...defaults, tileMm: Number.NaN };
    expect(equalSettings(empty, { ...empty })).toBe(true);
    const merged = { ...defaults, merges: [['#000000', '#ffffff']] as [string, string][] };
    expect(equalSettings(merged, { ...merged, merges: [['#000000', '#ffffff']] })).toBe(true);
    expect(equalSettings(merged, { ...merged, merges: [['#ffffff', '#000000']] })).toBe(false);
    expect(equalSettings(defaults, { ...defaults, skipped: ['#ffffff'] })).toBe(false);
  });

  it('round whole numbers for the engine and keep colours as project hex strings', () => {
    const project = toProjectSettings({
      ...defaults,
      dpi: 299.6,
      colours: 7.4,
      background: '#c02f34',
      merges: [
        ['#9c3d17', '#e8772e'],
        ['#000000', '#ffffff']
      ]
    });
    expect(project.tiles.dpi).toBe(300);
    expect(project.colours.count).toBe(7);
    expect(project.colours.background).toBe('#c02f34');
    expect(project.stencils.merges).toEqual([
      ['#9c3d17', '#e8772e'],
      ['#000000', '#ffffff']
    ]);
  });

  it('round-trips both modes in the project file settings', () => {
    const mixed = {
      ...defaults,
      projectMode: 'freeform',
      sizing: 'pixels',
      sizeMode: 'within',
      artWidthMm: 175,
      artHeightMm: 135,
      supportKind: 'flat',
      bridgeWidthMm: 1.4,
      connectorRoof: 'teardrop',
      registrationClearanceMm: 0.35,
      registrationExtraHeightMm: 0,
      bedDepthMm: 210,
      skipped: ['#202030']
    } as const;
    const p = toProjectSettings({ ...mixed, skipped: [...mixed.skipped] });
    expect(p.freeform.size).toEqual({ within_mm: [175, 135] });
    expect(fromProjectSettings(p)).toEqual(mixed);
  });

  it('keeps both support sizes and the finishing when the active support changes', () => {
    const settings: Settings = {
      ...defaults,
      supportKind: 'raised',
      bridgeWidthMm: 1.6,
      connectorWidthMm: 2.3,
      connectorClearanceMm: 5.2,
      beamMm: 0.9,
      warnSpanMm: 33,
      paintOrder: ['#193559', '#ffffff'],
      mark: 'ral',
      chamferMm: 0.35,
      overlapMm: 0.2,
      matchRal: true
    };
    for (const supportKind of ['none', 'flat', 'raised'] as const) {
      const selected = { ...settings, supportKind };
      const project = toProjectSettings(selected);
      expect(project.freeform.raised_connectors !== undefined).toBe(supportKind === 'raised');
      expect(project.freeform.bridge_width_mm !== undefined).toBe(supportKind === 'flat');
      expect(fromProjectSettings(project)).toEqual(selected);
    }
    expect(sanitise({ bridgeWidthMm: 1.8 })).toMatchObject({
      supportKind: 'flat',
      bridgeWidthMm: 1.8
    });
  });

  it('take a picture for pixel art while Fit to bed keeps its tiles useful', () => {
    const picture = (pixelsX: number, pixelsY: number) => ({
      width: pixelsX * 20,
      height: pixelsY * 20,
      pixelsX,
      pixelsY
    });
    const bed = (bedWidthMm: number, bedDepthMm: number) => ({
      ...defaults,
      bedWidthMm,
      bedDepthMm
    });
    // The same pictures and beds as the engine's test of its suggested sizing.
    const guess = (x: number, y: number, w: number, d: number) =>
      guessSizing(picture(x, y), bed(w, d));
    expect(guess(22, 22, 256, 256)).toBe('bed');
    expect(guess(128, 64, 256, 256)).toBe('bed');
    expect(guess(140, 140, 256, 256)).toBe('bed');
    expect(guess(150, 100, 256, 256)).toBe('canvas');
    expect(guess(100, 100, 180, 180)).toBe('bed');
    expect(guess(110, 110, 180, 180)).toBe('canvas');
    expect(guess(60, 140, 300, 120)).toBe('bed');
    expect(guess(300, 300, 256, 256)).toBe('canvas');
    // The engine's own figures: 22 pixels on a 256 mm bed at 300 DPI.
    expect(bedTileMm(picture(22, 22), bed(256, 256))).toBeCloseTo((128 / 300) * 25.4, 9);
  });

  it('leave the canvas colour without a stencil until it is ticked', () => {
    const white = '#ffffff';
    const red = '#c02f34';
    expect(isSkipped(defaults, white)).toBe(true);
    expect(isSkipped(defaults, red)).toBe(false);

    const ticked = { ...defaults, ...toggledStencil(defaults, white) };
    expect(isSkipped(ticked, white)).toBe(false);
    const unticked = { ...ticked, ...toggledStencil(ticked, white) };
    expect(isSkipped(unticked, white)).toBe(true);
    expect(unticked.skipped).toEqual([]);

    const noRed = { ...defaults, ...toggledStencil(defaults, red) };
    expect(noRed.skipped).toEqual([red]);
    expect(isSkipped({ ...noRed, ...toggledStencil(noRed, red) }, red)).toBe(false);
    // Another canvas colour, and white is a paint like any other.
    expect(isSkipped({ ...defaults, background: '#000000' }, white)).toBe(false);
  });
});
