//! The finished files: what became of each picture, and ways to take it along.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use crop_top_app::{CropTop, Outcome, Words};
use gtk::{gdk, gio};

use crate::picture::texture;
use crate::settings::{after, column, warning};

/// The longer side of a thumbnail, on the screen. Its picture has twice as many pixels, for sharp screens.
const THUMBNAIL: i32 = 60;

/// What the buttons on a result do.
pub trait Actions {
    fn save(&self, id: u32, name: &str);
    fn look(&self, id: u32);
}

pub struct Results {
    pub widget: gtk::Box,
    core: Arc<CropTop>,
    words: Rc<Words>,
    actions: Rc<dyn Actions>,
    rows: RefCell<Vec<Row>>,
}

struct Row {
    outcome: Outcome,
    widget: gtk::Box,
    /// All that can be done with a finished file.
    buttons: Vec<gtk::Button>,
}

impl Results {
    pub fn new(core: &Arc<CropTop>, words: &Rc<Words>, actions: Rc<dyn Actions>) -> Self {
        Self { widget: column(12), core: core.clone(), words: words.clone(), actions, rows: RefCell::default() }
    }

    pub fn show(&self, outcomes: &[Outcome], outdated: bool, with_names: bool) {
        let mut rows = self.rows.borrow_mut();
        let is_same = |row: &Row, outcome: &Outcome| row.outcome == *outcome;
        // They come one after the other, or all are new.
        let kept = rows.iter().zip(outcomes).take_while(|(row, outcome)| is_same(row, outcome)).count();
        for row in rows.drain(kept..) {
            self.widget.remove(&row.widget);
        }
        for outcome in &outcomes[kept..] {
            let row = self.row(outcome, with_names);
            self.widget.append(&row.widget);
            rows.push(row);
        }
        for row in rows.iter() {
            row.widget.set_opacity(if outdated { 0.5 } else { 1.0 });
            row.buttons.iter().for_each(|button| button.set_sensitive(!outdated));
        }
    }

    /// The finished files that can be seen now.
    pub fn done(&self) -> Vec<u32> {
        self.rows.borrow().iter().filter(|row| row.outcome.is_done).map(|row| row.outcome.id).collect()
    }

    fn row(&self, outcome: &Outcome, with_name: bool) -> Row {
        let widget = column(6);
        let mut buttons = Vec::new();
        if outcome.is_done {
            let line = gtk::Box::builder().spacing(12).build();
            let thumbnail = self.thumbnail(outcome.id);
            line.append(&thumbnail);
            let facts = column(0);
            facts.set_hexpand(true);
            facts.set_valign(gtk::Align::Center);
            if with_name {
                facts.append(&text(&outcome.name, &["caption", "dim-label"]));
            }
            facts.append(&text(&outcome.facts, &["heading", "numeric"]));
            if let Some(meets) = &outcome.meets {
                facts.append(&text(meets, &["caption", "dim-label"]));
            }
            line.append(&facts);
            let save = gtk::Button::builder().label(&self.words.save).valign(gtk::Align::Center).build();
            // With several, "Save all" is the one that stands out.
            save.set_css_classes(if with_name { &["pill-like"] } else { &["suggested-action", "pill-like"] });
            save.connect_clicked({
                let (actions, id, name) = (self.actions.clone(), outcome.id, outcome.name.clone());
                move |_| actions.save(id, &name)
            });
            line.append(&save);
            widget.append(&line);
            buttons.extend([thumbnail, save]);
        }
        for warning_text in &outcome.warnings {
            let label = warning();
            label.set_label(warning_text);
            label.set_visible(true);
            widget.append(&label);
        }
        for note in &outcome.notes {
            widget.append(&text(note, &["caption", "dim-label"]));
        }
        Row { outcome: outcome.clone(), widget, buttons }
    }

    /// It opens the picture, and can be dragged into another program.
    fn thumbnail(&self, id: u32) -> gtk::Button {
        let picture = gtk::Image::builder().pixel_size(THUMBNAIL).build();
        let button = gtk::Button::builder()
            .child(&picture)
            .tooltip_text(&self.words.look)
            .css_classes(["look"])
            .valign(gtk::Align::Center)
            .build();
        button.connect_clicked({
            let actions = self.actions.clone();
            move |_| actions.look(id)
        });
        let drag = gtk::DragSource::new();
        drag.connect_prepare({
            let core = self.core.clone();
            move |_, _, _| {
                let file = gio::File::for_path(core.hand_out(id)?);
                Some(gdk::ContentProvider::for_value(&gdk::FileList::from_array(&[file]).to_value()))
            }
        });
        button.add_controller(drag);
        let (core, show) = (self.core.clone(), picture.clone());
        after(
            move || core.picture(id, THUMBNAIL as u32 * 2),
            move |pixels| show.set_paintable(pixels.map(|pixels| texture(&pixels)).as_ref()),
        );
        button
    }
}

fn text(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .css_classes(classes)
        .build()
}
