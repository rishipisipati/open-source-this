/** Escape closes the topmost layer (drawer, modal, popover, pending preview). */
type Closer = () => void;
const stack: { id: number; close: Closer }[] = [];
let seq = 0;

export function pushLayer(close: Closer): () => void {
  const id = ++seq;
  stack.push({ id, close });
  return () => {
    const i = stack.findIndex((l) => l.id === id);
    if (i >= 0) stack.splice(i, 1);
  };
}

/** Returns true when a layer handled Escape. */
export function closeTopLayer(): boolean {
  const top = stack[stack.length - 1];
  if (!top) return false;
  top.close();
  return true;
}

export function hasLayers(): boolean {
  return stack.length > 0;
}
