//! What the apps of all systems have in common: the settings, the frame, the work and every word they show. A screen draws
//! [`State`] and [`FrameView`], and passes on what people do.

mod budget;
mod crop_top;
mod frame;
mod glide;
mod guard;
mod make;
mod marks;
#[cfg(feature = "uniffi")]
mod offer;
mod pictures;
mod reports;
mod save;
mod settings;
mod words;

pub use crop_top::{CropTop, FieldState, Listener, Outcome, SettingsState, Stage, State};
pub use frame::{FrameView, MOST_ZOOM, Rect};
pub use marks::MarksView;
#[cfg(feature = "uniffi")]
pub use offer::{FormatOffer, Offer, offer};
pub use pictures::{Chosen, Pixels};
pub use reports::{Reports, ReportsPage, ReportsState, reports_app, reports_folder};
pub use save::NotSaved;
pub use settings::{Field, FileUnit, Format, SHAPES, Shape, Unit};
pub use words::Words;

/// The app's name and what it is known by, from `identity.xcconfig`.
pub const NAME: &str = env!("APP_NAME");
pub const ID: &str = env!("APP_ID");
pub const VERSION: &str = env!("APP_VERSION");
pub const SITE: &str = concat!("https://", env!("APP_SITE"));
pub const SOURCE: &str = concat!("https://", env!("APP_SOURCE"));

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();
