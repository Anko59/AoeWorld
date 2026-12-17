// The game module downloads and compiles behind the cinematic or the resume
// probe. Without streaming compilation, or if this fails, the client fetches
// the module itself when it starts and reports any failure there.
export const gameModule = typeof globalThis.WebAssembly?.compileStreaming === 'function'
  ? WebAssembly.compileStreaming(fetch('/pkg/aoe_client_bg.wasm')).catch(() => undefined) : undefined;
