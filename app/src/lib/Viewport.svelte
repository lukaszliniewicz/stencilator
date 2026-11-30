<script lang="ts">
  import type { Snippet } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import type { CanvasActions } from './bench-space';
  import CanvasControls from './CanvasControls.svelte';
  import { text } from './text';

  let {
    children,
    overlay,
    corners,
    dockOverlay = false,
    enabled = true,
    controls,
    room = $bindable(),
    scale = $bindable(1),
    frameKey,
    label = text.viewport.label,
    help: helpText = text.viewport.help,
    helpId,
    onmanual,
    onreset
  }: {
    children: Snippet;
    /** Shown over the canvas without moving with it, such as a placement bar. */
    overlay?: Snippet;
    /** Controls anchored to the upper canvas corners, outside its pan target. */
    corners?: Snippet;
    /** Keep larger overlays outside the usable drawing area on narrow screens. */
    dockOverlay?: boolean;
    /** Pan and zoom here, or leave them to the content. */
    enabled?: boolean;
    /** Used for the floating buttons when the content moves itself. */
    controls?: CanvasActions | undefined;
    room?: DOMRectReadOnly | undefined;
    scale?: number;
    frameKey: string;
    label?: string;
    help?: string;
    /** The help text's id, for content that describes itself with it, such as the 3D view. */
    helpId?: string;
    onmanual?: () => void;
    onreset?: () => void;
  } = $props();
  const ownHelp = $props.id();
  const help = $derived(helpId ?? ownHelp);
  const ZOOM = 1.22;
  const START_DISTANCE = 5;
  let viewport: HTMLDivElement | undefined = $state();
  let x = $state(0);
  let y = $state(0);
  let moving = $state(false);
  let suppressClick = false;
  let pinchStart: { scale: number; distance: number } | undefined;
  interface Pointer {
    startX: number;
    startY: number;
    x: number;
    y: number;
  }
  const pointers = new SvelteMap<number, Pointer>();

  function reset(): void {
    x = 0;
    y = 0;
    scale = 1;
    pinchStart = undefined;
    onreset?.();
  }

  $effect(() => {
    // A fitted frame is also the new origin for the interactive view.
    // Switching to another view temporarily disables input, not its framing.
    if (frameKey) reset();
  });

  $effect(() => {
    if (!viewport || !enabled) return;
    const node = viewport;
    function wheel(event: WheelEvent): void {
      // A horizontal-only wheel gesture has no vertical delta and must not zoom.
      if (event.deltaY === 0) return;
      event.preventDefault();
      zoomTo(event.deltaY < 0 ? scale * ZOOM : scale / ZOOM, event.clientX, event.clientY);
    }
    function click(event: MouseEvent): void {
      if (!suppressClick || event.detail === 0) return;
      suppressClick = false;
      event.preventDefault();
      event.stopPropagation();
    }
    node.addEventListener('wheel', wheel, { passive: false });
    node.addEventListener('click', click, true);
    return () => {
      node.removeEventListener('wheel', wheel);
      node.removeEventListener('click', click, true);
    };
  });

  function zoomTo(targetScale: number, clientX?: number, clientY?: number): void {
    const next = Math.min(10, Math.max(0.3, targetScale));
    if (next === scale) return;
    // The scene is centred in the content box, whose padding is deeper at the bottom.
    let offsetX = 0;
    let offsetY = 0;
    if (viewport && clientX !== undefined && clientY !== undefined) {
      const box = viewport.getBoundingClientRect();
      const style = getComputedStyle(viewport);
      const pad = (side: string): number => parseFloat(style.getPropertyValue(`padding-${side}`));
      offsetX = clientX - box.left - (box.width + pad('left') - pad('right')) / 2;
      offsetY = clientY - box.top - (box.height + pad('top') - pad('bottom')) / 2;
    }
    const ratio = next / scale;
    x += (offsetX - x) * (1 - ratio);
    y += (offsetY - y) * (1 - ratio);
    scale = next;
    onmanual?.();
  }

  function pan(dx: number, dy: number): void {
    if (!dx && !dy) return;
    x += dx;
    y += dy;
    onmanual?.();
  }

  function down(event: PointerEvent): void {
    if (
      !enabled ||
      event.button !== 0 ||
      pointers.size >= 2 ||
      (event.target instanceof Element &&
        event.target.closest('button, input, select, a, summary, [data-no-pan]'))
    )
      return;
    if (!pointers.size) suppressClick = false;
    const { clientX: x, clientY: y } = event;
    pointers.set(event.pointerId, { startX: x, startY: y, x, y });
    if (pointers.size === 2) {
      moving = true;
      suppressClick = true;
      for (const id of pointers.keys()) viewport?.setPointerCapture(id);
    }
  }

  function move(event: PointerEvent): void {
    const pointer = pointers.get(event.pointerId);
    if (!pointer || !enabled) return;
    const { clientX, clientY } = event;
    const { x: previousX, y: previousY } = pointer;
    pointer.x = clientX;
    pointer.y = clientY;
    let dx = clientX - previousX;
    let dy = clientY - previousY;
    if (!moving) {
      // Begin a one-finger drag at its landing point, including any earlier drift.
      dx = clientX - pointer.startX;
      dy = clientY - pointer.startY;
      if (Math.hypot(dx, dy) < START_DISTANCE) return;
      viewport?.setPointerCapture(event.pointerId);
      moving = true;
      suppressClick = true;
    }
    const sibling = [...pointers.values()].find((point) => point !== pointer);
    if (sibling) {
      pinchStart ??= {
        scale,
        distance: Math.hypot(previousX - sibling.x, previousY - sibling.y)
      };
      const distance = Math.hypot(clientX - sibling.x, clientY - sibling.y);
      // Start from the unclamped gesture so returning to the same separation
      // keeps the same zoom, even if one pointer briefly moves beyond a limit.
      if (pinchStart.distance > 0) {
        zoomTo(
          (pinchStart.scale * distance) / pinchStart.distance,
          (previousX + sibling.x) / 2,
          (previousY + sibling.y) / 2
        );
      } else pinchStart.distance = distance;
      pan(dx / 2, dy / 2);
    } else pan(dx, dy);
  }

  function up(event: PointerEvent): void {
    if (!pointers.delete(event.pointerId)) return;
    pinchStart = undefined;
    if (!pointers.size) moving = false;
  }

  function key(event: KeyboardEvent): void {
    if (!enabled || event.target !== viewport || event.ctrlKey || event.metaKey || event.altKey)
      return;
    const amount = event.shiftKey ? 60 : 20;
    switch (event.key) {
      case 'ArrowLeft':
        pan(-amount, 0);
        break;
      case 'ArrowRight':
        pan(amount, 0);
        break;
      case 'ArrowUp':
        pan(0, -amount);
        break;
      case 'ArrowDown':
        pan(0, amount);
        break;
      case '+':
      case '=':
        zoomTo(scale * ZOOM);
        break;
      case '-':
        zoomTo(scale / ZOOM);
        break;
      case '0':
        reset();
        break;
      default:
        return;
    }
    event.preventDefault();
  }
</script>

<div class="viewport-stage" class:docked={dockOverlay}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (The focused canvas supports pan and zoom.) -->
  <div
    class="viewport"
    class:interactive={enabled}
    class:moving
    role={enabled ? 'application' : undefined}
    aria-label={enabled ? label : undefined}
    aria-describedby={enabled ? help : undefined}
    tabindex={enabled ? 0 : undefined}
    bind:this={viewport}
    bind:contentRect={room}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    onlostpointercapture={(event) => {
      // On touch, taking capture from a child sends a bubbling loss to that child.
      if (event.target === viewport) up(event);
    }}
    onpointerleave={(event) => {
      if (!moving) up(event);
    }}
    onkeydown={key}
  >
    <div
      class="scene"
      style:transform={enabled
        ? `translate(${String(x)}px, ${String(y)}px) scale(${String(scale)})`
        : undefined}
    >
      {@render children()}
    </div>
  </div>
  {#if corners}
    <div class="corners">{@render corners()}</div>
  {/if}
  <div class="floating">
    {@render overlay?.()}
    {#if enabled}
      <CanvasControls
        zoomOut={() => {
          zoomTo(scale / ZOOM);
        }}
        zoomIn={() => {
          zoomTo(scale * ZOOM);
        }}
        {reset}
        help={helpText}
        helpId={help}
      />
    {:else if controls}
      <CanvasControls
        zoomOut={controls.zoomOut}
        zoomIn={controls.zoomIn}
        reset={controls.reset}
        disabled={controls.disabled}
        help={helpText}
        helpId={help}
      />
    {/if}
  </div>
</div>

<style>
  .viewport-stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .viewport {
    flex: 1;
    min-height: 0;
    padding: clamp(8px, 2vw, 22px);
    display: grid;
    place-items: center;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    overflow: hidden;
  }

  .corners {
    position: absolute;
    inset: 10px 10px auto;
    z-index: 2;
    display: flex;
    justify-content: space-between;
    align-items: start;
    pointer-events: none;
  }

  .corners > :global(*) {
    pointer-events: auto;
  }

  /* Messages sit at the bottom left; when the canvas is too narrow for both, the
     buttons move up above them. */
  .floating {
    position: absolute;
    inset: auto 10px 10px;
    z-index: 1;
    display: flex;
    flex-wrap: wrap-reverse;
    align-items: flex-end;
    gap: 8px;
    pointer-events: none;
  }

  .floating > :global(*) {
    pointer-events: auto;
  }

  .interactive {
    /* Leave the fitted drawing clear of the floating controls, which are taller on touch. */
    padding-bottom: 52px;
    touch-action: none;
    cursor: grab;
  }
  .moving {
    cursor: grabbing;
    user-select: none;
  }
  .viewport:focus-visible {
    outline-offset: -3px;
  }
  .scene {
    display: grid;
    place-items: center;
    min-width: 0;
  }
  .scene :global(img) {
    -webkit-user-drag: none;
  }

  @media (pointer: coarse) {
    .interactive {
      padding-bottom: 64px;
    }
  }

  @media (max-width: 600px) {
    .viewport-stage.docked {
      flex: none;
    }
    .docked .viewport {
      min-height: 280px;
    }
    .docked .interactive {
      padding-bottom: clamp(8px, 2vw, 22px);
    }
    .docked .floating {
      position: static;
      display: grid;
      padding: 0 10px 10px;
    }
  }
</style>
