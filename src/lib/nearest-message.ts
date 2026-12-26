/**
 * The message to open after `removed` left the list: the one below it, or the
 * one above if none below is left. `null` when the list is empty.
 */
export function nearestMessage(
  idsBefore: number[],
  removed: number,
  remaining: Set<number>,
): number | null {
  const index = idsBefore.indexOf(removed);
  const below = idsBefore.slice(index + 1);
  const above = idsBefore.slice(0, index).reverse();
  return [...below, ...above].find((id) => remaining.has(id)) ?? null;
}
