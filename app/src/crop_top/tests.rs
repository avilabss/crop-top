use std::sync::Weak;
use std::sync::mpsc::{Receiver, Sender, channel};

use crop_top_core::{Limits, encode_within};
use tempfile::TempDir;

use super::*;

struct OnDisk(PathBuf);

impl Chosen for OnDisk {
    fn name(&self) -> String {
        self.0.file_name().unwrap().to_string_lossy().into_owned()
    }

    fn path(&self) -> Option<String> {
        self.0.to_str().map(str::to_owned)
    }

    fn read(&self, _: u64) -> Option<Vec<u8>> {
        None
    }

    fn decode(&self, _: u64) -> Option<Arc<Pixels>> {
        None
    }
}

type Hook = Box<dyn Fn(&CropTop) -> bool + Send>;

#[derive(Default)]
struct Tell {
    news: Mutex<Option<Sender<()>>>,
    core: Mutex<Weak<CropTop>>,
    /// Something to do right in the middle of the worker's steps, until it says that it's done.
    hook: Mutex<Option<Hook>>,
}

impl Listener for Tell {
    fn changed(&self) {
        let core = self.core.lock().unwrap().upgrade();
        // Taken out, as what it does comes here again.
        let hook = self.hook.lock().unwrap().take();
        if let (Some(core), Some(hook)) = (core, hook)
            && !hook(&core)
        {
            *self.hook.lock().unwrap() = Some(hook);
        }
        let _ = self.news.lock().unwrap().as_ref().unwrap().send(());
    }
}

/// The app as a screen sees it, with a folder of pictures.
struct App {
    core: Arc<CropTop>,
    tell: Arc<Tell>,
    news: Receiver<()>,
    folder: TempDir,
}

const ENOUGH: u64 = 400_000_000;

impl App {
    fn new(memory: u64) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (tell, news) = channel();
        let tell = Arc::new(Tell { news: Mutex::new(Some(tell)), ..Tell::default() });
        let results = folder.path().join("results");
        let core = Arc::new(CropTop::new(results.to_str().unwrap().into(), memory, tell.clone()));
        *tell.core.lock().unwrap() = Arc::downgrade(&core);
        core.set_room(448.0, 348.0);
        Self { core, tell, news, folder }
    }

    /// A photo with detail in it, as a JPEG.
    fn photo(&self, name: &str, width: u32, height: u32) -> Arc<dyn Chosen> {
        let rgba = (0..width * height).flat_map(|i| {
            let (x, y) = (i % width, i / width);
            [(x * 255 / width) as u8, (y * 255 / height) as u8, (x * y % 97) as u8, 255]
        });
        let picture = Picture { width, height, rgba: rgba.collect() };
        self.file(name, &encode_within(&picture, Limits::default(), None).unwrap().bytes)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> Arc<dyn Chosen> {
        let path = self.folder.path().join(name);
        fs::write(&path, bytes).unwrap();
        Arc::new(OnDisk(path))
    }

    /// What the screen shows once the work is over.
    fn done(&self) -> State {
        self.when(|state| state.is_ready)
    }

    /// How many finished files wait.
    fn waiting(&self) -> usize {
        fs::read_dir(self.folder.path().join("results")).unwrap().count()
    }

    fn when(&self, is_there: impl Fn(&State) -> bool) -> State {
        loop {
            let state = self.core.state();
            if is_there(&state) {
                return state;
            }
            self.news.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("still {state:?}"));
        }
    }

    fn result(&self, state: &State) -> (Vec<u8>, Picture) {
        let to = self.folder.path().join("saved");
        self.core.save(state.results[0].id, to.to_str().unwrap().into()).unwrap();
        let bytes = fs::read(to).unwrap();
        let picture = crop_top_codecs::read(&bytes, u64::MAX).unwrap().picture;
        (bytes, picture)
    }
}

#[test]
fn a_size_asked_for_is_met_in_every_format() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 800, 600)]);
    app.core.type_text(Field::Width, "200".into());
    app.core.type_text(Field::Height, "230".into());
    // A BMP of this size has 138 KB, whatever is in it.
    app.core.type_text(Field::MaxSize, "140".into());
    for format in Format::ALL {
        app.core.choose_format(format);
        let state = app.done();
        assert_eq!(state.results.len(), 1);
        let result = &state.results[0];
        assert!(result.is_done, "{result:?}");
        assert_eq!(result.name, format!("me-200x230.{}", format.ending()));
        assert_eq!(result.meets.as_deref(), Some("✓ up to 140 KB"));
        let (bytes, picture) = app.result(&state);
        assert!(bytes.len() <= 140_000);
        assert_eq!((picture.width, picture.height), (200, 230));
    }
}

#[test]
fn a_minimum_is_met_in_every_format_too() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 80, 60)]);
    app.core.type_text(Field::MinSize, "60".into());
    for format in Format::ALL {
        app.core.choose_format(format);
        let state = app.done();
        assert!(state.results[0].is_done, "{format:?} {:?}", state.results[0]);
        let (bytes, picture) = app.result(&state);
        assert!(bytes.len() >= 60 * 1024, "{format:?}");
        assert_eq!((picture.width, picture.height), (80, 60), "{format:?}");
    }
}

#[test]
fn a_png_gets_fewer_colours_before_it_is_impossible() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 800, 600)]);
    app.core.choose_format(Format::Png);
    app.core.type_text(Field::Width, "200".into());
    app.core.type_text(Field::MaxSize, "40".into());
    let state = app.done();
    assert!(state.results[0].is_done && state.results[0].warnings[0].contains("fewer"), "{:?}", state.results[0]);
    assert!(app.result(&state).0.len() <= 40_000);
}

#[test]
fn a_format_that_needs_too_much_memory_is_refused_and_others_are_not() {
    let app = App::new(400 * 300 * 4);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    app.core.choose_format(Format::Avif);
    let warning = app.done().results[0].warnings[0].clone();
    assert!(warning.starts_with("Writing 400 × 300 pixels as AVIF takes more memory"), "{warning}");
    app.core.choose_format(Format::WebP);
    assert!(app.done().results[0].is_done);
    app.core.choose_format(Format::Avif);
    app.core.type_text(Field::Width, "200".into());
    assert!(app.done().results[0].is_done);
}

#[test]
fn an_icon_is_never_too_large() {
    let app = App::new(ENOUGH);
    app.core.choose_format(Format::Ico);
    app.core.choose(vec![app.photo("me.jpg", 800, 600)]);
    assert_eq!(app.done().results[0].name, "me-256x192.ico");
    app.core.type_text(Field::Width, "257".into());
    let state = app.done();
    assert!(state.results[0].warnings[0].starts_with("ICO has at most 256"), "{:?}", state.results[0]);
}

#[test]
fn only_a_file_size_takes_as_many_pixels_as_fit_and_shows_them() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 1600, 1200)]);
    app.core.type_text(Field::MaxSize, "20".into());
    let state = app.done();
    let (bytes, picture) = app.result(&state);
    assert!(bytes.len() <= 20_000);
    assert!(picture.width < 1600);
    assert_eq!(state.settings.width.hint, picture.width.to_string());
}

#[test]
fn an_impossible_size_says_how_far_it_gets() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 800, 600)]);
    app.core.type_text(Field::Width, "800".into());
    app.core.type_text(Field::MaxSize, "1".into());
    let state = app.done();
    assert!(!state.results[0].is_done);
    assert!(state.results[0].warnings[0].starts_with("It can't get below "), "{:?}", state.results[0]);
}

#[test]
fn shows_the_picture_and_what_the_empty_fields_come_to() {
    let app = App::new(ENOUGH);
    assert_eq!(app.core.state().stage, Stage::Empty);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    let state = app.done();
    assert_eq!(state.stage, Stage::One);
    assert_eq!((state.settings.width.hint.as_str(), state.settings.height.hint.as_str()), ("400", "300"));
    let preview = app.core.preview().unwrap();
    assert_eq!((preview.width(), preview.height()), (400, 300));
    // Of a crop drawn by hand, while the hand still moves.
    app.core.press(1, 24.0, 24.0, 8.0);
    app.core.drag(1, 124.0, 74.0);
    assert_eq!(app.core.state().settings.width.hint, "300");
    assert!(app.core.state().outdated);
}

/// The crop's pixels are rounded and stay the same, but the height that follows from the width doesn't.
#[test]
fn a_hair_drawn_off_a_small_picture_counts() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 100, 100)]);
    app.core.type_text(Field::Width, "1000".into());
    assert_eq!(app.done().results[0].name, "me-1000x1000.jpg");
    let crop = app.core.frame().crop;
    let right = crop.x + crop.width;
    app.core.press(1, right, 174.0, 8.0);
    app.core.drag(1, right - 1.0, 174.0);
    app.core.release(1);
    let state = app.done();
    assert_eq!((app.core.frame().width, app.core.frame().height), (100, 100));
    assert_eq!(state.results[0].name, "me-1000x1003.jpg");
    assert_eq!(state.settings.height.hint, "1003");
}

#[test]
fn opening_waits_for_memory_and_refuses_what_is_no_photo() {
    let app = App::new(400 * 300 * 4);
    let used = app.core.shared.budget.take(400 * 300 * 4 * 3);
    app.core.choose(vec![app.photo("me.jpg", 200, 150)]);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(app.core.state().stage, Stage::Opening);
    drop(used);
    assert!(app.done().results[0].is_done);
    app.core.choose(vec![app.file("film.mov", &vec![0; 400 * 300 * 4 + 1])]);
    let warning = app.done().results[0].warnings[0].clone();
    assert!(warning.starts_with("film.mov has more pixels"), "{warning}");
}

#[test]
fn a_turn_turns_the_preview_and_the_result() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    let before = app.done().preview;
    app.core.turn();
    let state = app.done();
    assert_ne!(state.preview, before);
    assert_eq!(app.core.preview().unwrap().height(), 400);
    let (_, picture) = app.result(&state);
    assert_eq!((picture.width, picture.height), (300, 400));
    // Red grows to the right and green downwards; a quarter clockwise puts the top left at the top right.
    let at = |x: usize, y: usize| &picture.rgba[(y * 300 + x) * 4..][..2];
    assert!(at(295, 5).iter().all(|c| *c < 20), "{:?}", at(295, 5));
    assert!(at(295, 395)[0] > 230 && at(5, 5)[1] > 230);
}

#[test]
fn goes_on_where_it_was_after_the_system_ended_it() {
    let before = App::new(ENOUGH);
    before.core.set_calm(true); // to compare where the frame belongs, and not where it is on the way there
    before.core.choose(vec![before.photo("me.jpg", 400, 300)]);
    before.core.choose_format(Format::Png);
    before.core.type_text(Field::MaxSize, "no number".into());
    before.done();
    before.core.press(1, 24.0, 24.0, 8.0);
    before.core.drag(1, 124.0, 74.0);
    before.core.release(1);
    before.core.turn();
    let (state, frame, kept) = (before.done(), before.core.frame(), before.core.keep());
    assert_eq!((frame.width, frame.height), (250, 300));

    let after = App::new(ENOUGH);
    after.core.choose_again(vec![after.photo("me.jpg", 400, 300)], kept.clone());
    // Ended again before the photo is open, nothing of it may be lost.
    assert_eq!(after.core.keep(), kept);
    after.when(|state| state.stage == Stage::One);
    assert_eq!(after.done().settings, state.settings);
    assert_eq!(after.core.frame(), frame);
    let preview = after.core.preview().unwrap();
    assert_eq!((preview.width(), preview.height()), (300, 400));
    after.core.type_text(Field::MaxSize, String::new());
    let (_, picture) = after.result(&after.done());
    assert_eq!((picture.width, picture.height), (250, 300));
}

#[test]
fn what_no_longer_fits_what_was_kept_is_left_out() {
    let before = App::new(ENOUGH);
    before.core.choose(vec![before.photo("me.jpg", 400, 300)]);
    before.done();
    before.core.zoom_to(2.0);
    before.core.choose_format(Format::Png);
    let kept = before.core.keep();

    let app = App::new(ENOUGH);
    let whole = |name: &str, width, height, kept: &str| {
        app.core.choose_again(vec![app.photo(name, width, height)], kept.into());
        app.when(|state| state.stage == Stage::One);
        let frame = app.core.frame();
        (frame.width, frame.height) == (width, height)
    };
    assert!(whole("changed.jpg", 300, 200, &kept), "another picture lies under that name by now");
    assert_eq!(app.core.state().settings.format, Format::Png);
    assert!(whole("me.jpg", 400, 300, "nothing"), "nothing that can be read was kept");

    app.core.choose_again(vec![app.file("gone.jpg", b"nothing")], kept.clone());
    let state = app.done();
    assert_eq!((state.stage, state.results[0].is_done), (Stage::Empty, false));
    assert!(whole("next.jpg", 400, 300, "nothing"), "the crop was for another picture");

    // Another shape was chosen before the photo was open.
    app.core.choose_again(vec![app.photo("me.jpg", 400, 300)], kept.clone());
    app.core.choose_shape(Some(Shape { across: 1, down: 1 }));
    app.when(|state| state.stage == Stage::One);
    app.done();
    assert_eq!(app.core.frame().width, app.core.frame().height);

    app.core.choose_again(Vec::new(), kept);
    assert_eq!(app.core.state().settings.shape, None, "the settings come back without a picture too");
}

#[test]
fn a_change_replaces_the_result_and_its_file() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    let first = app.done().results[0].id;
    app.core.choose_shape(Some(Shape { across: 1, down: 1 }));
    let second = app.done().results[0].clone();
    assert_eq!(second.name, "me-300x300.jpg");
    assert!(app.core.save(first, "/dev/null".into()).is_err());
    assert_eq!(app.waiting(), 1);
}

#[test]
fn what_another_app_was_given_stays() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    let file = app.core.hand_out(app.done().results[0].id).unwrap();
    app.core.choose_format(Format::Png);
    app.done();
    assert!(Path::new(&file).exists());

    // Not even the next run of the app puts another picture there.
    let App { core, tell, folder, .. } = app;
    drop(core);
    let next = CropTop::new(folder.path().join("results").to_str().unwrap().into(), ENOUGH, tell);
    let left = || fs::read_dir(folder.path().join("results")).unwrap().count();
    assert!(Path::new(&file).exists() && left() == 1, "the one that nobody was given is gone");
    drop(next);
    let mark = Path::new(&file).parent().unwrap().join(HANDED_OUT);
    let yesterday = SystemTime::now() - HANDED_OUT_FOR - Duration::from_secs(1);
    fs::File::options().write(true).open(mark).unwrap().set_modified(yesterday).unwrap();
    tidy(&folder.path().join("results"));
    assert_eq!(left(), 0);
}

#[test]
fn only_saves_what_the_screen_showed() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("a.jpg", 400, 300), app.photo("b.jpg", 90, 200)]);
    let ids = |state: State| state.results.iter().map(|result| result.id).collect::<Vec<_>>();
    let shown = ids(app.done());
    let to = tempfile::tempdir().unwrap();
    let save_all = |ids| app.core.save_all(ids, to.path().to_str().unwrap().into());

    // Fewer than there are, or none.
    assert!(matches!(save_all(shown[..1].to_vec()), Err(NotSaved::Outdated)));
    assert!(matches!(save_all(Vec::new()), Err(NotSaved::Outdated)));

    // Asked for, but not made yet.
    app.core.choose_format(Format::Png);
    assert!(matches!(save_all(shown.clone()), Err(NotSaved::Outdated)));
    assert!(app.core.hand_out(shown[0]).is_none());

    // While somebody looks for a folder, another program hands over other pictures.
    app.core.choose(vec![app.photo("c.jpg", 400, 300), app.photo("d.jpg", 90, 200)]);
    let others = ids(app.done());
    assert!(matches!(save_all(shown), Err(NotSaved::Outdated)));
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 0);
    save_all(others).unwrap();
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 2);
}

/// One finished picture may be saved while others are still being made, but not all.
#[test]
fn all_can_be_saved_once_all_are_there() {
    let app = App::new(ENOUGH);
    let (to, early) = (tempfile::tempdir().unwrap(), Arc::new(Mutex::new(Vec::new())));
    let was_asked_for = Arc::new(AtomicBool::new(false));
    let (folder, tried, asked) = (to.path().to_owned(), early.clone(), was_asked_for.clone());
    *app.tell.hook.lock().unwrap() = Some(Box::new(move |core| {
        let Some(first) = core.state().results.first().map(|result| result.id) else { return false };
        let all = core.save_all(vec![first], folder.to_str().unwrap().into());
        let one = core.save(first, folder.join("one.jpg").to_str().unwrap().into());
        let beside = [(); 2].map(|()| core.save_beside(first, folder.to_str().unwrap().into()).is_ok());
        *tried.lock().unwrap() = vec![all.is_ok(), one.is_ok(), beside == [true; 2], !asked.load(Ordering::Relaxed)];
        true
    }));
    let second = Arc::new(Watched(app.photo("b.jpg", 90, 200), was_asked_for.clone()));
    app.core.choose(vec![app.photo("a.jpg", 400, 300), second]);
    app.when(|state| state.is_ready && state.results.len() == 2);
    assert_eq!(*early.lock().unwrap(), [false, true, true, true]);
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 3, "neither took the other's place");
}

/// Chooses right when the worker has opened a picture and is about to read what is asked for.
#[test]
fn a_choice_in_the_middle_of_the_work_is_not_lost() {
    for next in [1, 2] {
        let app = App::new(ENOUGH);
        let mut others = vec![app.photo("b.jpg", 640, 480), app.photo("c.jpg", 90, 200)];
        others.truncate(next);
        *app.tell.hook.lock().unwrap() = Some(Box::new(move |core| {
            let is_open = core.state().stage == Stage::One;
            if is_open {
                core.choose(others.clone());
            }
            is_open
        }));
        app.core.choose(vec![app.photo("a.jpg", 400, 300)]);
        let state =
            app.when(|state| state.is_ready && state.results.len() == next && app.tell.hook.lock().unwrap().is_none());
        assert_eq!(state.results[0].name, "b-640x480.jpg");
        assert_eq!(app.waiting(), next);
    }
}

#[test]
fn a_choice_while_several_are_worked_on_ends_them() {
    let app = App::new(ENOUGH);
    let next = app.photo("next.jpg", 640, 480);
    *app.tell.hook.lock().unwrap() = Some(Box::new(move |core| {
        let has_first = !core.state().results.is_empty();
        if has_first {
            core.choose(vec![next.clone()]);
        }
        has_first
    }));
    let was_asked_for = Arc::new(AtomicBool::new(false));
    let second = Arc::new(Watched(app.photo("b.jpg", 90, 200), was_asked_for.clone()));
    app.core.choose(vec![app.photo("a.jpg", 400, 300), second, app.photo("c.jpg", 90, 200)]);
    let state = app.when(|state| state.is_ready && state.stage == Stage::One);
    assert_eq!(state.results.iter().map(|result| result.name.as_str()).collect::<Vec<_>>(), ["next-640x480.jpg"]);
    assert!(!was_asked_for.load(Ordering::Relaxed), "nobody waited for it any more");
    assert_eq!(app.waiting(), 1);
}

/// A picture that tells whether anybody asked for it.
struct Watched(Arc<dyn Chosen>, Arc<AtomicBool>);

impl Chosen for Watched {
    fn name(&self) -> String {
        self.0.name()
    }

    fn path(&self) -> Option<String> {
        self.1.store(true, Ordering::Relaxed);
        self.0.path()
    }

    fn read(&self, _: u64) -> Option<Vec<u8>> {
        None
    }

    fn decode(&self, _: u64) -> Option<Arc<Pixels>> {
        None
    }
}

/// Another program puts another picture in its place, which is opened right in the middle of a turn.
#[test]
fn a_turn_turns_the_frame_and_the_preview_of_the_same_picture() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    let before = app.done().preview;
    app.core.rest();
    app.photo("me.jpg", 200, 100);
    *app.tell.hook.lock().unwrap() = Some(Box::new(move |core| {
        let start = Instant::now();
        while core.state().preview == before && start.elapsed() < Duration::from_secs(60) {
            thread::sleep(Duration::from_millis(5));
        }
        true
    }));
    app.core.turn();
    let state = app.done();
    let (preview, frame) = (app.core.preview().unwrap(), app.core.frame());
    assert_eq!((preview.width(), preview.height()), (frame.width, frame.height));
    assert_eq!(state.results[0].name, format!("me-{}x{}.jpg", frame.width, frame.height));
}

/// A name that takes a while, and asks for the state meanwhile, as an app may on its way to another thread.
struct Slow(Arc<Mutex<Weak<CropTop>>>);

impl Chosen for Slow {
    fn name(&self) -> String {
        let core = self.0.lock().unwrap().upgrade().unwrap();
        core.state();
        "slow.jpg".into()
    }

    fn path(&self) -> Option<String> {
        None
    }

    fn read(&self, _: u64) -> Option<Vec<u8>> {
        None
    }

    fn decode(&self, _: u64) -> Option<Arc<Pixels>> {
        None
    }
}

#[test]
fn asks_a_picture_for_nothing_that_the_screen_waits_for() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![Arc::new(Slow(Arc::new(Mutex::new(Arc::downgrade(&app.core)))))]);
    assert_eq!(app.done().results[0].name, "slow.jpg");
}

#[test]
fn says_that_it_works_only_when_it_takes_long() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    app.done();
    app.core.choose_format(Format::Png);
    assert!(!app.core.state().is_ready);
    loop {
        let state = app.core.state();
        assert_eq!(state.working, "");
        if state.is_ready {
            break;
        }
        app.news.recv_timeout(Duration::from_secs(60)).unwrap();
    }
    let photo = app.photo("large.jpg", 5000, 4000);
    app.core.choose(vec![photo]);
    app.core.choose_format(Format::Avif);
    assert_eq!(app.when(|state| !state.working.is_empty()).working, app.core.words().working);
    app.core.choose_format(Format::Png);
    assert!(!app.core.state().working.is_empty(), "once said, it stays");
    assert_eq!(app.done().working, "");
}

#[test]
fn a_wrong_number_leaves_no_result_and_a_right_one_brings_it_back() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    app.done();
    app.core.type_text(Field::Width, "2x".into());
    let state = app.done();
    assert_eq!(state.results, []);
    assert!(state.settings.width.problem.is_some());
    app.core.type_text(Field::Width, "2".into());
    assert_eq!(app.done().results[0].name, "me-2x2.jpg");
}

#[test]
fn several_pictures_are_cut_evenly_and_saved_together() {
    let app = App::new(ENOUGH);
    app.core.choose_shape(Some(Shape { across: 1, down: 1 }));
    app.core.choose(vec![app.photo("a.jpg", 400, 300), app.file("b.jpg", b"nothing"), app.photo("c.jpg", 90, 200)]);
    let state = app.done();
    assert_eq!(state.stage, Stage::Many);
    let names: Vec<_> = state.results.iter().map(|result| (result.name.as_str(), result.is_done)).collect();
    assert_eq!(names, [("a-300x300.jpg", true), ("b.jpg", false), ("c-90x90.jpg", true)]);
    let to = tempfile::tempdir().unwrap();
    let done = state.results.iter().filter(|result| result.is_done).map(|result| result.id).collect();
    app.core.save_all(done, to.path().to_str().unwrap().into()).unwrap();
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 2);
}

#[test]
fn never_saves_over_a_chosen_picture() {
    let app = App::new(ENOUGH);
    let photo = app.photo("me.jpg", 400, 300);
    let path = photo.path().unwrap();
    let before = fs::read(&path).unwrap();
    app.core.choose(vec![photo]);
    let refused = app.core.save(app.done().results[0].id, path.clone());
    assert!(matches!(refused, Err(NotSaved::IsTheOriginal)));
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn says_what_it_cannot_open() {
    let app = App::new(400 * 300 * 4);
    app.core.choose(vec![app.photo("large.jpg", 401, 300)]);
    let state = app.done();
    assert_eq!(state.stage, Stage::Empty);
    assert_eq!(state.results[0].warnings, ["large.jpg has more pixels than this device has memory for."]);
    app.core.choose(vec![app.file("phone.heic", b"\0\0\0\x18ftypheic\0\0\0\0mif1heic")]);
    let state = app.when(|state| state.results.first().is_some_and(|result| result.name == "phone.heic"));
    assert_eq!(state.results[0].warnings, ["phone.heic is a HEIC photo, which this device can't open yet."]);
}

/// A picture that only the system can open.
struct FromSystem;

impl Chosen for FromSystem {
    fn name(&self) -> String {
        "phone.heic".into()
    }

    fn path(&self) -> Option<String> {
        None
    }

    fn read(&self, most: u64) -> Option<Vec<u8>> {
        assert_eq!(most, ENOUGH, "it knows when to stop");
        Some(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec())
    }

    fn decode(&self, _: u64) -> Option<Arc<Pixels>> {
        let pixels = Pixels::new(4, 2);
        // SAFETY: eight pixels of four bytes, which nobody else has yet.
        unsafe { std::slice::from_raw_parts_mut(pixels.address() as *mut u8, 32) }.fill(255);
        Some(Arc::new(pixels))
    }
}

#[test]
fn takes_pixels_from_the_systems_decoder() {
    let app = App::new(ENOUGH);
    app.core.choose_format(Format::Png);
    app.core.choose(vec![Arc::new(FromSystem)]);
    let state = app.done();
    assert_eq!(state.results[0].name, "phone-4x2.png");
    assert!(app.result(&state).1.rgba.iter().all(|byte| *byte == 255));
}

#[test]
fn a_link_fills_in_the_settings_and_a_change_ends_its_note() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    assert!(!app.core.open_link("https://example.com/".into()));
    assert!(app.core.open_link("https://example.com/#width=100&height=100&colour=red".into()));
    let state = app.done();
    assert_eq!(state.results[0].name, "me-100x100.jpg");
    assert!(state.partly.is_some());
    app.core.type_text(Field::Width, "90".into());
    assert!(app.core.state().partly.is_none());
}

#[test]
fn works_again_after_a_rest() {
    let app = App::new(ENOUGH);
    app.core.choose(vec![app.photo("me.jpg", 400, 300)]);
    app.done();
    app.core.press(1, 24.0, 24.0, 8.0);
    app.core.drag(1, 124.0, 74.0);
    app.core.release(1);
    let before = app.done();
    app.core.rest();
    app.core.choose_format(Format::Png);
    let state = app.done();
    assert_eq!(state.results[0].name, "me-300x250.png");
    assert_eq!(state.preview, before.preview, "the same picture isn't shown anew");

    // Another program wrote a smaller one under that name while nobody looked.
    app.core.rest();
    app.photo("me.jpg", 200, 100);
    app.core.choose_format(Format::Jpeg);
    let state = app.done();
    assert_eq!(state.results[0].name, "me-200x100.jpg");
    assert_eq!(app.core.preview().unwrap().width(), 200);
}

/// Whatever comes while a photo opens or is worked on, the last word counts.
#[test]
fn many_changes_at_once_end_with_the_last() {
    let app = App::new(ENOUGH);
    let photos = [app.photo("a.jpg", 1200, 900), app.photo("b.jpg", 640, 480)];
    for round in 0..30 {
        app.core.choose(if round % 5 == 4 { photos.to_vec() } else { vec![photos[round % 2].clone()] });
        thread::sleep(Duration::from_millis(round as u64 * 7 % 60));
        app.core.type_text(Field::Width, (100 + round).to_string());
        app.core.turn();
    }
    app.core.choose(vec![photos[0].clone()]);
    app.core.type_text(Field::Width, "77".into());
    let state = app.done();
    let names: Vec<_> = state.results.iter().map(|result| result.name.as_str()).collect();
    assert_eq!(names, ["a-77x58.jpg"]);
    assert_eq!(app.waiting(), 1);
}
