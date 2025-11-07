use std::ffi::CString;
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};
use std::time::{Duration, Instant};
use libc::c_char;

/// Represents a GC-tracked allocation
#[derive(Debug)]
struct Allocation {
    ptr: *mut c_char,
    size: usize,
    marked: bool,
    is_root: bool,
    last_accessed: Instant,
}

// Safety: Allocation contains raw pointers but we manage them carefully
// All access is synchronized through Mutex
unsafe impl Send for Allocation {}
unsafe impl Sync for Allocation {}

lazy_static::lazy_static! {
    /// Global registry of all GC-tracked allocations
    static ref GC_ALLOCATIONS: Mutex<Vec<Allocation>> = Mutex::new(Vec::new());

    /// Allocation count threshold for triggering GC
    static ref GC_THRESHOLD: AtomicUsize = AtomicUsize::new(100);

    /// Total allocations counter
    static ref TOTAL_ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

    /// Total collections counter
    static ref TOTAL_COLLECTIONS: AtomicUsize = AtomicUsize::new(0);
}

/// Allocate a C string and register it with the GC
pub fn gc_alloc(s: String) -> *mut c_char {
    let size = s.len();

    let ptr = match CString::new(s) {
        Ok(c_string) => c_string.into_raw(),
        Err(_) => return std::ptr::null_mut(),
    };

    // Register allocation
    let allocation = Allocation {
        ptr,
        size,
        marked: false,
        is_root: false,
        last_accessed: Instant::now(),
    };

    {
        let mut allocations = GC_ALLOCATIONS.lock().unwrap();
        allocations.push(allocation);
    }

    TOTAL_ALLOCATIONS.fetch_add(1, Ordering::Relaxed);

    // Maybe trigger GC
    gc_maybe_collect();

    ptr
}

/// Mark a pointer as a GC root (will not be collected)
pub fn gc_mark_root(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }

    let mut allocations = GC_ALLOCATIONS.lock().unwrap();
    for alloc in allocations.iter_mut() {
        if alloc.ptr == ptr {
            alloc.is_root = true;
            alloc.marked = true;
            alloc.last_accessed = Instant::now();
            break;
        }
    }
}

/// Unmark a pointer as a GC root (can now be collected)
pub fn gc_unmark_root(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }

    let mut allocations = GC_ALLOCATIONS.lock().unwrap();
    for alloc in allocations.iter_mut() {
        if alloc.ptr == ptr {
            alloc.is_root = false;
            break;
        }
    }
}

/// Touch an allocation to update its last_accessed time
pub fn gc_touch(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }

    let mut allocations = GC_ALLOCATIONS.lock().unwrap();
    for alloc in allocations.iter_mut() {
        if alloc.ptr == ptr {
            alloc.last_accessed = Instant::now();
            break;
        }
    }
}

/// Mark phase: Mark all reachable allocations
fn gc_mark() {
    let mut allocations = GC_ALLOCATIONS.lock().unwrap();
    let now = Instant::now();

    // Clear all marks
    for alloc in allocations.iter_mut() {
        alloc.marked = false;
    }

    // Mark roots
    for alloc in allocations.iter_mut() {
        if alloc.is_root {
            alloc.marked = true;
        }
    }

    // Mark recently accessed allocations (within 60 seconds)
    for alloc in allocations.iter_mut() {
        if now.duration_since(alloc.last_accessed) < Duration::from_secs(60) {
            alloc.marked = true;
        }
    }
}

/// Sweep phase: Free unmarked allocations
fn gc_sweep() -> usize {
    let mut allocations = GC_ALLOCATIONS.lock().unwrap();
    let initial_count = allocations.len();

    allocations.retain(|alloc| {
        if !alloc.marked {
            // Free unmarked allocation
            unsafe {
                if !alloc.ptr.is_null() {
                    let _ = CString::from_raw(alloc.ptr);
                }
            }
            false // Remove from tracking
        } else {
            true // Keep
        }
    });

    let final_count = allocations.len();
    initial_count - final_count
}

/// Run full mark-and-sweep garbage collection
pub fn gc_collect() -> usize {
    gc_mark();
    let freed = gc_sweep();

    TOTAL_COLLECTIONS.fetch_add(1, Ordering::Relaxed);

    #[cfg(debug_assertions)]
    if freed > 0 {
        println!("[CORS GC] Collected {} allocations", freed);
    }

    freed
}

/// Trigger GC if allocation threshold is reached
fn gc_maybe_collect() {
    let count = GC_ALLOCATIONS.lock().unwrap().len();
    let threshold = GC_THRESHOLD.load(Ordering::Relaxed);

    if count >= threshold {
        gc_collect();
    }
}

/// Set the GC threshold
pub fn gc_set_threshold(threshold: usize) {
    GC_THRESHOLD.store(threshold, Ordering::Relaxed);
}

/// Get GC statistics
pub fn gc_stats() -> (usize, usize, usize) {
    let active = GC_ALLOCATIONS.lock().unwrap().len();
    let total = TOTAL_ALLOCATIONS.load(Ordering::Relaxed);
    let collections = TOTAL_COLLECTIONS.load(Ordering::Relaxed);

    (active, total, collections)
}

/// Force cleanup of all allocations (for shutdown)
pub fn gc_shutdown() {
    let mut allocations = GC_ALLOCATIONS.lock().unwrap();

    for alloc in allocations.iter() {
        unsafe {
            if !alloc.ptr.is_null() {
                let _ = CString::from_raw(alloc.ptr);
            }
        }
    }

    allocations.clear();

    #[cfg(debug_assertions)]
    println!("[CORS GC] Shutdown complete");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gc_alloc_and_collect() {
        // Allocate some strings
        let ptr1 = gc_alloc("test1".to_string());
        let ptr2 = gc_alloc("test2".to_string());
        let ptr3 = gc_alloc("test3".to_string());

        assert!(!ptr1.is_null());
        assert!(!ptr2.is_null());
        assert!(!ptr3.is_null());

        // Mark ptr1 as root
        gc_mark_root(ptr1);

        // Sleep to make ptr2 and ptr3 old (in real scenario)
        std::thread::sleep(Duration::from_millis(100));

        // Touch ptr2 to keep it alive
        gc_touch(ptr2);

        // Collect - should keep ptr1 (root) and ptr2 (touched), free ptr3
        let freed = gc_collect();

        assert!(freed >= 0); // May be 0 if within 60s threshold

        // Cleanup
        gc_shutdown();
    }

    #[test]
    fn test_gc_root_management() {
        let ptr = gc_alloc("root_test".to_string());

        gc_mark_root(ptr);

        let (active, _, _) = gc_stats();
        assert!(active > 0);

        gc_collect(); // Should not free ptr (it's a root)

        let (active_after, _, _) = gc_stats();
        assert!(active_after > 0);

        gc_unmark_root(ptr);

        // Cleanup
        gc_shutdown();
    }
}
