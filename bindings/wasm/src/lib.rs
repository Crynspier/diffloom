#![allow(unsafe_code)]

//! WebAssembly linear-memory ABI for Diffloom.
//! Exposes both Unicode-scalar and UTF-16 JS-profile diff/match/patch calls.

use diffloom_core::{
    diff_utf16, match_main, match_utf16, patch_apply, patch_from_text, patch_make, patch_to_text,
    CompatProfile, DiffEngine, DiffMode, DiffOptions, MatchOptions, Operation, DMP_DELETE,
    DMP_EQUAL, DMP_INSERT,
};
use std::cell::RefCell;

thread_local! {
    static RESULT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn store_result(bytes: Vec<u8>) -> u32 {
    let len = bytes.len() as u32;
    RESULT_BUF.with(|b| {
        *b.borrow_mut() = bytes;
    });
    len
}

fn escape_json(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

#[unsafe(no_mangle)]
pub extern "C" fn diffloom_wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must match an allocation from `diffloom_wasm_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        unsafe {
            drop(Vec::from_raw_parts(ptr, 0, len));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn diffloom_wasm_result_ptr() -> *const u8 {
    RESULT_BUF.with(|b| b.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn diffloom_wasm_result_len() -> u32 {
    RESULT_BUF.with(|b| b.borrow().len() as u32)
}

unsafe fn read_utf8(ptr: *const u8, len: usize) -> Option<String> {
    if len == 0 {
        return Some(String::new());
    }
    if ptr.is_null() {
        return None;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice).ok().map(str::to_owned)
}

unsafe fn read_u16_le(ptr: *const u8, byte_len: usize) -> Vec<u16> {
    if byte_len < 2 || ptr.is_null() {
        return Vec::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, byte_len) };
    slice
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

/// Computes UTF-8 diffs under either Canonical (`js_profile == 0`) or
/// `DmpJavaScript` (`js_profile != 0`) and stores JSON array in the result buffer.
///
/// # Safety
/// Pointers must reference valid UTF-8 byte ranges in WASM linear memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_diff(
    old_ptr: *const u8,
    old_len: usize,
    new_ptr: *const u8,
    new_len: usize,
    js_profile: u32,
) -> u32 {
    let (Some(old), Some(new)) = (unsafe { read_utf8(old_ptr, old_len) }, unsafe {
        read_utf8(new_ptr, new_len)
    }) else {
        return store_result(b"{\"error\":\"invalid utf-8\"}".to_vec());
    };
    let opts = DiffOptions {
        mode: DiffMode::DmpCompatible,
        profile: if js_profile != 0 {
            CompatProfile::DmpJavaScript
        } else {
            CompatProfile::CanonicalDiffloom
        },
        ..DiffOptions::default()
    };
    let diffs = DiffEngine::new(opts).diff(&old, &new);
    let mut out = String::from("[");
    for (i, d) in diffs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let op = match d.operation {
            Operation::Delete => DMP_DELETE,
            Operation::Insert => DMP_INSERT,
            Operation::Equal => DMP_EQUAL,
        };
        out.push_str(&format!("[{op},\"{}\"]", escape_json(&d.text)));
    }
    out.push(']');
    store_result(out.into_bytes())
}

/// Computes exact raw UTF-16 code-unit diffs (preserving surrogate-level splits
/// identical to Google DMP JavaScript). Returns JSON `[[op, [u16,...]], ...]`.
///
/// # Safety
/// Pointers must reference valid little-endian UTF-16 byte buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_diff_utf16(
    old_ptr: *const u8,
    old_bytes: usize,
    new_ptr: *const u8,
    new_bytes: usize,
) -> u32 {
    let old = unsafe { read_u16_le(old_ptr, old_bytes) };
    let new = unsafe { read_u16_le(new_ptr, new_bytes) };
    let (diffs, _) = diff_utf16(&old, &new, DiffOptions::default(), None);
    let mut out = String::from("[");
    for (i, d) in diffs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let op = match d.operation {
            Operation::Delete => DMP_DELETE,
            Operation::Insert => DMP_INSERT,
            Operation::Equal => DMP_EQUAL,
        };
        out.push_str(&format!("[{op},["));
        for (j, u) in d.units.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            out.push_str(&u.to_string());
        }
        out.push_str("]]");
    }
    out.push(']');
    store_result(out.into_bytes())
}

/// UTF-16 code-unit approximate match (returns `-1` if no match).
///
/// # Safety
/// Pointers must reference valid little-endian UTF-16 byte buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_match_utf16(
    text_ptr: *const u8,
    text_bytes: usize,
    pat_ptr: *const u8,
    pat_bytes: usize,
    location: u32,
) -> i32 {
    let text = unsafe { read_u16_le(text_ptr, text_bytes) };
    let pat = unsafe { read_u16_le(pat_ptr, pat_bytes) };
    match match_utf16(
        &text,
        &pat,
        location as usize,
        MatchOptions::default(),
        None,
    ) {
        Some(pos) => i32::try_from(pos).unwrap_or(-1),
        None => -1,
    }
}

/// Scalar approximate match (returns `-1` if no match).
///
/// # Safety
/// Pointers must reference valid UTF-8 byte buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_match(
    text_ptr: *const u8,
    text_len: usize,
    pat_ptr: *const u8,
    pat_len: usize,
    location: u32,
) -> i32 {
    let (Some(text), Some(pat)) = (unsafe { read_utf8(text_ptr, text_len) }, unsafe {
        read_utf8(pat_ptr, pat_len)
    }) else {
        return -1;
    };
    let opts = MatchOptions {
        profile: CompatProfile::DmpJavaScript,
        ..MatchOptions::default()
    };
    match match_main(&text, &pat, location as usize, opts) {
        Some(pos) => i32::try_from(pos).unwrap_or(-1),
        None => -1,
    }
}

/// Generates DMP patch text.
///
/// # Safety
/// Pointers must reference valid UTF-8 byte buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_patch_make(
    old_ptr: *const u8,
    old_len: usize,
    new_ptr: *const u8,
    new_len: usize,
) -> u32 {
    let (Some(old), Some(new)) = (unsafe { read_utf8(old_ptr, old_len) }, unsafe {
        read_utf8(new_ptr, new_len)
    }) else {
        return store_result(Vec::new());
    };
    let patches = patch_make(&old, &new, DiffOptions::default());
    store_result(patch_to_text(&patches).into_bytes())
}

/// Parses and applies DMP patch text, returning JSON `{"text":"...","applied":[...]}`
/// or `{"error":"..."}`.
///
/// # Safety
/// Pointers must reference valid UTF-8 byte buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_wasm_patch_apply(
    patch_ptr: *const u8,
    patch_len: usize,
    input_ptr: *const u8,
    input_len: usize,
) -> u32 {
    let (Some(patch_text), Some(input_text)) =
        (unsafe { read_utf8(patch_ptr, patch_len) }, unsafe {
            read_utf8(input_ptr, input_len)
        })
    else {
        return store_result(b"{\"error\":\"invalid utf-8\"}".to_vec());
    };
    let parsed = match patch_from_text(&patch_text) {
        Ok(p) => p,
        Err(e) => {
            return store_result(
                format!("{{\"error\":\"{}\"}}", escape_json(&e.to_string())).into_bytes(),
            );
        }
    };
    let applied = match patch_apply(&parsed, &input_text, MatchOptions::default()) {
        Ok(r) => r,
        Err(e) => {
            return store_result(
                format!("{{\"error\":\"{}\"}}", escape_json(&e.to_string())).into_bytes(),
            );
        }
    };
    let flags: Vec<&str> = applied
        .applied
        .iter()
        .map(|b| if *b { "true" } else { "false" })
        .collect();
    store_result(
        format!(
            "{{\"text\":\"{}\",\"applied\":[{}]}}",
            escape_json(&applied.text),
            flags.join(",")
        )
        .into_bytes(),
    )
}
