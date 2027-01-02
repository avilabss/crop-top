use std::fmt;

use crop_top_core::{FileUnit as CoreUnit, Limits};
use serde::{Deserialize, Serialize};

use crate::words::{Words, fill};

/// Width to height. Upright ones first, which is how phones are held. Links name them, so none may go.
pub const SHAPES: [Shape; 10] = [
    Shape::new(1, 1),
    Shape::new(4, 5),
    Shape::new(5, 7),
    Shape::new(3, 4),
    Shape::new(2, 3),
    Shape::new(35, 45),
    Shape::new(9, 16),
    Shape::new(4, 3),
    Shape::new(3, 2),
    Shape::new(16, 9),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Shape {
    pub across: u32,
    pub down: u32,
}

impl Shape {
    const fn new(across: u32, down: u32) -> Self {
        Self { across, down }
    }

    fn ratio(self) -> f64 {
        self.across as f64 / self.down as f64
    }
}

/// As links name it.
impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}x{}", self.across, self.down)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Unit {
    #[default]
    Pixels,
    Millimetres,
    Centimetres,
    Inches,
}

impl Unit {
    pub const ALL: [Self; 4] = [Self::Pixels, Self::Millimetres, Self::Centimetres, Self::Inches];

    /// How many inches one of it is. Pixels have none.
    pub(crate) fn inches(self) -> Option<f64> {
        match self {
            Self::Pixels => None,
            Self::Millimetres => Some(1.0 / 25.4),
            Self::Centimetres => Some(1.0 / 2.54),
            Self::Inches => Some(1.0),
        }
    }

    fn in_link(self) -> &'static str {
        match self {
            Self::Pixels => "px",
            Self::Millimetres => "mm",
            Self::Centimetres => "cm",
            Self::Inches => "in",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum FileUnit {
    #[default]
    Kb,
    Mb,
}

impl FileUnit {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Kb => "KB",
            Self::Mb => "MB",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Format {
    #[default]
    Jpeg,
    Png,
    WebP,
    Avif,
    Gif,
    Tiff,
    Bmp,
    Ico,
    JpegXl,
}

impl Format {
    /// How many of all are the ones people are asked for. They stand in front, the rest behind "More".
    pub const COMMON: usize = 3;
    pub const ALL: [Self; 9] =
        [Self::Jpeg, Self::Png, Self::WebP, Self::Avif, Self::Gif, Self::Tiff, Self::Bmp, Self::Ico, Self::JpegXl];

    pub fn name(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::WebP => "WebP",
            Self::Avif => "AVIF",
            Self::Gif => "GIF",
            Self::Tiff => "TIFF",
            Self::Bmp => "BMP",
            Self::Ico => "ICO",
            Self::JpegXl => "JPEG XL",
        }
    }

    pub(crate) fn ending(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Avif => "avif",
            Self::Gif => "gif",
            Self::Tiff => "tiff",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
            Self::JpegXl => "jxl",
        }
    }

    fn in_link(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            other => other.ending(),
        }
    }

    /// Transparent parts become white in the others.
    pub(crate) fn has_transparency(self) -> bool {
        !matches!(self, Self::Jpeg | Self::Bmp)
    }

    /// Whether the file can say how large to print it.
    pub(crate) fn has_resolution(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png | Self::Tiff | Self::Bmp)
    }

    /// How many bytes it takes to write one pixel, with the finished picture itself. Measured on a photo of 50 megapixels, as it
    /// is and made see-through from one side to the other, and with a file size to look for.
    pub(crate) fn memory(self, is_see_through: bool, has_file_size: bool) -> u64 {
        match self {
            Self::Png if has_file_size => 20, // it may need a list of colours
            Self::Png | Self::Ico => 6,
            Self::WebP => {
                if is_see_through {
                    20
                } else {
                    7
                }
            }
            Self::Tiff => 9,
            Self::Bmp => 11,
            Self::Jpeg => {
                if has_file_size {
                    19
                } else {
                    12
                }
            }
            Self::Gif => 20,
            Self::JpegXl => {
                if is_see_through {
                    29
                } else {
                    19
                }
            }
            Self::Avif => {
                if is_see_through {
                    32
                } else {
                    23
                }
            }
        }
    }

    /// Of each side, in pixels.
    pub(crate) fn longest_side(self) -> Option<u32> {
        (self == Self::Ico).then_some(256)
    }
}

/// The fields people type into.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Field {
    Width,
    Height,
    Dpi,
    MinSize,
    MaxSize,
}

/// What's asked for, with numbers as they were typed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub unit: Unit,
    pub file_unit: FileUnit,
    pub format: Format,
    pub shape: Option<Shape>,
    pub width: String,
    pub height: String,
    pub dpi: String,
    pub min: String,
    pub max: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            unit: Unit::default(),
            file_unit: FileUnit::default(),
            format: Format::default(),
            shape: None,
            width: String::new(),
            height: String::new(),
            dpi: DPI.to_string(),
            min: String::new(),
            max: String::new(),
        }
    }
}

/// What printers are commonly set to.
const DPI: u16 = 300;

/// Pixels. Catches slips of the finger; the largest prints anyone makes at home need less.
const LONGEST_SIDE: f64 = 20_000.0;

/// Which numbers a field takes.
struct Range {
    least: f64,
    most: f64,
    whole: bool,
}

impl Range {
    fn takes(&self, number: f64) -> bool {
        (self.least..=self.most).contains(&number) && (!self.whole || number.fract() == 0.0)
    }
}

/// The settings, once every number in them can be used.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    /// In pixels.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Width divided by height, if it was asked for.
    pub shape: Option<f64>,
    pub limits: Limits,
    pub format: Format,
    pub dpi: u16,
}

impl Settings {
    pub fn text(&self, field: Field) -> &str {
        match field {
            Field::Width => &self.width,
            Field::Height => &self.height,
            Field::Dpi => &self.dpi,
            Field::MinSize => &self.min,
            Field::MaxSize => &self.max,
        }
    }

    pub fn text_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Width => &mut self.width,
            Field::Height => &mut self.height,
            Field::Dpi => &mut self.dpi,
            Field::MinSize => &mut self.min,
            Field::MaxSize => &mut self.max,
        }
    }

    /// Nothing for an empty field, and for one with something else than a number that it takes.
    fn number(&self, field: Field) -> Option<f64> {
        number(self.text(field)).filter(|number| self.range(field).takes(*number))
    }

    fn range(&self, field: Field) -> Range {
        match field {
            Field::Width | Field::Height => match self.unit.inches() {
                None => Range { least: 1.0, most: LONGEST_SIDE, whole: true },
                // Rounded down to two decimals, or the largest could come to a pixel too many.
                Some(inches) => {
                    let most = (LONGEST_SIDE / self.dpi() as f64 / inches * 100.0).floor() / 100.0;
                    Range { least: 0.01, most, whole: false }
                }
            },
            Field::Dpi => Range { least: 1.0, most: 2400.0, whole: true },
            Field::MinSize | Field::MaxSize => match self.file_unit {
                FileUnit::Kb => Range { least: 1.0, most: 50_000.0, whole: true },
                FileUnit::Mb => Range { least: 0.01, most: 50.0, whole: false },
            },
        }
    }

    /// Also with the field emptied: a link without a resolution means the same.
    pub fn dpi(&self) -> u16 {
        let range = Range { least: 1.0, most: 2400.0, whole: true };
        number(&self.dpi).filter(|dpi| range.takes(*dpi)).map_or(DPI, |dpi| dpi as u16)
    }

    /// Nothing when no file can be between the two.
    fn limits(&self) -> Option<Limits> {
        let unit = match self.file_unit {
            FileUnit::Kb => CoreUnit::Kb,
            FileUnit::Mb => CoreUnit::Mb,
        };
        Limits::asked(self.number(Field::MinSize), self.number(Field::MaxSize), unit)
    }

    /// Both sides already say the shape, so the one chosen has no effect.
    pub fn sides_say_the_shape(&self) -> bool {
        self.number(Field::Width).is_some() && self.number(Field::Height).is_some()
    }

    /// Width divided by height, or nothing for the picture's own. From the numbers as typed, so that another unit or
    /// resolution doesn't move the picture in its frame.
    pub fn ratio(&self) -> Option<f64> {
        match (self.number(Field::Width), self.number(Field::Height)) {
            (Some(width), Some(height)) => Some(width / height),
            _ => self.shape.map(Shape::ratio),
        }
    }

    fn pixels(&self, field: Field) -> Option<u32> {
        let length = self.number(field)?;
        let pixels = self.unit.inches().map_or(length, |inches| length * inches * self.dpi() as f64);
        Some(pixels.round().max(1.0) as u32)
    }

    /// Nothing while a field has something in it that can't be used.
    pub fn asked(&self) -> Option<Asked> {
        let fields = [Field::Width, Field::Height, Field::Dpi, Field::MinSize, Field::MaxSize];
        if !fields.iter().all(|field| self.is_fine(*field)) {
            return None;
        }
        Some(Asked {
            width: self.pixels(Field::Width),
            height: self.pixels(Field::Height),
            shape: self.ratio(),
            limits: self.limits()?,
            format: self.format,
            dpi: self.dpi(),
        })
    }

    fn is_fine(&self, field: Field) -> bool {
        self.text(field).trim().is_empty() || self.number(field).is_some()
    }

    /// What's wrong with a field, in words.
    pub fn problem(&self, field: Field, words: &Words) -> Option<String> {
        if !self.is_fine(field) {
            let Range { least, most, whole } = self.range(field);
            let text = if whole { &words.wrong_whole_number } else { &words.wrong_number };
            return Some(fill(text, &[("least", &least), ("most", &most)]));
        }
        (field == Field::MinSize && self.limits().is_none()).then(|| words.too_close.clone())
    }

    /// The largest length that belongs to a side of so many pixels, in the unit chosen.
    pub fn length(&self, pixels: u32) -> String {
        let Some(inches) = self.unit.inches() else { return pixels.to_string() };
        let length = pixels as f64 / inches / self.dpi() as f64;
        // About a pixel at 300 dpi.
        let digits = if self.unit == Unit::Millimetres { 10.0 } else { 100.0 };
        ((length * digits).round() / digits).to_string()
    }

    /// Without the settings that are as at the start, but always with the unit: a link with none at all wouldn't replace
    /// what an open page has. What a missing name means is a promise to every link already shared, see docs/product.md.
    pub fn link(&self) -> String {
        let mut link = form_urlencoded::Serializer::new(String::new());
        link.append_pair("unit", self.unit.in_link());
        if self.dpi() != DPI {
            link.append_pair("dpi", &self.dpi().to_string());
        }
        let (max, min) = match self.file_unit {
            FileUnit::Kb => ("maxkb", "minkb"),
            FileUnit::Mb => ("maxmb", "minmb"),
        };
        for (name, field) in
            [("width", Field::Width), ("height", Field::Height), (max, Field::MaxSize), (min, Field::MinSize)]
        {
            if let Some(number) = self.number(field) {
                link.append_pair(name, &number.to_string());
            }
        }
        if let Some(shape) = self.shape.filter(|_| !self.sides_say_the_shape()) {
            link.append_pair("shape", &shape.to_string());
        }
        if self.format != Format::default() {
            link.append_pair("format", self.format.in_link());
        }
        format!("https://{}/#{}", env!("APP_SITE"), link.finish())
    }

    /// The settings in a link, and whether all of it could be used. Nothing when it holds no settings.
    pub fn from_link(link: &str) -> Option<(Self, bool)> {
        // The settings stand after the #, which browsers never send to a server.
        let (_, link) = link.trim().split_once('#')?;
        if !link.contains('=') {
            return None;
        }
        let link = link.to_lowercase();
        let named: Vec<(String, String)> = form_urlencoded::parse(link.as_bytes()).into_owned().collect();
        let value = |name: &str| named.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str());

        let mut settings = Self::default();
        // Both sizes share one unit, so beside a name in KB one in MB counts as unknown.
        let in_kb = value("maxkb").is_some() || value("minkb").is_some();
        if !in_kb && (value("maxmb").is_some() || value("minmb").is_some()) {
            settings.file_unit = FileUnit::Mb;
        }
        let (max, min) = if settings.file_unit == FileUnit::Kb { ("maxkb", "minkb") } else { ("maxmb", "minmb") };
        let known = ["unit", "dpi", "width", "height", max, min, "shape", "format"];
        let mut all = named.iter().all(|(name, _)| known.contains(&name.as_str()));

        if let Some(asked) = value("unit") {
            let unit = Unit::ALL.into_iter().find(|unit| unit.in_link() == asked);
            all &= unit.is_some();
            settings.unit = unit.unwrap_or_default();
        }
        // The resolution before the sides and the maximum before the minimum, which depend on them.
        let fields = [
            ("dpi", Field::Dpi),
            ("width", Field::Width),
            ("height", Field::Height),
            (max, Field::MaxSize),
            (min, Field::MinSize),
        ];
        for (name, field) in fields {
            let Some(asked) = value(name) else { continue };
            let before = std::mem::replace(settings.text_mut(field), asked.to_owned());
            // A comma is for people's keyboards, not for links.
            if asked.contains(',') || settings.number(field).is_none() || settings.limits().is_none() {
                all = false;
                *settings.text_mut(field) = before;
            }
        }
        if let Some(asked) = value("shape") {
            settings.shape = SHAPES.into_iter().find(|shape| shape.to_string() == asked);
            all &= settings.shape.is_some();
        }
        if let Some(asked) = value("format") {
            let format = Format::ALL.into_iter().find(|format| format.in_link() == asked);
            all &= format.is_some();
            settings.format = format.unwrap_or_default();
        }
        Some((settings, all))
    }
}

/// With a dot or a comma for decimals, whichever the keyboard has.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    // Rust would also take "1e3", "inf" and signs.
    if !text.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    text.replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(settings: &str) -> (Settings, bool) {
        Settings::from_link(&format!("https://croptop.avilabs.net/#{settings}")).unwrap()
    }

    #[test]
    fn a_link_fills_in_what_it_names() {
        let (settings, all) = link("unit=mm&width=35&height=45&maxkb=250");
        assert!(all);
        let asked = settings.asked().unwrap();
        assert_eq!((asked.width, asked.height, asked.dpi), (Some(413), Some(531), 300));
        assert_eq!(asked.limits, Limits { min: None, max: Some(250_000) });
        assert_eq!(settings.link(), "https://croptop.avilabs.net/#unit=mm&width=35&height=45&maxkb=250");
    }

    #[test]
    fn a_link_that_was_made_gives_the_same_settings() {
        for all in [
            "unit=px",
            "unit=px&dpi=600&width=200&height=230&maxkb=50&minkb=20",
            "unit=cm&width=3.5&shape=35x45&format=webp",
            "unit=in&height=2&maxmb=2.5&minmb=0.5&shape=2x3&format=png",
        ] {
            let (settings, used) = link(all);
            assert!(used, "{all}");
            assert_eq!(settings.link(), format!("https://croptop.avilabs.net/#{all}"));
        }
    }

    #[test]
    fn what_cannot_be_used_is_left_out_and_the_rest_filled_in() {
        for wrong in [
            "colour=red",
            "width=0",
            "width=1.5",
            "width=",
            "dpi=1e2",
            "unit=mile",
            "shape=7x3",
            "format=gifv",
            "maxkb=12,5",
            "maxmb=1",
        ] {
            let (settings, all) = link(&format!("height=200&minkb=10&{wrong}"));
            assert!(!all, "{wrong}");
            let asked = settings.asked().unwrap();
            assert_eq!((asked.width, asked.height, asked.dpi), (None, Some(200), 300), "{wrong}");
        }
    }

    #[test]
    fn of_two_sizes_that_no_file_can_meet_the_maximum_stays() {
        let (settings, all) = link("minkb=50&maxkb=50");
        assert!(!all);
        assert_eq!(settings.asked().unwrap().limits, Limits { min: None, max: Some(50_000) });
    }

    #[test]
    fn capital_letters_make_no_difference_and_no_settings_are_no_link() {
        assert!(link("UNIT=MM&Width=35&FORMAT=JPEG").1);
        assert_eq!(Settings::from_link("https://croptop.avilabs.net/#top"), None);
        assert_eq!(Settings::from_link("width=35"), None);
    }

    #[test]
    fn takes_a_comma_from_the_keyboard() {
        let settings = Settings { unit: Unit::Centimetres, width: "3,5".into(), ..Settings::default() };
        assert_eq!(settings.asked().unwrap().width, Some(413));
    }

    #[test]
    fn says_which_numbers_a_field_takes() {
        let words = Words::english();
        let settings = Settings { width: "0".into(), min: "49".into(), max: "50".into(), ..Settings::default() };
        assert_eq!(settings.asked(), None);
        assert_eq!(settings.problem(Field::Width, &words).unwrap(), "Use a whole number from 1 to 20000.");
        assert_eq!(settings.problem(Field::MinSize, &words), Some(words.too_close.clone()));
        assert_eq!(settings.problem(Field::MaxSize, &words), None);
        let settings = Settings { unit: Unit::Millimetres, width: "9999".into(), ..Settings::default() };
        assert_eq!(settings.problem(Field::Width, &words).unwrap(), "Use a number from 0.01 to 1693.33.");
    }

    #[test]
    fn both_sides_together_are_the_shape() {
        let mut settings = Settings { shape: Some(Shape::new(1, 1)), width: "300".into(), ..Settings::default() };
        assert_eq!(settings.ratio(), Some(1.0));
        settings.height = "200".into();
        assert_eq!(settings.ratio(), Some(1.5));
        assert!(!settings.link().contains("shape"));
    }
}
