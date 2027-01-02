//! Whether a crash report may be sent, the choice for later ones, and a problem in somebody's own words.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use crop_top_app::{Reports, ReportsPage, ReportsState, Words};
use gtk::gio;
use say_so::Reporting;

use crate::settings::{column, tell, warning};

pub struct ReportsDialog {
    dialog: adw::Dialog,
    title: adw::WindowTitle,
    both: gtk::Box,
    /// The page, below what couldn't be saved.
    content: RefCell<gtk::Box>,
    not_kept: gtk::Label,
    reports: Arc<Reports>,
    words: Rc<Words>,
    shown: RefCell<Option<ReportsPage>>,
    /// The choice as the settings show it, to tell a new one from being shown. The controls say both in the same way.
    reporting: Rc<Cell<Reporting>>,
    choices: RefCell<Vec<(Reporting, gtk::CheckButton)>>,
}

impl ReportsDialog {
    pub fn new(reports: &Arc<Reports>, words: &Rc<Words>) -> Self {
        let not_kept = warning();
        let content = column(18);
        let both = column(12);
        both.set_margin_top(6);
        both.set_margin_bottom(24);
        both.set_margin_start(18);
        both.set_margin_end(18);
        both.append(&not_kept);
        both.append(&content);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&both)
            .build();
        let title = adw::WindowTitle::new("", "");
        let whole = adw::ToolbarView::builder().content(&scrolled).build();
        whole.add_top_bar(&adw::HeaderBar::builder().title_widget(&title).build());
        // A line with a report's number fits, which is the longest that every report has.
        let dialog = adw::Dialog::builder().content_width(560).child(&whole).can_close(false).build();
        // Closing it is an answer too, and what comes after it is for the core to say.
        dialog.connect_close_attempt({
            let reports = reports.clone();
            move |_| reports.close_page()
        });
        Self {
            dialog,
            title,
            both,
            content: RefCell::new(content),
            not_kept,
            reports: reports.clone(),
            words: words.clone(),
            shown: RefCell::default(),
            reporting: Rc::new(Cell::new(Reporting::Ask)),
            choices: RefCell::default(),
        }
    }

    pub fn show(&self, window: &adw::ApplicationWindow, state: &ReportsState) {
        let words = &self.words;
        let not_kept = format!("{}. {}", words.not_kept, words.not_kept_text);
        tell(&self.not_kept, state.not_saved.then_some(not_kept.as_str()));
        self.reporting.set(state.reporting);
        let before = self.shown.replace(state.page.clone());
        if before != state.page {
            self.choices.take();
            let old = self.content.replace(column(18));
            self.both.append(&*self.content.borrow());
            match &state.page {
                Some(page) => self.build(page, state),
                None => self.dialog.force_close(),
            }
            // Last, as the button that was pressed would take the focus along to nowhere.
            self.both.remove(&old);
            if before.is_none() {
                self.dialog.present(Some(window));
            }
        }
        for (reporting, choice) in &*self.choices.borrow() {
            choice.set_active(*reporting == state.reporting);
        }
    }

    /// Each puts the keyboard where Enter pressed twice sends nothing.
    fn build(&self, page: &ReportsPage, state: &ReportsState) {
        let words = &self.words;
        match page {
            ReportsPage::Settings => self.build_settings(),
            ReportsPage::Crash { report } => self.build_crash(report, state),
            ReportsPage::Problem { text } => self.build_problem(text),
            ReportsPage::CheckProblem { report } => {
                self.set_title(&words.check_title);
                let back = self.button(&words.back, Reports::close_page);
                self.append(&beside([&back, &self.button(&words.send, Reports::send_problem)]));
                self.whole_report(report);
                back.grab_focus();
            }
            ReportsPage::Sent { number, mail, to_copy } => self.build_sent(number, mail, to_copy),
            ReportsPage::TooLate => {
                self.set_title(&words.too_late);
                self.append(&text(&words.too_late_text));
                let done = self.button(&words.done, Reports::close_page);
                self.append(&done);
                done.grab_focus();
            }
        }
    }

    fn build_settings(&self) {
        let words = &self.words;
        self.set_title(&words.settings);
        let crashes =
            adw::PreferencesGroup::builder().title(&words.after_a_crash).description(&words.report_text).build();
        let mut first = None::<gtk::CheckButton>;
        let all = [(Reporting::Ask, &words.ask), (Reporting::Always, &words.always), (Reporting::Never, &words.never)];
        for (reporting, name) in all {
            let choice = gtk::CheckButton::builder().valign(gtk::Align::Center).build();
            choice.set_group(first.as_ref());
            first.get_or_insert_with(|| choice.clone());
            let row = adw::ActionRow::builder().title(name).activatable_widget(&choice).build();
            row.add_prefix(&choice);
            crashes.add(&row);
            let (reports, shown) = (self.reports.clone(), self.reporting.clone());
            choice.connect_toggled(move |choice| {
                if choice.is_active() && shown.get() != reporting {
                    shown.set(reporting);
                    reports.set_reporting(reporting);
                }
            });
            self.choices.borrow_mut().push((reporting, choice));
        }
        self.append(&crashes);
        self.append(&self.button(&words.report_a_problem, Reports::report_problem));
    }

    fn build_crash(&self, report: &str, state: &ReportsState) {
        let words = &self.words;
        self.set_title(&words.crash_title);
        self.append(&text(&words.crash_text));
        let note = adw::EntryRow::builder().title(&words.note).build();
        let more = adw::PreferencesGroup::builder().description(&words.note_text).build();
        more.add(&note);
        let always = adw::SwitchRow::builder().title(&words.always_from_now_on).build();
        if state.reporting == Reporting::Always {
            more.add(&adw::ActionRow::builder().title(&words.why_asked).build());
        } else {
            more.add(&always);
        }
        let too_long = warning();
        note.connect_changed({
            let (reports, too_long, words) = (self.reports.clone(), too_long.clone(), words.clone());
            move |note| tell(&too_long, reports.is_too_long(note.text().into()).then_some(words.too_long.as_str()))
        });
        let send = self.button(&words.send, {
            let note = note.clone();
            move |reports| reports.send_crash(note.text().into(), always.is_active())
        });
        self.append(&more);
        self.append(&too_long);
        self.append(&beside([&self.button(&words.dont_send, Reports::close_page), &send]));
        self.whole_report(report);
        note.grab_focus();
    }

    fn build_problem(&self, words_so_far: &str) {
        let words = &self.words;
        self.set_title(&words.problem_question);
        let typed = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            // So that Tab goes on to the next control.
            .accepts_tab(false)
            .top_margin(12)
            .bottom_margin(12)
            .left_margin(12)
            .right_margin(12)
            .build();
        typed.update_property(&[gtk::accessible::Property::Label(&words.problem_question)]);
        // One of its own, or a long text would be typed out of sight. About five lines, as more than one is welcome.
        let field = gtk::ScrolledWindow::builder().child(&typed).min_content_height(120).css_classes(["card"]).build();
        let text_of = |typed: &gtk::TextBuffer| typed.text(&typed.start_iter(), &typed.end_iter(), false).to_string();
        let next = self.button(&words.next, {
            let typed = typed.buffer();
            move |reports| reports.check_problem(text_of(&typed))
        });
        let too_long = warning();
        let look_at = {
            // Weak, as the button knows the text as well: they would keep each other for as long as the app runs.
            let (reports, next, too_long, words) =
                (self.reports.clone(), next.downgrade(), too_long.clone(), words.clone());
            move |typed: &gtk::TextBuffer| {
                let text = text_of(typed);
                if let Some(next) = next.upgrade() {
                    next.set_sensitive(!text.trim().is_empty());
                }
                tell(&too_long, reports.is_too_long(text).then_some(words.too_long.as_str()));
            }
        };
        typed.buffer().set_text(words_so_far);
        look_at(&typed.buffer());
        typed.buffer().connect_changed(look_at);
        self.append(&field);
        self.append(&too_long);
        self.append(&text(&words.problem_text));
        self.append(&beside([&self.button(&words.back, Reports::close_page), &next]));
        typed.grab_focus();
    }

    fn build_sent(&self, number: &str, mail: &str, to_copy: &str) {
        let words = &self.words;
        self.set_title(&words.thanks);
        self.append(&text(&words.thanks_text));
        self.append(&to_the_letter(number));
        let no_mail = warning();
        let write = gtk::Button::builder().label(&words.write).halign(gtk::Align::Start).build();
        write.connect_clicked({
            let (no_mail, mail, words) = (no_mail.clone(), mail.to_owned(), words.clone());
            move |write| {
                let window = write.root().and_downcast::<gtk::Window>();
                let (no_mail, words) = (no_mail.clone(), words.clone());
                gtk::UriLauncher::new(&mail).launch(window.as_ref(), gio::Cancellable::NONE, move |opened| {
                    // Closing the desktop's question which app to take is no mistake.
                    let is_missing = opened.is_err_and(|error| !error.matches(gtk::DialogError::Dismissed));
                    tell(&no_mail, is_missing.then_some(words.no_mail.as_str()));
                });
            }
        });
        let copy = gtk::Button::builder().label(&words.copy).halign(gtk::Align::Start).build();
        copy.connect_clicked({
            let (words, to_copy) = (words.clone(), to_copy.to_owned());
            move |copy| {
                copy.clipboard().set_text(&to_copy);
                copy.set_label(&words.copied);
            }
        });
        self.append(&write);
        self.append(&no_mail);
        self.append(&copy);
        self.append(&self.button(&words.done, Reports::close_page));
        copy.grab_focus();
    }

    fn append(&self, widget: &impl IsA<gtk::Widget>) {
        self.content.borrow().append(widget);
    }

    fn set_title(&self, title: &str) {
        self.title.set_title(title);
        self.dialog.set_title(title);
    }

    fn whole_report(&self, report: &str) {
        let heading = gtk::Label::builder()
            .label(&self.words.whole_report)
            .accessible_role(gtk::AccessibleRole::Heading)
            .css_classes(["heading"])
            .xalign(0.0)
            .build();
        self.append(&heading);
        let card = column(0);
        card.set_css_classes(&["card", "roomy"]);
        card.append(&to_the_letter(report));
        self.append(&card);
    }

    fn button(&self, label: &str, act: impl Fn(&Reports) + 'static) -> gtk::Button {
        let button = gtk::Button::builder().label(label).halign(gtk::Align::Start).build();
        let reports = self.reports.clone();
        button.connect_clicked(move |_| act(&reports));
        button
    }
}

fn beside(buttons: [&gtk::Button; 2]) -> gtk::Box {
    let row = gtk::Box::builder().spacing(8).build();
    buttons.iter().for_each(|button| row.append(*button));
    row
}

fn text(words: &str) -> gtk::Label {
    gtk::Label::builder().label(words).wrap(true).xalign(0.0).build()
}

/// What is sent, or a report's number.
fn to_the_letter(message: &str) -> gtk::Label {
    // Pango adds a hyphen where it breaks a word, which would look like a part of the number.
    let attributes = gtk::pango::AttrList::new();
    attributes.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
    gtk::Label::builder()
        .label(message)
        .css_classes(["monospace", "caption"])
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .attributes(&attributes)
        .xalign(0.0)
        .build()
}
