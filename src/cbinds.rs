use std::ffi::{CString, c_char};

unsafe extern "C" {
    fn c_runa_init(filename: *mut c_char);
    fn c_runa_deinit();
    fn c_runa_constexpr(expr: *mut c_char) -> bool;
    fn c_runa_starts(expr: *mut c_char);
}

thread_local! {
    static KNOWN: std::cell::RefCell<std::collections::HashMap<String, bool>> = Default::default();
}

pub struct Runa;
impl Runa {
    pub fn init<T: ToString>(filename: T) {
        unsafe {
            let c = CString::new(filename.to_string().as_str()).unwrap();
            let ptr: *mut c_char = c.as_ptr() as *mut c_char;
            c_runa_init(ptr);
        }
    }

    pub fn deinit() {
        unsafe { c_runa_deinit(); }
    }

    pub fn starts<T: ToString>(expr: T) {
        KNOWN.with(|k| k.borrow_mut().clear());
        unsafe {
            let c = CString::new(expr.to_string().as_str()).unwrap();
            let ptr: *mut c_char = c.as_ptr() as *mut c_char;
            c_runa_starts(ptr);
        }
    }

    /// The answer is the same until `starts` changes the target: a library asks `os == Linux` many times.
    pub fn constexpr<T: ToString>(expr: T) -> bool {
        let expr = expr.to_string();
        if let Some(known) = KNOWN.with(|k| k.borrow().get(&expr).copied()) {
            return known;
        }
        let value = unsafe {
            let c = CString::new(expr.as_str()).unwrap();
            let ptr: *mut c_char = c.as_ptr() as *mut c_char;
            c_runa_constexpr(ptr)
        };
        KNOWN.with(|k| k.borrow_mut().insert(expr, value));
        value
    }
}
