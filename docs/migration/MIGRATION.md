# Migration

Historical call -> Diffloom equivalent; existing DMP patch data is preserved.

```text
dmp.diff_main(old, new)      -> DiffEngine::new(opts).diff(old, new)
dmp.diff_cleanupSemantic(d)  -> cleanup_semantic(&mut d)
dmp.match_main(t, p, l)      -> match_main(t, p, l, MatchOptions::default())
dmp.patch_make(old, new)     -> patch_make(old, new, opts)
dmp.patch_toText(p)          -> patch_to_text(&p)
dmp.patch_fromText(s)        -> patch_from_text(s)
dmp.patch_apply(p, s)        -> patch_apply(&p, s, MatchOptions::default())
```

## Python (`bindings/python`)

```python
import diffloom

diffs = diffloom.diff(old, new)
patch = diffloom.patch_make(old, new)
result = diffloom.patch_apply(patch, old)
```

## JavaScript / WASM (`bindings/wasm`, UTF-16 `DmpJavaScript` profile)

```js
import { loadDiffloom } from "./bindings/wasm/index.mjs";

const diffloom = await loadDiffloom();
const diffs = diffloom.diff(old, next);
const patch = diffloom.patchMake(old, next);
const result = diffloom.patchApply(patch, old);
```

## C (`crates/diffloom-ffi` + `include/diffloom.h`, ABI v3)

```c
char *patch = diffloom_patch_make(old_text, new_text);
char *result = diffloom_patch_apply(patch, old_text);
diffloom_free_string(patch);
diffloom_free_string(result);
```

Known behavioral boundaries: UTF-16 surrogate splitting in raw `diff_utf16` vs UTF-8 scalar safety in `String` APIs, deterministic work budgets vs timing-dependent historical timeouts. See `docs/spec/DMP-COMPATIBILITY-V1.md`.
