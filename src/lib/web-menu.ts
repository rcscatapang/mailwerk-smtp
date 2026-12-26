/**
 * Hides the web view's own right-click menu, which offers "Reload". Keeps it
 * where it can copy or paste: on text fields, links, and selected text.
 */
export function hideWebMenu(event: MouseEvent) {
  const target = event.target;
  if (!(target instanceof Element)) return;
  const selection = window.getSelection();
  const onSelectedText =
    selection?.isCollapsed === false && selection.containsNode(target, true);
  if (onSelectedText || target.closest("input, textarea, a[href]")) return;
  event.preventDefault();
}
