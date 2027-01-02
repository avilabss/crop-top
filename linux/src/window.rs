use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use adw::prelude::*;
use crop_top_app::{Chosen, CropTop, MOST_ZOOM, NotSaved, Reports, Stage as Shows, State, Words};
use gtk::{gdk, gio, glib};

use crate::picture::{ChosenFile, Pasted, texture};
use crate::reports::ReportsDialog;
use crate::results::{Actions, Results};
use crate::settings::{Settings, after, column, wrapping};
use crate::stage::Stage;
use crate::start::Start;
use crate::{at_each, wake};

/// Below this width, the settings go under the picture, as beside it too little of it would show.
const NARROW: f64 = 720.0;

/// Below this one, four buttons don't fit beside each other. Both grow with the system's letters, so with those of usual size no
/// window gets there: the smallest one is 360 wide.
const TIGHT: f64 = 345.0;

/// How wide they are beside it: enough for the longest row of buttons, and both sizes in one line.
const SETTINGS: i32 = 390;

/// The longer side of a finished picture when it's looked at. More than nearly all screens have.
const LARGE: u32 = 4096;

pub struct Window {
    window: adw::ApplicationWindow,
    core: Arc<CropTop>,
    reports: Arc<Reports>,
    words: Rc<Words>,
    this: Weak<Window>,
    toasts: adw::ToastOverlay,
    /// The message that was shown last.
    told: RefCell<adw::Toast>,
    /// What the window is about: where to choose pictures, one in its frame, or the results of several.
    pages: gtk::Stack,
    stage: Stage,
    start: Start,
    controls: gtk::Box,
    zoom: gtk::Scale,
    frame_tools: gtk::Box,
    working: gtk::Label,
    settings: Settings,
    one: Results,
    many: Results,
    bar: gtk::Box,
    save_all: gtk::Button,
    questions: ReportsDialog,
    preview: Cell<u32>,
    /// The one result there is, for the menu and the keyboard.
    result: RefCell<Option<(u32, String)>>,
    /// Files that wait for the answer about a crash, which one of them may have caused.
    waiting: RefCell<Vec<Arc<dyn Chosen>>>,
}

pub fn set_look() {
    let display = gdk::Display::default().expect("a window needs one");
    let dark = gtk::CssProvider::new();
    let light = gtk::CssProvider::new();
    light.load_from_string(include_str!("style.css"));
    // After the light one, so that its colours win when they are there.
    gtk::style_context_add_provider_for_display(&display, &light, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    gtk::style_context_add_provider_for_display(&display, &dark, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    let manager = adw::StyleManager::default();
    let follow = move |manager: &adw::StyleManager| {
        dark.load_from_string(if manager.is_dark() { include_str!("style-dark.css") } else { "" });
    };
    follow(&manager);
    manager.connect_dark_notify(follow);
}

/// Bytes that one photo may take: a third of the memory, as the finished picture and the rest of the desktop need some too.
fn memory() -> u64 {
    let all = std::fs::read_to_string("/proc/meminfo").ok().and_then(|text| {
        let line = text.lines().find(|line| line.starts_with("MemTotal:"))?;
        line.split_whitespace().nth(1)?.parse::<u64>().ok()
    });
    // In KB. Without an answer, as if it were 4 GB.
    all.unwrap_or(4_000_000) * 1024 / 3
}

impl Window {
    pub fn new(app: &adw::Application, reports: Arc<Reports>, news: async_channel::Receiver<()>) -> Rc<Self> {
        let (listener, changes) = wake();
        let folder = glib::user_cache_dir().join(crop_top_app::ID).join("results");
        let core = Arc::new(CropTop::new(folder.to_string_lossy().into(), memory(), listener));
        let words = Rc::new(core.words());

        let window = Rc::new_cyclic(|this: &Weak<Self>| {
            let zoom = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, MOST_ZOOM, 0.1);
            zoom.set_hexpand(true);
            zoom.update_property(&[gtk::accessible::Property::Label(&words.zoom)]);
            let stage = Stage::new(&core, &words, {
                let zoom = zoom.clone();
                move |view| zoom.set_value(view.zoom)
            });
            let actions = this.clone() as Weak<dyn Actions>;
            let actions: Rc<dyn Actions> = Rc::new(Later(actions));
            Self {
                window: adw::ApplicationWindow::builder()
                    .application(app)
                    .title(crop_top_app::NAME)
                    .default_width(1100)
                    .default_height(760)
                    // The narrowest screen that GNOME's guidelines ask apps to fit.
                    .width_request(360)
                    .height_request(480)
                    .build(),
                this: this.clone(),
                toasts: adw::ToastOverlay::new(),
                told: RefCell::new(adw::Toast::new("")),
                pages: gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build(),
                start: Start::new(&core, &start_page(&words)),
                stage,
                controls: gtk::Box::builder().spacing(6).visible(false).build(),
                zoom,
                frame_tools: gtk::Box::builder().spacing(6).hexpand(true).build(),
                working: gtk::Label::builder()
                    .css_classes(["status"])
                    .halign(gtk::Align::Center)
                    .valign(gtk::Align::End)
                    .margin_bottom(12)
                    .can_target(false)
                    .visible(false)
                    .build(),
                settings: Settings::new(&core, &words),
                one: Results::new(&core, &words, actions.clone()),
                many: Results::new(&core, &words, actions),
                bar: column(12),
                save_all: gtk::Button::builder()
                    .label(&words.save_all)
                    .css_classes(["suggested-action", "pill-like"])
                    .action_name("win.save")
                    .build(),
                questions: ReportsDialog::new(&reports, &words),
                preview: Cell::new(0),
                result: RefCell::default(),
                waiting: RefCell::default(),
                core,
                reports,
                words,
            }
        });
        window.build();
        window.add_actions();
        window.accept_drops();
        let this = Rc::downgrade(&window);
        at_each(changes, {
            let this = this.clone();
            move || _ = this.upgrade().inspect(|window| window.show(&window.core.state()))
        });
        at_each(news, {
            let this = this.clone();
            move || _ = this.upgrade().inspect(|window| window.show_reports())
        });
        window.window.connect_is_active_notify({
            let reports = window.reports.clone();
            move |window| {
                if window.is_active() {
                    reports.came_to_front();
                }
            }
        });
        // Out of sight, the opened photo gives its memory back.
        window.window.connect_suspended_notify({
            let core = window.core.clone();
            move |window| {
                if window.is_suspended() {
                    core.rest();
                }
            }
        });
        window.show(&window.core.state());
        window
    }

    pub fn present(&self) {
        self.window.present();
        self.show_reports();
        self.reports.look_for_crash();
    }

    /// Before the app ends.
    pub fn finish(&self) {
        self.reports.finish();
    }

    pub fn choose(&self, files: Vec<gio::File>) {
        self.take(files.iter().map(|file| Arc::new(ChosenFile::new(file)) as Arc<dyn Chosen>).collect());
    }

    fn take(&self, pictures: Vec<Arc<dyn Chosen>>) {
        if self.reports.state().asks_first {
            self.waiting.replace(pictures);
        } else {
            self.core.choose(pictures);
        }
    }

    fn show_reports(&self) {
        let state = self.reports.state();
        self.questions.show(&self.window, &state);
        if !state.asks_first {
            self.core.choose(self.waiting.take());
        }
    }

    // How it's put together

    fn build(&self) {
        let words = &self.words;
        let header = adw::HeaderBar::new();
        let open = gtk::Button::builder()
            .icon_name("document-open-symbolic")
            .tooltip_text(&words.choose_pictures)
            .action_name("win.open")
            .build();
        header.pack_start(&open);
        let menu = gio::Menu::new();
        let links = gio::Menu::new();
        links.append(Some(&words.copy_link), Some("win.copy-link"));
        links.append(Some(&words.paste_link), Some("win.paste-link"));
        menu.append_section(None, &links);
        let app = gio::Menu::new();
        app.append(Some(&words.settings), Some("win.settings"));
        app.append(Some(&words.about), Some("win.about"));
        menu.append_section(None, &app);
        header.pack_end(
            &gtk::MenuButton::builder()
                .icon_name("open-menu-symbolic")
                .menu_model(&menu)
                .tooltip_text(&words.menu)
                .primary(true)
                .build(),
        );

        self.start.add_css_class("empty");
        self.pages.add_named(&self.start, Some("empty"));
        self.pages.add_named(&self.stage, Some("one"));
        let results = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&adw::Clamp::builder().maximum_size(640).child(&self.many.widget).build())
            .build();
        self.pages.add_named(&results, Some("many"));
        // Said here and not left to the pages in it, so that a window made wide again goes back to it.
        let shown = gtk::Overlay::builder().child(&self.pages).vexpand(true).build();
        shown.add_overlay(&self.working);

        let turn = labelled_icon("object-rotate-right-symbolic", &words.turn, "win.turn");
        self.frame_tools.append(&gtk::Image::from_icon_name("zoom-in-symbolic"));
        self.frame_tools.append(&self.zoom);
        self.frame_tools.append(&turn);
        self.controls.append(&self.frame_tools);
        self.controls.append(&labelled_icon("image-x-generic-symbolic", &words.other_pictures, "win.open"));
        self.zoom.connect_change_value({
            let (core, stage) = (self.core.clone(), self.stage.downgrade());
            move |_, _, value| {
                core.zoom_to(value);
                if let Some(stage) = stage.upgrade() {
                    stage.settle();
                }
                glib::Propagation::Stop
            }
        });

        let left = column(12);
        left.set_hexpand(true);
        all_margins(&left, 18);
        left.set_margin_top(6);
        left.append(&shown);
        left.append(&self.controls);

        all_margins(&self.settings.widget, 18);
        self.settings.widget.set_margin_top(6);
        let copy_link = gtk::Button::builder()
            .label(&words.copy_link)
            .css_classes(["flat", "dim-label"])
            .halign(gtk::Align::Start)
            .action_name("win.copy-link")
            .build();
        self.settings.widget.append(&wrapping(copy_link));
        let settings = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&self.settings.widget)
            .vexpand(true)
            .build();
        self.bar.add_css_class("bar");
        self.bar.append(&self.one.widget);
        self.bar.append(&self.save_all);
        let right = column(0);
        right.append(&settings);
        // As high as the results are, or scrolls if that would push the settings out of a low window.
        let bar = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&self.bar)
            .build();
        self.bar.bind_property("visible", &bar, "visible").sync_create().build();
        right.append(&bar);
        // As wide as it has to be, or long texts would take the room from the picture.
        let right = adw::Clamp::builder().maximum_size(SETTINGS).tightening_threshold(SETTINGS).child(&right).build();
        right.set_width_request(SETTINGS);
        right.set_hexpand(false);

        let both = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        both.append(&left);
        both.append(&right);
        // Of those that hold, the last one counts, and alone.
        for (width, is_tight) in [(NARROW, false), (TIGHT, true)] {
            let below = adw::BreakpointCondition::new_length(
                adw::BreakpointConditionLengthType::MaxWidth,
                width,
                adw::LengthUnit::Sp,
            );
            let below = adw::Breakpoint::new(below);
            let vertical = gtk::Orientation::Vertical.to_value();
            below.add_setter(&both, "orientation", Some(&vertical));
            below.add_setter(&right, "width-request", Some(&(-1).to_value()));
            below.add_setter(&right, "maximum-size", Some(&(NARROW as i32).to_value()));
            // Leaves the first settings in sight in a window of usual height, also when large letters need more of it.
            let high = if is_tight { 180 } else { 240 };
            below.add_setter(&shown, "height-request", Some(&high.to_value()));
            below.add_setter(&shown, "vexpand", Some(&false.to_value()));
            below.add_setter(&self.pages, "vexpand", Some(&false.to_value()));
            if is_tight {
                below.add_setter(&self.controls, "orientation", Some(&vertical));
                for (signal, is_tight) in [("apply", true), ("unapply", false)] {
                    let this = self.this.clone();
                    below.connect_local(signal, false, move |_| {
                        this.upgrade().inspect(|window| window.settings.tighten(is_tight));
                        None
                    });
                }
            }
            self.window.add_breakpoint(below);
        }

        self.toasts.set_child(Some(&both));
        let whole = adw::ToolbarView::new();
        whole.add_top_bar(&header);
        whole.set_content(Some(&self.toasts));
        self.window.set_content(Some(&whole));
    }

    fn add_actions(&self) {
        self.action("open", |window| window.ask_for_pictures());
        self.action("save", |window| match (window.result.borrow().clone(), window.save_all.is_visible()) {
            (Some((id, name)), _) => window.save(id, &name),
            (None, true) => window.save_all(),
            _ => {}
        });
        self.action("turn", |window| {
            window.core.turn();
            // Not only the frame: the turned picture has to come in the same step.
            window.show(&window.core.state());
        });
        self.action("copy", |window| window.copy_picture());
        self.action("paste", |window| window.paste());
        self.action("copy-link", |window| {
            window.window.clipboard().set_text(&window.core.link());
            window.toast(&window.words.link_copied);
        });
        self.action("paste-link", |window| window.paste_link());
        self.action("settings", |window| window.reports.open_settings());
        self.action("about", |window| window.about());
        // Not as keys of the whole app, which would take them from the fields to type in.
        let keys = gtk::ShortcutController::new();
        for (key, action) in [("<Control>v", "win.paste"), ("<Control>c", "win.copy")] {
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(key),
                Some(gtk::NamedAction::new(action)),
            ));
        }
        self.window.add_controller(keys);
    }

    fn action(&self, name: &str, act: impl Fn(&Rc<Self>) + 'static) {
        let action = gio::SimpleAction::new(name, None);
        let this = self.this.clone();
        action.connect_activate(move |_, _| _ = this.upgrade().inspect(|window| act(window)));
        self.window.add_action(&action);
    }

    // What it shows

    fn show(&self, state: &State) {
        let page = match state.stage {
            Shows::Empty | Shows::Opening => "empty",
            Shows::One => "one",
            Shows::Many => "many",
        };
        if self.preview.replace(state.preview) != state.preview {
            self.stage.show(self.core.preview().map(|pixels| texture(&pixels)));
        }
        self.pages.set_visible_child_name(page);
        self.stage.settle();
        self.start.look();
        self.controls.set_visible(matches!(state.stage, Shows::One | Shows::Many));
        self.frame_tools.set_visible(state.stage == Shows::One);
        self.working.set_label(&state.working);
        self.working.set_visible(!state.working.is_empty());
        self.settings.show(&state.settings, state.partly.as_deref());

        let is_many = state.stage == Shows::Many;
        let (one, many) = if is_many { (&[][..], &state.results[..]) } else { (&state.results[..], &[][..]) };
        self.one.show(one, state.outdated, false);
        self.many.show(many, state.outdated, true);
        let is_done = state.results.iter().any(|result| result.is_done);
        let has_all = is_many && is_done;
        self.save_all.set_visible(has_all);
        self.save_all.set_sensitive(state.is_ready);
        self.bar.set_visible(!one.is_empty() || has_all);
        let result = one.first().filter(|result| result.is_done && !state.outdated);
        self.result.replace(result.map(|result| (result.id, result.name.clone())));
        self.enable("save", result.is_some() || is_many && is_done && state.is_ready);
        self.enable("copy", result.is_some());
        self.enable("turn", state.stage == Shows::One);
    }

    fn enable(&self, action: &str, is_enabled: bool) {
        if let Some(action) = self.window.lookup_action(action).and_downcast::<gio::SimpleAction>() {
            action.set_enabled(is_enabled);
        }
    }

    fn toast(&self, text: &str) {
        self.tell(adw::Toast::new(text));
    }

    /// In place of the last message. The overlay would wait until that one is gone, and a problem would show too late.
    fn tell(&self, toast: adw::Toast) {
        self.told.replace(toast.clone()).dismiss();
        self.toasts.add_toast(toast);
    }

    fn about(&self) {
        let about = adw::AboutDialog::builder()
            .application_name(crop_top_app::NAME)
            .application_icon(crop_top_app::ID)
            .version(crop_top_app::VERSION)
            .developer_name("Avi Labs")
            .website(crop_top_app::SITE)
            .comments(format!("{}\n\n{}", self.words.private, self.words.credit))
            .license_type(gtk::License::MitX11)
            .build();
        about.add_link(&self.words.source, crop_top_app::SOURCE);
        about.present(Some(&self.window));
    }

    // Taking pictures

    fn ask_for_pictures(&self) {
        let pictures = gtk::FileFilter::new();
        pictures.set_name(Some(&self.words.all_pictures));
        pictures.add_mime_type("image/*");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&pictures);
        let dialog =
            gtk::FileDialog::builder().title(&self.words.choose_pictures).filters(&filters).modal(true).build();
        let this = self.this.clone();
        dialog.open_multiple(Some(&self.window), gio::Cancellable::NONE, move |files| {
            // Nothing comes back when it was closed.
            let (Some(window), Ok(files)) = (this.upgrade(), files) else { return };
            window.choose(files.iter::<gio::File>().flatten().collect());
        });
    }

    fn accept_drops(&self) {
        let types = [gdk::FileList::static_type(), gdk::Texture::static_type()];
        let target = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
        target.set_types(&types);
        let this = self.this.clone();
        target.connect_drop(move |_, value, _, _| {
            let Some(window) = this.upgrade() else { return false };
            if let Ok(files) = value.get::<gdk::FileList>() {
                window.choose(files.files());
            } else if let Ok(texture) = value.get::<gdk::Texture>() {
                window.take_texture(texture);
            }
            true
        });
        let start = self.start.downgrade();
        target.connect_current_drop_notify(move |target| {
            let Some(start) = start.upgrade() else { return };
            let is_held = target.current_drop().is_some();
            if is_held {
                start.add_css_class("drop")
            } else {
                start.remove_css_class("drop")
            }
            start.hold(is_held);
        });
        self.window.add_controller(target);
    }

    fn take_texture(&self, texture: gdk::Texture) {
        let (name, this) = (self.words.pasted.clone(), self.this.clone());
        after(
            move || texture.save_to_png_bytes().to_vec(),
            move |bytes| _ = this.upgrade().inspect(|window| window.take(vec![Arc::new(Pasted { name, bytes })])),
        );
    }

    /// Files, a picture, or a link with settings.
    fn paste(&self) {
        let clipboard = self.window.clipboard();
        let formats = clipboard.formats();
        let this = self.this.clone();
        if formats.contains_type(gdk::FileList::static_type()) {
            clipboard.read_value_async(
                gdk::FileList::static_type(),
                glib::Priority::DEFAULT,
                gio::Cancellable::NONE,
                move |value| {
                    let files = value.ok().and_then(|value| value.get::<gdk::FileList>().ok());
                    if let (Some(window), Some(files)) = (this.upgrade(), files) {
                        window.choose(files.files());
                    }
                },
            );
        } else if formats.contains_type(gdk::Texture::static_type()) {
            clipboard.read_texture_async(gio::Cancellable::NONE, move |texture| {
                if let (Some(window), Ok(Some(texture))) = (this.upgrade(), texture) {
                    window.take_texture(texture);
                }
            });
        } else {
            self.paste_link();
        }
    }

    fn paste_link(&self) {
        let this = self.this.clone();
        self.window.clipboard().read_text_async(gio::Cancellable::NONE, move |text| {
            let Some(window) = this.upgrade() else { return };
            let text = text.ok().flatten().unwrap_or_default();
            if !window.core.open_link(text.into()) {
                window.toast(&window.words.no_link);
            }
        });
    }

    // Giving results

    /// Where the pictures are, until somebody chooses another folder: the desktop remembers that by itself.
    fn save_all(&self) {
        let ids = self.many.done();
        let dialog = gtk::FileDialog::builder().title(&self.words.save_all).modal(true).build();
        let this = self.this.clone();
        dialog.select_folder(Some(&self.window), gio::Cancellable::NONE, move |folder| {
            let (Some(window), Ok(folder)) = (this.upgrade(), folder) else { return };
            let Some(path) = folder.path() else { return window.toast(&window.words.not_saved) };
            let text = window.words.saved_all.replace("{count}", &ids.len().to_string());
            let core = window.core.clone();
            after_saving(
                window.window.application().map(|app| app.hold()),
                move || core.save_all(ids, path.to_string_lossy().into()),
                move |saved| match saved {
                    Ok(()) => {
                        window.saved(&text, move |launcher| launcher.set_file(Some(&folder)));
                    }
                    Err(problem) => window.not_saved(problem),
                },
            );
        });
    }

    fn not_saved(&self, problem: NotSaved) {
        self.toast(&self.core.why_not_saved(problem));
    }

    /// Says so, and offers to show the file where it lies.
    fn saved(&self, text: &str, set_place: impl Fn(&gtk::FileLauncher) + 'static) {
        let toast = adw::Toast::builder().title(text).button_label(&self.words.show_file).build();
        let window = self.window.clone();
        toast.connect_button_clicked(move |_| {
            let launcher = gtk::FileLauncher::new(None::<&gio::File>);
            set_place(&launcher);
            launcher.open_containing_folder(Some(&window), gio::Cancellable::NONE, |_| {});
        });
        self.tell(toast);
        self.stage.nod();
    }

    /// For other programs: the pixels for a text or a drawing, and the file itself for a folder or a mail.
    fn copy_picture(&self) {
        let Some((id, _)) = self.result.borrow().clone() else { return };
        let Some(file) = self.core.hand_out(id) else { return };
        let file = gio::File::for_path(file);
        let files = gdk::ContentProvider::for_value(&gdk::FileList::from_array(std::slice::from_ref(&file)).to_value());
        let mut all = vec![files];
        if let Ok(texture) = gdk::Texture::from_file(&file) {
            all.push(gdk::ContentProvider::for_value(&texture.to_value()));
        }
        if self.window.clipboard().set_content(Some(&gdk::ContentProvider::new_union(&all))).is_ok() {
            self.toast(&self.words.picture_copied);
        }
    }
}

impl Actions for Window {
    fn save(&self, id: u32, name: &str) {
        let dialog = gtk::FileDialog::builder().title(&self.words.save).initial_name(name).modal(true).build();
        let this = self.this.clone();
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |file| {
            let (Some(window), Ok(file)) = (this.upgrade(), file) else { return };
            let Some(path) = file.path() else { return window.toast(&window.words.not_saved) };
            let core = window.core.clone();
            after_saving(
                window.window.application().map(|app| app.hold()),
                move || core.save(id, path.to_string_lossy().into()),
                move |saved| match saved {
                    Ok(()) => window.saved(&window.words.saved, move |launcher| launcher.set_file(Some(&file))),
                    Err(problem) => window.not_saved(problem),
                },
            );
        });
    }

    fn look(&self, id: u32) {
        let picture = gtk::Picture::builder().content_fit(gtk::ContentFit::ScaleDown).vexpand(true).build();
        picture.update_property(&[gtk::accessible::Property::Label(&self.words.look)]);
        let whole = adw::ToolbarView::builder().content(&picture).build();
        whole.add_top_bar(&adw::HeaderBar::new());
        let dialog = adw::Dialog::builder()
            .title(&self.words.look)
            .child(&whole)
            .content_width(1000)
            .content_height(800)
            .build();
        dialog.present(Some(&self.window));
        let core = self.core.clone();
        after(
            move || core.picture(id, LARGE),
            move |pixels| picture.set_paintable(pixels.map(|pixels| texture(&pixels)).as_ref()),
        );
    }
}

/// The app stays until the file is written, also when its window is closed meanwhile.
fn after_saving(
    stay: Option<gio::ApplicationHoldGuard>,
    save: impl FnOnce() -> Result<(), NotSaved> + Send + 'static,
    then: impl FnOnce(Result<(), NotSaved>) + 'static,
) {
    after(save, move |saved| {
        then(saved);
        drop(stay);
    });
}

/// The window's actions for what is made before the window is.
struct Later(Weak<dyn Actions>);

impl Actions for Later {
    fn save(&self, id: u32, name: &str) {
        self.0.upgrade().inspect(|window| window.save(id, name));
    }

    fn look(&self, id: u32) {
        self.0.upgrade().inspect(|window| window.look(id));
    }
}

fn labelled_icon(icon: &str, label: &str, action: &str) -> gtk::Button {
    let content = adw::ButtonContent::builder().icon_name(icon).label(label).build();
    gtk::Button::builder().child(&content).action_name(action).build()
}

fn all_margins(widget: &impl IsA<gtk::Widget>, margin: i32) {
    widget.set_margin_top(margin);
    widget.set_margin_bottom(margin);
    widget.set_margin_start(margin);
    widget.set_margin_end(margin);
}

/// What to choose pictures with, in the middle of the start screen.
fn start_page(words: &Words) -> gtk::Box {
    let choose = gtk::Button::builder()
        .label(&words.choose_pictures)
        .css_classes(["choose"])
        .halign(gtk::Align::Center)
        .action_name("win.open")
        .build();
    let page = column(12);
    page.set_halign(gtk::Align::Center);
    page.set_margin_start(12);
    page.set_margin_end(12);
    page.set_valign(gtk::Align::Center);
    let text = |text: &str| gtk::Label::builder().label(text).wrap(true).justify(gtk::Justification::Center);
    page.append(&wrapping(choose));
    page.append(&text(&words.drop_here).build());
    page.append(&text(&words.private).css_classes(["caption"]).margin_top(12).build());
    page
}
