/** Stack of open overlay layers (modal, drawer, palette, popover). Esc closes only the topmost. */
let seq = 0;
class Layers {
  stack = $state<number[]>([]);
  open() {
    const id = ++seq;
    this.stack = [...this.stack, id];
    return id;
  }
  close(id: number) {
    this.stack = this.stack.filter((x) => x !== id);
  }
  isTop(id: number) {
    return this.stack[this.stack.length - 1] === id;
  }
  get any() {
    return this.stack.length > 0;
  }
}
export const layers = new Layers();
