use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, mem};

use crop_top_core::{Hidden, Picture, Placement, TooSmall};
use serde::{Deserialize, Serialize};

use crate::budget::Budget;
use crate::frame::{Frame, FrameView, KeptFrame};
use crate::guard::guarded;
use crate::make::{Made, Order, Stopped, make, middle};
use crate::marks::{Around, Marks, MarksView};
use crate::pictures::{CantOpen, Chosen, Pixels, READING, Source, smaller};
use crate::save::{self, NotSaved, Originals, Print};
use crate::settings::{Asked, Field, FileUnit, Format, Settings, Shape, Unit};
use crate::words::{self, Words, fill};

/// Hears that there is something new to show.
#[cfg_attr(feature = "uniffi", uniffi::export(with_foreign))]
pub trait Listener: Send + Sync {
    /// Ask for [`CropTop::state`] again, soon but not right here: this comes from any thread, also in the middle of a call
    /// from the screen.
    fn changed(&self);
}

/// What the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Stage {
    /// Where pictures can be chosen.
    #[default]
    Empty,
    /// One picture is on its way.
    Opening,
    /// One picture in its frame.
    One,
    /// The results of several, which are cut evenly.
    Many,
}

/// All a screen shows, but for the frame, which changes more often.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct State {
    pub stage: Stage,
    /// Goes up when [`CropTop::preview`] has another picture.
    pub preview: u32,
    pub settings: SettingsState,
    /// What is being done, in words. Empty when nothing is, or not for long yet.
    pub working: String,
    /// The results no longer belong to what's asked for, so they can't be saved until new ones are there.
    pub outdated: bool,
    /// All that was asked for is done, so all results can be saved together.
    pub is_ready: bool,
    pub results: Vec<Outcome>,
    /// About the link that was opened last, if part of it couldn't be used.
    pub partly: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SettingsState {
    pub unit: Unit,
    pub file_unit: FileUnit,
    pub format: Format,
    /// Nothing for the picture's own shape, or one drawn by hand.
    pub shape: Option<Shape>,
    /// Width and height together already say the shape, so none of the buttons for it is pressed.
    pub sides_say_the_shape: bool,
    pub width: FieldState,
    pub height: FieldState,
    pub dpi: FieldState,
    pub min: FieldState,
    pub max: FieldState,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FieldState {
    pub text: String,
    /// For the empty field: what it will be, or that anything goes.
    pub hint: String,
    /// What's wrong with it, in words.
    pub problem: Option<String>,
}

/// What became of one picture.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Outcome {
    pub id: u32,
    /// Of the finished file, or of the picture that couldn't be used.
    pub name: String,
    /// There is a file, to be shown, saved and shared.
    pub is_done: bool,
    /// Its size and format, in two lines.
    pub facts: String,
    /// That it is within the limits asked for.
    pub meets: Option<String>,
    /// What people should know before they use it, or why there is no file.
    pub warnings: Vec<String>,
    /// What it's good to know.
    pub notes: Vec<String>,
}

/// One window's pictures, settings and results, and the thread that works on them. Only one large photo is in memory at a
/// time.
///
/// No call from a screen waits for the work, but for those that say so.
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct CropTop {
    shared: Arc<Shared>,
    /// The one that works on them, and the one that says so when it takes long.
    threads: Vec<JoinHandle<()>>,
}

struct Shared {
    now: Mutex<Now>,
    /// There's something to do for the worker.
    wake: Condvar,
    /// There's something that could take long.
    begun: Condvar,
    /// Goes up with every change, so that work for an older one is recognised.
    turn: AtomicU64,
    listener: Arc<dyn Listener>,
    /// Finished files wait here to be saved, each in a folder of its own.
    folder: PathBuf,
    /// In the names of those folders, so that none is ever used twice: another app may still have leave to read the file that
    /// was there.
    started: u128,
    ids: AtomicU32,
    originals: Mutex<Originals>,
    /// How many bytes the largest photo may take.
    memory: u64,
    /// What the work and looking at its results share.
    budget: Budget,
    words: Words,
}

#[derive(Default)]
struct Now {
    settings: Settings,
    pictures: Vec<Arc<dyn Chosen>>,
    /// Goes up with every choice of pictures. A change while a photo opens must not lose the photo.
    choice: u64,
    stage: Stage,
    /// The size of the place for the frame, on the screen.
    room: (f64, f64),
    calm: bool,
    /// Of the start screen.
    marks: Marks,
    frame: Option<Frame>,
    /// For the frame of the picture that is on its way.
    kept: Option<KeptFrame>,
    /// The shape the frame has, as asked for.
    shape: Option<f64>,
    preview: Option<Arc<Picture>>,
    previews: u32,
    /// When the work on what's asked for begins.
    due: Option<Instant>,
    /// Empty when nothing is being done.
    working: String,
    /// When the screen hears of it. Nothing once it has.
    told: Option<Instant>,
    outdated: bool,
    results: Vec<Finished>,
    /// The file of the opened picture, to notice when another one took its place.
    print: Option<Print>,
    /// What was replaced. It's let go of after the lock: that deletes files, and calls into Swift, Kotlin or C#.
    gone: Gone,
    partly: bool,
    /// Of the last result, whose size only the work can tell.
    made: Option<(u32, u32)>,
    /// The opened photo should give back its memory.
    rest: bool,
    ends: bool,
}

type Gone = (Vec<Arc<dyn Chosen>>, Vec<Finished>);

/// What [`CropTop::keep`] writes down.
#[derive(Serialize, Deserialize)]
struct Kept {
    settings: Settings,
    frame: Option<KeptFrame>,
}

struct Finished {
    outcome: Outcome,
    file: Option<Arc<Waiting>>,
}

/// A finished file. It's deleted once it was replaced and nobody copies it any more.
struct Waiting {
    path: PathBuf,
    pixels: u64,
    is_handed_out: AtomicBool,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if !self.is_handed_out.load(Ordering::Relaxed)
            && let Some(folder) = self.path.parent()
        {
            // What can't be deleted now is at the next start.
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// Beside the folder of a file that was handed to another app, which may read it whenever it likes.
const HANDED_OUT: &str = "handed-out";

/// How long such a file stays at least; the first start after that deletes it. Nobody says when they're done with it, but a mail
/// that somebody writes it into is mostly sent on the same day.
const HANDED_OUT_FOR: Duration = Duration::from_hours(24);

/// Deletes what earlier runs of the app left.
fn tidy(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let since = fs::metadata(path.join(HANDED_OUT)).and_then(|about| about.modified()).ok();
        // A clock that was set back makes no age, and ends it too.
        if !since.is_some_and(|since| since.elapsed().is_ok_and(|age| age < HANDED_OUT_FOR)) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

/// After a change, before the work begins: long enough to skip most steps of a movement, short enough not to be noticed.
const PAUSE: Duration = Duration::from_millis(200);

/// Shorter work isn't worth a word, which would only flicker.
const LONG: Duration = Duration::from_millis(500);

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        // A panic elsewhere ends the app or one picture, and leaves nothing half done in here.
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes something, without telling the screen.
    fn with<T>(&self, change: impl FnOnce(&mut Now) -> T) -> T {
        let mut now = self.now();
        let done = change(&mut now);
        let gone = mem::take(&mut now.gone);
        drop(now);
        drop(gone);
        done
    }

    fn next_id(&self) -> u32 {
        self.ids.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Changes something and tells the screen.
    fn change<T>(&self, change: impl FnOnce(&mut Now) -> T) -> T {
        let done = self.with(change);
        self.wake.notify_one();
        self.listener.changed();
        done
    }

    /// What's on the screen no longer belongs to what's asked for. The work begins after `pause`.
    fn outdate(&self, now: &mut Now, pause: Duration) {
        self.turn.fetch_add(1, Ordering::Relaxed);
        now.made = None;
        // Opening a photo ends with a run of its own, by the settings of that moment.
        if now.pictures.is_empty() || (now.pictures.len() == 1 && now.frame.is_none()) {
            return;
        }
        now.due = None;
        if now.settings.asked().is_none() {
            now.finish(Vec::new());
            return;
        }
        now.outdated = true;
        self.begin(now, pause);
    }

    /// The work itself begins after `pause`.
    fn begin(&self, now: &mut Now, pause: Duration) {
        let due = Instant::now() + pause;
        now.due = Some(due);
        // Once said, it stays until the work is over.
        if !now.is_busy() || now.told.is_some() {
            now.told = Some(due + LONG);
            self.begun.notify_one();
        }
        now.working = self.words.working.clone();
    }

    /// Tells the screen about work that takes long. Lives on its own thread, as the worker is busy.
    fn tell_of_long_work(&self) {
        let mut now = self.now();
        while !now.ends {
            now = match now.told.map(|at| at.saturating_duration_since(Instant::now())) {
                Some(Duration::ZERO) => {
                    now.told = None;
                    drop(now);
                    self.listener.changed();
                    self.now()
                }
                Some(left) => self.begun.wait_timeout(now, left).unwrap_or_else(PoisonError::into_inner).0,
                None => self.begun.wait(now).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn take(&self, now: &mut Now, pictures: Vec<Arc<dyn Chosen>>, kept: Option<KeptFrame>) {
        now.stage = if pictures.len() == 1 { Stage::Opening } else { Stage::Many };
        let before = mem::replace(&mut now.pictures, pictures);
        now.gone.0.extend(before);
        now.print = None;
        now.choice += 1;
        now.frame = None;
        now.kept = kept;
        now.preview = None;
        self.outdate(now, Duration::ZERO);
        now.show(Vec::new());
        self.begin(now, Duration::ZERO);
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) {
        self.change(|now| {
            let before = now.settings.clone();
            change(&mut now.settings);
            if now.settings == before {
                return;
            }
            now.partly = false;
            now.fit_frame();
            self.outdate(now, PAUSE);
        });
    }

    fn move_frame(&self, change: impl FnOnce(&mut Frame)) -> FrameView {
        self.move_frame_and(change, |_| ())
    }

    /// `then` belongs to the same moment, so that nobody sees or replaces one without the other.
    fn move_frame_and(&self, change: impl FnOnce(&mut Frame), then: impl FnOnce(&mut Now)) -> FrameView {
        // The order too: a crop drawn by hand can keep its pixels, which are rounded, and still come to another height.
        let look = |now: &Now| {
            let (crop, turns) = now.frame.as_ref().map(|frame| (frame.crop(), frame.turns()))?;
            let order = now.settings.asked().and_then(|asked| now.order(&asked));
            let sides = (crop.width, crop.height, order.as_ref().map(|order| (order.width, order.height)));
            Some(((crop, turns, order), sides))
        };
        let (shown, is_new, is_news) = self.with(|now| {
            let before = look(now);
            let Some(frame) = &mut now.frame else { return (FrameView::default(), false, false) };
            change(frame);
            let shown = frame.shown();
            let after = look(now);
            if after == before {
                return (shown, false, false);
            }
            // Once for a whole movement, except where the fields show what it comes to.
            let is_news = !now.outdated || before.map(|before| before.1) != after.map(|after| after.1);
            self.outdate(now, PAUSE);
            let preview = now.previews;
            then(now);
            (shown, true, is_news || now.previews != preview)
        });
        if is_new {
            self.wake.notify_one();
        }
        if is_news {
            self.listener.changed();
        }
        shown
    }
}

/// By quarters, clockwise.
fn turned(picture: &Picture, turns: u8) -> Picture {
    smaller(picture, Placement { turns, mirrored: false }, u32::MAX)
}

impl Now {
    /// Puts the frame back to the middle when another shape is asked for, and only then.
    fn fit_frame(&mut self) {
        let shape = self.settings.ratio();
        if self.shape != shape {
            self.shape = shape;
            self.kept = None;
            if let Some(frame) = &mut self.frame {
                frame.set_shape(shape);
            }
        }
    }

    fn show(&mut self, results: Vec<Finished>) {
        let before = mem::replace(&mut self.results, results);
        self.gone.1.extend(before);
        self.outdated = false;
    }

    fn finish(&mut self, results: Vec<Finished>) {
        self.show(results);
        self.end_work();
    }

    fn is_busy(&self) -> bool {
        !self.working.is_empty()
    }

    fn end_work(&mut self) {
        self.working.clear();
        self.told = None;
    }

    /// The order for the picture in the frame.
    fn order(&self, asked: &Asked) -> Option<Order> {
        let frame = self.frame.as_ref()?;
        Some(Order::new(asked, frame.crop(), frame.turns(), frame.drawn(), frame.source()))
    }

    fn state(&self, words: &Words) -> State {
        let settings = &self.settings;
        let order = settings.asked().and_then(|asked| self.order(&asked));
        // With only a file size, how many pixels fit shows when it's done.
        let known = order.filter(|order| !order.may_shrink || order.limits == Default::default());
        let sides = self.made.or(known.map(|order| (order.width, order.height)));
        let side = |side: Option<u32>| side.map_or(words.auto.clone(), |side| settings.length(side));
        let field = |field, hint: String| FieldState {
            text: settings.text(field).to_owned(),
            hint,
            problem: settings.problem(field, words),
        };
        State {
            stage: self.stage,
            preview: self.previews,
            settings: SettingsState {
                unit: settings.unit,
                file_unit: settings.file_unit,
                format: settings.format,
                shape: settings.shape,
                sides_say_the_shape: settings.sides_say_the_shape(),
                width: field(Field::Width, side(sides.map(|sides| sides.0))),
                height: field(Field::Height, side(sides.map(|sides| sides.1))),
                dpi: field(Field::Dpi, settings.dpi().to_string()),
                min: field(Field::MinSize, words.any.clone()),
                max: field(Field::MaxSize, words.any.clone()),
            },
            working: if self.told.is_some() { String::new() } else { self.working.clone() },
            outdated: self.outdated,
            is_ready: !self.is_busy() && !self.outdated,
            results: self.results.iter().map(|result| result.outcome.clone()).collect(),
            partly: self.partly.then(|| words.link_partly.clone()),
        }
    }
}

#[cfg_attr(feature = "uniffi", uniffi::export)]
impl CropTop {
    /// `folder` is for finished files that wait to be saved, and is emptied first, but for those that were handed to another app
    /// within the last day. No other window may use it.
    /// `memory` is how many bytes the largest photo may take: a third of what the app may use altogether, as writing the result
    /// takes the rest.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(folder: String, memory: u64, listener: Arc<dyn Listener>) -> Self {
        let folder = PathBuf::from(folder);
        tidy(&folder);
        let shared = Arc::new(Shared {
            now: Mutex::default(),
            wake: Condvar::new(),
            begun: Condvar::new(),
            turn: AtomicU64::new(0),
            listener,
            folder,
            started: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos(),
            ids: AtomicU32::new(0),
            originals: Mutex::default(),
            memory,
            budget: Budget::new(memory * 3),
            words: Words::english(),
        });
        let start = |name: &str, run: fn(&Shared)| {
            let shared = shared.clone();
            let thread = thread::Builder::new().name(name.into()).spawn(move || run(&shared));
            thread.expect("the system lets an app have more threads")
        };
        let threads = vec![
            start("pictures", |shared| Worker { shared, held: None }.run()),
            start("long work", Shared::tell_of_long_work),
        ];
        Self { shared, threads }
    }

    pub fn words(&self) -> Words {
        self.shared.words.clone()
    }

    pub fn state(&self) -> State {
        self.shared.now().state(&self.shared.words)
    }

    /// Takes other pictures in place of those that are there. The settings stay.
    pub fn choose(&self, pictures: Vec<Arc<dyn Chosen>>) {
        if !pictures.is_empty() {
            self.shared.change(|now| self.shared.take(now, pictures, None));
        }
    }

    /// The settings and what was done to the frame, but no picture, for a system that ends apps while nobody looks and
    /// expects them back as they were.
    pub fn keep(&self) -> String {
        let now = self.shared.now();
        let frame = now.frame.as_ref().map(Frame::keep).or(now.kept);
        serde_json::to_string(&Kept { settings: now.settings.clone(), frame })
            .expect("it has nothing that JSON can't hold")
    }

    /// Takes the same pictures again, if there were any, and goes on where [`Self::keep`] was. What doesn't fit any more is
    /// left out: all of a text that can't be read, and the crop of a picture that has another size by now.
    pub fn choose_again(&self, pictures: Vec<Arc<dyn Chosen>>, kept: String) {
        let kept = serde_json::from_str::<Kept>(&kept).ok();
        self.shared.change(|now| {
            let mut frame = None;
            if let Some(kept) = kept {
                now.settings = kept.settings;
                now.partly = false;
                now.fit_frame();
                frame = kept.frame;
                self.shared.outdate(now, PAUSE);
            }
            if !pictures.is_empty() {
                self.shared.take(now, pictures, frame);
            }
        });
    }

    /// The picture for the frame, upright and turned as it was asked, with sides of 2048 pixels at most.
    pub fn preview(&self) -> Option<Arc<Pixels>> {
        let preview = self.shared.now().preview.clone()?;
        Some(Arc::new(Pixels::of(Picture::clone(&preview))))
    }

    // The settings

    pub fn type_text(&self, field: Field, text: String) {
        self.shared.set(|settings| *settings.text_mut(field) = text);
    }

    pub fn choose_unit(&self, unit: Unit) {
        self.shared.set(|settings| settings.unit = unit);
    }

    pub fn choose_file_unit(&self, unit: FileUnit) {
        self.shared.set(|settings| settings.file_unit = unit);
    }

    pub fn choose_format(&self, format: Format) {
        self.shared.set(|settings| settings.format = format);
    }

    /// Nothing for the picture's own shape. Chosen again, it undoes what a hand did to the crop.
    pub fn choose_shape(&self, shape: Option<Shape>) {
        let is_again = {
            let settings = &self.shared.now().settings;
            settings.shape == shape && !settings.sides_say_the_shape()
        };
        if is_again {
            let shape = self.shared.now().settings.ratio();
            self.shared.move_frame(|frame| frame.set_shape(shape));
            self.shared.listener.changed();
            return;
        }
        self.shared.set(|settings| {
            // Both sides together already are a shape. The width is the one that stays.
            if settings.sides_say_the_shape() {
                settings.height.clear();
            }
            settings.shape = shape;
        });
    }

    /// A link that opens the website, or another of these apps, with these settings.
    pub fn link(&self) -> String {
        self.shared.now().settings.link()
    }

    /// Fills in the settings of a link. False if it holds none.
    pub fn open_link(&self, link: String) -> bool {
        let Some((settings, all)) = Settings::from_link(&link) else { return false };
        self.shared.set(|now| *now = settings);
        self.shared.change(|now| now.partly = !all);
        true
    }

    // The frame. Lengths and places are in the screen's units, from the top left of the place for it.

    /// Where to draw things. All that change it give it back too.
    pub fn frame(&self) -> FrameView {
        self.shared.now().frame.as_ref().map_or(FrameView::default(), Frame::shown)
    }

    pub fn set_room(&self, width: f64, height: f64) -> FrameView {
        let mut now = self.shared.now();
        now.room = (width, height);
        let Some(frame) = &mut now.frame else { return FrameView::default() };
        frame.set_stage(width, height);
        frame.shown()
    }

    /// The next place of everything that is on its way, with the seconds since the last one. For each frame the screen shows
    /// while [`FrameView::gliding`] says so.
    pub fn glide(&self, seconds: f64) -> FrameView {
        let mut now = self.shared.now();
        let Some(frame) = &mut now.frame else { return FrameView::default() };
        frame.step(seconds);
        frame.shown()
    }

    /// The corners on the start screen, for a stage of that size with `inside` in its middle. `seconds` since the last call, and 0
    /// for the first. `is_held` while a picture or the mouse is over it. To be called again when [`MarksView::wait`] says so, and
    /// at once when one of these or the state changes; not while the start screen can't be seen.
    pub fn marks(
        &self,
        seconds: f64,
        width: f64,
        height: f64,
        inside_width: f64,
        inside_height: f64,
        is_held: bool,
    ) -> MarksView {
        let mut now = self.shared.now();
        if !now.pictures.is_empty() {
            now.marks.end();
        }
        let around = Around {
            stage: (width, height),
            inside: (inside_width, inside_height),
            shape: now.settings.ratio(),
            is_held,
            calm: now.calm,
        };
        now.marks.step(seconds, &around)
    }

    /// Whether the system was asked for less movement. Then nothing glides.
    pub fn set_calm(&self, calm: bool) {
        let mut now = self.shared.now();
        now.calm = calm;
        if let Some(frame) = &mut now.frame {
            frame.set_calm(calm);
        }
    }

    /// The frame closes a little and opens again: to be called once a picture was saved.
    pub fn nod(&self) -> FrameView {
        self.shared.move_frame(Frame::nod)
    }

    /// A finger, or the mouse with its button pressed. `reach` is how far beside a corner or an edge still counts as on it.
    pub fn press(&self, pointer: u32, x: f64, y: f64, reach: f64) -> FrameView {
        self.shared.move_frame(|frame| frame.press(pointer, x, y, reach))
    }

    pub fn drag(&self, pointer: u32, x: f64, y: f64) -> FrameView {
        self.shared.move_frame(|frame| _ = frame.drag(pointer, x, y))
    }

    /// Also when the system takes the finger away.
    pub fn release(&self, pointer: u32) -> FrameView {
        self.shared.move_frame(|frame| frame.release(pointer))
    }

    /// Moves the picture, for a trackpad.
    pub fn move_by(&self, dx: f64, dy: f64) -> FrameView {
        self.shared.move_frame(|frame| frame.move_by(dx, dy))
    }

    /// Zooms by a factor and keeps what's under a point there: for the wheel of a mouse, or a system that puts fingers
    /// together by itself.
    pub fn zoom_at(&self, x: f64, y: f64, times: f64) -> FrameView {
        self.shared.move_frame(|frame| frame.zoom_at((x, y), (x, y), times))
    }

    /// From 1 to 8.
    pub fn zoom_to(&self, zoom: f64) -> FrameView {
        self.shared.move_frame(|frame| frame.zoom_to(zoom))
    }

    /// An arrow key: -1, 0 or 1 to the right and down. With `resize`, for Shift, it changes the crop's size.
    pub fn nudge(&self, x: f64, y: f64, resize: bool) -> FrameView {
        self.shared.move_frame(|frame| frame.nudge(x, y, resize))
    }

    /// The same for an action that a screen reader offers. It goes further, as nobody holds that one down.
    pub fn adjust(&self, x: f64, y: f64, resize: bool) -> FrameView {
        self.shared.move_frame(|frame| frame.adjust(x, y, resize))
    }

    /// Which corner or edge is there, for the shape of the mouse's pointer: -1 or 1 across and down, 0 for neither, and
    /// 0 for both where the picture itself would move.
    pub fn grip(&self, x: f64, y: f64, reach: f64) -> Vec<i8> {
        let side = self.shared.now().frame.as_ref().and_then(|frame| frame.grip(x, y, reach)).unwrap_or((0, 0));
        vec![side.0, side.1]
    }

    /// A quarter clockwise.
    pub fn turn(&self) {
        self.shared.move_frame_and(Frame::turn, |now| {
            if let Some(preview) = &now.preview {
                now.preview = Some(Arc::new(turned(preview, 1)));
                now.previews += 1;
            }
        });
    }

    /// Where the crop is, for a screen reader.
    pub fn crop_place(&self) -> String {
        let FrameView { width, height, left, top, .. } = self.frame();
        fill(&self.shared.words.crop_place, &[("width", &width), ("height", &height), ("left", &left), ("top", &top)])
    }

    // The results

    /// A finished file as it looks, with neither side longer than `side`. Reads it from the disk, and a large one waits
    /// for memory that the work needs, so not on the screen's thread.
    pub fn picture(&self, id: u32, side: u32) -> Option<Arc<Pixels>> {
        let file = self.shared.now().results.iter().find(|result| result.outcome.id == id)?.file.clone()?;
        let length = fs::metadata(&file.path).ok()?.len();
        let _share = self.shared.budget.take(length + file.pixels * READING);
        let file = fs::read(&file.path).ok()?;
        // Without a limit: it was in memory when it was made.
        let opened = guarded(|| crop_top_codecs::read(&file, u64::MAX))?.ok()?;
        Some(Arc::new(Pixels::of(smaller(&opened.picture, opened.placement, side))))
    }

    /// Where a finished file lies, to be handed to another app. It stays there for a day, also when this app ends. Nothing if
    /// something else is asked for by now.
    pub fn hand_out(&self, id: u32) -> Option<String> {
        let file = self.files(&[id], false).ok()?.pop()?;
        fs::write(file.path.parent()?.join(HANDED_OUT), []).ok()?;
        file.is_handed_out.store(true, Ordering::Relaxed);
        Some(file.path.to_string_lossy().into_owned())
    }

    /// Copies a finished file to a place that was chosen for it. Waits for the disk.
    pub fn save(&self, id: u32, to: String) -> Result<(), NotSaved> {
        let files = self.files(&[id], false)?;
        let mut originals = self.shared.originals.lock().unwrap_or_else(PoisonError::into_inner).clone();
        // Also those whose turn is still to come. Only to replace a file, as a system may first have to fetch each one for this.
        if Path::new(&to).exists() {
            let pictures = self.shared.now().pictures.clone();
            pictures.iter().for_each(|picture| originals.add(picture.path().map(PathBuf::from), None, None));
        }
        save::save(&files[0].path, Path::new(&to), &originals)
    }

    /// Copies finished files into a folder, beside what is there. `ids` are those that the screen showed when somebody asked for
    /// it: while they choose a folder, other pictures can arrive. Waits for the disk.
    pub fn save_all(&self, ids: Vec<u32>, folder: String) -> Result<(), NotSaved> {
        for file in self.files(&ids, true)? {
            save::save_beside(&file.path, Path::new(&folder))?;
        }
        Ok(())
    }

    /// The same for one of them, which may be saved while others are still being made.
    pub fn save_beside(&self, id: u32, folder: String) -> Result<(), NotSaved> {
        save::save_beside(&self.files(&[id], false)?[0].path, Path::new(&folder))?;
        Ok(())
    }

    /// What to tell somebody whose file wasn't saved.
    pub fn why_not_saved(&self, problem: NotSaved) -> String {
        let words = &self.shared.words;
        match problem {
            NotSaved::IsTheOriginal => words.is_the_original.clone(),
            NotSaved::Outdated => words.changed_meanwhile.clone(),
            NotSaved::OnlyTheSystemCan => words.file_exists.clone(),
            NotSaved::Failed { .. } => words.not_saved.clone(),
        }
    }

    /// Nobody looks at the app. Gives back the memory of the opened photo, which is read again when it's needed.
    pub fn rest(&self) {
        self.shared.now().rest = true;
        self.shared.wake.notify_one();
    }
}

impl CropTop {
    /// The files of these results, which stay for as long as somebody has them here. All of them, or none if what's asked for
    /// has changed since. With `all`, only if they are all there are, and none are still being made.
    fn files(&self, ids: &[u32], all: bool) -> Result<Vec<Arc<Waiting>>, NotSaved> {
        let now = self.shared.now();
        let done = now.results.iter().filter(|result| result.file.is_some()).map(|result| result.outcome.id);
        if now.outdated || (all && (now.is_busy() || ids.is_empty() || !done.eq(ids.iter().copied()))) {
            return Err(NotSaved::Outdated);
        }
        let file = |id: &u32| now.results.iter().find(|result| result.outcome.id == *id)?.file.clone();
        ids.iter().map(file).collect::<Option<_>>().ok_or(NotSaved::Outdated)
    }
}

impl Drop for CropTop {
    fn drop(&mut self) {
        self.shared.with(|now| {
            now.ends = true;
            now.finish(Vec::new());
        });
        self.shared.turn.fetch_add(1, Ordering::Relaxed);
        self.shared.wake.notify_one();
        self.shared.begun.notify_one();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Lives on its own thread.
struct Worker<'a> {
    shared: &'a Shared,
    /// The opened photo, and the choice it belongs to.
    held: Option<(u64, Source)>,
}

impl Worker<'_> {
    fn run(mut self) {
        while let Some((choice, pictures)) = self.wait() {
            // Before the next one is opened, so that two are never in memory together.
            self.held.take_if(|(held, _)| *held != choice);
            match pictures.as_slice() {
                [] => {}
                [picture] => self.work_on_one(choice, &**picture),
                all => self.work_on_all(choice, all),
            }
        }
    }

    /// Until there is work: the pictures, and which choice they are. Nothing when the app ends.
    fn wait(&mut self) -> Option<(u64, Vec<Arc<dyn Chosen>>)> {
        let mut now = self.shared.now();
        loop {
            if now.ends {
                return None;
            }
            if mem::take(&mut now.rest) {
                self.held = None;
            }
            now = match now.due.map(|due| due.saturating_duration_since(Instant::now())) {
                Some(Duration::ZERO) => {
                    now.due = None;
                    return Some((now.choice, now.pictures.clone()));
                }
                Some(left) => self.shared.wake.wait_timeout(now, left).unwrap_or_else(PoisonError::into_inner).0,
                None => self.shared.wake.wait(now).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn work_on_one(&mut self, choice: u64, picture: &dyn Chosen) {
        if self.held.is_none() {
            let opened = self.open(picture).map(|source| (source.preview(), source));
            let complaint = opened.as_ref().err().map(|why| self.complain(picture, *why));
            let is_open = self.shared.change(|now| {
                if now.choice != choice {
                    return false;
                }
                let Ok((preview, source)) = opened else {
                    now.finish(complaint.into_iter().collect());
                    if now.frame.is_none() {
                        now.stage = Stage::Empty;
                    }
                    return false;
                };
                // Read again after a rest, it's the one that is shown already, unless another program changed the file.
                if now.print != Some(source.print) {
                    now.print = Some(source.print);
                    now.shape = now.settings.ratio();
                    let mut frame = Frame::new(source.size(), now.shape, now.room, now.calm);
                    match now.kept.take() {
                        Some(kept) => frame.put_back(kept),
                        None => frame.land(),
                    }
                    now.preview = Some(Arc::new(match frame.turns() {
                        0 => preview,
                        turns => turned(&preview, turns),
                    }));
                    now.frame = Some(frame);
                    now.previews += 1;
                    now.stage = Stage::One;
                }
                self.held = Some((choice, source));
                true
            });
            if !is_open {
                return;
            }
        }
        let Some((_, source)) = &self.held else { return };
        let (turn, order) = {
            let mut now = self.shared.now();
            if now.choice != choice {
                return; // and its work is still due
            }
            now.due = None; // what changed while the photo opened is in this order
            let order = now.settings.asked().and_then(|asked| now.order(&asked));
            (self.shared.turn.load(Ordering::Relaxed), order)
        };
        let Some(order) = order else {
            return self.shared.change(|now| now.finish(Vec::new()));
        };
        let Some(result) = self.make(turn, picture, source, &order) else { return };
        self.shared.change(|now| {
            if self.is_wanted(turn) {
                now.finish(vec![result.finished]);
                now.made = result.size;
            } else {
                now.gone.1.push(result.finished);
            }
        });
    }

    fn work_on_all(&mut self, choice: u64, pictures: &[Arc<dyn Chosen>]) {
        self.held = None;
        let begun = self.shared.change(|now| {
            if now.choice != choice {
                return None;
            }
            now.show(Vec::new());
            let Some(asked) = now.settings.asked() else {
                now.end_work();
                return None;
            };
            Some((self.shared.turn.load(Ordering::Relaxed), asked))
        });
        let Some((turn, asked)) = begun else { return };
        for (index, picture) in pictures.iter().enumerate() {
            let working = fill(&self.shared.words.working_on, &[("number", &(index + 1)), ("all", &pictures.len())]);
            let is_wanted = self.shared.change(|now| {
                let is_wanted = self.is_wanted(turn);
                if is_wanted {
                    now.working = working;
                }
                is_wanted
            });
            // Another app may take long to hand over a picture that nobody waits for any more. A change can also have come from
            // the screen that was just told.
            if !is_wanted || !self.is_wanted(turn) {
                return;
            }
            let opened = self.open(&**picture);
            if !self.is_wanted(turn) {
                return;
            }
            let finished = match opened {
                Err(why) => self.complain(&**picture, why),
                Ok(source) => {
                    let order = Order::new(&asked, middle(source.size(), asked.shape), 0, None, source.size());
                    let Some(result) = self.make(turn, &**picture, &source, &order) else { return };
                    result.finished
                }
            };
            self.shared.change(|now| {
                let to = if self.is_wanted(turn) { &mut now.results } else { &mut now.gone.1 };
                to.push(finished);
            });
        }
        self.shared.change(|now| {
            if self.is_wanted(turn) {
                now.end_work();
            }
        });
    }

    fn open(&self, picture: &dyn Chosen) -> Result<Source, CantOpen> {
        Source::open(picture, self.shared.memory, &self.shared.budget, &self.shared.originals)
    }

    fn is_wanted(&self, turn: u64) -> bool {
        self.shared.turn.load(Ordering::Relaxed) == turn
    }

    /// Nothing if something else is asked for by now.
    fn make(&self, turn: u64, picture: &dyn Chosen, source: &Source, order: &Order) -> Option<Work> {
        let words = &self.shared.words;
        let name = picture.name();
        let without = |why: String| Some(Work { finished: self.without_file(name.clone(), why), size: None });
        if order.is_too_large() {
            return without(fill(&words.too_large, &[("width", &order.width), ("height", &order.height)]));
        }
        // A system ends an app that takes too much, and says nothing.
        let memory = order.memory(source);
        if !self.shared.budget.has(memory) {
            let (width, height) = (order.width, order.height);
            let told = [("format", &order.format.name() as _), ("width", &width as _), ("height", &height as _)];
            return without(fill(&words.too_much_memory, &told));
        }
        if let Some(most) = order.format.longest_side().filter(|most| order.width.max(order.height) > *most) {
            return without(fill(&words.too_large_format, &[("format", &order.format.name()), ("most", &most)]));
        }
        let share = self.shared.budget.take(memory);
        let made = match make(source, order, &|| self.is_wanted(turn)) {
            Err(Stopped::NobodyWaits) => return None,
            Err(Stopped::Failed) => return without(fill(&words.failed, &[("name", &name)])),
            Ok(Err(missed)) => return without(self.explain(missed, order)),
            Ok(Ok(made)) => made,
        };
        drop(share);
        // The last look at the file itself, whatever was asked of the encoder.
        let length = made.bytes.len();
        if length < order.limits.min.unwrap_or(0) || length > order.limits.max.unwrap_or(usize::MAX) {
            return without(fill(&words.failed, &[("name", &name)]));
        }
        let id = self.shared.next_id();
        let stem = Path::new(&name).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let name = format!("{stem}-{}x{}.{}", made.width, made.height, order.format.ending());
        let folder = self.shared.folder.join(format!("{:x}-{id}", self.shared.started));
        let pixels = u64::from(made.width) * u64::from(made.height);
        let file = Arc::new(Waiting { path: folder.join(&name), pixels, is_handed_out: AtomicBool::new(false) });
        if fs::create_dir_all(&folder).and_then(|()| fs::write(&file.path, &made.bytes)).is_err() {
            return without(words.not_saved.clone());
        }
        let outcome = self.describe(id, name, &made, source, order);
        let size = Some((made.width, made.height));
        Some(Work { finished: Finished { outcome, file: Some(file) }, size })
    }

    fn describe(&self, id: u32, name: String, made: &Made, source: &Source, order: &Order) -> Outcome {
        let words = &self.shared.words;
        let settings = self.shared.now().settings.clone();
        let (min, max) = (settings.min.trim().to_owned(), settings.max.trim().to_owned());
        let unit = settings.file_unit.name();
        let limits = match (min.is_empty(), max.is_empty()) {
            (true, true) => None,
            (false, false) => Some(format!("{min}–{max} {unit}")),
            (true, false) => Some(fill(&words.up_to, &[("max", &max), ("unit", &unit)])),
            (false, true) => Some(fill(&words.no_less_than, &[("min", &min), ("unit", &unit)])),
        };
        let size = words::size(made.bytes.len() as u64);
        let facts = [
            ("width", &made.width as _),
            ("height", &made.height as _),
            ("size", &size as _),
            ("format", &order.format.name() as _),
        ];
        // A little stretching can't be seen, and rounding a crop causes some.
        let is_enlarged = made.width as f64 > order.crop.width as f64 * 1.1;
        let mut warnings = Vec::new();
        if source.is_cut_short {
            warnings.push(words.cut_short.clone());
        }
        if is_enlarged {
            warnings.push(words.enlarged.clone());
        }
        if made.is_reduced {
            warnings.push(fill(&words.fewer_colours, &[("format", &order.format.name())]));
        }
        let mut notes = Vec::new();
        if made.padding > 0 {
            let added = words::size(made.padding as u64);
            notes.push(fill(&words.padded, &[("min", &min), ("unit", &unit), ("added", &added)]));
        }
        if settings.unit.inches().is_some() && !order.format.has_resolution() {
            notes.push(fill(&words.no_resolution, &[("format", &order.format.name())]));
        }
        notes.push(self.tell_hidden(&source.hidden));
        Outcome {
            id,
            name,
            is_done: true,
            facts: fill(&words.result, &facts),
            meets: limits.map(|limits| fill(&words.meets, &[("limits", &limits)])),
            warnings,
            notes,
        }
    }

    fn tell_hidden(&self, hidden: &Hidden) -> String {
        let words = &self.shared.words;
        // Four decimals are about 10 metres: enough to recognise the place.
        let place = hidden.place.map(|(north, east)| format!("{north:.4}, {east:.4}"));
        let told: Vec<String> = [
            place.map(|place| fill(&words.hidden_place, &[("place", &place)])),
            hidden.taken.as_ref().map(|when| fill(&words.hidden_taken, &[("when", when)])),
            hidden.camera.as_ref().map(|camera| fill(&words.hidden_camera, &[("camera", camera)])),
        ]
        .into_iter()
        .flatten()
        .collect();
        if told.is_empty() { words.clean.clone() } else { format!("{} {}", told.join(" "), words.hidden_gone) }
    }

    fn explain(&self, missed: TooSmall, order: &Order) -> String {
        let words = &self.shared.words;
        let text = if order.format == Format::Jpeg { &words.too_small } else { &words.too_small_other };
        let smallest = words::size(missed.smallest as u64);
        fill(text, &[("smallest", &smallest), ("format", &order.format.name())])
    }

    fn complain(&self, picture: &dyn Chosen, why: CantOpen) -> Finished {
        let words = &self.shared.words;
        let text = match why {
            CantOpen::Unreadable => &words.cant_read,
            // Only there everybody can do the same about it. The names are those in Microsoft's store.
            CantOpen::Heic if cfg!(windows) => &words.cant_read_heic_windows,
            CantOpen::Heic => &words.cant_read_heic,
            CantOpen::TooLarge => &words.too_many_pixels,
        };
        let name = picture.name();
        self.without_file(name.clone(), fill(text, &[("name", &name)]))
    }

    fn without_file(&self, name: String, why: String) -> Finished {
        let outcome = Outcome {
            id: self.shared.next_id(),
            name,
            is_done: false,
            facts: String::new(),
            meets: None,
            warnings: vec![why],
            notes: Vec::new(),
        };
        Finished { outcome, file: None }
    }
}

/// A finished picture, and its size if there is a file.
struct Work {
    finished: Finished,
    size: Option<(u32, u32)>,
}

#[cfg(test)]
mod tests;
