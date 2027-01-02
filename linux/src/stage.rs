use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use crop_top_app::{CropTop, FrameView, Rect, Words};
use gtk::{gdk, glib, graphene, gsk};

/// How far beside a corner or an edge a press still counts as on it.
const MOUSE: f64 = 14.0;
const FINGER: f64 = 28.0;

/// The one finger or button there can be: GTK puts two fingers together by itself.
const POINTER: u32 = 0;

type OnMove = Box<dyn Fn(FrameView)>;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use super::*;

    #[derive(Default)]
    pub struct Stage {
        pub core: OnceCell<Arc<CropTop>>,
        pub words: OnceCell<Words>,
        pub texture: RefCell<Option<gdk::Texture>>,
        pub view: Cell<FrameView>,
        /// Asks for the next place with every frame of the screen, and when it did last, in microseconds.
        pub ticks: RefCell<Option<gtk::TickCallbackId>>,
        pub ticked: Cell<i64>,
        pub on_move: RefCell<Option<OnMove>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "CropTopStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("stage");
            // A slider with two directions, for a screen reader.
            class.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    impl ObjectImpl for Stage {}

    impl WidgetImpl for Stage {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // Room for the frame's margins and two corners.
            (120, 120, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(core) = self.core.get() {
                self.obj().put(core.set_room(width as f64, height as f64));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(texture) = &*self.texture.borrow() else { return };
            let widget = self.obj();
            let view = self.view.get();
            let (picture, crop) = (rect(view.picture), rect(view.crop));
            snapshot.push_clip(&graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32));
            let middle = graphene::Point::new(crop.x() + crop.width() / 2.0, crop.y() + crop.height() / 2.0);
            snapshot.translate(&middle);
            snapshot.rotate(view.angle as f32);
            snapshot.translate(&graphene::Point::new(-middle.x(), -middle.y()));
            snapshot.push_opacity(0.25);
            snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &picture);
            snapshot.pop();
            snapshot.push_clip(&crop);
            snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &picture);
            snapshot.pop();

            let line = |x: f32, y: f32, width: f32, height: f32, color: &gdk::RGBA| {
                snapshot.append_color(color, &graphene::Rect::new(x, y, width, height));
            };
            let (left, top, right, bottom) = (crop.x(), crop.y(), crop.x() + crop.width(), crop.y() + crop.height());
            for (x, y, width, height) in [
                (left, top, crop.width(), 1.0),
                (left, bottom - 1.0, crop.width(), 1.0),
                (left, top, 1.0, crop.height()),
                (right - 1.0, top, 1.0, crop.height()),
            ] {
                line(x, y, width, height, &gdk::RGBA::WHITE);
            }
            // On a small crop they don't meet.
            let long = [crop.width() / 3.0, crop.height() / 3.0].map(|third| third.min(28.0));
            draw_marks(snapshot, &crop, long, &widget.color());
            snapshot.pop();
        }
    }
}

/// The marks of the icon, around the corners and that long, across and down.
pub fn draw_marks(snapshot: &gtk::Snapshot, crop: &graphene::Rect, [across, down]: [f32; 2], color: &gdk::RGBA) {
    const THICK: f32 = 5.0;
    let (left, top, right, bottom) = (crop.x(), crop.y(), crop.x() + crop.width(), crop.y() + crop.height());
    let line = |x: f32, y: f32, width: f32, height: f32| {
        snapshot.append_color(color, &graphene::Rect::new(x, y, width, height));
    };
    for (x, wide_x) in [(left - THICK, left - THICK), (right, right - across)] {
        for (y, high_y) in [(top - THICK, top - THICK), (bottom, bottom - down)] {
            line(wide_x, y, across + THICK, THICK);
            line(x, high_y, THICK, down + THICK);
        }
    }
}

pub fn rect(rect: Rect) -> graphene::Rect {
    graphene::Rect::new(rect.x as f32, rect.y as f32, rect.width as f32, rect.height as f32)
}

glib::wrapper! {
    /// The frame to crop in. Where things are comes from the core; this draws them and passes on hands and keys.
    pub struct Stage(ObjectSubclass<imp::Stage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Stage {
    /// `on_move` hears of every movement.
    pub fn new(core: &Arc<CropTop>, words: &Words, on_move: impl Fn(FrameView) + 'static) -> Self {
        let stage: Self = glib::Object::builder()
            .property("focusable", true)
            .property("focus-on-click", true)
            .property("overflow", gtk::Overflow::Hidden)
            .build();
        let imp = stage.imp();
        let _ = imp.core.set(core.clone());
        let _ = imp.words.set(words.clone());
        imp.on_move.replace(Some(Box::new(on_move)));
        // The system's setting for less movement, which can change at any time.
        let settings = stage.settings();
        let tell = {
            let core = core.clone();
            move |settings: &gtk::Settings| core.set_calm(!settings.is_gtk_enable_animations())
        };
        tell(&settings);
        settings.connect_gtk_enable_animations_notify(tell);
        stage.update_property(&[
            gtk::accessible::Property::Label(&words.crop),
            gtk::accessible::Property::Description(&words.how),
            gtk::accessible::Property::ValueMin(0.0),
            gtk::accessible::Property::ValueMax(100.0),
        ]);
        stage.listen_to_hands(core);
        stage.listen_to_keys(core);
        stage
    }

    pub fn show(&self, texture: Option<gdk::Texture>) {
        self.imp().texture.replace(texture);
        self.queue_draw();
        self.settle();
    }

    /// Something else than a hand on it may have moved the frame.
    pub fn settle(&self) {
        self.put(self.core().frame());
    }

    /// Something was saved.
    pub fn nod(&self) {
        self.put(self.core().nod());
    }

    fn core(&self) -> &CropTop {
        self.imp().core.get().expect("set as it's made")
    }

    fn put(&self, view: FrameView) {
        self.keep_gliding(view.gliding);
        let before = self.imp().view.replace(view);
        if before == view {
            return;
        }
        self.queue_draw();
        let is_news = |of: FrameView| (of.width, of.height, of.left, of.top, of.zoom);
        if is_news(before) == is_news(view) {
            return; // only on its way
        }
        self.update_property(&[
            gtk::accessible::Property::ValueNow(view.left as f64),
            gtk::accessible::Property::ValueText(&self.core().crop_place()),
        ]);
        if let Some(on_move) = &*self.imp().on_move.borrow() {
            on_move(view);
        }
    }

    fn keep_gliding(&self, glides: bool) {
        let imp = self.imp();
        if !glides {
            if let Some(ticks) = imp.ticks.take() {
                ticks.remove();
            }
            return;
        }
        if imp.ticks.borrow().is_some() {
            return;
        }
        imp.ticked.set(0);
        let ticks = self.add_tick_callback(|stage, clock| {
            let now = clock.frame_time();
            let before = stage.imp().ticked.replace(now);
            // The first one only says when it began.
            if before > 0 {
                stage.put(stage.core().glide((now - before) as f64 / 1e6));
            }
            glib::ControlFlow::Continue // `put` ends it
        });
        imp.ticks.replace(Some(ticks));
    }

    fn listen_to_hands(&self, core: &Arc<CropTop>) {
        let reach =
            |event: Option<gdk::Event>| match event.and_then(|event| event.device()).map(|device| device.source()) {
                Some(gdk::InputSource::Touchscreen) => FINGER,
                _ => MOUSE,
            };

        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin({
            let (stage, core) = (self.downgrade(), core.clone());
            move |drag, x, y| {
                drag.set_state(gtk::EventSequenceState::Claimed);
                if let Some(stage) = stage.upgrade() {
                    stage.grab_focus();
                    let reach = reach(drag.last_event(drag.current_sequence().as_ref()));
                    stage.put(core.press(POINTER, x, y, reach));
                }
            }
        });
        drag.connect_drag_update({
            let (stage, core) = (self.downgrade(), core.clone());
            move |drag, dx, dy| {
                if let (Some(stage), Some((x, y))) = (stage.upgrade(), drag.start_point()) {
                    stage.put(core.drag(POINTER, x + dx, y + dy));
                }
            }
        });
        let release = {
            let (stage, core) = (self.downgrade(), core.clone());
            move || {
                if let Some(stage) = stage.upgrade() {
                    stage.put(core.release(POINTER));
                }
            }
        };
        drag.connect_drag_end({
            let release = release.clone();
            move |_, _, _| release()
        });
        drag.connect_cancel(move |_, _| release());

        // Two fingers, on the screen or on a touchpad.
        let pinch = gtk::GestureZoom::new();
        let last = std::rc::Rc::new(std::cell::Cell::new(None::<(f64, f64, f64)>));
        pinch.connect_begin({
            let (stage, core, last) = (self.downgrade(), core.clone(), last.clone());
            move |_, _| {
                last.set(None);
                // The first finger alone was moving the picture.
                if let Some(stage) = stage.upgrade() {
                    stage.put(core.release(POINTER));
                }
            }
        });
        pinch.connect_scale_changed({
            let (stage, core) = (self.downgrade(), core.clone());
            move |pinch, scale| {
                let (Some(stage), Some((x, y))) = (stage.upgrade(), pinch.bounding_box_center()) else { return };
                if let Some((from_x, from_y, before)) = last.replace(Some((x, y, scale))) {
                    core.move_by(x - from_x, y - from_y);
                    stage.put(core.zoom_at(x, y, scale / before));
                }
            }
        });
        pinch.group_with(&drag);

        let pointer = gtk::EventControllerMotion::new();
        pointer.connect_motion({
            let (stage, core) = (self.downgrade(), core.clone());
            move |pointer, x, y| {
                let Some(stage) = stage.upgrade() else { return };
                // While a button is held, the pointer keeps the look it had.
                if pointer.current_event_state().contains(gdk::ModifierType::BUTTON1_MASK) {
                    return;
                }
                let look = match core.grip(x, y, MOUSE)[..] {
                    [0, 0] => "grab",
                    [_, 0] => "ew-resize",
                    [0, _] => "ns-resize",
                    [across, down] if across == down => "nwse-resize",
                    _ => "nesw-resize",
                };
                stage.set_cursor_from_name(Some(look));
            }
        });

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.connect_scroll({
            let (stage, core) = (self.downgrade(), core.clone());
            move |wheel, dx, dy| {
                let Some(stage) = stage.upgrade() else { return glib::Propagation::Proceed };
                let zooms = wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
                if wheel.unit() == gdk::ScrollUnit::Surface && !zooms {
                    stage.put(core.move_by(-dx, -dy));
                } else {
                    // 20 percent for each notch, or for 50 units of a touchpad.
                    let notches = if wheel.unit() == gdk::ScrollUnit::Surface { dy / 50.0 } else { dy };
                    let at = wheel.current_event().and_then(|event| event.position());
                    let native = stage.native();
                    let at = at.zip(native).and_then(|((x, y), native)| {
                        // Events count from the edge of the surface, which lies outside of the window's shadow.
                        let (left, top) = native.surface_transform();
                        let at = graphene::Point::new((x - left) as f32, (y - top) as f32);
                        native.compute_point(&stage, &at)
                    });
                    if let Some(at) = at {
                        stage.put(core.zoom_at(at.x() as f64, at.y() as f64, 1.2_f64.powf(-notches)));
                    }
                }
                glib::Propagation::Stop
            }
        });

        self.add_controller(drag);
        self.add_controller(pinch);
        self.add_controller(pointer);
        self.add_controller(wheel);
    }

    fn listen_to_keys(&self, core: &Arc<CropTop>) {
        let keys = gtk::EventControllerKey::new();
        let (stage, core) = (self.downgrade(), core.clone());
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(stage) = stage.upgrade() else { return glib::Propagation::Proceed };
            if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let resize = state.contains(gdk::ModifierType::SHIFT_MASK);
            // 10 percent for each press.
            let zoom = |times| core.zoom_to(core.frame().zoom * times);
            let view = match key {
                gdk::Key::Left | gdk::Key::KP_Left => core.nudge(-1.0, 0.0, resize),
                gdk::Key::Right | gdk::Key::KP_Right => core.nudge(1.0, 0.0, resize),
                gdk::Key::Up | gdk::Key::KP_Up => core.nudge(0.0, -1.0, resize),
                gdk::Key::Down | gdk::Key::KP_Down => core.nudge(0.0, 1.0, resize),
                gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => zoom(1.1),
                gdk::Key::minus | gdk::Key::KP_Subtract => zoom(1.0 / 1.1),
                _ => return glib::Propagation::Proceed,
            };
            stage.put(view);
            glib::Propagation::Stop
        });
        self.add_controller(keys);
    }
}
