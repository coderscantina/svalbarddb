//! The engine behind `svalbard`: host detection, storage targets, the signed catalog, sync,
//! update, offline verification and launching entries on the host. The CLI and TUI only call
//! into this crate.

pub mod catalog;
pub mod host;
pub mod launch;
pub mod license;
pub mod plan;
pub mod storage;
pub mod sync;
pub mod trust;
pub mod update;
pub mod verify;
