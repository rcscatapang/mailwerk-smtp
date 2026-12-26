/** An empty header that moves the window. macOS draws its buttons over the one
 * in the sidebar. */
export function DragStrip() {
  return <div data-tauri-drag-region className="h-13 shrink-0" />;
}
