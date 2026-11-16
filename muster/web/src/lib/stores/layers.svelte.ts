/** Stack of open overlays so Esc closes the topmost and page shortcuts pause under modals. */
interface Layer {
  id: number;
  modal: boolean;
  close: () => void;
}
let next = 1;
class Layers {
  stack = $state<Layer[]>([]);
  push(close: () => void, modal = true) {
    const id = next++;
    this.stack = [...this.stack, { id, modal, close }];
    return id;
  }
  remove(id: number) {
    this.stack = this.stack.filter((l) => l.id !== id);
  }
  get modalOpen() {
    return this.stack.some((l) => l.modal);
  }
  get any() {
    return this.stack.length > 0;
  }
  closeTop(): boolean {
    const top = this.stack.at(-1);
    if (!top) return false;
    top.close();
    return true;
  }
}
export const layers = new Layers();
