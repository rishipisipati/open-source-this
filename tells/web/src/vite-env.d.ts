/// <reference types="svelte" />
/// <reference types="vite/client" />

declare module 'virtual:tells-wasm' {
  /** The engine's wasm bytes, base64. */
  const b64: string;
  export default b64;
}
