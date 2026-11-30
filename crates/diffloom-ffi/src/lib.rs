#![allow(unsafe_code)]

//! Safe C ABI for Diffloom.
//!
//! - All error storage is thread-local (no cross-thread UAF data races).
//! - All `extern "C"` entrypoints catch Rust panics to prevent UB across FFI.
//! - Sizes and offsets use `usize`/`u64` matching `size_t`/`uint64_t` in `include/diffloom.h`.

use diffloom_core::{
    match_main, patch_apply, patch_from_text, patch_make, patch_to_text, DiffEngine, DiffOptions,
    MatchOptions, Operation, ABI_VERSION, DMP_DELETE, DMP_EQUAL, DMP_INSERT,
};
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

thread_local! {
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

fn set_last_error(message: &str) {
    let sanitized = message.replace('\0', " ");
    let cstr = CString::new(sanitized).ok();
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = cstr;
    });
}

unsafe fn read_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .map(str::to_owned)
}

fn into_c(value: String) -> *mut c_char {
    match CString::new(value) {
        Ok(s) => s.into_raw(),
        Err(_) => {
            set_last_error("result contained interior NUL byte");
            ptr::null_mut()
        }
    }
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

fn escape_tsv(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Returns a thread-local borrowed pointer to the last recorded FFI error string,
/// or NULL if no error was recorded on the calling thread.
/// The pointer is owned by Diffloom and must NOT be freed by the caller.
#[unsafe(no_mangle)]
pub extern "C" fn diffloom_last_error() -> *const c_char {
    LAST_ERROR.with(|slot| match slot.borrow().as_ref() {
        Some(cstr) => cstr.as_ptr(),
        None => ptr::null(),
    })
}

/// Opaque diff handle: create, inspect elements, destroy.
#[repr(C)]
pub struct DiffHandle {
    _private: [u8; 0],
}

struct DiffHandleInner {
    diffs: Vec<diffloom_core::Diff>,
}

/// # Safety
///
/// `old` and `new` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff_handle_new(
    old: *const c_char,
    new: *const c_char,
) -> *mut DiffHandle {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(old), Some(new)) = (unsafe { read_str(old) }, unsafe { read_str(new) }) else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };
        let diffs = DiffEngine::new(DiffOptions::default()).diff(&old, &new);
        Box::into_raw(Box::new(DiffHandleInner { diffs })) as *mut DiffHandle
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// # Safety
///
/// `handle` must be null or a live handle from `diffloom_diff_handle_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff_handle_len(handle: *const DiffHandle) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return 0;
        }
        unsafe { &*(handle as *const DiffHandleInner) }.diffs.len()
    }))
    .unwrap_or(0)
}

/// Returns `-1` (Delete), `0` (Equal), `1` (Insert), or `-2` on invalid handle/index.
///
/// # Safety
///
/// `handle` must be null or a live handle from `diffloom_diff_handle_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff_handle_op(handle: *const DiffHandle, index: usize) -> c_int {
    catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return -2;
        }
        let inner = unsafe { &*(handle as *const DiffHandleInner) };
        match inner.diffs.get(index).map(|d| d.operation) {
            Some(Operation::Delete) => c_int::from(DMP_DELETE),
            Some(Operation::Equal) => c_int::from(DMP_EQUAL),
            Some(Operation::Insert) => c_int::from(DMP_INSERT),
            None => -2,
        }
    }))
    .unwrap_or(-2)
}

/// Returns an owned UTF-8 copy of the diff chunk text at `index`, or NULL if out of bounds.
/// Free with `diffloom_free_string`.
///
/// # Safety
///
/// `handle` must be null or a live handle from `diffloom_diff_handle_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff_handle_text(
    handle: *const DiffHandle,
    index: usize,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if handle.is_null() {
            set_last_error("null handle");
            return ptr::null_mut();
        }
        let inner = unsafe { &*(handle as *const DiffHandleInner) };
        match inner.diffs.get(index) {
            Some(d) => into_c(d.text.clone()),
            None => {
                set_last_error("diff index out of bounds");
                ptr::null_mut()
            }
        }
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// # Safety
///
/// `handle` must be null or a live handle from `diffloom_diff_handle_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff_handle_free(handle: *mut DiffHandle) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return;
        }
        unsafe {
            drop(Box::from_raw(handle as *mut DiffHandleInner));
        }
    }));
}

/// # Safety
///
/// `ptr` must be null or a valid allocation previously returned by Diffloom and
/// must not have been freed already.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_free_string(ptr: *mut c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ptr.is_null() {
            return;
        }
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }));
}

/// # Safety
///
/// `old` and `new` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff(old: *const c_char, new: *const c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(old), Some(new)) = (unsafe { read_str(old) }, unsafe { read_str(new) }) else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };

        let diffs = DiffEngine::new(DiffOptions::default()).diff(&old, &new);
        let mut out = String::new();
        for diff in diffs {
            let code = match diff.operation {
                Operation::Delete => 'D',
                Operation::Insert => 'I',
                Operation::Equal => 'E',
            };
            out.push(code);
            out.push('\t');
            out.push_str(&escape_tsv(&diff.text));
            out.push('\n');
        }
        into_c(out)
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// Returns JSON array `[{"op":-1|0|1,"text":"..."}, ...]`.
///
/// # Safety
///
/// `old` and `new` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_diff_json(old: *const c_char, new: *const c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(old), Some(new)) = (unsafe { read_str(old) }, unsafe { read_str(new) }) else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };
        let diffs = DiffEngine::new(DiffOptions::default()).diff(&old, &new);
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
            out.push_str(&format!(
                "{{\"op\":{op},\"text\":\"{}\"}}",
                escape_json(&d.text)
            ));
        }
        out.push(']');
        into_c(out)
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// # Safety
///
/// `old` and `new` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_patch_make(
    old: *const c_char,
    new: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(old), Some(new)) = (unsafe { read_str(old) }, unsafe { read_str(new) }) else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };
        let patches = patch_make(&old, &new, DiffOptions::default());
        into_c(patch_to_text(&patches))
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// # Safety
///
/// `patch` and `input` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_patch_apply(
    patch: *const c_char,
    input: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(patch), Some(input)) = (unsafe { read_str(patch) }, unsafe { read_str(input) })
        else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };

        let parsed = match patch_from_text(&patch) {
            Ok(value) => value,
            Err(e) => {
                set_last_error(&e.to_string());
                return ptr::null_mut();
            }
        };

        let result = match patch_apply(&parsed, &input, MatchOptions::default()) {
            Ok(value) => value,
            Err(e) => {
                set_last_error(&e.to_string());
                return ptr::null_mut();
            }
        };

        if result.applied.iter().any(|value| !value) {
            set_last_error("one or more patches did not apply");
            return ptr::null_mut();
        }

        into_c(result.text)
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// Returns JSON `{"text":"...","applied":[true|false,...]}` including partial
/// application outcomes.
///
/// # Safety
///
/// `patch` and `input` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_patch_apply_json(
    patch: *const c_char,
    input: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(patch), Some(input)) = (unsafe { read_str(patch) }, unsafe { read_str(input) })
        else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };
        let parsed = match patch_from_text(&patch) {
            Ok(value) => value,
            Err(e) => {
                set_last_error(&e.to_string());
                return ptr::null_mut();
            }
        };
        let result = match patch_apply(&parsed, &input, MatchOptions::default()) {
            Ok(value) => value,
            Err(e) => {
                set_last_error(&e.to_string());
                return ptr::null_mut();
            }
        };
        let flags: Vec<&str> = result
            .applied
            .iter()
            .map(|b| if *b { "true" } else { "false" })
            .collect();
        into_c(format!(
            "{{\"text\":\"{}\",\"applied\":[{}]}}",
            escape_json(&result.text),
            flags.join(",")
        ))
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// Returns the stable C ABI version.
#[unsafe(no_mangle)]
pub extern "C" fn diffloom_abi_version() -> c_int {
    ABI_VERSION
}

/// # Safety
///
/// `text` and `pattern` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_match(
    text: *const c_char,
    pattern: *const c_char,
    location: u64,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let (Some(text), Some(pattern)) = (unsafe { read_str(text) }, unsafe { read_str(pattern) })
        else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };
        let loc = usize::try_from(location).unwrap_or(usize::MAX);
        let pos = match_main(&text, &pattern, loc, MatchOptions::default());
        into_c(
            pos.map(|v| v.to_string())
                .unwrap_or_else(|| "-1".to_string()),
        )
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

/// # Safety
///
/// `patch` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diffloom_inspect(patch: *const c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(patch) = (unsafe { read_str(patch) }) else {
            set_last_error("null or invalid UTF-8 input");
            return ptr::null_mut();
        };
        let parsed = match patch_from_text(&patch) {
            Ok(value) => value,
            Err(e) => {
                set_last_error(&e.to_string());
                return ptr::null_mut();
            }
        };
        into_c(format!("patches: {}", parsed.len()))
    }))
    .unwrap_or_else(|_| {
        set_last_error("internal panic caught at FFI boundary");
        ptr::null_mut()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_is_stable() {
        assert_eq!(diffloom_abi_version(), ABI_VERSION);
    }

    #[test]
    fn opaque_handle_roundtrip_and_accessors() {
        let old = CString::new("hello").unwrap();
        let new = CString::new("hullo").unwrap();
        let handle = unsafe { diffloom_diff_handle_new(old.as_ptr(), new.as_ptr()) };
        assert!(!handle.is_null());
        let len = unsafe { diffloom_diff_handle_len(handle) };
        assert!(len >= 3);
        let op0 = unsafe { diffloom_diff_handle_op(handle, 0) };
        assert_eq!(op0, 0);
        let t0 = unsafe { diffloom_diff_handle_text(handle, 0) };
        assert!(!t0.is_null());
        let s0 = unsafe { CStr::from_ptr(t0) }.to_str().unwrap().to_owned();
        unsafe { diffloom_free_string(t0) };
        assert_eq!(s0, "h");
        assert_eq!(unsafe { diffloom_diff_handle_op(handle, 999) }, -2);
        unsafe { diffloom_diff_handle_free(handle) };
        unsafe { diffloom_diff_handle_free(std::ptr::null_mut()) };
    }

    #[test]
    fn last_error_is_thread_local() {
        let bad = CString::new("@@ -1,1 +1,1 @@\n😀\n").unwrap();
        let input = CString::new("x").unwrap();
        let out = unsafe { diffloom_patch_apply(bad.as_ptr(), input.as_ptr()) };
        assert!(out.is_null());
        let err = diffloom_last_error();
        assert!(!err.is_null());

        // Spawn another thread: its thread-local error must start NULL and not race ours.
        let handle = std::thread::spawn(|| {
            assert!(diffloom_last_error().is_null());
            let out2 = unsafe { diffloom_diff(ptr::null(), ptr::null()) };
            assert!(out2.is_null());
            assert!(!diffloom_last_error().is_null());
        });
        handle.join().unwrap();

        // Main thread's error pointer is STILL valid and untouched.
        let msg = unsafe { CStr::from_ptr(err) }.to_str().unwrap();
        assert!(msg.contains("invalid patch"));
    }

    #[test]
    fn c_diff_and_json_roundtrip() {
        let old = CString::new("hello").unwrap();
        let new = CString::new("hullo").unwrap();
        let value = unsafe { diffloom_diff(old.as_ptr(), new.as_ptr()) };
        assert!(!value.is_null());
        let result = unsafe { CStr::from_ptr(value) }
            .to_str()
            .unwrap()
            .to_owned();
        unsafe { diffloom_free_string(value) };
        assert!(result.contains("D\t"));
        assert!(result.contains("I\t"));

        let json_ptr = unsafe { diffloom_diff_json(old.as_ptr(), new.as_ptr()) };
        assert!(!json_ptr.is_null());
        let json = unsafe { CStr::from_ptr(json_ptr) }
            .to_str()
            .unwrap()
            .to_owned();
        unsafe { diffloom_free_string(json_ptr) };
        assert!(json.starts_with('[') && json.contains("\"op\":-1"));
    }
}
