//! The engine behind `svalbard`: host detection and storage targets, later planning, sync,
//! update and verification. The CLI and TUI only call into this crate.

pub mod host;
pub mod license;
pub mod plan;
pub mod storage;
pub mod trust;
