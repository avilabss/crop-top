use std::fmt::Display;

use serde::Deserialize;

macro_rules! words {
    ($($name:ident),* $(,)?) => {
        /// Every word the apps show, but for the names of units and formats that are the same in all languages. A word
        /// that is missing from a language's file is found by the tests.
        #[derive(Clone, Debug, PartialEq, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
        pub struct Words { $(pub $name: String,)* }
    };
}

words!(
    // The empty app
    choose_pictures,
    drop_here,
    private,
    photos,
    files,
    paste_picture,
    // The frame
    crop,
    crop_place,
    crop_left,
    crop_right,
    crop_up,
    crop_down,
    crop_wider,
    crop_narrower,
    crop_taller,
    crop_shorter,
    how,
    zoom,
    turn,
    other_pictures,
    // The settings
    shape,
    any_shape,
    size,
    width,
    height,
    unit,
    pixels,
    inches,
    auto,
    print,
    resolution,
    file_size,
    at_least,
    at_most,
    any,
    format,
    more,
    copy_link,
    link_copied,
    link_partly,
    paste_link,
    no_link,
    wrong_number,
    wrong_whole_number,
    too_close,
    // The results
    working,
    working_on,
    save,
    save_all,
    changed_meanwhile,
    save_to_photos,
    save_to_files,
    no_photos_access,
    saved,
    saved_all,
    share,
    look,
    close,
    result,
    meets,
    up_to,
    no_less_than,
    padded,
    clean,
    hidden_place,
    hidden_taken,
    hidden_camera,
    hidden_gone,
    enlarged,
    cut_short,
    too_small,
    too_small_other,
    too_large_format,
    too_much_memory,
    fewer_colours,
    no_resolution,
    too_large,
    cant_read,
    cant_read_heic,
    cant_read_heic_windows,
    too_many_pixels,
    failed,
    not_saved,
    is_the_original,
    file_exists,
    // The menu
    menu,
    open,
    about,
    source,
    licences,
    credit,
    quit,
    // Desktops
    copy_picture,
    picture_copied,
    show_file,
    pasted,
    all_pictures,
    // Crashes and problems. On Apple's systems Say So can't always tell when a crash was, so the choice has a text of its own.
    settings,
    after_a_crash,
    report_text,
    report_text_apple,
    ask,
    always,
    never,
    report_a_problem,
    crash_title,
    crash_text,
    note,
    note_text,
    always_from_now_on,
    why_asked,
    dont_send,
    send,
    whole_report,
    problem_question,
    problem_text,
    too_long,
    next,
    back,
    check_title,
    thanks,
    thanks_text,
    write,
    no_mail,
    copy,
    copied,
    too_late,
    too_late_text,
    not_kept,
    not_kept_text,
    done,
    ok,
);

impl Words {
    pub fn english() -> Self {
        let mut words: Self = serde_json::from_str(include_str!("text/en.json")).expect("a test reads this file");
        words.about = fill(&words.about, &[("app", &crate::NAME)]);
        words.no_photos_access = fill(&words.no_photos_access, &[("app", &crate::NAME)]);
        words.write = fill(&words.write, &[("contact", &env!("APP_CONTACT"))]);
        words
    }
}

/// Puts values into the places marked with their names, such as `{width}`.
pub(crate) fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    values.iter().fold(text.to_owned(), |text, (name, value)| text.replace(&format!("{{{name}}}"), &value.to_string()))
}

/// In thousands of bytes, the stricter reading of KB and the one phones show.
pub(crate) fn size(bytes: u64) -> String {
    if bytes < 1_000_000 { format!("{:.1} KB", bytes as f64 / 1e3) } else { format!("{:.2} MB", bytes as f64 / 1e6) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_all_there() {
        assert_eq!(Words::english().save, "Save");
    }
}
