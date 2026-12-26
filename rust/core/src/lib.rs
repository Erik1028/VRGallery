//! VR Gallery's library, without a window.
//!
//! Stage 1 of the Rust rewrite only READS: the database is copied to a temporary folder and
//! the copy is what gets opened, because even a read-only SQLite connection leaves -wal and
//! -shm files next to a WAL database. Nothing in this crate writes into the library's folder.

pub mod library;
pub mod meta;
pub mod query;
pub mod scan;
pub mod thumbs;

pub use library::{Album, Library, Photo, Settings};
pub use query::Filter;
