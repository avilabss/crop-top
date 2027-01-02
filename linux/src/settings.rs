//! What to make of the picture: its shape, size, file size and format.

use std::sync::Arc;

use adw::prelude::*;
use crop_top_app::{CropTop, Field, FieldState, FileUnit, Format, SHAPES, SettingsState, Shape, Unit, Words};
use gtk::glib;

/// The longer side of the little drawing on a shape's button.
const DRAWING: f64 = 20.0;

/// Of buttons beside each other, where there is room.
const COLUMNS: i32 = 4;

pub struct Settings {
    pub widget: gtk::Box,
    partly: gtk::Label,
    shapes: Vec<(Option<Shape>, Chip)>,
    formats: Vec<(Format, Chip)>,
    more: gtk::Revealer,
    unit: gtk::DropDown,
    file_unit: gtk::DropDown,
    print: gtk::Expander,
    fields: Vec<(Field, Entry)>,
    /// The grids of buttons, and the rows of fields with the unit that ends each.
    grids: Vec<gtk::Grid>,
    rows: [(gtk::Grid, gtk::Widget); 2],
}

impl Settings {
    pub fn new(core: &Arc<CropTop>, words: &Words) -> Self {
        let widget = column(20);
        let partly = warning();
        widget.append(&partly);

        let mut shapes = Vec::new();
        for shape in std::iter::once(None).chain(SHAPES.map(Some)) {
            let name = shape.map_or(words.any_shape.clone(), |shape| format!("{} × {}", shape.across, shape.down));
            let chip = Chip::new(&name, Some(&drawing(shape)), {
                let core = core.clone();
                move || core.choose_shape(shape)
            });
            shapes.push((shape, chip));
        }
        let shape_grid = grid_of(shapes.iter().map(|(_, chip)| &chip.0));
        widget.append(&group(&words.shape, &[shape_grid.upcast_ref()]));

        let width = Entry::new(core, Field::Width, &words.width);
        let height = Entry::new(core, Field::Height, &words.height);
        let names = [words.pixels.as_str(), "mm", "cm", words.inches.as_str()];
        let unit = choice(&names, {
            let core = core.clone();
            move |index| core.choose_unit(Unit::ALL[index])
        });
        let dpi = Entry::new(core, Field::Dpi, &words.resolution);
        let print = gtk::Expander::builder().label(&words.print).child(&dpi.widget).build();
        print.add_css_class("dim-label");
        let sides = beside(&width.widget, "×", &height.widget, labelled(&words.unit, &unit));
        widget.append(&group(
            &words.size,
            &[sides.0.upcast_ref(), &width.problem, &height.problem, print.upcast_ref(), &dpi.problem],
        ));

        let min = Entry::new(core, Field::MinSize, &words.at_least);
        let max = Entry::new(core, Field::MaxSize, &words.at_most);
        let file_unit = choice(&["KB", "MB"], {
            let core = core.clone();
            move |index| core.choose_file_unit([FileUnit::Kb, FileUnit::Mb][index])
        });
        let limits = beside(&min.widget, "–", &max.widget, labelled(&words.unit, &file_unit));
        widget.append(&group(&words.file_size, &[limits.0.upcast_ref(), &min.problem, &max.problem]));

        let formats: Vec<(Format, Chip)> = Format::ALL
            .map(|format| {
                let core = core.clone();
                (format, Chip::new(format.name(), None, move || core.choose_format(format)))
            })
            .into();
        let (common, others) = formats.split_at(Format::COMMON);
        let others = grid_of(others.iter().map(|(_, chip)| &chip.0));
        let more = gtk::Revealer::builder().child(&others).build();
        let open = gtk::ToggleButton::with_label(&words.more);
        open.add_css_class("chip");
        open.bind_property("active", &more, "reveal-child").bidirectional().build();
        let common = grid_of(common.iter().map(|(_, chip)| &chip.0).chain([&open]));
        widget.append(&group(&words.format, &[common.upcast_ref(), more.upcast_ref()]));

        let fields = vec![
            (Field::Width, width),
            (Field::Height, height),
            (Field::Dpi, dpi),
            (Field::MinSize, min),
            (Field::MaxSize, max),
        ];
        let (grids, rows) = (vec![shape_grid, common, others], [sides, limits]);
        Self { widget, partly, shapes, formats, more, unit, file_unit, print, fields, grids, rows }
    }

    /// Two buttons in a row instead of four and the units below their fields, for large letters in a narrow window.
    pub fn tighten(&self, is_tight: bool) {
        for grid in &self.grids {
            let mut next = grid.first_child();
            for index in 0.. {
                let Some(chip) = next else { break };
                place(grid, &chip, index, if is_tight { 2 } else { COLUMNS });
                next = chip.next_sibling();
            }
        }
        for (row, unit) in &self.rows {
            place(row, unit, 3, if is_tight { 3 } else { 4 }); // the fourth thing in the row
        }
    }

    pub fn show(&self, state: &SettingsState, partly: Option<&str>) {
        tell(&self.partly, partly);
        for (shape, chip) in &self.shapes {
            chip.press(!state.sides_say_the_shape && *shape == state.shape);
        }
        for (index, (format, chip)) in self.formats.iter().enumerate() {
            let is_chosen = *format == state.format;
            chip.press(is_chosen);
            if is_chosen && index >= Format::COMMON {
                self.more.set_reveal_child(true);
            }
        }
        // Choosing what is chosen already tells nobody.
        let place = |all: &[Unit]| all.iter().position(|unit| *unit == state.unit).unwrap_or(0);
        self.unit.set_selected(place(&Unit::ALL) as u32);
        self.file_unit.set_selected((state.file_unit == FileUnit::Mb).into());
        if state.dpi.problem.is_some() {
            self.print.set_expanded(true);
        }
        for (field, entry) in &self.fields {
            entry.show(match field {
                Field::Width => &state.width,
                Field::Height => &state.height,
                Field::Dpi => &state.dpi,
                Field::MinSize => &state.min,
                Field::MaxSize => &state.max,
            });
        }
    }
}

/// A button that stays pressed for as long as its choice holds.
struct Chip(gtk::ToggleButton);

impl Chip {
    fn new(name: &str, drawing: Option<&gtk::Widget>, choose: impl Fn() + 'static) -> Self {
        let content = column(4);
        content.set_valign(gtk::Align::Center);
        if let Some(drawing) = drawing {
            content.append(drawing);
        }
        content.append(&gtk::Label::new(Some(name)));
        let button = gtk::ToggleButton::builder().child(&content).hexpand(true).css_classes(["chip"]).build();
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        button.connect_clicked(move |button| {
            // Which one is pressed is for the core to say, also when it's the one that was pressed already.
            button.set_active(true);
            choose();
        });
        Self(button)
    }

    fn press(&self, is_chosen: bool) {
        self.0.set_active(is_chosen);
    }
}

/// The shape itself, in a square that keeps all buttons the same height.
fn drawing(shape: Option<Shape>) -> gtk::Widget {
    let (across, down) = shape.map_or((1.0, 1.0), |shape| (shape.across as f64, shape.down as f64));
    let side = |length: f64| (length / across.max(down) * DRAWING).round() as i32;
    let outline = gtk::Box::builder()
        .width_request(side(across))
        .height_request(side(down))
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes([if shape.is_some() { "shape" } else { "any-shape" }])
        .build();
    let square = gtk::CenterBox::builder().height_request(DRAWING as i32).build();
    square.set_center_widget(Some(&outline));
    square.upcast()
}

struct Entry {
    widget: gtk::Widget,
    entry: gtk::Entry,
    problem: gtk::Widget,
    problem_text: gtk::Label,
}

impl Entry {
    fn new(core: &Arc<CropTop>, field: Field, name: &str) -> Self {
        // Wide enough for five digits, and it takes what room there is.
        let entry = gtk::Entry::builder().width_chars(5).hexpand(true).input_purpose(gtk::InputPurpose::Number).build();
        entry.add_css_class("numeric");
        let core = core.clone();
        entry.connect_changed(move |entry| core.type_text(field, entry.text().into()));
        let problem_text = warning();
        Self { widget: labelled(name, &entry), problem: problem_text.clone().upcast(), entry, problem_text }
    }

    fn show(&self, state: &FieldState) {
        // Only what a link brought: what somebody types is there already, and setting it would move the cursor.
        if self.entry.text() != state.text {
            self.entry.set_text(&state.text);
        }
        self.entry.set_placeholder_text(Some(&state.hint));
        tell(&self.problem_text, state.problem.as_deref());
        let is_wrong = state.problem.is_some();
        if is_wrong {
            self.entry.add_css_class("error")
        } else {
            self.entry.remove_css_class("error")
        }
        self.entry.update_state(&[gtk::accessible::State::Invalid(match is_wrong {
            true => gtk::AccessibleInvalidState::True,
            false => gtk::AccessibleInvalidState::False,
        })]);
    }
}

fn choice(names: &[&str], choose: impl Fn(usize) + 'static) -> gtk::DropDown {
    let list = gtk::DropDown::from_strings(names);
    list.connect_selected_notify(move |list| choose(list.selected() as usize));
    list
}

/// With its name above it, which also is its name for a screen reader.
fn labelled(name: &str, control: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>)) -> gtk::Widget {
    let label = gtk::Label::builder().label(name).xalign(0.0).css_classes(["caption", "dim-label"]).build();
    control.update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
    let both = column(4);
    both.append(&label);
    both.append(control);
    both.upcast()
}

/// Two fields, a sign between them, and their unit, which comes back too.
fn beside(first: &gtk::Widget, sign: &str, second: &gtk::Widget, unit: gtk::Widget) -> (gtk::Grid, gtk::Widget) {
    let sign = gtk::Label::builder().label(sign).valign(gtk::Align::End).css_classes(["dim-label", "between"]).build();
    let row = gtk::Grid::builder().row_spacing(8).column_spacing(8).build();
    for (column, widget) in [first, sign.upcast_ref(), second, &unit].into_iter().enumerate() {
        row.attach(widget, column as i32, 0, 1, 1);
    }
    (row, unit)
}

fn grid_of<'a>(chips: impl Iterator<Item = &'a gtk::ToggleButton>) -> gtk::Grid {
    let grid = gtk::Grid::builder().row_spacing(6).column_spacing(6).column_homogeneous(true).build();
    for (index, chip) in chips.enumerate() {
        grid.attach(chip, index as i32 % COLUMNS, index as i32 / COLUMNS, 1, 1);
    }
    grid
}

/// Moves what is in the grid already to where it comes with that many in a row.
fn place(grid: &gtk::Grid, widget: &gtk::Widget, index: i32, columns: i32) {
    let place = grid.layout_manager().map(|layout| layout.layout_child(widget)).and_downcast::<gtk::GridLayoutChild>();
    let place = place.expect("a grid keeps the place of each child");
    place.set_column(index % columns);
    place.set_row(index / columns);
}

fn group(name: &str, all: &[&gtk::Widget]) -> gtk::Box {
    let group = column(8);
    let heading = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .css_classes(["heading"])
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    group.append(&heading);
    all.iter().for_each(|widget| group.append(*widget));
    group
}

pub fn column(spacing: i32) -> gtk::Box {
    gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(spacing).build()
}

/// A button that is never wider than its longest word.
pub fn wrapping(button: gtk::Button) -> gtk::Button {
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_wrap(true);
        label.set_justify(gtk::Justification::Center);
    }
    button
}

pub fn warning() -> gtk::Label {
    gtk::Label::builder().wrap(true).xalign(0.0).visible(false).css_classes(["warning", "caption"]).build()
}

/// Shows a text, and reads it to who can't see it. The label hides when there is none.
pub fn tell(label: &gtk::Label, text: Option<&str>) {
    let text = text.unwrap_or_default();
    if label.label() == text {
        return;
    }
    label.set_label(text);
    label.set_visible(!text.is_empty());
    if !text.is_empty() {
        label.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

/// Later on, on the thread for the screen, with what a slow piece of work found.
pub fn after<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(T) + 'static) {
    let work = gtk::gio::spawn_blocking(work);
    glib::spawn_future_local(async move { then(work.await.expect("a panic there ends the app")) });
}
