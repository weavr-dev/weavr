//! Tells a stored layout from every other one, so that a surface does not write over a change it
//! has not seen.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::Layout;

/// Made from the content alone: the same layout has the same revision again. It holds for one
/// running service; another build may count differently, which only makes a surface look again.
pub fn revision(layout: &Layout) -> u64 {
    let mut hasher = DefaultHasher::new();
    // A layout always becomes text; if it did not, it would not have been stored.
    serde_json::to_string(layout).ok().hash(&mut hasher);
    // As exact in a surface whose numbers are 64-bit floating point ones.
    hasher.finish() >> 11
}
