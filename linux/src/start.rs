use std::cell::{Cell, OnceCell, RefCell};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use crop_top_app::{CropTop, MarksView};
use gtk::{glib, graphene};

use crate::stage::{draw_marks, rect};

/// What will ask for the marks' next place.
enum Next {
    Frame(gtk::TickCallbackId),
    Later(glib::SourceId),
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Start {
        pub core: OnceCell<Arc<CropTop>>,
        /// What to choose pictures with, in the middle.
        pub inside: OnceCell<gtk::Widget>,
        pub view: Cell<MarksView>,
        pub is_held: Cell<bool>,
        pub(super) next: RefCell<Option<Next>>,
        /// When the marks were asked for last, in microseconds.
        pub asked: Cell<Option<i64>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Start {
        const NAME: &'static str = "CropTopStart";
        type Type = super::Start;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("start");
        }
    }

    impl ObjectImpl for Start {
        fn dispose(&self) {
            self.obj().rest();
            if let Some(inside) = self.inside.get() {
                inside.unparent();
            }
        }
    }

    impl WidgetImpl for Start {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.inside.get().map_or((0, 0, -1, -1), |inside| inside.measure(orientation, for_size))
        }

        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(inside) = self.inside.get() {
                inside.allocate(width, height, -1, None);
            }
            self.obj().look();
        }

        fn map(&self) {
            self.parent_map();
            self.obj().look();
        }

        fn unmap(&self) {
            self.obj().rest();
            self.parent_unmap();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            snapshot.push_clip(&graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32));
            let MarksView { place, long, .. } = self.view.get();
            if long > 0.0 {
                draw_marks(snapshot, &rect(place), [long as f32; 2], &widget.color());
            }
            snapshot.pop();
            self.parent_snapshot(snapshot);
        }
    }
}

glib::wrapper! {
    /// The start screen, with the marks of a frame around what is in its middle. Where they are comes from the core.
    pub struct Start(ObjectSubclass<imp::Start>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Start {
    pub fn new(core: &Arc<CropTop>, inside: &impl IsA<gtk::Widget>) -> Self {
        let start: Self = glib::Object::new();
        let imp = start.imp();
        let _ = imp.core.set(core.clone());
        inside.set_parent(&start);
        let _ = imp.inside.set(inside.clone().upcast());
        let pointer = gtk::EventControllerMotion::new();
        for is_held in [true, false] {
            let this = start.downgrade();
            let tell = move || _ = this.upgrade().inspect(|start| start.hold(is_held));
            if is_held {
                pointer.connect_enter(move |_, _, _| tell());
            } else {
                pointer.connect_leave(move |_| tell());
            }
        }
        start.add_controller(pointer);
        start
    }

    /// A picture is held over it, or the mouse.
    pub fn hold(&self, is_held: bool) {
        self.imp().is_held.set(is_held);
        self.look();
    }

    /// Where the marks are now. Also asks when it's time for the next look, but not while nobody sees them.
    pub fn look(&self) {
        let imp = self.imp();
        let (Some(core), Some(inside)) = (imp.core.get(), imp.inside.get()) else { return };
        if !self.is_mapped() || self.width() == 0 {
            return;
        }
        let now = self.frame_clock().map_or_else(glib::monotonic_time, |clock| clock.frame_time());
        let seconds = imp.asked.replace(Some(now)).map_or(0.0, |before| (now - before).max(0) as f64 / 1e6);
        let (stage, inside) =
            ((self.width() as f64, self.height() as f64), (inside.width() as f64, inside.height() as f64));
        let view = core.marks(seconds, stage.0, stage.1, inside.0, inside.1, imp.is_held.get());
        let before = imp.view.replace(view);
        if (before.place, before.long) != (view.place, view.long) {
            self.queue_draw();
        }
        match view.wait {
            None => self.rest(),
            Some(0.0) => {
                if !matches!(*imp.next.borrow(), Some(Next::Frame(_))) {
                    self.rest();
                    let ticks = self.add_tick_callback(|start, _| {
                        start.look();
                        glib::ControlFlow::Continue // `rest` ends it
                    });
                    imp.next.replace(Some(Next::Frame(ticks)));
                }
            }
            Some(wait) => {
                self.rest();
                let this = self.downgrade();
                let later = glib::timeout_add_local_once(Duration::from_secs_f64(wait), move || {
                    if let Some(start) = this.upgrade() {
                        start.imp().next.take(); // this one, which is over
                        start.look();
                    }
                });
                imp.next.replace(Some(Next::Later(later)));
            }
        }
    }

    fn rest(&self) {
        match self.imp().next.take() {
            Some(Next::Frame(ticks)) => ticks.remove(),
            Some(Next::Later(later)) => later.remove(),
            None => {}
        }
    }
}
