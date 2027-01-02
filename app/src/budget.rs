use std::sync::{Condvar, Mutex, PoisonError};

/// The memory that large pictures share, so that work on one waits rather than ending the app.
pub(crate) struct Budget {
    all: u64,
    used: Mutex<u64>,
    given_back: Condvar,
}

/// Gives it back when it's dropped.
pub(crate) struct Share<'a>(&'a Budget, u64);

impl Budget {
    pub fn new(all: u64) -> Self {
        Self { all, used: Mutex::default(), given_back: Condvar::new() }
    }

    pub fn has(&self, bytes: u64) -> bool {
        bytes <= self.all
    }

    /// Waits until that much is free. Something alone always gets its share, or it would wait forever.
    pub fn take(&self, bytes: u64) -> Share<'_> {
        let used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        let is_full = |used: &mut u64| *used > 0 && *used + bytes > self.all;
        *self.given_back.wait_while(used, is_full).unwrap_or_else(PoisonError::into_inner) += bytes;
        Share(self, bytes)
    }
}

impl Share<'_> {
    /// Takes more for the same work, and waits only for others. No two that hold one may wait here at a time, or each would
    /// wait for the other: only the worker does.
    pub fn grow(&mut self, bytes: u64) {
        let Share(budget, mine) = self;
        let used = budget.used.lock().unwrap_or_else(PoisonError::into_inner);
        let is_full = |used: &mut u64| *used > *mine && *used + bytes > budget.all;
        *budget.given_back.wait_while(used, is_full).unwrap_or_else(PoisonError::into_inner) += bytes;
        *mine += bytes;
    }
}

impl Drop for Share<'_> {
    fn drop(&mut self) {
        *self.0.used.lock().unwrap_or_else(PoisonError::into_inner) -= self.1;
        self.0.given_back.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn grows_past_all_there_is_once_it_is_alone() {
        let budget = Budget::new(10);
        let (mut mine, other) = (budget.take(4), budget.take(4));
        let (tell, told) = channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                mine.grow(20);
                tell.send(()).unwrap();
                drop(mine);
            });
            assert_eq!(told.recv_timeout(Duration::from_millis(50)), Err(RecvTimeoutError::Timeout));
            drop(other);
            told.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        assert_eq!(*budget.used.lock().unwrap(), 0);
    }

    #[test]
    fn waits_for_its_share() {
        let budget = Budget::new(10);
        let first = budget.take(20);
        let (tell, told) = channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                let _both = (budget.take(5), budget.take(5));
                tell.send(()).unwrap();
            });
            assert_eq!(told.recv_timeout(Duration::from_millis(50)), Err(RecvTimeoutError::Timeout));
            drop(first);
            told.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        assert_eq!(*budget.used.lock().unwrap(), 0);
    }
}
