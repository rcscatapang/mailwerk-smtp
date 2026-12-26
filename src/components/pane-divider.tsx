import type { KeyboardEvent, PointerEvent } from "react";

const KEYBOARD_STEP = 16;

interface PaneDividerProps {
  label: string;
  width: number;
  min: number;
  max: number;
  onResize: (width: number) => void;
}

/**
 * Sits on the right edge of the pane it resizes. Shows only with the focus.
 * Starts below the headers, because a drag there moves the window.
 */
export function PaneDivider({
  label,
  width,
  min,
  max,
  onResize,
}: PaneDividerProps) {
  const resize = (next: number) =>
    onResize(Math.round(Math.min(max, Math.max(min, next))));

  function onPointerMove(event: PointerEvent<HTMLDivElement>) {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
    const pane = event.currentTarget.previousElementSibling;
    if (pane) resize(event.clientX - pane.getBoundingClientRect().left);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "ArrowLeft") resize(width - KEYBOARD_STEP);
    if (event.key === "ArrowRight") resize(width + KEYBOARD_STEP);
  }

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={(event) => {
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={onPointerMove}
      onKeyDown={onKeyDown}
      className="relative mt-13 w-px shrink-0 cursor-col-resize outline-none after:absolute after:inset-y-0 after:-left-1 after:w-2 focus-visible:bg-ring focus-visible:after:bg-ring/50"
    />
  );
}
