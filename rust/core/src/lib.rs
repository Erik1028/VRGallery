//! VR Gallery's library, without a window.
//!
//! Reading works on a private copy of the database, so it never holds up the Python app or
//! leaves files behind. Only write.rs changes the library, and only after backing it up;
//! index.rs keeps it up to date through that.

pub mod convert;
pub mod export;
pub mod index;
pub mod library;
pub mod log;
pub mod meta;
pub mod pages;
pub mod query;
pub mod scan;
pub mod settings;
pub mod sig;
pub mod thumbs;
pub mod write;

pub use library::{Album, Library, Photo};
pub use pages::Pages;
pub use query::Filter;
pub use settings::Settings;
pub use write::Writer;
