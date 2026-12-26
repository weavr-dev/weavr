//! The icons of the agents' programs for the owner's own browser (`remote-3`, 10). `state` has
//! only the key of a picture, so each browser asks for it once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use weavr_protocol::remote::MAX_PICTURE;
use weavr_types::Provider;

/// What was read counts for this long (P-6): a tool that is renewed can bring another icon.
const AGAIN: Duration = Duration::from_secs(10 * 60);
/// The page draws it with 18 pixels, and a phone's screen takes up to three dots for one (C-5).
const PIXELS: u32 = 48;

struct Icon {
    key: String,
    file: Vec<u8>,
}

/// When a tool's program was read, and what was in it.
type Kept = (Instant, Option<Arc<Icon>>);
type Read = Box<dyn Fn(Provider) -> Option<Vec<u8>> + Send + Sync>;

/// What was read of each tool, and when. Only in memory.
pub struct Icons {
    read: Read,
    known: Mutex<HashMap<Provider, Kept>>,
}

impl Default for Icons {
    fn default() -> Icons {
        let read = |tool| weavr_client::program_icon(tool, PIXELS, MAX_PICTURE);
        Icons::read_with(Box::new(read))
    }
}

impl Icons {
    fn read_with(read: Read) -> Icons {
        let known = Mutex::default();
        Icons { read, known }
    }

    /// The key of `tool`'s icon, if its program here has one. Reads the program's file at times.
    pub fn key(&self, tool: Provider) -> Option<String> {
        self.key_at(tool, Instant::now())
    }

    fn key_at(&self, tool: Provider, now: Instant) -> Option<String> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = known.get(&tool);
        let icon = match kept.filter(|(at, _)| now.saturating_duration_since(*at) < AGAIN) {
            Some((_, icon)) => icon.clone(),
            None => {
                let file = (self.read)(tool).filter(|file| file.len() <= MAX_PICTURE);
                let icon = file.map(|file| Arc::new(Icon::of(file)));
                known.insert(tool, (now, icon.clone()));
                icon
            }
        };
        icon.map(|icon| icon.key.clone())
    }

    /// The picture that has this key.
    pub fn file(&self, key: &str) -> Option<Vec<u8>> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut icons = known.values().filter_map(|(_, icon)| icon.as_ref());
        icons.find(|i| i.key == key).map(|i| i.file.clone())
    }

    /// As if this had just been read of `tool`.
    #[cfg(all(test, windows))]
    pub fn know(&self, tool: Provider, file: Vec<u8>) {
        let icon = Some(Arc::new(Icon::of(file)));
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(tool, (Instant::now(), icon));
    }
}

impl Icon {
    fn of(file: Vec<u8>) -> Icon {
        let digest = Sha256::digest(&file);
        let key = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
        Icon { key, file }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const TOOL: Provider = Provider::OpenCode;
    const OTHER: Provider = Provider::Antigravity;

    #[test]
    fn p_6_a_program_is_read_again_after_ten_minutes_at_the_earliest() {
        let reads = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&reads);
        let icons = Icons::read_with(Box::new(move |tool| {
            let n = count.fetch_add(1, Ordering::Relaxed);
            (tool == TOOL).then(|| vec![u8::from(n >= 2)])
        }));
        let start = Instant::now();
        let key = icons.key_at(TOOL, start).unwrap();
        // The first half of the SHA-256 of one zero.
        assert_eq!(key, "6e340b9cffb37a989ca544e6bb780a2c");
        assert_eq!(icons.key_at(OTHER, start), None);
        let nearly = start + AGAIN - Duration::from_secs(1);
        assert_eq!(icons.key_at(TOOL, nearly).as_deref(), Some(&*key));
        assert_eq!(icons.key_at(OTHER, nearly), None);
        assert_eq!(reads.load(Ordering::Relaxed), 2, "none is an answer too");
        assert_eq!(icons.file(&key), Some(vec![0]));

        let renewed = icons.key_at(TOOL, start + AGAIN).unwrap();
        assert_ne!(renewed, key);
        assert_eq!(icons.file(&renewed), Some(vec![1]));
        assert_eq!(icons.file(&key), None, "the old one is gone");
    }

    #[test]
    fn ac_17_a_picture_over_32_kib_has_no_key() {
        for (length, fits) in [(MAX_PICTURE, true), (MAX_PICTURE + 1, false)] {
            let icons = Icons::read_with(Box::new(move |_| Some(vec![7; length])));
            assert_eq!(icons.key(TOOL).is_some(), fits, "{length}");
        }
    }
}
