//! The app for Linux desktops, with GNOME's own controls.

mod picture;
mod reports;
mod results;
mod settings;
mod stage;
mod start;
mod window;

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use crop_top_app::{Listener, Reports, reports_app, reports_folder};
use gtk::{gio, glib};
use say_so::{Linux, SaySo};

use crate::window::Window;

/// Wakes the screen when there is something new, once for many changes.
struct Wake(async_channel::Sender<()>);

impl Listener for Wake {
    fn changed(&self) {
        let _ = self.0.try_send(()); // Full if the screen hasn't looked yet, and then it will see this too
    }
}

/// A listener, and what hears of it on the thread for the screen.
fn wake() -> (Arc<dyn Listener>, async_channel::Receiver<()>) {
    let (sender, receiver) = async_channel::bounded(1);
    (Arc::new(Wake(sender)), receiver)
}

/// Calls something on the screen's thread after each change, for as long as there can be any.
fn at_each(news: async_channel::Receiver<()>, act: impl Fn() + 'static) {
    glib::spawn_future_local(async move {
        while news.recv().await.is_ok() {
            act();
        }
    });
}

fn main() -> glib::ExitCode {
    let app =
        adw::Application::builder().application_id(crop_top_app::ID).flags(gio::ApplicationFlags::HANDLES_OPEN).build();
    let opening = Rc::new(Opening::default());
    // Before anything that could crash, and only in the one process that stays.
    app.connect_startup({
        let opening = opening.clone();
        move |app| {
            window::set_look();
            opening.start(app);
        }
    });
    app.connect_activate({
        let opening = opening.clone();
        move |_| opening.open(Vec::new())
    });
    app.connect_open({
        let opening = opening.clone();
        move |_, files, _| opening.open(files.to_vec())
    });
    app.connect_shutdown(move |_| {
        if let Some(window) = opening.window.get() {
            window.finish();
        }
    });
    app.set_accels_for_action("window.close", &["<Control>w", "<Control>q"]);
    app.set_accels_for_action("win.open", &["<Control>o"]);
    app.set_accels_for_action("win.save", &["<Control>s"]);
    app.set_accels_for_action("win.turn", &["<Control>r"]);
    app.set_accels_for_action("win.settings", &["<Control>comma"]);
    app.run()
}

/// The window comes once it's known whether a crash has to be asked about first, which takes a few milliseconds.
#[derive(Default)]
struct Opening {
    window: OnceCell<Rc<Window>>,
    /// Files that came before the window.
    files: RefCell<Vec<gio::File>>,
    /// Without it, GTK ends an app that has no window.
    hold: Cell<Option<gio::ApplicationHoldGuard>>,
}

impl Opening {
    fn start(self: &Rc<Self>, app: &adw::Application) {
        self.hold.set(Some(app.hold()));
        let (listener, news) = wake();
        let (opening, app) = (self.clone(), app.clone());
        glib::spawn_future_local(async move {
            let reports = gio::spawn_blocking(move || Arc::new(Reports::new(start_say_so(), listener)));
            let reports = reports.await.expect("a panic there ends the app");
            let window = opening.window.get_or_init(|| Window::new(&app, reports, news)).clone();
            window.choose(opening.files.take());
            window.present();
            opening.hold.take();
        });
    }

    fn open(&self, files: Vec<gio::File>) {
        match self.window.get() {
            None => self.files.borrow_mut().extend(files),
            Some(window) => {
                window.choose(files);
                window.present();
            }
        }
    }
}

fn start_say_so() -> Arc<SaySo> {
    let folder = glib::user_config_dir().join(crop_top_app::ID).join(reports_folder());
    SaySo::start(reports_app(), folder.to_string_lossy().into(), Arc::new(Linux::new()))
}
