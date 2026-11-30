import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

export const DIFF_DELETE = -1;
export const DIFF_EQUAL = 0;
export const DIFF_INSERT = 1;

function defaultWasmPath() {
  const dir = path.dirname(fileURLToPath(import.meta.url));
  const candidates = [
    path.join(dir, "dist", "diffloom_wasm.wasm"),
    path.join(dir, "target", "wasm32-unknown-unknown", "release", "diffloom_wasm.wasm"),
    path.join(dir, "..", "..", "target", "wasm32-unknown-unknown", "release", "diffloom_wasm.wasm"),
  ];
  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error(
    "diffloom_wasm.wasm not found; build with: cargo build --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release"
  );
}

export async function loadDiffloom(wasmBytesOrPath) {
  const bytes =
    wasmBytesOrPath instanceof Uint8Array || wasmBytesOrPath instanceof ArrayBuffer
      ? wasmBytesOrPath
      : fs.readFileSync(wasmBytesOrPath ?? defaultWasmPath());

  const { instance } = await WebAssembly.instantiate(bytes, {});
  const exports = instance.exports;
  const memory = exports.memory;

  function withUtf8(str, fn) {
    const encoded = encoder.encode(str);
    const ptr = exports.diffloom_wasm_alloc(encoded.length);
    new Uint8Array(memory.buffer, ptr, encoded.length).set(encoded);
    try {
      return fn(ptr, encoded.length);
    } finally {
      exports.diffloom_wasm_dealloc(ptr, encoded.length);
    }
  }

  function withUtf16(str, fn) {
    const u16 = new Uint16Array(str.length);
    for (let i = 0; i < str.length; i++) u16[i] = str.charCodeAt(i);
    const byteView = new Uint8Array(u16.buffer);
    const ptr = exports.diffloom_wasm_alloc(byteView.length);
    new Uint8Array(memory.buffer, ptr, byteView.length).set(byteView);
    try {
      return fn(ptr, byteView.length);
    } finally {
      exports.diffloom_wasm_dealloc(ptr, byteView.length);
    }
  }

  function readResultString() {
    const ptr = exports.diffloom_wasm_result_ptr();
    const len = exports.diffloom_wasm_result_len();
    return decoder.decode(new Uint8Array(memory.buffer, ptr, len));
  }

  return {
    diff(oldText, newText, { jsProfile = true } = {}) {
      return withUtf8(oldText, (p1, l1) =>
        withUtf8(newText, (p2, l2) => {
          exports.diffloom_wasm_diff(p1, l1, p2, l2, jsProfile ? 1 : 0);
          return JSON.parse(readResultString());
        })
      );
    },

    diffUtf16(oldText, newText) {
      return withUtf16(oldText, (p1, l1) =>
        withUtf16(newText, (p2, l2) => {
          exports.diffloom_wasm_diff_utf16(p1, l1, p2, l2);
          const raw = JSON.parse(readResultString());
          return raw.map(([op, units]) => [op, String.fromCharCode(...units)]);
        })
      );
    },

    matchMain(text, pattern, location = 0) {
      return withUtf16(text, (p1, l1) =>
        withUtf16(pattern, (p2, l2) =>
          exports.diffloom_wasm_match_utf16(p1, l1, p2, l2, location >>> 0)
        )
      );
    },

    patchMake(oldText, newText) {
      return withUtf8(oldText, (p1, l1) =>
        withUtf8(newText, (p2, l2) => {
          exports.diffloom_wasm_patch_make(p1, l1, p2, l2);
          return readResultString();
        })
      );
    },

    patchApply(patchText, inputText) {
      return withUtf8(patchText, (p1, l1) =>
        withUtf8(inputText, (p2, l2) => {
          exports.diffloom_wasm_patch_apply(p1, l1, p2, l2);
          const parsed = JSON.parse(readResultString());
          if (parsed.error) throw new Error(parsed.error);
          return parsed;
        })
      );
    },
  };
}
