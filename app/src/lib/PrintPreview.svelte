<script lang="ts">
  import { untrack } from 'svelte';
  import {
    Box3,
    BoxGeometry,
    BufferGeometry,
    DoubleSide,
    DirectionalLight,
    Float32BufferAttribute,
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
    ShapeGeometry,
    Vector2,
    Vector3,
    WebGLRenderer
  } from 'three';
  import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
  import { STLLoader } from 'three/addons/loaders/STLLoader.js';
  import { SVGLoader } from 'three/addons/loaders/SVGLoader.js';
  import type { Ends, PlateDrawing, Point, RoofProfile, SupportDrawing } from '../engine/client';
  import BridgeHint from './BridgeHint.svelte';
  import BridgePopover from './BridgePopover.svelte';
  import type { CanvasActions } from './bench-space';
  import {
    feet,
    type Foot,
    GRIP_RADIUS_PX,
    GRIP_SHARE,
    landingDepth,
    LONE_END_RADIUS_PX,
    Material,
    toMm,
    toUm,
    withinDragSlop
  } from './landing';
  import type { PrintPart } from './print-parts';
  import { raisedDimensions } from './settings';
  import { text } from './text';

  import type { PrintMeshes, Workbench } from './workbench.svelte';

  interface Props {
    bench: Workbench;
    active: boolean;
    part: PrintPart;
    turned: boolean;
    over: boolean;
    fit: 'bed' | 'part';
    resetCount: number;
    width: number;
    height: number;
    dark: boolean;
    /** The canvas's floating zoom and reset buttons, which drive this view. */
    actions?: CanvasActions | undefined;
    /** The id of the text that explains how to use this view. */
    describedby?: string | undefined;
    failed?: boolean;
    onmanual: () => void;
    onreset: () => void;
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
    /** The ends that can be dragged: a selected or hovered bridge's, or those placed so far. */
    handles: { end: 0 | 1; point: Point; foot?: Foot; holds: boolean | undefined }[];
    loneEnd: boolean;
    /** Whether the ends are those of a bridge being placed, whose clicks land beside them. */
    placing: boolean;
    thicknessMm: number;
    sizeMm: Point;
  }

  type Hit =
    | { kind: 'handle'; end: 0 | 1; nearby?: true }
    | { kind: 'bridge'; support: SupportDrawing }
    | { kind: 'plate'; point: Point };

  let {
    bench,
    active,
    part,
    turned,
    over,
    fit,
    resetCount,
    width,
    height,
    dark,
    actions = $bindable(),
    failed = $bindable(false),
    describedby,
    onmanual,
    onreset
  }: Props = $props();
  let canvas = $state<HTMLCanvasElement>();
  let space = $state<HTMLDivElement>();
  let parts = $state.raw<{ part: PrintPart; meshes: PrintMeshes }>();
  let rig = $state.raw<ReturnType<typeof viewer>>();
  let meshFailed = $state(false);
  let meshAttempt = $state(0);
  let hovered = $state.raw<SupportDrawing>();
  let cursor = $state('');
  /** An end being dragged: of a bridge, or of the draft if `support` is unset. */
  let drag = $state.raw<{
    end: 0 | 1;
    start: Ends;
    ends: Ends;
    pointer: number;
    offset: Point;
    pressedAt: Point;
    tapToPlace: boolean;
    moved: boolean;
    support: SupportDrawing | undefined;
  }>();
  /** Where a bridge was dropped on the current drawing. */
  let settling = $state.raw<{
    support: SupportDrawing;
    ends: Ends;
    on: PlateDrawing | undefined;
  }>();
  let press: { at: Point; pointer: number } | undefined;
  /** Places the bridge editor beside its bridge again, as the view turns. */
  let placeEditor: (() => void) | undefined;
  let hoverFrame = 0;
  /** The pointer's last event over the view, unless it is a finger, which cannot hover. */
  let resting: PointerEvent | undefined;
  const rest = (event: PointerEvent): void => {
    resting = event.pointerType === 'touch' ? undefined : event;
  };
  const geometryCurrent = $derived(
    bench.current && bench.valid && !bench.opening && parts?.part === part
  );
  const loading = $derived(
    !meshFailed && !geometryCurrent && (!bench.current || bench.opening || bench.valid)
  );
  const drawing = $derived(bench.drawingFor(part.plate));
  const supports = $derived(bench.supportKind === 'none' ? [] : (drawing?.supports ?? []));
  const selected = $derived(bench.selectedSupport);
  const index = $derived(selected ? supports.indexOf(selected) : -1);
  const draft = $derived(bench.supportDraft);
  const raised = $derived(bench.supportKind === 'raised');
  const thicknessMm = $derived(bench.freeform?.thicknessMm ?? bench.settings.thicknessMm);
  const editable = $derived(!!drawing && geometryCurrent && bench.ready && !bench.checkingSupport);
  const material = $derived(
    drawing ? new Material(drawing.landing ?? drawing.plate, drawing.height_mm) : undefined
  );
  /** The drag, while what it moves is still on show. */
  const dragging = $derived(
    drag && editable && (drag.support ? canMove(drag.support) : !!draft) ? drag : undefined
  );
  /** A hovered bridge offers its ends without its editor, unless another one is open. */
  const offered = $derived(!drag && !selected && hovered && canMove(hovered) ? hovered : undefined);
  /** The bridge whose ends can be dragged. */
  const movable = $derived(selected ?? dragging?.support ?? offered);
  const held = $derived(!!dragging);

  function canMove(support: SupportDrawing): boolean {
    return (
      editable &&
      !draft &&
      !support.issue &&
      supports.includes(support) &&
      (!selected || selected === support)
    );
  }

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
    const normal = own ? own.normal_roof : bench.settings.normalRoof;
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const top =
      clearance +
      rise(length, widthMm, roof) +
      (own?.beam_mm ?? defaults.beam_mm) * (normal && roof !== 'flat' ? Math.SQRT2 : 1);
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
      : movable && canMove(movable)
        ? (dragging?.ends ?? movable.ends)
        : undefined;
    const sizeMm: Point = drawing
      ? [drawing.width_mm, drawing.height_mm]
      : [part.width, part.depth];
    const widthMm = bridgeWidth(movable);
    const landings = draft
      ? ghost?.feet
      : ends &&
        feet(
          ends,
          widthMm,
          landingDepth(widthMm, raised),
          !dragging ? movable?.foot_flares_mm : undefined
        );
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
              ? [
                  {
                    end,
                    point: toMm(ends[end]),
                    ...(landings?.[end] ? { foot: landings[end] } : {}),
                    holds: ghost?.holds[end]
                  }
                ]
              : []
          )
        : [],
      loneEnd: !!draft && draft.ends.filter((point) => point.every(Number.isFinite)).length === 1,
      placing: !!draft,
      thicknessMm,
      sizeMm
    };
  });

  function bridgeWidth(support: SupportDrawing | undefined): number {
    return raised
      ? (support?.raised?.width_mm ?? bench.settings.connectorWidthMm)
      : bench.settings.bridgeWidthMm;
  }

  $effect(() => {
    if (!canvas) return;
    try {
      const view = viewer(
        canvas,
        () => (failed = true),
        () => placeEditor?.(),
        () => {
          hovered = undefined;
          onmanual();
        },
        () => {
          hovered = undefined;
          onreset();
        }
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
    // Returning to 3D retries a failure, but does not restart a request still running.
    if (active)
      untrack(() => {
        if (meshFailed) meshAttempt++;
      });
  });

  $effect(() => {
    if (!bench.ready || geometryCurrent || failed) return;
    const requested = part;
    const attempt = meshAttempt;
    let waiting = true;
    const stillWaiting = (): boolean => waiting && attempt === meshAttempt;
    meshFailed = false;
    const request = requested.plate
      ? bench.printMeshes(requested.plate)
      : bench
          .bedMesh(requested.id)
          .then((plate) => plate && { plate, frame: undefined, insetMm: 0 });
    void request.then(
      (next) => {
        if (!stillWaiting()) return;
        if (next) parts = { part: requested, meshes: next };
        else meshFailed = true;
      },
      () => {
        if (stillWaiting()) meshFailed = true;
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
    rig?.place(
      bench.settings.bedWidthMm,
      bench.settings.bedDepthMm,
      turned,
      over,
      part.id === 'frame' || part.id === 'clip',
      !!part.plate && bench.assembly === 'exploded',
      dark
    );
  });

  $effect(() => {
    rig?.fit(fit, resetCount);
  });

  $effect(() => {
    if (parts && rig) rig.bridges(parts.part === part ? scene : undefined, dark);
  });

  $effect(() => {
    if (parts && rig) rig.details(geometryCurrent ? drawing : undefined, bench.highlights, dark);
  });

  $effect(() => {
    rig?.showCurrent(geometryCurrent);
  });

  // A rebuilt plate may have a bridge under a pointer that has not moved since.
  $effect(() => {
    if (editable) untrack(hover);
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
  function viewer(
    canvas: HTMLCanvasElement,
    lost: () => void,
    moved: () => void,
    manual: () => void,
    refit: () => void
  ) {
    const scene = new Scene();
    const context = canvas.getContext('webgl2', { antialias: true, alpha: true });
    if (!context) throw new Error();
    const renderer = new WebGLRenderer({ canvas, context, antialias: true, alpha: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    const camera = new PerspectiveCamera(36, 1, 0.1, 10000);
    camera.up.set(0, 0, 1);
    camera.position.set(200, -260, 200);
    const orbit = new OrbitControls(camera, canvas);
    orbit.zoomToCursor = true;
    const light = new DirectionalLight(0xffffff, 2);
    light.position.set(-4, -5, 9);
    scene.add(light, new HemisphereLight(0xf4f7ff, 0x535964, 2));

    const group = new Group();
    const bed = new Group();
    scene.add(bed);
    scene.add(group);
    const loader = new STLLoader();
    const plateMaterial = new MeshLambertMaterial();
    const frameMaterial = new MeshLambertMaterial();
    const bedMaterial = new MeshLambertMaterial();
    const gridMaterial = new LineBasicMaterial();
    const bedBlock = new Mesh(new BoxGeometry(1, 1, 2), bedMaterial);
    const grid = new LineSegments(new BufferGeometry(), gridMaterial);
    bed.add(bedBlock, grid);
    let bedWidth = 0;
    let bedDepth = 0;
    let top: Mesh | undefined;
    let frame: Mesh | undefined;
    let frameTo: 'bed' | 'part' = 'bed';
    let expiry = -1;
    let partBounds = new Box3();
    let turn = false;
    let exploded = false;
    let inset = 0;
    /** Whether the person has turned, moved or zoomed the view since it was fitted. */
    let steered = false;

    // Bridges, handles and the outline of a bridge being placed, in the plate's own space.
    const layer = new Group();
    const cube = new BoxGeometry(1, 1, 1);
    const detailLayer = new Group();
    const svgLoader = new SVGLoader();
    const tint = (opacity: number): MeshBasicMaterial =>
      new MeshBasicMaterial({ transparent: true, opacity, depthWrite: false });
    // Handles stay in front of the bridges and the plate, so they can always be seen.
    const front = (): MeshBasicMaterial =>
      new MeshBasicMaterial({ transparent: true, depthTest: false, depthWrite: false });
    const picker = new MeshBasicMaterial({ visible: false });
    const ghostLook = tint(0.3);
    const hoverLook = front();
    const handleLook = front();
    const badHandle = front();
    hoverLook.opacity = 0.32;
    handleLook.opacity = 0.72;
    badHandle.opacity = 0.75;
    const looks: Look[] = [picker, hoverLook, ghostLook, handleLook, badHandle];
    const detailLooks = Array.from(
      { length: 4 },
      () =>
        new MeshBasicMaterial({
          side: DoubleSide,
          transparent: true,
          opacity: 0.6,
          depthTest: false,
          depthWrite: false
        })
    );
    let pickable: { mesh: Mesh; support: SupportDrawing }[] = [];
    let handles: { mesh: Mesh; end: 0 | 1 }[] = [];
    let loneEnd = false;
    let placing = false;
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
      if (!bedWidth) return;
      const box = partBounds.clone();
      if (frameTo === 'bed' || box.isEmpty()) box.union(new Box3().setFromObject(bed));
      const centre = box.getCenter(new Vector3());
      const direction = new Vector3(0.84, -1.45, 1.7).normalize();
      const right = new Vector3().crossVectors(camera.up, direction).normalize();
      const up = new Vector3().crossVectors(direction, right);
      const halfFov = Math.tan((camera.fov * Math.PI) / 360) * 0.84;
      let distance = 0;
      for (const x of [box.min.x, box.max.x])
        for (const y of [box.min.y, box.max.y])
          for (const z of [box.min.z, box.max.z]) {
            const corner = new Vector3(x, y, z).sub(centre);
            distance = Math.max(
              distance,
              corner.dot(direction) +
                Math.max(
                  Math.abs(corner.dot(up)) / halfFov,
                  Math.abs(corner.dot(right)) / (halfFov * camera.aspect)
                )
            );
          }
      orbit.target.copy(centre);
      camera.position.copy(centre).addScaledVector(direction, distance);
      camera.near = distance / 400;
      camera.far = Math.max(distance * 24, Math.hypot(bedWidth, bedDepth) * 10);
      camera.updateProjectionMatrix();
      orbit.minDistance = Math.min(2, distance / 20);
      orbit.maxDistance = Math.max(distance * 4, Math.hypot(bedWidth, bedDepth) * 4);
      orbit.update();
      steered = false;
      refit();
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
      if (previous !== camera.aspect && !steered) reset();
      else render();
    };
    const resize = new ResizeObserver(size);
    resize.observe(canvas);
    orbit.addEventListener('change', render);
    const steering = (): void => {
      steered = true;
      manual();
    };
    // Pointerdown alone can be a bridge pick. Only a changed camera counts as steering.
    let interacting = false;
    orbit.addEventListener('start', () => {
      interacting = true;
    });
    orbit.addEventListener('end', () => {
      interacting = false;
    });
    orbit.addEventListener('change', () => {
      if (interacting) steering();
    });

    const arrows = new Map([
      ['ArrowLeft', [-1, 0]],
      ['ArrowRight', [1, 0]],
      ['ArrowUp', [0, -1]],
      ['ArrowDown', [0, 1]]
    ]);
    const zoomStep = 1 / 1.2;
    const zoomIn = (): void => {
      steering();
      orbit.dollyIn(zoomStep);
    };
    const zoomOut = (): void => {
      steering();
      orbit.dollyOut(zoomStep);
    };
    const key = (event: KeyboardEvent): void => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const arrow = arrows.get(event.key);
      if (arrow) {
        steering();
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
    const horizontalWheel = (event: WheelEvent): void => {
      if (!event.deltaY) event.stopImmediatePropagation();
    };
    canvas.addEventListener('wheel', horizontalWheel, { capture: true, passive: true });

    function clearLayer(): void {
      layer.clear();
      pickable = [];
      handles = [];
    }

    function clear(): void {
      clearLayer();
      clearDetails();
      top?.remove(layer);
      top?.remove(detailLayer);
      top?.geometry.dispose();
      frame?.geometry.dispose();
      group.clear();
      top = undefined;
      frame = undefined;
    }

    function clearDetails(): void {
      for (const item of detailLayer.children) {
        if (item instanceof Mesh && item.geometry instanceof BufferGeometry)
          item.geometry.dispose();
      }
      detailLayer.clear();
    }

    function positionParts(): void {
      // Centre the actual exported footprint on the bed, then rotate the whole
      // assembly together. Bridge picks are transformed back into plate space.
      group.position.set(0, 0, 0);
      group.rotation.z = 0;
      if (top) top.position.set(inset, inset, exploded && frame ? 10 : 0);
      const box = new Box3();
      for (const mesh of [top, frame]) {
        if (mesh) {
          if (!mesh.geometry.boundingBox) mesh.geometry.computeBoundingBox();
          if (mesh.geometry.boundingBox)
            box.union(mesh.geometry.boundingBox.clone().translate(mesh.position));
        }
      }
      if (!box.isEmpty()) {
        const centre = box.getCenter(new Vector3());
        group.rotation.z = turn ? Math.PI / 2 : 0;
        centre.applyAxisAngle(new Vector3(0, 0, 1), group.rotation.z);
        group.position.set(-centre.x, -centre.y, 0);
      }
      const before = partBounds;
      group.updateMatrix();
      partBounds = box.applyMatrix4(group.matrix);
      if (!steered && !partBounds.equals(before)) reset();
      else render();
    }

    function setBed(width: number, depth: number): boolean {
      if (width === bedWidth && depth === bedDepth) return false;
      bedWidth = width;
      bedDepth = depth;
      bedBlock.scale.set(width, depth, 1);
      bedBlock.position.z = -1.02;
      const w = width / 2;
      const d = depth / 2;
      const points: number[] = [];
      const line = (ax: number, ay: number, bx: number, by: number): number =>
        points.push(ax, ay, -0.01, bx, by, -0.01);
      for (let x = 0; x < width; x += 10) line(x - w, -d, x - w, d);
      for (let y = 0; y < depth; y += 10) line(-w, y - d, w, y - d);
      line(w, -d, w, d);
      line(-w, d, w, d);
      grid.geometry.dispose();
      grid.geometry = new BufferGeometry().setAttribute(
        'position',
        new Float32BufferAttribute(points, 3)
      );
      return true;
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
    function pad([p0, p1, p2, p3]: Foot, z0: number, z1: number, look: Look): Mesh {
      const across = Math.hypot(p1[0] - p0[0], p1[1] - p0[1]);
      return bar(middle(p0, p1), middle(p2, p3), across, z0, z1, look);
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
      const origin = top.getWorldPosition(new Vector3());
      const plane = new Plane(new Vector3(0, 0, 1), -(origin.z + limits.thicknessMm));
      const hit = raycaster.ray.intersectPlane(plane, new Vector3());
      if (!hit) return;
      const local = top.worldToLocal(hit);
      return [local.x, local.y];
    }

    /** The bounded plate surface used for placing a new end. */
    function platePoint(clientX: number, clientY: number): Point | undefined {
      const point = surface(clientX, clientY);
      const [w, h] = limits.sizeMm;
      if (point && point[0] >= 0 && point[1] >= 0 && point[0] <= w && point[1] <= h) return point;
      return;
    }

    /** What is under the pointer: a handle first, then a bridge, then the plate's top. */
    function pick({ clientX, clientY, pointerType }: PointerEvent): Hit | undefined {
      if (!top) return;
      aim(clientX, clientY);
      const [handle] = raycaster.intersectObjects(
        handles.map(({ mesh }) => mesh),
        false
      );
      const grabbed = handle && handles.find(({ mesh }) => mesh === handle.object);
      if (grabbed) return { kind: 'handle', end: grabbed.end };
      const knob = loneEnd ? handles[0] : undefined;
      if (knob) {
        const rect = canvas.getBoundingClientRect();
        const centre = knob.mesh.getWorldPosition(new Vector3()).project(camera);
        const dx = rect.left + ((centre.x + 1) / 2) * rect.width - clientX;
        const dy = rect.top + ((1 - centre.y) / 2) * rect.height - clientY;
        if (
          Math.abs(centre.z) <= 1 &&
          Math.abs(dx) <= LONE_END_RADIUS_PX &&
          Math.abs(dy) <= LONE_END_RADIUS_PX
        )
          return { kind: 'handle', end: knob.end, nearby: true };
      } else if (!placing && pointerType !== 'touch' && handles.length === 2) {
        // Beside the end itself, a finger turns the view.
        const rect = canvas.getBoundingClientRect();
        const [a, b] = handles.map(({ mesh }) => {
          const at = mesh.getWorldPosition(new Vector3()).project(camera);
          return new Vector2(
            rect.left + ((at.x + 1) / 2) * rect.width,
            rect.top + ((1 - at.y) / 2) * rect.height
          );
        }) as [Vector2, Vector2];
        const reach = Math.min(GRIP_RADIUS_PX, GRIP_SHARE * a.distanceTo(b));
        const from = new Vector2(clientX, clientY);
        const near = [a, b].findIndex((at) => at.distanceTo(from) <= reach);
        const grip = handles[near];
        if (grip) return { kind: 'handle', end: grip.end };
      }
      const [bridge] = raycaster.intersectObjects(
        pickable.map(({ mesh }) => mesh),
        false
      );
      const chosen = bridge && pickable.find(({ mesh }) => mesh === bridge.object);
      if (chosen) return { kind: 'bridge', support: chosen.support };
      const point = platePoint(clientX, clientY);
      return point ? { kind: 'plate', point } : undefined;
    }

    return {
      mount(parts: PrintMeshes): () => void {
        try {
          inset = parts.insetMm;
          top = new Mesh(loader.parse(parts.plate.slice().buffer), plateMaterial);
          top.add(layer, detailLayer);
          group.add(top);
          if (parts.frame) {
            frame = new Mesh(loader.parse(parts.frame.slice().buffer), frameMaterial);
            group.add(frame);
          }
          positionParts();
          return clear;
        } catch (error) {
          clear();
          throw error;
        }
      },
      place(
        width: number,
        depth: number,
        turned: boolean,
        over: boolean,
        onlyFrame: boolean,
        lifted: boolean,
        dark: boolean
      ): void {
        const newBed = setBed(width, depth);
        turn = turned;
        exploded = lifted;
        bedMaterial.color.set(dark ? 0x354452 : 0xc6d0d8);
        gridMaterial.color.set(dark ? 0x607080 : 0xa6b5c1);
        plateMaterial.color.set(
          over ? 0xda8b56 : onlyFrame ? 0x6e7786 : dark ? 0x8ba6c1 : 0x7895b4
        );
        frameMaterial.color.set(over ? 0xa76843 : dark ? 0x737d8f : 0x586473);
        positionParts();
        if (newBed && !steered) reset();
      },
      fit(next: 'bed' | 'part', count: number): void {
        if (count === expiry && frameTo === next) return;
        expiry = count;
        frameTo = next;
        reset();
      },
      showCurrent(current: boolean): void {
        for (const material of [plateMaterial, frameMaterial]) {
          material.opacity = current ? 1 : 0.4;
          material.transparent = !current;
          material.depthWrite = current;
          material.needsUpdate = true;
        }
        render();
      },
      bridges(state: BridgeScene | undefined, dark: boolean): void {
        clearLayer();
        if (!state) {
          render();
          return;
        }
        limits = { thicknessMm: state.thicknessMm, sizeMm: state.sizeMm };
        loneEnd = state.loneEnd;
        placing = state.placing;
        const accent = dark ? 0x60a5fa : 0x2563eb;
        for (const look of [hoverLook, ghostLook, handleLook]) look.color.set(accent);
        badHandle.color.set(dark ? 0xff6b6b : 0xdc2626);
        const t = state.thicknessMm;
        for (const { support, shape } of state.bridges) {
          // The larger hit volume is invisible. Mark only the actual landings.
          const height = (shape.beam?.[1] ?? t) + 0.3;
          pickable.push({
            mesh: bar(shape.a, shape.b, shape.widthMm + 0.4, t, height, picker),
            support
          });
          if (support === state.hovered && support !== state.selected) {
            const landings = feet(
              support.ends,
              shape.widthMm,
              landingDepth(shape.widthMm, !!shape.beam),
              support.foot_flares_mm
            );
            for (const foot of landings ?? []) pad(foot, t, t + 0.04, hoverLook).renderOrder = 3;
          }
        }
        if (state.ghost) {
          const { shape } = state.ghost;
          bar(shape.a, shape.b, shape.widthMm, t, t + 0.05, ghostLook);
        }
        for (const {
          end,
          point: [x, y],
          foot,
          holds
        } of state.handles) {
          const look = holds === false ? badHandle : handleLook;
          const mesh = foot
            ? pad(foot, t + 0.03, t + 0.07, look)
            : bar([x - 0.4, y], [x + 0.4, y], 0.8, t + 0.03, t + 0.07, look);
          mesh.renderOrder = 4;
          handles.push({ mesh, end });
        }
        render();
      },
      details(
        drawing: PlateDrawing | undefined,
        toggles: Workbench['highlights'],
        dark: boolean
      ): void {
        clearDetails();
        if (!drawing) {
          render();
          return;
        }
        const details = [
          [toggles.islands && drawing.islands, dark ? 0xf4aa44 : 0xd97706],
          [toggles.weak && drawing.weakly_held, dark ? 0xe879f9 : 0xa21caf],
          [toggles.webs && drawing.thin_webs, dark ? 0xff6262 : 0xdc2626],
          [toggles.openings && drawing.narrow_openings, dark ? 0x60a5fa : 0x2563eb]
        ] as const;
        for (const [i, [path, color]] of details.entries()) {
          const look = detailLooks[i];
          if (!path || !look) continue;
          look.color.setHex(color);
          const { paths } = svgLoader.parse(
            `<svg xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" d="${path}" /></svg>`
          );
          const geometry = new ShapeGeometry(paths.flatMap((shape) => shape.toShapes()));
          geometry.rotateX(Math.PI).translate(0, drawing.height_mm, limits.thicknessMm + 0.02);
          const mesh = new Mesh(geometry, look);
          mesh.renderOrder = 2;
          detailLayer.add(mesh);
        }
        render();
      },
      pick,
      surface,
      platePoint,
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
        canvas.removeEventListener('wheel', horizontalWheel, true);
        orbit.dispose();
        plateMaterial.dispose();
        frameMaterial.dispose();
        bedMaterial.dispose();
        bedBlock.geometry.dispose();
        grid.geometry.dispose();
        gridMaterial.dispose();
        cube.dispose();
        for (const look of looks) look.dispose();
        for (const look of detailLooks) look.dispose();
        renderer.dispose();
        renderer.forceContextLoss();
      }
    };
  }

  function pointerDown(event: PointerEvent): void {
    rest(event);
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
    if (event.button !== 0 || event.shiftKey || event.ctrlKey || event.metaKey || !rig) return;
    press = { at: [event.clientX, event.clientY], pointer: event.pointerId };
    if (!editable) return;
    const hit = rig.pick(event);
    const support = draft ? undefined : movable;
    const ends = draft ? draft.ends : movable?.ends;
    if (hit?.kind !== 'handle' || !ends) return;
    const grab = rig.surface(event.clientX, event.clientY);
    if (!grab) return;
    const at = toUm(grab);
    const point = ends[hit.end];
    // Keep the press from the orbit controls, and from the bridge editor's outside close.
    event.stopPropagation();
    event.preventDefault();
    space?.setPointerCapture(event.pointerId);
    drag = {
      end: hit.end,
      start: ends,
      ends,
      pointer: event.pointerId,
      offset: [point[0] - at[0], point[1] - at[1]],
      pressedAt: [event.clientX, event.clientY],
      tapToPlace: hit.nearby === true,
      moved: false,
      support
    };
    cursor = 'grabbing';
    press = undefined;
  }

  /** Offers what is under the resting pointer, if it can be edited now. */
  function hover(): void {
    cancelAnimationFrame(hoverFrame);
    hoverFrame = requestAnimationFrame(() => {
      if (drag || !resting || resting.buttons) return;
      const hit = editable ? rig?.pick(resting) : undefined;
      if (hit?.kind !== 'handle') hovered = hit?.kind === 'bridge' ? hit.support : undefined;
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

  function pointerMove(event: PointerEvent): void {
    if (!rig) return;
    rest(event);
    const current = dragging;
    if (current) {
      event.stopPropagation();
      if (current.pointer !== event.pointerId) return;
      // A press on a bridge that is not selected yet may turn out to be a click.
      const mayClick = current.tapToPlace || (current.support && current.support !== selected);
      if (mayClick && !current.moved && withinDragSlop(event, current.pressedAt)) return;
      const point = rig.surface(event.clientX, event.clientY);
      if (!point) return;
      const at = toUm(point);
      at[0] += current.offset[0];
      at[1] += current.offset[1];
      const previous = current.ends[current.end];
      if (at[0] === previous[0] && at[1] === previous[1]) return;
      const ends: Ends = [...current.ends];
      ends[current.end] = at;
      drag = { ...current, ends, moved: true };
      if (!current.support) bench.setSupportEndAt(current.end, at);
      return;
    }
    // A press that travels turns the view, and is no click even if it comes back.
    if (press?.pointer === event.pointerId && !withinDragSlop(event, press.at)) press = undefined;
    if (!event.buttons) hover();
  }

  function pointerUp(event: PointerEvent): void {
    rest(event);
    if (dragging) pointerMove(event);
    const current = dragging;
    if (current) {
      event.stopPropagation();
      if (current.pointer !== event.pointerId) return;
      stopDrag();
      cursor = 'grab';
      if (!current.moved && current.tapToPlace && withinDragSlop(event, current.pressedAt)) {
        const point = rig?.platePoint(event.clientX, event.clientY);
        if (point) bench.setSupportEnd(toUm(point));
        return;
      }
      const { support, ends, moved } = current;
      if (!support) return;
      if (!moved) {
        if (support !== selected) bench.selectSupport(support);
        return;
      }
      settling = { support, ends, on: drawing };
      void bench.moveSupport(support, ends).finally(() => {
        // A refused move goes back at once; a kept one stays until the plate is redrawn.
        if (settling?.ends === ends && bench.current) settling = undefined;
      });
      return;
    }
    const start = press;
    press = undefined;
    if (!rig || start?.pointer !== event.pointerId || !withinDragSlop(event, start.at)) return;
    const hit = rig.pick(event);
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

<div class="preview" class:inactive={!active} style:width="{width}px">
  {#if !failed}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (The 3D view is an application: arrow keys turn it and Delete removes the selected bridge.) -->
    <div
      class="space"
      bind:this={space}
      aria-busy={loading}
      data-stale={!geometryCurrent}
      style:height="{height}px"
      role="application"
      tabindex="0"
      aria-label={text.bed.title}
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
        resting = undefined;
        if (drag?.pointer === event.pointerId) cancelDrag();
        else if (press?.pointer === event.pointerId) press = undefined;
      }}
      onlostpointercapture={(event) => {
        if (drag?.pointer === event.pointerId) cancelDrag();
      }}
      onpointerleave={() => {
        cancelAnimationFrame(hoverFrame);
        resting = undefined;
        hovered = undefined;
        if (!dragging) cursor = '';
      }}
    >
      <canvas style:cursor={cursor || undefined} bind:this={canvas}></canvas>
      {#if loading}<p class="loading note" role="status">
          {text.printPreview.loading}
        </p>{/if}
      {#if meshFailed}<p class="loading note" role="status">
          {text.printPreview.meshUnavailable}
        </p>{/if}
      {#if parts?.meshes.frame && bench.assembly === 'exploded'}
        <p class="lift note">{text.registration.lift}</p>
      {/if}
    </div>
  {/if}
</div>

{#if active && offered}
  {#key offered}
    {@const support = offered}
    <BridgeHint
      anchor={() =>
        rig?.screenRect(support) ?? canvas?.getBoundingClientRect() ?? new DOMRectReadOnly()}
    />
  {/key}
{/if}

{#if active && selected && index >= 0 && !draft}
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
  .preview {
    display: grid;
    gap: 8px;
    margin: 0;
    max-width: 100%;
    min-width: 0;
  }
  .preview.inactive {
    display: none;
  }

  .space {
    position: relative;
    border: 1px solid var(--line);
    background: color-mix(in srgb, var(--surface) 80%, transparent);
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
