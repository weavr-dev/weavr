//! Weavr's local service (ADR-0014): it owns this computer's sessions, the account and its
//! credential, the grants and the link to the relay, and it alone decides what is allowed.
//! Surfaces speak to it through `weavr-client`; none of them needs this package.

mod artifacts;
mod conversation;
mod count;
mod credentials;
pub mod daemon;
mod desk;
mod devices;
mod entries;
mod exchange;
mod files;
mod filter;
mod grants;
pub mod ipc;
mod jobs;
mod kept;
mod link;
mod live;
mod logins;
mod own_agents;
mod platform;
pub mod presence;
mod relay;
pub mod remote_access;
pub mod sizes;
mod talk;
#[cfg(feature = "lock-messages")]
mod team_keys;
mod teams;
mod tokens;
mod updates;

pub use daemon::hand_on_limits;
pub use updates::{look_for_a_cure, update_alone};

/// Where the service keeps its state (`weavr-client`).
pub mod paths {
    pub use weavr_client::StatePaths;
}

/// The account as every surface may read it; [`credentials`] writes it.
mod account {
    pub use weavr_client::{Account, account_file, load_account as load};
}

/// The first thing the service does, before it opens anything: it keeps nothing open that belongs
/// to whoever started it. Elsewhere than on Windows a program is handed no such thing.
pub fn keep_nothing_of_the_starter() {
    #[cfg(windows)]
    platform::close_foreign_handles();
}

/// Ends this process when the one that started it is gone: it holds the other end of the
/// standard input and never writes to it.
pub fn end_with_parent() {
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        std::process::exit(0);
    });
}
