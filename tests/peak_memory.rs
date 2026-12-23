use nbt::{Encoding, Value, from_reader};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

struct PeakLive;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(size: usize) {
    let live = LIVE.fetch_add(size, Ordering::Relaxed) + size;
    PEAK.fetch_max(live, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for PeakLive {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grew(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        grew(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: PeakLive = PeakLive;

fn peak_of<T>(decode: impl FnOnce() -> T) -> (T, usize) {
    static ALONE: Mutex<()> = Mutex::new(());
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let result = decode();
    (result, PEAK.load(Ordering::Relaxed) - before)
}

#[test]
fn nested_lists_with_huge_counts_reserve_little_memory() {
    let mut bytes = vec![10, 0, 0, 9, 0, 0];
    for _ in 0..300 {
        bytes.push(9);
        bytes.extend_from_slice(&0x0fff_ffffu32.to_be_bytes());
    }

    let (result, peak) =
        peak_of(|| from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian));

    assert!(result.is_err());
    assert!(
        peak < 4 << 20,
        "{} input bytes peaked at {peak} bytes",
        bytes.len()
    );
}

#[cfg(feature = "snbt")]
#[test]
fn operations_with_many_arguments_use_little_memory() {
    let text = format!("bool({}1)", "1,".repeat(1_000_000));

    let (result, peak) = peak_of(|| nbt::snbt::from_str::<Value>(&text));

    let err = result.unwrap_err();
    assert!(
        matches!(err.kind(), nbt::ErrorKind::InvalidOperation { .. }),
        "{err}"
    );
    assert!(peak < 1 << 20, "peaked at {peak} bytes");
}
