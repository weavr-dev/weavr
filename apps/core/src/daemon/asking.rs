//! Who asked which question. A command that waits for its answer, also one typed in a pane of
//! Weavr, prints it: then it has been read, although a caller from inside a session is no person
//! as far as the service can tell.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::ipc::{Caller, CallerRef, Response};

#[derive(Default)]
pub(super) struct Askers(Mutex<HashMap<String, CallerRef>>);

impl Askers {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, CallerRef>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Remembers who asked, for as long as that connection is open.
    pub(super) fn note(&self, reply: &Response, caller: &Caller) {
        let mut askers = self.lock();
        askers.retain(|_, asker| asker.is_there());
        if let Response::Json { value } = reply
            && let Some(id) = value["request_id"].as_str()
        {
            askers.insert(id.to_owned(), caller.to_ref());
        }
    }

    /// Whether this caller asked it, on the same connection.
    pub(super) fn asked(&self, request: &str, caller: &Caller) -> bool {
        let askers = self.lock();
        askers.get(request).is_some_and(|asker| asker.is(caller))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_connection_that_asked_counts_and_only_while_it_is_open() {
        let reply = |id: &str| Response::Json {
            value: serde_json::json!({ "request_id": id }),
        };
        // The same process twice, as two connections of it.
        let connect = || Caller::of(Some(std::process::id()));
        let (first, second) = (connect(), connect());
        let askers = Askers::default();
        askers.note(&reply("req_1"), &first);
        assert!(askers.asked("req_1", &first) && askers.asked("req_1", &first.clone()));
        assert!(!askers.asked("req_1", &second) && !askers.asked("req_2", &first));
        // Nobody knows who that is, so it is nobody.
        let unknown = Caller::default();
        askers.note(&reply("req_2"), &unknown);
        assert!(!askers.asked("req_2", &unknown));
        drop(first);
        askers.note(&reply("req_3"), &second);
        assert_eq!(askers.lock().len(), 1, "the others are gone");
    }
}
