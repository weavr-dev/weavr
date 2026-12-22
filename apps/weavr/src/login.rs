//! Logging this computer in to a relay (`identity-1`): one flow for `weavr login` and for the
//! interface's team window.

use std::time::{Duration, Instant};

use crate::account::{self, Account};
use crate::commands::{
    EXIT_REFUSED, EXIT_TIMED_OUT, Failure, failure, remote_failure, text_field, unexpected,
};
use crate::messages::Messages;
use crate::paths::StatePaths;
use crate::remote::{LoginStart, Remote};

/// Where an account lives unless another relay is named (session-4 D-1).
const DEFAULT_SERVER: &str = "https://app.weavr.dev";

/// `WEAVR_SERVER`, for people who run their own relay, or else Weavr's.
pub(crate) fn default_server() -> String {
    std::env::var("WEAVR_SERVER")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_SERVER.to_owned())
}

pub(crate) fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "computer".to_owned())
}

/// A login waiting for its owner to confirm the code in a browser.
pub(crate) struct Pending {
    server: String,
    name: String,
    remote: Remote,
    pub start: LoginStart,
}

pub(crate) async fn begin(
    m: &Messages,
    server: String,
    name: String,
    dev: Option<&str>,
) -> Result<Pending, Failure> {
    let remote = Remote::new(&server);
    let start = remote
        .login_start(&name, std::env::consts::OS, dev)
        .await
        .map_err(|e| remote_failure(m, &server, e))?;
    Ok(Pending {
        server,
        name,
        remote,
        start,
    })
}

impl Pending {
    /// Waits for the confirmation, then stores the account and its credential here. The
    /// caller tells the local service (`ReloadAccount`).
    pub async fn finish(self, m: &Messages, paths: &StatePaths) -> Result<Account, Failure> {
        let deadline = Instant::now() + Duration::from_secs(self.start.expires_in.max(1));
        let mut interval = Duration::from_secs(self.start.interval);
        let done = loop {
            if Instant::now() > deadline {
                return Err(failure(EXIT_TIMED_OUT, m.get("error.login_expired")));
            }
            let reply = self
                .remote
                .login_poll(&self.start.login_id)
                .await
                .map_err(|e| remote_failure(m, &self.server, e))?;
            match reply.get("status").and_then(|s| s.as_str()) {
                Some("done") => break reply,
                Some("pending") => {}
                Some("slow_down") => interval += Duration::from_secs(5),
                _ => {
                    let reason = text_field(&reply, "reason");
                    return Err(failure(
                        EXIT_REFUSED,
                        m.fmt("error.login_failed", &[("reason", &reason)]),
                    ));
                }
            }
            tokio::time::sleep(interval.max(Duration::from_millis(200))).await;
        };
        let new = Account {
            server: self.server,
            account_id: text_field(&done, "account_id"),
            login: text_field(&done, "login"),
            device_id: text_field(&done, "device_id"),
            device_name: self.name,
            team: None,
        };
        account::store_credential(&new, &text_field(&done, "credential"))
            .map_err(|e| unexpected(m, e))?;
        account::save(paths, &new).map_err(|e| unexpected(m, e))?;
        Ok(new)
    }
}
