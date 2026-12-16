use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicUsize, Ordering};

pub struct SpinLock<T> {
    next_ticket: AtomicUsize,
    serving: AtomicUsize,
    value: UnsafeCell<T>,
}

// SAFETY: Access to value is serialized by the ticket counters; moving the
// lock is safe whenever its contained value is Send.
unsafe impl<T: Send> Send for SpinLock<T> {}

// SAFETY: Only the unique serving ticket can access value, and T is Send.
unsafe impl<T: Send> Sync for SpinLock<T> {}

pub type KernelLock<T> = SpinLock<T>;

impl<T> SpinLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            next_ticket: AtomicUsize::new(0),
            serving: AtomicUsize::new(0),
            value: UnsafeCell::new(value),
        }
    }

    pub fn lock(&self) -> SpinLockGuard<'_, T> {
        #[cfg(kani)]
        {
            return self
                .try_lock()
                .expect("sequential Kani model must not contend");
        }
        #[cfg(not(kani))]
        {
            use core::hint::spin_loop;

            let ticket = self.next_ticket.fetch_add(1, Ordering::Relaxed);
            while self.serving.load(Ordering::Acquire) != ticket {
                spin_loop();
            }
            SpinLockGuard { lock: self }
        }
    }

    pub fn try_lock(&self) -> Option<SpinLockGuard<'_, T>> {
        let serving = self.serving.load(Ordering::Acquire);
        self.next_ticket
            .compare_exchange(
                serving,
                serving.wrapping_add(1),
                Ordering::Acquire,
                Ordering::Relaxed,
            )
            .ok()
            .map(|_| SpinLockGuard { lock: self })
    }
}

pub struct SpinLockGuard<'a, T> {
    lock: &'a SpinLock<T>,
}

impl<T> Deref for SpinLockGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: This guard owns the currently served ticket, so no other
        // guard can access the value until Drop advances the serving counter.
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> DerefMut for SpinLockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: This guard owns the currently served ticket, so its mutable
        // reference is exclusive until Drop advances the serving counter.
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T> Drop for SpinLockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.serving.fetch_add(1, Ordering::Release);
    }
}

#[cfg(test)]
#[test_case]
fn try_lock_is_exclusive_and_released_by_guard_drop() {
    let lock = SpinLock::new(0usize);
    let mut guard = lock.try_lock().expect("uncontended lock should succeed");
    *guard = 7;
    assert!(lock.try_lock().is_none());
    drop(guard);
    let guard = lock.try_lock().expect("dropped guard should release lock");
    assert_eq!(*guard, 7);
}

#[cfg(kani)]
mod verification {
    use super::*;

    #[kani::proof]
    fn lock_and_try_lock_preserve_exclusive_mutation_and_release_order() {
        let lock = SpinLock::new(0usize);
        let mut guard: Option<SpinLockGuard<'_, usize>> = None;
        let mut expected = 0usize;

        for _ in 0..6 {
            let operation: u8 = kani::any();
            match operation % 3 {
                0 if guard.is_none() => {
                    guard = lock.try_lock();
                }
                1 if guard.is_none() => {
                    guard = Some(lock.lock());
                }
                2 => {
                    drop(guard.take());
                }
                _ => {}
            }
            if let Some(value) = guard.as_mut() {
                **value = expected;
                expected = expected.wrapping_add(1);
                assert!(lock.try_lock().is_none());
            } else if let Some(probe) = lock.try_lock() {
                assert_eq!(*probe, expected.saturating_sub(1));
                drop(probe);
            }
        }

        drop(guard);
        let mut final_guard = lock.lock();
        assert_eq!(*final_guard, expected.saturating_sub(1));
        *final_guard = expected;
        drop(final_guard);
        assert!(lock.try_lock().is_some());
    }
}
