//! Which panics end the app, and so become a crash report. Reading a picture is `guarded`: a damaged one fails, and the app goes
//! on. Any other panic would leave an app that looks alive with a part of it gone.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook, take_hook};
use std::sync::Once;

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
}

/// What `work` returns, or `None` if it panics. Not for threads that it starts: the decoder for AVIF would wait forever for one
/// of its own that is gone, so there a panic does end the app.
pub(crate) fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    let outside = GUARDED.replace(true);
    let done = catch_unwind(AssertUnwindSafe(work));
    GUARDED.set(outside);
    done.ok()
}

/// From now on a panic outside of guarded work ends the app, and one inside is kept from the hooks that are there already. So call
/// it after the start of what reports crashes.
pub(crate) fn end_at_panics() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| end_with(|| std::process::abort()));
}

fn end_with(end: fn()) {
    let earlier = take_hook();
    set_hook(Box::new(move |panic| {
        if !GUARDED.get() {
            earlier(panic);
            end();
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Output};
    use std::thread;

    /// The exit code. Not 101, which a panic itself or a failed test has.
    const ENDED: i32 = 3;

    /// The hook is the whole process's, so each case has one of its own.
    fn run(case: &str) -> Output {
        let mut test = Command::new(std::env::current_exe().unwrap());
        test.args(["--exact", "guard::tests::case", "--nocapture"]).env("CASE", case).output().unwrap()
    }

    #[test]
    fn case() {
        let Ok(case) = std::env::var("CASE") else { return };
        set_hook(Box::new(|_| eprintln!("reported")));
        // Not by `abort`, which leaves a dump of the memory behind on many computers.
        end_with(|| std::process::exit(ENDED));
        let fail = || panic!("damaged");
        let on = |name: &str| thread::Builder::new().name(name.into()).spawn(fail);
        match case.as_str() {
            "guarded" => assert_eq!(guarded(fail), None::<()>),
            "after" => {
                guarded(|| ());
                fail()
            }
            "other thread" => drop(guarded(|| on("pictures").unwrap().join())),
            _ => unreachable!("no such case"),
        }
        eprintln!("went on");
    }

    #[test]
    fn only_a_panic_outside_of_guarded_work_ends_the_app_and_is_reported() {
        for (case, ends) in [("guarded", false), ("after", true), ("other thread", true)] {
            let done = run(case);
            let said = String::from_utf8_lossy(&done.stderr);
            assert_eq!(said.contains("reported"), ends, "{case}: {said}");
            assert_eq!(said.contains("went on"), !ends, "{case}: {said}");
            assert_eq!(done.status.code(), Some(if ends { ENDED } else { 0 }), "{case}");
        }
    }
}
