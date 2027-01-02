//! Whether a report of a crash may be sent, and problems that people describe themselves. Say So keeps the answers and sends what
//! was agreed to. Here is what is asked when, and what comes after an answer.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use say_so::{App, Report, Reporting, SaySo, Submitted};

use crate::crop_top::Listener;

/// Where released apps send to.
const RELEASED: &str = "https://reports.avilabs.net";

/// Another one can be named while an app is built, to try things out.
const SERVER: &str = match option_env!("REPORTS_SERVER") {
    Some(server) => server,
    None if cfg!(debug_assertions) => "http://127.0.0.1:8090",
    None => RELEASED,
};

/// What to start Say So with.
#[cfg_attr(feature = "uniffi", uniffi::export)]
pub fn reports_app() -> App {
    App {
        server: SERVER.into(),
        name: env!("APP_PROGRAM").into(),
        version: env!("APP_VERSION").into(),
        build: env!("APP_BUILD").into(),
    }
}

/// What to call the folder where Say So keeps the answers and the reports that wait. A yes for one server is none for another, so a
/// build that sends elsewhere has a folder of its own, also where it takes the place of the released app.
#[cfg_attr(feature = "uniffi", uniffi::export)]
pub fn reports_folder() -> String {
    if SERVER == RELEASED {
        return "reports".into();
    }
    // Each byte of the address as a number: no two servers come to the same, also where a file's name has no large letters.
    format!("reports-{}", SERVER.bytes().map(|byte| format!("{byte:02x}")).collect::<String>())
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReportsState {
    /// The last starts crashed at once, so nothing else may load before the answer.
    pub asks_first: bool,
    /// Lies over the rest of the app.
    pub page: Option<ReportsPage>,
    /// The choice for later crashes.
    pub reporting: Reporting,
    /// The last answer couldn't be written down.
    pub not_saved: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ReportsPage {
    /// The choice for later crashes, and the way to describe a problem.
    Settings,
    /// Whether this report of a crash may be sent.
    Crash { report: String },
    /// What went wrong, in somebody's own words.
    Problem { text: String },
    /// The whole report with these words, to look at before it goes.
    CheckProblem { report: String },
    /// Thanks, and how to have the report deleted. `mail` is a link that starts a mail with the number as its subject.
    Sent { number: String, mail: String, to_copy: String },
    /// Nothing was sent, as the report had its answer already or is too old.
    TooLate,
}

/// Screens show its [`state`](Self::state) and call the functions here. None of them waits for the disk but [`Self::finish`].
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct Reports {
    say_so: Arc<SaySo>,
    told: Arc<Told>,
    /// One after the other, on a thread of their own.
    orders: mpsc::Sender<Order>,
}

type Order = Box<dyn FnOnce(&mut Questions) + Send>;

struct Told {
    state: Mutex<ReportsState>,
    listener: Arc<dyn Listener>,
}

impl Told {
    fn now(&self) -> MutexGuard<'_, ReportsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut ReportsState)) {
        let is_new = {
            let mut state = self.now();
            let before = state.clone();
            change(&mut state);
            *state != before
        };
        if is_new {
            self.listener.changed();
        }
    }
}

#[cfg_attr(feature = "uniffi", uniffi::export)]
impl Reports {
    /// Before anything else loads. It takes up to 3 seconds after two crashes in a row and a few milliseconds otherwise, so not on
    /// the thread for the screen. The listener hears of each state after the first.
    ///
    /// From here on, a panic ends the app and becomes a report.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(say_so: Arc<SaySo>, listener: Arc<dyn Listener>) -> Self {
        // One failed test would end all the others.
        if !cfg!(test) {
            crate::guard::end_at_panics();
        }
        let first = if say_so.should_ask_first() { say_so.crash_to_ask_about() } else { None };
        let reporting = say_so.reporting();
        let mut questions = Questions {
            say_so: say_so.clone(),
            has_asked: first.is_some(),
            report: first.as_ref().map(|report| report.id.clone()),
            words: String::new(),
            has_to_look: false,
            reporting,
            told: Arc::new(Told {
                state: Mutex::new(ReportsState {
                    asks_first: first.is_some(),
                    page: first.map(|report| ReportsPage::Crash { report: report.text }),
                    reporting,
                    not_saved: false,
                }),
                listener,
            }),
        };
        let told = questions.told.clone();
        let (orders, ordered) = mpsc::channel::<Order>();
        thread::spawn(move || ordered.into_iter().for_each(|order| order(&mut questions)));
        Self { say_so, told, orders }
    }

    pub fn state(&self) -> ReportsState {
        self.told.now().clone()
    }

    /// At the start and whenever the app comes back. Sends what is due, if that was agreed to.
    pub fn came_to_front(&self) {
        self.order(|questions| questions.say_so.clone().came_to_front());
    }

    /// After the first picture. On Apple's systems also whenever Say So hears of a crash. Asks about one at each start.
    pub fn look_for_crash(&self) {
        self.order(|questions| {
            if questions.page().is_some() {
                questions.has_to_look = true;
            } else if let Some(report) = questions.crash() {
                questions.ask_about(report);
            }
        });
    }

    pub fn set_reporting(&self, reporting: Reporting) {
        // At once, so that a control stays where it was put.
        self.told.change(|state| (state.reporting, state.not_saved) = (reporting, false));
        self.order(move |questions| questions.save_reporting(reporting));
    }

    pub fn open_settings(&self) {
        self.order(|questions| {
            if questions.page().is_none() {
                questions.show(Some(ReportsPage::Settings));
            }
        });
    }

    /// From the settings.
    pub fn report_problem(&self) {
        self.order(|questions| {
            if questions.page() == Some(ReportsPage::Settings) {
                questions.words.clear();
                questions.show(Some(ReportsPage::Problem { text: String::new() }));
            }
        });
    }

    /// Makes the report about it and shows that, for [`send_problem`](Self::send_problem).
    pub fn check_problem(&self, text: String) {
        self.order(move |questions| {
            if !matches!(questions.page(), Some(ReportsPage::Problem { .. })) {
                return;
            }
            let Some(report) = questions.say_so.describe_problem(&text) else { return };
            questions.words = text;
            questions.report = Some(report.id);
            questions.show(Some(ReportsPage::CheckProblem { report: report.text }));
        });
    }

    pub fn send_problem(&self) {
        self.order(|questions| {
            if matches!(questions.page(), Some(ReportsPage::CheckProblem { .. })) && questions.submit(None) {
                questions.words.clear();
            }
        });
    }

    /// A yes to the report of a crash. `always` is a yes for later ones too.
    pub fn send_crash(&self, note: String, always: bool) {
        self.order(move |questions| {
            // Two quick taps are one answer.
            if !matches!(questions.page(), Some(ReportsPage::Crash { .. })) {
                return;
            }
            if questions.submit(Some(note)) && always {
                questions.told.change(|state| state.reporting = Reporting::Always);
                questions.save_reporting(Reporting::Always);
            }
        });
    }

    /// Goes back to where somebody came from. For the question about a crash it is a no.
    pub fn close_page(&self) {
        self.order(|questions| {
            if let Some(report) = questions.report.take() {
                questions.say_so.discard_report(&report);
            }
            let back = match questions.page() {
                Some(ReportsPage::Problem { .. }) => {
                    questions.words.clear();
                    Some(ReportsPage::Settings)
                }
                Some(ReportsPage::CheckProblem { .. }) => Some(ReportsPage::Problem { text: questions.words.clone() }),
                _ => None,
            };
            questions.show(back);
        });
    }

    /// Waits until every answer so far is on the disk, for when the app ends: a no given just before would be lost with it. Not for
    /// anything to be sent.
    pub fn finish(&self) {
        let (done, is_done) = mpsc::channel();
        self.order(move |_| {
            let _ = done.send(()); // Fails if nobody waits any more
        });
        // Windows calls an app hung after 5 seconds, and a disk that needs 2 is broken.
        let _ = is_done.recv_timeout(Duration::from_secs(2));
    }

    pub fn dismiss_not_saved(&self) {
        self.told.change(|state| state.not_saved = false);
    }

    /// A report has room for so much, and nobody should find out afterwards that the end of their words is missing. Quick enough to
    /// be asked at each letter.
    pub fn is_too_long(&self, note: String) -> bool {
        self.say_so.note_room(&note) < 0
    }
}

impl Reports {
    fn order(&self, order: impl FnOnce(&mut Questions) + Send + 'static) {
        let _ = self.orders.send(Box::new(order)); // Fails only if that thread is gone, and a panic there ends the app
    }
}

/// Lives on the thread for the orders.
struct Questions {
    say_so: Arc<SaySo>,
    told: Arc<Told>,
    /// The number of the one that is being asked about.
    report: Option<String>,
    /// What went wrong, for who goes back to change it. Empty once they are through with it.
    words: String,
    has_asked: bool,
    /// For a crash, once the page that is open now is closed. Not before, as "never" may be chosen on it.
    has_to_look: bool,
    /// The choice that holds: a no also if it couldn't be saved, but not a yes. Not simply what Say So tells, which is "ask" while
    /// its file can't be read, by a virus scanner's doing say.
    reporting: Reporting,
}

impl Questions {
    fn page(&self) -> Option<ReportsPage> {
        self.told.now().page.clone()
    }

    fn save_reporting(&mut self, reporting: Reporting) {
        let is_saved = self.say_so.set_reporting(reporting);
        if is_saved || reporting != Reporting::Always {
            self.reporting = reporting;
        }
        self.told.change(|state| {
            state.not_saved = !is_saved;
            // Not if something else was chosen meanwhile
            if state.reporting == reporting {
                state.reporting = self.reporting;
            }
        });
    }

    /// One is enough for a start.
    fn crash(&self) -> Option<Report> {
        if self.has_asked { None } else { self.say_so.crash_to_ask_about() }
    }

    fn ask_about(&mut self, report: Report) {
        self.has_asked = true;
        self.report = Some(report.id);
        self.show(Some(ReportsPage::Crash { report: report.text }));
    }

    fn show(&mut self, page: Option<ReportsPage>) {
        if page.is_none()
            && std::mem::take(&mut self.has_to_look)
            && let Some(report) = self.crash()
        {
            return self.ask_about(report);
        }
        if page == Some(ReportsPage::Settings) {
            // If the file couldn't be read at the start, Say So knows an earlier choice only later, and goes by it.
            if let known @ (Reporting::Always | Reporting::Never) = self.say_so.reporting() {
                self.reporting = known;
            }
        }
        self.told.change(|state| {
            state.asks_first &= page.is_some();
            state.page = page;
            state.reporting = self.reporting;
            state.not_saved = false;
        });
    }

    /// True if it goes out. What couldn't be saved stays for another try.
    fn submit(&mut self, note: Option<String>) -> bool {
        let Some(number) = self.report.take() else { return false };
        let result = self.say_so.clone().submit_report(&number, note);
        match result {
            Submitted::Accepted => self.show(Some(ReportsPage::Sent {
                mail: format!("mailto:{}?subject={number}", env!("APP_CONTACT")),
                to_copy: format!("{}\n{number}", env!("APP_CONTACT")),
                number,
            })),
            Submitted::Gone => self.show(Some(ReportsPage::TooLate)),
            Submitted::NotSaved => {
                self.report = Some(number);
                self.told.change(|state| state.not_saved = true);
            }
        }
        result == Submitted::Accepted
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::Instant;

    use say_so::{Device, Platform, Posted, SystemCrash, Thrown};
    use tempfile::TempDir;

    use super::*;

    /// A system that sends nothing and remembers what it should have sent.
    #[derive(Default)]
    struct Post(Mutex<Vec<String>>);

    impl Post {
        fn takes(&self, what: &str) -> usize {
            self.0.lock().unwrap().iter().filter(|sent| sent.contains(what)).count()
        }
    }

    impl Platform for Post {
        fn device(&self) -> Device {
            // So that the test's own crashes aren't caught, and the ones it makes up are all there are.
            Device {
                system: "android".into(),
                version: "16".into(),
                main_version: Some(16),
                model: None,
                notes_native_crashes: true,
            }
        }

        fn post(&self, _: String, body: Vec<u8>) -> Posted {
            self.0.lock().unwrap().push(String::from_utf8(body).unwrap());
            Posted::Answered { status: 204, body: Vec::new() }
        }

        fn crashes(&self, _: i64) -> Vec<SystemCrash> {
            Vec::new()
        }
    }

    struct Nobody;

    impl Listener for Nobody {
        fn changed(&self) {}
    }

    /// An installation of the app, which can be started again and again.
    struct Installed {
        folder: TempDir,
        post: Arc<Post>,
    }

    impl Installed {
        fn new() -> Self {
            Self { folder: tempfile::tempdir().unwrap(), post: Arc::default() }
        }

        fn choices(&self) -> PathBuf {
            self.folder.path().join("choices")
        }

        fn say_so(&self) -> Arc<SaySo> {
            // Nothing goes to its server: `Post` takes it all.
            SaySo::start(reports_app(), self.choices().to_string_lossy().into(), self.post.clone())
        }

        fn start(&self) -> Reports {
            Reports::new(self.say_so(), Arc::new(Nobody))
        }

        fn crash(&self) {
            self.say_so().threw("kotlin", vec![Thrown { name: "Oops".into(), stack: Vec::new() }]);
        }

        /// Nothing can be written from now on, as if the disk were full.
        fn fill_disk(&self) {
            fs::remove_dir_all(self.choices()).unwrap();
            fs::write(self.choices(), "").unwrap();
        }
    }

    fn until(what: impl Fn() -> bool) {
        let begin = Instant::now();
        while !what() {
            assert!(begin.elapsed() < Duration::from_secs(5), "it never came");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The page once all that was ordered so far is done.
    fn page(reports: &Reports) -> Option<ReportsPage> {
        reports.finish();
        reports.state().page
    }

    #[test]
    fn shows_a_crash_and_sends_it_after_a_yes() {
        let app = Installed::new();
        app.crash();
        let reports = app.start();
        assert!(!reports.state().asks_first, "one crash holds up nothing");
        reports.look_for_crash();
        let Some(ReportsPage::Crash { report }) = page(&reports) else { panic!("no question") };
        assert!(report.contains("Oops"));
        assert_eq!(app.post.takes("Oops"), 0, "nothing goes out before a yes");
        reports.send_crash("It cropped".into(), true);
        reports.send_crash("It cropped".into(), true); // Tapped twice
        let Some(ReportsPage::Sent { number, mail, .. }) = page(&reports) else { panic!("no thanks") };
        assert!(report.contains(&number));
        assert_eq!(mail, format!("mailto:contact@avilabs.net?subject={number}"));
        until(|| app.post.takes("It cropped") == 1);
        reports.close_page();
        assert_eq!(page(&reports), None);
        assert_eq!(reports.state().reporting, Reporting::Always);

        app.crash();
        let reports = app.start();
        reports.look_for_crash();
        assert_eq!(page(&reports), None, "it was answered for good");
    }

    #[test]
    fn after_two_crashes_nothing_else_loads_before_the_answer() {
        let app = Installed::new();
        app.crash();
        app.crash();
        let reports = app.start();
        let state = reports.state();
        assert!(state.asks_first && matches!(state.page, Some(ReportsPage::Crash { .. })));
        reports.send_crash(String::new(), false);
        assert!(matches!(page(&reports), Some(ReportsPage::Sent { .. })));
        assert!(reports.state().asks_first, "the next crash would take the number with it");
        reports.look_for_crash();
        reports.close_page();
        assert_eq!(page(&reports), None, "one question is enough for a start");
        assert!(!reports.state().asks_first);
        assert_eq!(reports.state().reporting, Reporting::Ask);
    }

    #[test]
    fn closing_the_question_is_a_no() {
        let app = Installed::new();
        app.crash();
        let reports = app.start();
        reports.look_for_crash();
        reports.close_page();
        assert_eq!(page(&reports), None);
        assert!(app.say_so().crash_to_ask_about().is_none());
        assert_eq!(app.post.takes("Oops"), 0);
    }

    #[test]
    fn a_crash_waits_while_somebody_writes_about_a_problem() {
        let app = Installed::new();
        app.crash();
        let reports = app.start();
        reports.open_settings();
        reports.report_problem();
        reports.look_for_crash();
        reports.check_problem(" ".into());
        reports.check_problem("The corner is gone".into());
        assert!(matches!(page(&reports), Some(ReportsPage::CheckProblem { .. })));
        reports.close_page();
        assert_eq!(page(&reports), Some(ReportsPage::Problem { text: "The corner is gone".into() }));
        reports.check_problem("The corner is stuck".into());
        let Some(ReportsPage::CheckProblem { report }) = page(&reports) else { panic!("nothing to check") };
        assert!(report.contains("stuck") && !report.contains("gone"));
        reports.send_problem();
        assert!(matches!(page(&reports), Some(ReportsPage::Sent { .. })));
        until(|| app.post.takes("The corner is stuck") == 1);
        assert_eq!(app.post.takes("The corner is gone"), 0);
        reports.close_page();
        assert!(matches!(page(&reports), Some(ReportsPage::Crash { .. })));
    }

    #[test]
    fn asks_about_nothing_after_never() {
        let app = Installed::new();
        app.crash();
        let reports = app.start();
        reports.open_settings();
        reports.look_for_crash();
        reports.set_reporting(Reporting::Never);
        reports.close_page();
        assert_eq!(page(&reports), None);
        assert_eq!(app.start().state().reporting, Reporting::Never);
    }

    #[test]
    fn what_could_not_be_saved_is_said_and_can_be_tried_again() {
        let app = Installed::new();
        app.crash();
        let reports = app.start();
        reports.look_for_crash();
        reports.finish();
        app.fill_disk();
        reports.send_crash(String::new(), true);
        assert!(matches!(page(&reports), Some(ReportsPage::Crash { .. })));
        assert!(reports.state().not_saved);
        reports.dismiss_not_saved();
        reports.set_reporting(Reporting::Always);
        reports.finish();
        let state = reports.state();
        assert!(state.not_saved);
        assert_eq!(state.reporting, Reporting::Ask, "a yes that wasn't saved is none");
        assert_eq!(app.post.takes("Oops"), 0);
    }

    #[test]
    fn knows_when_words_are_too_long() {
        let reports = Installed::new().start();
        // There is room for 4000 bytes, and this letter has two.
        assert!(!reports.is_too_long("é".repeat(2000)));
        assert!(reports.is_too_long("é".repeat(2001)));
    }
}
