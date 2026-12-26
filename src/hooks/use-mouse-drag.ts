import { useRef, type PointerEvent, type RefObject } from "react";

/** A press that moves less than this is a click. */
const MIN_DRAG = 5;

/**
 * Lets a mouse drag `scroller` sideways, as a swipe does on a trackpad. Scroll
 * snapping stays off after a drag, because it would skip the animation. Turn it
 * back on when the next swipe starts.
 */
export function useMouseDrag(
  scroller: RefObject<HTMLElement | null>,
  onStart: () => void,
) {
  const press = useRef<{ x: number; left: number } | null>(null);
  const dragged = useRef(false);

  function onPointerDown(event: PointerEvent<HTMLElement>) {
    dragged.current = false;
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    press.current = {
      x: event.clientX,
      left: scroller.current?.scrollLeft ?? 0,
    };
  }

  function onPointerMove(event: PointerEvent<HTMLElement>) {
    const element = scroller.current;
    if (!press.current || !element) return;
    if (event.buttons === 0) {
      press.current = null;
      return;
    }
    const distance = press.current.x - event.clientX;
    if (!dragged.current) {
      if (Math.abs(distance) < MIN_DRAG) return;
      dragged.current = true;
      event.currentTarget.setPointerCapture(event.pointerId);
      element.style.scrollSnapType = "none";
      element.style.scrollBehavior = "auto";
      onStart();
    }
    element.scrollLeft = press.current.left + distance;
  }

  /** Finishes the movement if it went a third of the way, or undoes it. */
  function onPointerEnd() {
    const element = scroller.current;
    const start = press.current;
    press.current = null;
    if (!start || !element || !dragged.current) return;
    const end = element.scrollWidth - element.clientWidth;
    const moved = element.scrollLeft - start.left;
    const isFar = Math.abs(moved) > end / 3;
    element.style.scrollBehavior = "";
    if (isFar) element.scrollLeft = moved > 0 ? end : 0;
    else element.scrollLeft = start.left;
  }

  return {
    /** True for the click that the browser sends when a drag ends. */
    wasDragged: () => dragged.current,
    handlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp: onPointerEnd,
      onPointerCancel: onPointerEnd,
    },
  };
}
