//! The precompiler, `libnorn.so`: macros (`@define`, `@match`, `@for`, `@if`...) and the forward
//! references of the functions.
//!
//! It is a session that goes file by file, so the macros of a file reach the ones it imports.
//! Norn doesn't know what an import is: `compiler::modules` tells it when a file starts and ends.

use std::{
    ffi::{CStr, CString, c_char, c_int},
    ptr,
};

unsafe extern "C" {
    fn norn_open();
    fn norn_push(path: *const c_char) -> *mut c_char;
    fn norn_pop() -> *mut c_char;
    fn norn_use(path: *const c_char, our: c_int) -> *mut c_char;
    fn norn_process(text: *const c_char, line: c_int, out: *mut *mut c_char) -> *mut c_char;
    fn norn_forwards(text: *const c_char, out: *mut *mut c_char) -> *mut c_char;
    fn norn_free(text: *mut c_char);
}

fn c_string(text: &str) -> Result<CString, String> {
    CString::new(text).map_err(|_| "Norn: the text has a NUL byte".to_string())
}

/// Takes a text that Norn allocated.
fn take(text: *mut c_char) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: Norn gives a NUL-terminated text that is ours until `norn_free`
    unsafe {
        let out = CStr::from_ptr(text).to_string_lossy().into_owned();
        norn_free(text);
        Some(out)
    }
}

fn check(error: *mut c_char) -> Result<(), String> {
    take(error).map_or(Ok(()), |e| Err(format!("Norn: {e}")))
}

/// A new session, without macros.
pub fn open() {
    unsafe { norn_open() }
}

/// Starts a file. All the macros of the current one are valid in it.
pub fn push(path: &str) -> Result<(), String> {
    let path = c_string(path)?;
    check(unsafe { norn_push(path.as_ptr()) })
}

/// Ends the current file and goes back to the one before it.
pub fn pop() -> Result<(), String> {
    check(unsafe { norn_pop() })
}

/// Brings the `our` macros of `path`. With `our`, they go on to whoever imports the current file.
pub fn bring(path: &str, our: bool) -> Result<(), String> {
    let path = c_string(path)?;
    check(unsafe { norn_use(path.as_ptr(), our as c_int) })
}

/// Expands a piece of the current file, which starts at `line`.
pub fn process(text: &str, line: usize) -> Result<String, String> {
    let text = c_string(text)?;
    let mut out = ptr::null_mut();
    check(unsafe { norn_process(text.as_ptr(), line as c_int, &mut out) })?;
    Ok(take(out).unwrap_or_default())
}

/// Adds the forward references to the text of a whole file.
pub fn forwards(text: &str) -> Result<String, String> {
    let text = c_string(text)?;
    let mut out = ptr::null_mut();
    check(unsafe { norn_forwards(text.as_ptr(), &mut out) })?;
    Ok(take(out).unwrap_or_default())
}
