//! A share of the machine's memory that big jobs reserve before they decode, so several
//! full-size images loading at once wait for each other instead of exhausting memory. Ported
//! from upstream `app/memory_budget.rs` (`19c99d4c`) for Photo Merge (Plan item 108), without
//! the export queue's `reserve_behind_waiters`, which the fork's export does not use.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::file_management::read_file_mapped;

pub struct MemoryBudget {
    total: u64,
    available: Mutex<u64>,
    released: Condvar,
}

pub struct MemoryReservation {
    budget: Arc<MemoryBudget>,
    bytes: u64,
}

impl MemoryBudget {
    pub fn new(total: u64) -> Arc<Self> {
        Arc::new(Self {
            total,
            available: Mutex::new(total),
            released: Condvar::new(),
        })
    }

    pub fn from_total_ram(fraction: f64) -> Arc<Self> {
        Self::new((installed_memory() as f64 * fraction) as u64)
    }

    /// Waits until `bytes` (at most the whole budget) are free and takes them until the
    /// reservation drops; `None` once `cancellation_token` is set while waiting.
    pub fn reserve(
        self: &Arc<Self>,
        bytes: u64,
        cancellation_token: Option<&AtomicBool>,
    ) -> Option<MemoryReservation> {
        let bytes = bytes.min(self.total);
        let mut available = self.available.lock().unwrap_or_else(|e| e.into_inner());
        while *available < bytes {
            if cancellation_token.is_some_and(|token| token.load(Ordering::SeqCst)) {
                return None;
            }
            available = self
                .released
                .wait_timeout(available, Duration::from_millis(200))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        *available -= bytes;
        Some(MemoryReservation {
            budget: Arc::clone(self),
            bytes,
        })
    }
}

impl Drop for MemoryReservation {
    fn drop(&mut self) {
        *self
            .budget
            .available
            .lock()
            .unwrap_or_else(|e| e.into_inner()) += self.bytes;
        self.budget.released.notify_all();
    }
}

/// The machine's installed memory in bytes.
pub fn installed_memory() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory()
}

pub fn image_pixel_count(path: &Path, is_raw: bool) -> Option<u64> {
    if is_raw {
        let (width, height) = crate::raw_processing::raw_dimensions(&read_file_mapped(path).ok()?)?;
        return Some(width as u64 * height as u64);
    }
    let (width, height) = image::image_dimensions(path).ok()?;
    Some(width as u64 * height as u64)
}

#[cfg(test)]
mod tests {
    use super::MemoryBudget;
    use std::sync::Arc;

    /// A reservation holds its bytes until it drops; one larger than the budget takes it all.
    #[test]
    fn reservations_return_their_bytes() {
        let budget = MemoryBudget::new(100);
        let first = budget.reserve(60, None).unwrap();
        assert_eq!(*budget.available.lock().unwrap(), 40);
        drop(first);
        let all = budget.reserve(500, None).unwrap();
        assert_eq!(*budget.available.lock().unwrap(), 0);
        let waiting = {
            let budget = Arc::clone(&budget);
            std::thread::spawn(move || budget.reserve(10, None).is_some())
        };
        drop(all);
        assert!(waiting.join().unwrap());
    }
}
