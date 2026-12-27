//! Shares work between the two cores of the chip.
//!
//! The same thread always helps. One for each piece of work would cost about 200 bytes that the
//! system never gives back, and there are several in each reading.
#![allow(unsafe_code)]

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Mutex, OnceLock};
use std::thread;

/// Enough for a model or for the search of a marker.
const STACK: usize = 10 * 1024;

/// Work that is only valid until `both` returns.
struct Job(*mut (dyn FnMut() + Send));

// SAFETY: what it points to can be sent, and only the helper uses it until it says that it is done.
unsafe impl Send for Job {}

struct Helper {
    jobs: SyncSender<Job>,
    done: Receiver<()>,
}

impl Helper {
    /// `None` without memory for another thread.
    fn start() -> Option<Mutex<Self>> {
        let (jobs, received) = sync_channel::<Job>(1);
        let (finished, done) = sync_channel(1);
        let work = move || {
            for job in received {
                // SAFETY: `both` waits for the message below before it gives the work back.
                unsafe { (*job.0)() };
                if finished.send(()).is_err() {
                    break;
                }
            }
        };
        thread::Builder::new().name("helper".into()).stack_size(STACK).spawn(work).ok()?;
        Some(Mutex::new(Self { jobs, done }))
    }
}

/// Waits for the end of the job when it is dropped, so also if the other half of the work panics.
struct Wait<'a>(&'a Receiver<()>);

impl Drop for Wait<'_> {
    fn drop(&mut self) {
        // An error means that the helper panicked: it does not use the job any more either.
        let _ = self.0.recv();
    }
}

/// Runs both at the same time, and returns when both are done.
pub(crate) fn both(one: &mut (dyn FnMut() + Send), other: &mut (dyn FnMut() + Send)) {
    static HELPER: OnceLock<Option<Mutex<Helper>>> = OnceLock::new();
    let helper = HELPER.get_or_init(Helper::start).as_ref().and_then(|helper| helper.try_lock().ok());
    if let Some(helper) = helper {
        // SAFETY: only the lifetime changes. `Wait` keeps this function from returning, and `other` from
        // being used here, before the helper is done with it.
        let job = Job(unsafe {
            std::mem::transmute::<*mut (dyn FnMut() + Send + '_), *mut (dyn FnMut() + Send + 'static)>(other)
        });
        if helper.jobs.send(job).is_ok() {
            let _wait = Wait(&helper.done);
            return one();
        }
    }
    // The helper does not exist, or is busy: one after the other.
    one();
    other();
}

#[cfg(test)]
mod tests {
    use super::both;

    #[test]
    fn runs_both() {
        let mut sums = [0u64; 2];
        for i in 0..1000 {
            let [a, b] = &mut sums;
            both(&mut || *a += i, &mut || *b += 2 * i);
        }
        assert_eq!(sums, [499_500, 999_000]);
    }

    #[test]
    fn several_users_and_nested() {
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        let (mut a, mut b, mut c) = (0, 0, 0);
                        both(&mut || both(&mut || a = 1, &mut || b = 2), &mut || c = 3);
                        assert_eq!((a, b, c), (1, 2, 3));
                    }
                });
            }
        });
    }

    #[test]
    fn waits_even_after_a_panic() {
        // Another test may be using the helper: then the second half does not even start.
        for _ in 0..20 {
            let (mut started, mut done) = (false, false);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                both(&mut || panic!("expected"), &mut || {
                    started = true;
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    done = true;
                });
            }));
            assert!(result.is_err());
            assert_eq!(started, done);
        }
    }
}
