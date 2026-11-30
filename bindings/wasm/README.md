# diffloom-wasm

WebAssembly + JavaScript/TypeScript binding for Diffloom.

Uses the UTF-16 `DmpJavaScript` profile (`diff_utf16`, `match_utf16`) so surrogate-pair indexing matches JavaScript strings and historical Diff Match Patch JavaScript behavior.

## Build & Test

```sh
cargo build --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
node --test bindings/wasm/test.mjs
```

## Usage

```js
import { loadDiffloom } from "./index.mjs";

const diffloom = await loadDiffloom();
const diffs = diffloom.diff("hello world", "hello brave world");
const pos = diffloom.matchMain("a😀b", "b", 0); // 3 (UTF-16 code units)
const patch = diffloom.patchMake("hello world", "hello brave world");
const applied = diffloom.patchApply(patch, "hello world");
```
