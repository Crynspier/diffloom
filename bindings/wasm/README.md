# diffloom-wasm

WebAssembly + JavaScript/TypeScript binding for Diffloom.

Supports both UTF-8-safe diff tuples (`diff()`, defaulting to the `DmpJavaScript` profile) and raw UTF-16 code-unit diff/match semantics (`diffUtf16()`, `matchMain()`) so surrogate-pair indexing matches JavaScript strings and historical Diff Match Patch JavaScript behavior.

## Build & Test

Requires Node.js (CI uses Node 22 for `node:test`) and the Rust `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`). Run from the repository root:

```sh
cargo build --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
node --test bindings/wasm/test.mjs
```

Or from `bindings/wasm/`:

```sh
npm run build
npm test
```

## Usage

`index.mjs` is a Node.js ESM loader (using `node:fs` by default to find `dist/diffloom_wasm.wasm` or Cargo's `target/wasm32-unknown-unknown/release/diffloom_wasm.wasm`). You can also pass a custom path, `Uint8Array`, or `ArrayBuffer` to `loadDiffloom(wasmBytesOrPath)`.

```js
import { loadDiffloom } from "./index.mjs";

const diffloom = await loadDiffloom();
const diffs = diffloom.diff("hello world", "hello brave world");
const utf16Diffs = diffloom.diffUtf16("a😀b", "a😁b");
const pos = diffloom.matchMain("a😀b", "b", 0); // 3 (UTF-16 code units, or -1 if not found)
const patch = diffloom.patchMake("hello world", "hello brave world");
const applied = diffloom.patchApply(patch, "hello world"); // { text, applied }
```

### Public API

- Exports: `loadDiffloom(wasmBytesOrPath?)`, `DIFF_DELETE` (`-1`), `DIFF_EQUAL` (`0`), `DIFF_INSERT` (`1`)
- Instance methods:
  - `diff(oldText, newText, { jsProfile = true } = {})` — UTF-8-safe diff tuples (`DmpJavaScript` when `jsProfile` is `true`, `CanonicalDiffloom` when `false`)
  - `diffUtf16(oldText, newText)` — raw UTF-16 code-unit diff tuples
  - `matchMain(text, pattern, location = 0)` — UTF-16 code-unit match index (`-1` if not found)
  - `patchMake(oldText, newText)` — serialized patch text
  - `patchApply(patchText, inputText)` — returns `{ text, applied }` (throws `Error` on malformed patches)

## License

Dual-licensed under `MIT OR Apache-2.0`.
