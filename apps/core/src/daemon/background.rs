//! Work that starts with the service and goes on beside its requests. [`start`] is the one place
//! where it begins: something new gets a line there and holds only a `Weak` handle, so that it
//! ends with the service.

use std::sync::{Arc, Weak};
use std::time::Duration;

use super::DaemonHandler;
use crate::ipc;
use crate::link::LinkHooks;

/// How often the shared sessions are looked at for a changed agent state.
const SHARES_LOOK: Duration = Duration::from_secs(2);
/// How often what is shared live is compared with what the relay knows of it.
const SHARES_COMPARE: Duration = Duration::from_secs(60);

/// Starts all of it; called once, inside the runtime.
pub(super) fn start(handler: &Arc<DaemonHandler>) {
    handler.follow_ended();
    handler.look_at_shares();
    handler.compare_shares_again();
    handler.follow_releases();
    handler.count_daily();
    handler.follow_for_phones();
    handler.keep_awake_while_they_work();
    handler.keep_what_is_published();
    handler.start_what_is_due();
    handler.read_tokens_each_hour();
    #[cfg(target_os = "linux")]
    handler.collect_orphans();
    // Links only while this computer is logged in (WR-ARC-03).
    handler.link.begin(Arc::new(Hooks {
        handler: Arc::downgrade(handler),
    }));
}

impl DaemonHandler {
    /// Newer versions of Weavr come by themselves (`update-1`).
    fn follow_releases(&self) {
        let updates = Arc::downgrade(&self.updates);
        self.runtime.spawn(async move {
            tokio::time::sleep(crate::updates::FIRST_LOOK).await;
            loop {
                let Some(updates) = updates.upgrade() else {
                    return;
                };
                updates.turn().await;
                drop(updates);
                tokio::time::sleep(crate::updates::TURN).await;
            }
        });
    }

    /// The daily count (`count-1`), which sends nothing without a yes.
    fn count_daily(&self) {
        let count = Arc::downgrade(&self.count);
        self.runtime.spawn(async move {
            while let Some(count) = count.upgrade() {
                count.turn().await;
                drop(count);
                tokio::time::sleep(crate::count::TURN).await;
            }
        });
    }

    /// Keeps teammates' lists right between the link's beats: a shared session that ended is
    /// told at once, however it ended. What was shared live of it ends too.
    pub(super) fn follow_ended(&self) {
        let (me, mut events) = (self.me.clone(), self.registry.events());
        self.runtime.spawn(async move {
            use tokio::sync::broadcast::error::RecvError;
            loop {
                match events.recv().await {
                    Ok(weavr_session::SessionEvent::Started(_)) => continue,
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                }
                let Some(h) = me.upgrade() else { return };
                h.end_shares_of_ended();
                if h.sharing() {
                    h.publish();
                }
            }
        });
    }

    /// The list of known computers may have changed: others hear of it, and messages that waited for
    /// that go on.
    #[cfg(feature = "lock-messages")]
    pub(super) fn computers_changed(&self) {
        self.carry_notes();
        if self.talk.computers_changed() {
            self.link.reload();
        }
    }

    /// The same for what no event tells: a changed agent state, and a share that ended by itself.
    pub(super) fn look_at_shares(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(SHARES_LOOK).await;
                let Some(h) = me.upgrade() else { return };
                // A share also ends by itself, with its time or its session.
                let this = Arc::clone(&h);
                let _ = tokio::task::spawn_blocking(move || {
                    this.finish_switch();
                    this.end_unshared();
                    this.conversations.end_ungranted();
                })
                .await;
                let this = Arc::clone(&h);
                tokio::task::spawn_blocking(move || this.take_back_unused());
                let linked = matches!(h.link.state(), ipc::LinkState::Connected { .. });
                if linked && h.sharing() {
                    let _ = tokio::task::spawn_blocking(move || h.tell_shares(false)).await;
                }
            }
        });
    }

    /// What ended only at the relay ends here too, soon after; see [`Hooks::linked`].
    fn compare_shares_again(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(SHARES_COMPARE).await;
                let Some(h) = me.upgrade() else { return };
                h.compare_shares(crate::teams::grants(&h.paths)).await;
            }
        });
    }
}

/// What the relay link hands the service.
struct Hooks {
    handler: Weak<DaemonHandler>,
}

impl LinkHooks for Hooks {
    fn envelope(&self, envelope: weavr_protocol::Envelope) {
        if let Some(h) = self.handler.upgrade() {
            if envelope.kind == weavr_protocol::Kind::RemoteOpen {
                return h.called(envelope);
            }
            if envelope.kind == weavr_protocol::Kind::Phones {
                return h.phones(envelope);
            }
            #[cfg(feature = "lock-messages")]
            if h.on_computers(&envelope) {
                return;
            }
            if h.talk.on_envelope(&envelope) {
                return;
            }
            let running = h.running_views();
            h.conversations.on_envelope(envelope, &running);
        }
    }

    fn linked(&self) {
        let Some(h) = self.handler.upgrade() else {
            return;
        };
        h.conversations.retry_ready();
        #[cfg(feature = "lock-messages")]
        if h.team_keys.turn() {
            // Only the first word on a link names the key.
            return h.link.reload();
        }
        h.talk.turn();
        #[cfg(feature = "lock-messages")]
        h.carry_notes();
        h.publish();
        let runtime = h.runtime.clone();
        runtime.spawn(async move { h.compare_shares(crate::teams::grants(&h.paths)).await });
    }

    fn welcomed(&self, features: &[String]) {
        if let Some(h) = self.handler.upgrade() {
            h.talk.linked(features);
            h.tell_switch();
        }
    }

    fn removed(&self) {
        if let Some(h) = self.handler.upgrade() {
            h.drop_key(h.remote.removed());
        }
    }

    #[cfg(feature = "lock-messages")]
    fn server_time(&self, at: &str) {
        if let (Some(h), Some(at)) = (self.handler.upgrade(), weavr_types::ms_of_iso8601(at)) {
            h.last_day.saw(at);
        }
    }

    #[cfg(feature = "lock-messages")]
    fn team_key(&self, account: &crate::account::Account) -> Option<String> {
        self.handler.upgrade()?.team_keys.begins(account)
    }
}
