<script lang="ts">
  import {
    Box3,
    BoxGeometry,
    CylinderGeometry,
    DirectionalLight,
    EdgesGeometry,
    Group,
    HemisphereLight,
    LineBasicMaterial,
    LineSegments,
    type Material as Look,
    Mesh,
    MeshBasicMaterial,
    MeshLambertMaterial,
    PerspectiveCamera,
    Plane,
    Raycaster,
    Scene,
    Vector2,
    Vector3,
    WebGLRenderer
  } from 'three';
  import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
  import { STLLoader } from 'three/addons/loaders/STLLoader.js';
  import type {
    Ends,
    PlateDrawing,
    PlateReport,
    Point,
    RoofProfile,
    SupportDrawing
  } from '../engine/client';
  import BridgePopover from './BridgePopover.svelte';
  import type { CanvasActions } from './bench-space';
  import { feet, type Foot, landingDepth, Material, toMm, toUm } from './landing';
  import { raisedDimensions } from './settings';
  import { text } from './text';

  import type { PrintMeshes, Workbench } from './workbench.svelte';

  interface Props {
    bench: Workbench;
    plate: PlateReport;
    width: number;
    height: number;
    dark: boolean;
    /** The canvas's floating zoom and reset buttons, which drive this view. */
    actions?: CanvasActions | undefined;
    /** The id of the text that explains how to use this view. */
    describedby?: string | undefined;
  }

  /** A bridge as this view outlines it, in millimetres from the plate's bottom-left. */
  interface Shape {
    a: Point;
    b: Point;
    widthMm: number;
    /** A raised bridge's beam, from its underside to the top of its roof. */
    beam: [number, number] | undefined;
  }

  /** What the bridge layer shows over the plate. */
  interface BridgeScene {
    /** The built bridges, for picking; the hovered and selected ones are tinted. */
    bridges: { support: SupportDrawing; shape: Shape }[];
    hovered: SupportDrawing | undefined;
    selected: SupportDrawing | undefined;
    /** Where a bridge would go while an end is dragged or a new one is placed. */
    ghost: { shape: Shape; feet: Foot[]; holds: boolean[] } | undefined;
    /** The ends that can be dragged: the selected bridge's, or those placed so far. */
    handles: { end: 0 | 1; point: Point; holds: boolean | undefined }[];
    handleMm: number;
    thicknessMm: number;
    sizeMm: Point;
  }

  type Hit =
    | { kind: 'handle'; end: 0 | 1 }
    | { kind: 'bridge'; support: SupportDrawing }
    | { kind: 'plate'; point: Point };

  let { bench, plate, width, height, dark, actions = $bindable(), describedby }: Props = $props();
  const CLICK_DISTANCE = 5;
  let canvas = $state<HTMLCanvasElement>();
  let space = $state<HTMLDivElement>();
  let parts = $state.raw<{ plate: PlateReport; meshes: PrintMeshes }>();
  let rig = $state.raw<ReturnType<typeof viewer>>();
  let failed = $state(false);
  let hovered = $state.raw<SupportDrawing>();
  let cursor = $state('');
  /** An end being dragged: of the selected bridge, or of the draft if `support` is unset. */
  let drag = $state.raw<{
    end: 0 | 1;
    start: Ends;
    ends: Ends;
    pointer: number;
    moved: boolean;
    support: SupportDrawing | undefined;
  }>();
  /** Where a bridge was dropped on the current drawing. */
  let settling = $state.raw<{
    support: SupportDrawing;
    ends: Ends;
    on: PlateDrawing | undefined;
  }>();
  let press: { x: number; y: number; pointer: number } | undefined;
  /** Places the bridge editor beside its bridge again, as the view turns. */
  let placeEditor: (() => void) | undefined;
  let hoverFrame = 0;
  const geometryCurrent = $derived(
    bench.current && bench.valid && !bench.opening && parts?.plate === plate
  );
  const loading = $derived(!geometryCurrent && (!bench.current || bench.opening || bench.valid));
  const showFrame = $derived(geometryCurrent && !!parts?.meshes.frame);
  const drawing = $derived(bench.drawing);
  const supports = $derived(bench.supportKind === 'none' ? [] : (drawing?.supports ?? []));
  const selected = $derived(bench.selectedSupport);
  const index = $derived(selected ? supports.indexOf(selected) : -1);
  const draft = $derived(bench.supportDraft);
  const raised = $derived(bench.supportKind === 'raised');
  const thicknessMm = $derived(bench.freeform?.thicknessMm ?? bench.settings.thicknessMm);
  const editable = $derived(geometryCurrent && bench.ready && !bench.checkingSupport);
  const material = $derived(
    drawing ? new Material(drawing.landing ?? drawing.plate, drawing.height_mm) : undefined
  );
  /** The drag, while what it moves is still on show. */
  const dragging = $derived(
    drag && editable && (drag.support ? drag.support === selected && !draft : !!draft)
      ? drag
      : undefined
  );
  const held = $derived(!!dragging);

  /** About how far the engine lifts a raised bridge's roof; the mesh itself is exact. */
  function rise(lengthMm: number, widthMm: number, roof: RoofProfile): number {
    if (roof === 'flat') {
      const gap = lengthMm - 2 * widthMm;
      return Math.min(8, Math.floor(Math.max(0, gap - 30) / 0.4) * 0.2);
    }
    const half = Math.max(0, lengthMm / 2 - widthMm);
    return roof === 'teardrop' && half >= 0.1 ? half * Math.SQRT2 : half;
  }

  function shapeOf(support: SupportDrawing | undefined, ends: Ends): Shape {
    const a = toMm(ends[0]);
    const b = toMm(ends[1]);
    if (!raised) return { a, b, widthMm: bench.settings.bridgeWidthMm, beam: undefined };
    const defaults = raisedDimensions(bench.settings);
    const own = support?.raised;
    const widthMm = own?.width_mm ?? defaults.width_mm;
    const clearance = own?.clearance_mm ?? defaults.clearance_mm;
    const roof = own ? (own.roof ?? 'flat') : defaults.roof;
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const top = clearance + rise(length, widthMm, roof) + (own?.beam_mm ?? defaults.beam_mm);
    return { a, b, widthMm, beam: [clearance, top] };
  }

  function ghostFor(ends: Ends, support: SupportDrawing | undefined): BridgeScene['ghost'] {
    if (!ends.every((point) => point.every(Number.isFinite))) return;
    const shape = shapeOf(support, ends);
    const landings = feet(ends, shape.widthMm, landingDepth(shape.widthMm, raised)) ?? [];
    return {
      shape,
      feet: landings,
      holds: landings.map((foot) => material?.holds(foot) ?? true)
    };
  }

  /** A bridge being moved, and where to: while dragged, checked, and the plate rebuilt. */
  const shifted = $derived.by(() => {
    if (draft) return;
    if (dragging?.support) return { support: dragging.support, ends: dragging.ends };
    if (settling?.on === drawing && (bench.checkingSupport || !bench.current)) return settling;
    return;
  });

  const scene = $derived.by((): BridgeScene => {
    const ghost = draft
      ? ghostFor(draft.ends, draft.support)
      : shifted
        ? ghostFor(shifted.ends, shifted.support)
        : undefined;
    const ends = draft
      ? draft.ends
      : selected && !selected.issue && editable
        ? (dragging?.ends ?? selected.ends)
        : undefined;
    const sizeMm: Point = drawing
      ? [drawing.width_mm, drawing.height_mm]
      : [plate.width_mm, plate.height_mm];
    return {
      bridges: draft
        ? []
        : supports.flatMap((support) =>
            support.issue ? [] : [{ support, shape: shapeOf(support, support.ends) }]
          ),
      hovered: dragging ? undefined : hovered,
      selected,
      ghost,
      handles: ends
        ? ([0, 1] as const).flatMap((end) =>
            ends[end].every(Number.isFinite)
              ? [{ end, point: toMm(ends[end]), holds: ghost?.holds[end] }]
              : []
          )
        : [],
      handleMm: Math.min(4, Math.max(0.8, Math.hypot(...sizeMm) * 0.012)),
      thicknessMm,
      sizeMm
    };
  });

  $effect(() => {
    if (!canvas) return;
    try {
      const view = viewer(
        canvas,
        () => (failed = true),
        () => placeEditor?.()
      );
      rig = view;
      return () => {
        cancelAnimationFrame(hoverFrame);
        view.dispose();
      };
    } catch {
      failed = true;
    }
  });

  $effect(() => {
    if (!bench.ready || geometryCurrent || failed) return;
    const requested = plate;
    let waiting = true;
    void bench.printMeshes(requested).then(
      (next) => {
        if (waiting && next) parts = { plate: requested, meshes: next };
      },
      () => {
        if (waiting) failed = true;
      }
    );
    return () => {
      waiting = false;
    };
  });

  $effect(() => {
    if (parts && rig) {
      try {
        return rig.mount(parts.meshes);
      } catch {
        failed = true;
      }
    }
  });

  $effect(() => {
    if (parts) rig?.show(bench.assembly === 'exploded', dark);
  });

  $effect(() => {
    if (parts && rig) rig.bridges(scene, dark);
  });

  // A drag whose bridge has been closed, or replaced by an undo, ends there.
  $effect(() => {
    if (drag && !dragging) stopDrag();
  });

  // Escape puts a dragged end back, before the bridge editor or placement can take it.
  $effect(() => {
    if (!held) return;
    const escape = (event: KeyboardEvent): void => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      cancelDrag();
    };
    window.addEventListener('keydown', escape, true);
    return () => {
      window.removeEventListener('keydown', escape, true);
    };
  });

  $effect(() => {
    const view = rig;
    actions = view && {
      zoomIn: view.zoomIn,
      zoomOut: view.zoomOut,
      reset: view.reset,
      disabled: !geometryCurrent
    };
    return () => {
      actions = undefined;
    };
  });

  /** `moved` is called after the scene has moved on the screen. */
  function viewer(canvas: HTMLCanvasElement, lost: () => void, moved: () => void) {
    const scene = new Scene();
    const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    const camera = new PerspectiveCamera(36, 1, 0.1, 10000);
    camera.up.set(0, 0, 1);
    camera.position.set(200, -260, 200);
    const orbit = new OrbitControls(camera, canvas);
    const light = new DirectionalLight(0xffffff, 2);
    light.position.set(-4, -5, 9);
    scene.add(light, new HemisphereLight(0xf4f7ff, 0x535964, 2));

    const group = new Group();
    scene.add(group);
    const loader = new STLLoader();
    const plateMaterial = new MeshLambertMaterial();
    const frameMaterial = new MeshLambertMaterial();
    let top: Mesh | undefined;
    let frame: Mesh | undefined;
    let extent = 0;
    let lift = 0;
    /** Whether the person has turned, moved or zoomed the view since it was fitted. */
    let steered = false;
    const centre = new Vector3();

    // Bridges, handles and the outline of a bridge being placed, in the plate's own space.
    const layer = new Group();
    const cube = new BoxGeometry(1, 1, 1);
    const edges = new EdgesGeometry(cube);
    const cylinder = new CylinderGeometry(1, 1, 1, 32).rotateX(Math.PI / 2);
    const tint = (opacity: number): MeshBasicMaterial =>
      new MeshBasicMaterial({ transparent: true, opacity, depthWrite: false });
    // Handles stay in front of the bridges and the plate, so they can always be seen.
    const front = (): MeshBasicMaterial =>
      new MeshBasicMaterial({ transparent: true, depthTest: false, depthWrite: false });
    const picker = new MeshBasicMaterial({ visible: false });
    const hoverLook = tint(0.22);
    const selectedLook = tint(0.26);
    // The plate is blue-grey, so a tint alone hardly shows: the selection is outlined too.
    const outlineLook = new LineBasicMaterial();
    const ghostLook = tint(0.3);
    const goodFoot = tint(0.62);
    const badFoot = tint(0.7);
    const ringLook = front();
    const handleLook = front();
    const badHandle = front();
    const looks: Look[] = [
      picker,
      hoverLook,
      selectedLook,
      outlineLook,
      ghostLook,
      goodFoot,
      badFoot,
      ringLook,
      handleLook,
      badHandle
    ];
    let pickable: { mesh: Mesh; support: SupportDrawing }[] = [];
    let handles: { mesh: Mesh; end: 0 | 1 }[] = [];
    let limits = { thicknessMm: 0, sizeMm: [0, 0] as Point };
    const raycaster = new Raycaster();
    const pointer = new Vector2();
    let movedFrame = 0;

    const render = (): void => {
      renderer.render(scene, camera);
      cancelAnimationFrame(movedFrame);
      movedFrame = requestAnimationFrame(moved);
    };
    const reset = (): void => {
      if (!extent) return;
      const fit = Math.min(1, camera.aspect);
      // Leave room above the frame for the plate to lift.
      const distance = (extent / 2 + lift) / (Math.sin((camera.fov * Math.PI) / 360) * fit);
      orbit.target.copy(centre);
      camera.position
        .copy(orbit.target)
        .addScaledVector(new Vector3(0.9, -1.5, 1.2).normalize(), distance);
      camera.near = distance / 400;
      camera.far = distance * 20;
      camera.updateProjectionMatrix();
      orbit.minDistance = extent / 4;
      orbit.maxDistance = distance * 3;
      orbit.update();
      steered = false;
      render();
    };
    const size = (): void => {
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      if (w <= 0 || h <= 0) return;
      renderer.setSize(w, h, false);
      const previous = camera.aspect;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      // Fit the plate to the new shape, unless the person has chosen their own view.
      if (previous !== camera.aspect && extent && !steered) reset();
      else render();
    };
    const resize = new ResizeObserver(size);
    resize.observe(canvas);
    orbit.addEventListener('change', render);
    orbit.addEventListener('start', () => {
      steered = true;
    });

    const arrows = new Map([
      ['ArrowLeft', [-1, 0]],
      ['ArrowRight', [1, 0]],
      ['ArrowUp', [0, -1]],
      ['ArrowDown', [0, 1]]
    ]);
    const zoomStep = 1 / 1.2;
    const zoomIn = (): void => {
      steered = true;
      orbit.dollyIn(zoomStep);
    };
    const zoomOut = (): void => {
      steered = true;
      orbit.dollyOut(zoomStep);
    };
    const key = (event: KeyboardEvent): void => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const arrow = arrows.get(event.key);
      if (arrow) {
        steered = true;
        const [x = 0, y = 0] = arrow;
        if (event.shiftKey) orbit.pan(x * 20, y * 20);
        else if (x) orbit.rotateLeft(-x * 0.13);
        else orbit.rotateUp(-y * 0.13);
      } else {
        switch (event.key) {
          case '+':
          case '=':
            zoomIn();
            break;
          case '-':
            zoomOut();
            break;
          case '0':
            reset();
            break;
          default:
            return;
        }
      }
      event.preventDefault();
    };
    canvas.addEventListener('webglcontextlost', lost);

    function clearLayer(): void {
      layer.clear();
      pickable = [];
      handles = [];
    }

    function clear(): void {
      clearLayer();
      top?.remove(layer);
      top?.geometry.dispose();
      frame?.geometry.dispose();
      group.clear();
      top = undefined;
      frame = undefined;
    }

    /** Stretches a unit box from `a` to `b`, `widthMm` across, between two heights. */
    function span<T extends Mesh | LineSegments>(
      item: T,
      [a, b]: [Point, Point],
      widthMm: number,
      z0: number,
      z1: number
    ): T {
      const length = Math.hypot(b[0] - a[0], b[1] - a[1]);
      item.scale.set(Math.max(length, 0.01), widthMm, Math.max(z1 - z0, 0.01));
      item.position.set((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (z0 + z1) / 2);
      item.rotation.z = Math.atan2(b[1] - a[1], b[0] - a[0]);
      layer.add(item);
      return item;
    }

    function bar(a: Point, b: Point, widthMm: number, z0: number, z1: number, look: Look): Mesh {
      return span(new Mesh(cube, look), [a, b], widthMm, z0, z1);
    }

    const middle = (p: Point, q: Point): Point => [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];

    /** A foot, from its outer edge inwards, between two heights. */
    function pad([p0, p1, p2, p3]: Foot, z0: number, z1: number, look: Look): void {
      const across = Math.hypot(p1[0] - p0[0], p1[1] - p0[1]);
      bar(middle(p0, p1), middle(p2, p3), across, z0, z1, look);
    }

    function disc(point: Point, radius: number, z: number, look: Look, order = 0): Mesh {
      const mesh = new Mesh(cylinder, look);
      mesh.scale.set(radius, radius, 0.2);
      mesh.position.set(point[0], point[1], z + 0.15);
      mesh.renderOrder = order;
      layer.add(mesh);
      return mesh;
    }

    function aim(clientX: number, clientY: number): void {
      const rect = canvas.getBoundingClientRect();
      pointer.set(
        ((clientX - rect.left) / rect.width) * 2 - 1,
        -((clientY - rect.top) / rect.height) * 2 + 1
      );
      raycaster.setFromCamera(pointer, camera);
    }

    /** Where the pointer meets the plane of the plate's top, in its own millimetres. */
    function surface(clientX: number, clientY: number): Point | undefined {
      if (!top) return;
      aim(clientX, clientY);
      const plane = new Plane(new Vector3(0, 0, 1), -(top.position.z + limits.thicknessMm));
      const hit = raycaster.ray.intersectPlane(plane, new Vector3());
      return hit ? [hit.x - top.position.x, hit.y - top.position.y] : undefined;
    }

    /** What is under the pointer: a handle first, then a bridge, then the plate's top. */
    function pick(clientX: number, clientY: number): Hit | undefined {
      if (!top) return;
      aim(clientX, clientY);
      const [handle] = raycaster.intersectObjects(
        handles.map(({ mesh }) => mesh),
        false
      );
      const grabbed = handle && handles.find(({ mesh }) => mesh === handle.object);
      if (grabbed) return { kind: 'handle', end: grabbed.end };
      const [bridge] = raycaster.intersectObjects(
        pickable.map(({ mesh }) => mesh),
        false
      );
      const chosen = bridge && pickable.find(({ mesh }) => mesh === bridge.object);
      if (chosen) return { kind: 'bridge', support: chosen.support };
      const point = surface(clientX, clientY);
      const [w, h] = limits.sizeMm;
      if (point && point[0] >= 0 && point[1] >= 0 && point[0] <= w && point[1] <= h)
        return { kind: 'plate', point };
      return;
    }

    return {
      mount(parts: PrintMeshes): () => void {
        try {
          top = new Mesh(loader.parse(parts.plate.slice().buffer), plateMaterial);
          top.position.set(parts.insetMm, parts.insetMm, 0);
          top.add(layer);
          group.add(top);
          if (parts.frame) {
            frame = new Mesh(loader.parse(parts.frame.slice().buffer), frameMaterial);
            group.add(frame);
          }
          const box = new Box3().setFromObject(group);
          const before = extent;
          extent = box.getSize(new Vector3()).length();
          lift = parts.frame ? Math.max(8, extent * 0.12) : 0;
          box.getCenter(centre);
          centre.z += lift * 0.25;
          // A plate rebuilt after an edit keeps the view the person chose, if its size held.
          if (steered && Math.abs(extent - before) <= before * 0.01) render();
          else reset();
          return clear;
        } catch (error) {
          clear();
          throw error;
        }
      },
      show(exploded: boolean, dark: boolean): void {
        plateMaterial.color.set(dark ? 0x8ba6c1 : 0x90a6c0);
        frameMaterial.color.set(dark ? 0x555b68 : 0x555962);
        if (top) top.position.z = exploded ? lift : 0;
        render();
      },
      bridges(state: BridgeScene, dark: boolean): void {
        clearLayer();
        limits = { thicknessMm: state.thicknessMm, sizeMm: state.sizeMm };
        const accent = dark ? 0x60a5fa : 0x2563eb;
        for (const look of [hoverLook, selectedLook, outlineLook, ghostLook, goodFoot, handleLook])
          look.color.set(accent);
        for (const look of [badFoot, badHandle]) look.color.set(dark ? 0xff6b6b : 0xdc2626);
        ringLook.color.set(dark ? 0x15171c : 0xffffff);
        const t = state.thicknessMm;
        for (const { support, shape } of state.bridges) {
          const look =
            support === state.selected
              ? selectedLook
              : support === state.hovered
                ? hoverLook
                : picker;
          // A little wider and taller than the bridge, so that it is easy to pick.
          const height = (shape.beam?.[1] ?? t) + 0.3;
          const across = Math.max(shape.widthMm, 1.2) + 0.6;
          pickable.push({ mesh: bar(shape.a, shape.b, across, 0, height, look), support });
          if (support === state.selected)
            span(new LineSegments(edges, outlineLook), [shape.a, shape.b], across, 0, height);
        }
        if (state.ghost) {
          const { shape, feet, holds } = state.ghost;
          const [under, over] = shape.beam ?? [0, t + 0.08];
          bar(shape.a, shape.b, shape.widthMm, under, over, ghostLook);
          feet.forEach((foot, i) => {
            pad(foot, t, shape.beam ? under : t + 0.3, holds[i] === false ? badFoot : goodFoot);
          });
        }
        const r = state.handleMm;
        for (const { end, point, holds } of state.handles) {
          disc(point, r * 1.45, t, ringLook, 10);
          disc(point, r, t, holds === false ? badHandle : handleLook, 11);
          handles.push({ mesh: disc(point, r * 2.4, t, picker), end });
        }
        render();
      },
      pick,
      surface,
      /** Where a bridge appears on the screen, to place its editor beside it. */
      screenRect(support: SupportDrawing): DOMRectReadOnly | undefined {
        const found = pickable.find((item) => item.support === support);
        if (!found) return;
        const bounds = new Box3().setFromObject(found.mesh);
        const rect = canvas.getBoundingClientRect();
        const xs: number[] = [];
        const ys: number[] = [];
        for (const x of [bounds.min.x, bounds.max.x])
          for (const y of [bounds.min.y, bounds.max.y])
            for (const z of [bounds.min.z, bounds.max.z]) {
              const corner = new Vector3(x, y, z).project(camera);
              xs.push(rect.left + ((corner.x + 1) / 2) * rect.width);
              ys.push(rect.top + ((1 - corner.y) / 2) * rect.height);
            }
        const left = Math.max(rect.left, Math.min(...xs));
        const upper = Math.max(rect.top, Math.min(...ys));
        const right = Math.min(rect.right, Math.max(...xs));
        const lower = Math.min(rect.bottom, Math.max(...ys));
        return new DOMRectReadOnly(
          left,
          upper,
          Math.max(0, right - left),
          Math.max(0, lower - upper)
        );
      },
      zoomIn,
      zoomOut,
      reset,
      key,
      dispose(): void {
        clear();
        cancelAnimationFrame(movedFrame);
        resize.disconnect();
        canvas.removeEventListener('webglcontextlost', lost);
        orbit.dispose();
        plateMaterial.dispose();
        frameMaterial.dispose();
        cube.dispose();
        edges.dispose();
        cylinder.dispose();
        for (const look of looks) look.dispose();
        renderer.dispose();
        renderer.forceContextLoss();
      }
    };
  }

  function pointerDown(event: PointerEvent): void {
    if (dragging) {
      // Another finger, while an end is dragged, must not turn the view under it.
      event.stopPropagation();
      event.preventDefault();
      return;
    }
    if (!event.isPrimary) {
      // A second finger turns a tap into a pinch.
      press = undefined;
      return;
    }
    if (event.button !== 0 || !rig) return;
    press = { x: event.clientX, y: event.clientY, pointer: event.pointerId };
    if (!editable) return;
    const hit = rig.pick(event.clientX, event.clientY);
    const support = draft ? undefined : selected;
    const ends = draft ? draft.ends : selected?.ends;
    if (hit?.kind !== 'handle' || !ends) return;
    // Keep the press from the orbit controls, and from the bridge editor's outside close.
    event.stopPropagation();
    event.preventDefault();
    space?.setPointerCapture(event.pointerId);
    drag = { end: hit.end, start: ends, ends, pointer: event.pointerId, moved: false, support };
    cursor = 'grabbing';
    press = undefined;
  }

  function pointerMove(event: PointerEvent): void {
    if (!rig) return;
    const current = dragging;
    if (current) {
      event.stopPropagation();
      if (current.pointer !== event.pointerId) return;
      const point = rig.surface(event.clientX, event.clientY);
      if (!point) return;
      const at = toUm(point);
      const ends: Ends = [...current.ends];
      ends[current.end] = at;
      drag = { ...current, ends, moved: true };
      if (!current.support) bench.setSupportEndAt(current.end, at);
      return;
    }
    // A press that travels turns the view, and is no click even if it comes back.
    if (
      press?.pointer === event.pointerId &&
      Math.hypot(event.clientX - press.x, event.clientY - press.y) > CLICK_DISTANCE
    )
      press = undefined;
    if (event.buttons) return;
    const { clientX, clientY } = event;
    cancelAnimationFrame(hoverFrame);
    hoverFrame = requestAnimationFrame(() => {
      const hit = editable ? rig?.pick(clientX, clientY) : undefined;
      hovered = hit?.kind === 'bridge' ? hit.support : undefined;
      cursor =
        hit?.kind === 'handle'
          ? 'grab'
          : hit?.kind === 'bridge'
            ? 'pointer'
            : draft && hit?.kind === 'plate'
              ? 'crosshair'
              : '';
    });
  }

  function pointerUp(event: PointerEvent): void {
    const current = dragging;
    if (current) {
      event.stopPropagation();
      if (current.pointer !== event.pointerId) return;
      stopDrag();
      cursor = 'grab';
      const { support, ends, moved } = current;
      if (!moved || !support) return;
      settling = { support, ends, on: drawing };
      void bench.moveSupport(support, ends).finally(() => {
        // A refused move goes back at once; a kept one stays until the plate is redrawn.
        if (settling?.ends === ends && bench.current) settling = undefined;
      });
      return;
    }
    const start = press;
    press = undefined;
    if (
      !rig ||
      start?.pointer !== event.pointerId ||
      Math.hypot(event.clientX - start.x, event.clientY - start.y) > CLICK_DISTANCE
    )
      return;
    const hit = rig.pick(event.clientX, event.clientY);
    // Turning the view keeps the bridge editor open; a click away from the bridges closes
    // it, even while a move is being checked.
    if (!draft && selected && hit?.kind !== 'bridge' && hit?.kind !== 'handle') {
      bench.closeSupport();
      return;
    }
    if (!editable) return;
    if (draft) {
      if (hit?.kind === 'plate') bench.setSupportEnd(toUm(hit.point));
    } else if (hit?.kind === 'bridge') bench.selectSupport(hit.support);
  }

  /** Ends a drag without keeping it: a dragged end of the draft goes back where it was. */
  function cancelDrag(): void {
    const current = dragging;
    stopDrag();
    cursor = '';
    if (current?.moved && !current.support) {
      bench.setSupportEndAt(current.end, current.start[current.end]);
    }
  }

  function stopDrag(): void {
    const pointer = drag?.pointer;
    drag = undefined;
    press = undefined;
    if (pointer !== undefined && space?.hasPointerCapture(pointer)) {
      space.releasePointerCapture(pointer);
    }
  }

  function anchor(): DOMRectReadOnly {
    return (
      (selected && rig?.screenRect(selected)) ??
      canvas?.getBoundingClientRect() ??
      new DOMRectReadOnly(window.innerWidth / 2, window.innerHeight / 2)
    );
  }
</script>

<figure style:width="{width}px">
  <figcaption class="label">
    {text.freeform.plateFor(plate.paint, plate.colour)}
    {#if bench.freeform?.frame}
      · {text.registration.heading}{/if}
  </figcaption>
  {#if failed}
    <p class="notice">{text.printPreview.unavailable}</p>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (The 3D view is an application: arrow keys turn it and Delete removes the selected bridge.) -->
    <div
      class="space"
      bind:this={space}
      aria-busy={loading}
      style:height="{height}px"
      role="application"
      tabindex="0"
      aria-label={text.printPreview.label}
      aria-describedby={describedby}
      onkeydown={(event) => {
        if (
          (event.key === 'Delete' || event.key === 'Backspace') &&
          selected &&
          editable &&
          !draft
        ) {
          event.preventDefault();
          bench.removeSupport(selected);
        } else rig?.key(event);
      }}
      onpointerdowncapture={pointerDown}
      onpointermovecapture={pointerMove}
      onpointerupcapture={pointerUp}
      onpointercancel={(event) => {
        if (drag?.pointer === event.pointerId) cancelDrag();
        else if (press?.pointer === event.pointerId) press = undefined;
      }}
      onlostpointercapture={(event) => {
        if (drag?.pointer === event.pointerId) cancelDrag();
      }}
      onpointerleave={() => {
        cancelAnimationFrame(hoverFrame);
        hovered = undefined;
        if (!dragging) cursor = '';
      }}
    >
      <canvas class:faded={!geometryCurrent} style:cursor={cursor || undefined} bind:this={canvas}
      ></canvas>
      {#if loading}<p class="loading note" role="status">
          {text.printPreview.loading}
        </p>{/if}
      {#if showFrame && bench.assembly === 'exploded'}
        <p class="lift note">{text.registration.lift}</p>
      {/if}
    </div>
  {/if}
</figure>

{#if selected && index >= 0 && !draft}
  {#key selected}
    <BridgePopover
      {bench}
      support={selected}
      {index}
      {anchor}
      dimmed={held}
      returnTo={() => space}
      keepsOpen={(target: Node) =>
        !!space?.contains(target) ||
        (target instanceof Element && !!target.closest('[data-canvas-controls]'))}
      follow={(place: () => void) => {
        placeEditor = place;
        return () => {
          if (placeEditor === place) placeEditor = undefined;
        };
      }}
    />
  {/key}
{/if}

<style>
  figure {
    display: grid;
    gap: 8px;
    margin: 0;
    max-width: 100%;
    min-width: 0;
  }

  .space {
    position: relative;
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .faded {
    opacity: 0.4;
  }

  .loading {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }

  .lift {
    position: absolute;
    inset: 8px auto auto 8px;
    max-width: calc(100% - 16px);
    padding: 4px 8px;
    background: color-mix(in srgb, var(--panel) 88%, transparent);
    pointer-events: none;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }

  canvas:active {
    cursor: grabbing;
  }
</style>
