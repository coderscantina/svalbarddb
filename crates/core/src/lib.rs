//! The engine behind `svalbard`: host detection, storage targets, the signed catalog, sync
//! and offline verification. The CLI and TUI only call into this crate.

pub mod catalog;
pub mod host;
pub mod license;
pub mod plan;
pub mod storage;
pub mod sync;
pub mod trust;
pub mod verify;
