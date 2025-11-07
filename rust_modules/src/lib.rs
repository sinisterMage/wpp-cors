use libc::{c_char, c_int};
use std::ffi::{CStr, CString};
use std::ptr;

mod gc;
use gc::{gc_alloc, gc_collect, gc_shutdown};

// ========================================
// Helper Functions
// ========================================

unsafe fn c_str_to_string(c_str: *const c_char) -> Option<String> {
    if c_str.is_null() {
        return None;
    }
    CStr::from_ptr(c_str)
        .to_str()
        .ok()
        .map(|s| s.to_string())
}

// Deprecated: Use gc_alloc instead
// fn string_to_c_str(s: String) -> *mut c_char {
//     match CString::new(s) {
//         Ok(c_string) => c_string.into_raw(),
//         Err(_) => ptr::null_mut(),
//     }
// }

// ========================================
// String Operations (Core Functions)
// ========================================

/// Get the length of a C string
#[no_mangle]
pub extern "C" fn cors_strlen(s: *const c_char) -> c_int {
    unsafe {
        match c_str_to_string(s) {
            Some(string) => string.len() as c_int,
            None => 0,
        }
    }
}

/// Convert integer to string (automatically garbage collected)
#[no_mangle]
pub extern "C" fn cors_int_to_string(n: c_int) -> *mut c_char {
    gc_alloc(n.to_string())
}

/// Check if haystack contains needle (substring search)
#[no_mangle]
pub extern "C" fn cors_contains(haystack: *const c_char, needle: *const c_char) -> c_int {
    unsafe {
        let hay = match c_str_to_string(haystack) {
            Some(s) => s,
            None => return 0,
        };

        let need = match c_str_to_string(needle) {
            Some(s) => s,
            None => return 0,
        };

        if hay.contains(&need) {
            1
        } else {
            0
        }
    }
}

/// Compare two strings for equality
#[no_mangle]
pub extern "C" fn cors_strcmp(s1: *const c_char, s2: *const c_char) -> c_int {
    unsafe {
        let str1 = match c_str_to_string(s1) {
            Some(s) => s,
            None => return 0,
        };

        let str2 = match c_str_to_string(s2) {
            Some(s) => s,
            None => return 0,
        };

        if str1 == str2 {
            1
        } else {
            0
        }
    }
}

/// Case-insensitive string comparison
#[no_mangle]
pub extern "C" fn cors_strcasecmp(s1: *const c_char, s2: *const c_char) -> c_int {
    unsafe {
        let str1 = match c_str_to_string(s1) {
            Some(s) => s.to_lowercase(),
            None => return 0,
        };

        let str2 = match c_str_to_string(s2) {
            Some(s) => s.to_lowercase(),
            None => return 0,
        };

        if str1 == str2 {
            1
        } else {
            0
        }
    }
}

// ========================================
// CORS Validation Functions
// ========================================

/// Check if origin is allowed
/// Returns 1 if allowed, 0 if not
#[no_mangle]
pub extern "C" fn cors_is_origin_allowed(origin: *const c_char, allowed_origin: *const c_char) -> c_int {
    unsafe {
        let orig = match c_str_to_string(origin) {
            Some(s) => s,
            None => return 0,
        };

        let allowed = match c_str_to_string(allowed_origin) {
            Some(s) => s,
            None => return 0,
        };

        // Wildcard allows all
        if allowed == "*" {
            return 1;
        }

        // Check for multiple allowed origins (comma-separated)
        for allowed_orig in allowed.split(',') {
            let trimmed = allowed_orig.trim();
            if trimmed == "*" || trimmed == orig {
                return 1;
            }
        }

        0
    }
}

/// Check if HTTP method is allowed
/// Returns 1 if allowed, 0 if not
#[no_mangle]
pub extern "C" fn cors_is_method_allowed(method: *const c_char, allowed_methods: *const c_char) -> c_int {
    unsafe {
        let meth = match c_str_to_string(method) {
            Some(s) => s.to_uppercase(),
            None => return 0,
        };

        let allowed = match c_str_to_string(allowed_methods) {
            Some(s) => s.to_uppercase(),
            None => return 0,
        };

        // Wildcard allows all
        if allowed == "*" {
            return 1;
        }

        // Check if method appears in comma-separated list
        for allowed_method in allowed.split(',') {
            let trimmed = allowed_method.trim();
            if trimmed == meth || trimmed == "*" {
                return 1;
            }
        }

        0
    }
}

/// Check if headers are allowed
/// requestHeaders is comma-separated list of headers to check
/// allowedHeaders is comma-separated list of allowed headers
/// Returns 1 if all headers are allowed, 0 if any are not
#[no_mangle]
pub extern "C" fn cors_are_headers_allowed(
    request_headers: *const c_char,
    allowed_headers: *const c_char,
) -> c_int {
    unsafe {
        let req_headers = match c_str_to_string(request_headers) {
            Some(s) => s.to_lowercase(),
            None => return 1, // Empty headers are always allowed
        };

        let allowed = match c_str_to_string(allowed_headers) {
            Some(s) => s.to_lowercase(),
            None => return 0,
        };

        // Wildcard allows all
        if allowed == "*" {
            return 1;
        }

        // Empty request headers are always allowed
        if req_headers.is_empty() || req_headers.trim().is_empty() {
            return 1;
        }

        // Parse allowed headers into a set for quick lookup
        let allowed_set: Vec<String> = allowed
            .split(',')
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .collect();

        // Check each requested header
        for req_header in req_headers.split(',') {
            let trimmed = req_header.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Check if this header is allowed
            let mut found = false;
            for allowed_header in &allowed_set {
                if allowed_header == "*" || allowed_header == trimmed {
                    found = true;
                    break;
                }
            }

            // If any header is not allowed, return false
            if !found {
                return 0;
            }
        }

        1 // All headers are allowed
    }
}

/// Check if request is a CORS preflight request (OPTIONS method)
#[no_mangle]
pub extern "C" fn cors_is_preflight(method: *const c_char) -> c_int {
    unsafe {
        let meth = match c_str_to_string(method) {
            Some(s) => s.to_uppercase(),
            None => return 0,
        };

        if meth == "OPTIONS" {
            1
        } else {
            0
        }
    }
}

// ========================================
// Memory Management
// ========================================

/// Free a string allocated by this library
#[no_mangle]
pub extern "C" fn cors_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

// ========================================
// Garbage Collection
// ========================================

#[no_mangle]
pub extern "C" fn cors_gc_collect() -> c_int {
    gc_collect() as c_int
}

#[no_mangle]
pub extern "C" fn cors_gc_shutdown() {
    gc_shutdown();
}

// ========================================
// Plugin Initialization
// ========================================

#[no_mangle]
pub extern "C" fn wpp_plugin_init() -> c_int {
    println!("🌐 W++ CORS library v1.0.0 initialized with Rust FFI");
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn test_cors_contains() {
        let haystack = CString::new("GET, POST, PUT").unwrap();
        let needle = CString::new("POST").unwrap();

        let result = cors_contains(haystack.as_ptr(), needle.as_ptr());
        assert_eq!(result, 1);
    }

    #[test]
    fn test_cors_is_origin_allowed() {
        let origin = CString::new("https://example.com").unwrap();
        let allowed = CString::new("*").unwrap();

        let result = cors_is_origin_allowed(origin.as_ptr(), allowed.as_ptr());
        assert_eq!(result, 1);
    }

    #[test]
    fn test_cors_is_method_allowed() {
        let method = CString::new("POST").unwrap();
        let allowed = CString::new("GET, POST, PUT").unwrap();

        let result = cors_is_method_allowed(method.as_ptr(), allowed.as_ptr());
        assert_eq!(result, 1);
    }
}
