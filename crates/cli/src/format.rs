//! Shared output formatting.

/// Decimal units, the way drive capacities are sold.
pub fn bytes(size: u64) -> String {
    let size = size as f64;
    if size >= 1e9 {
        format!("{:.1} GB", size / 1e9)
    } else if size >= 1e6 {
        format!("{:.1} MB", size / 1e6)
    } else if size >= 1e3 {
        format!("{:.1} kB", size / 1e3)
    } else {
        format!("{size} B")
    }
}
