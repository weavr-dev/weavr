//! What each adapter can do (§3.1). A "yes" rests on a real provider test (WR-TEST-10);
//! "unverified" behaves like "no" (D-2).

use serde::Serialize;

use crate::{Feature, Provider, Support};

/// Why an adapter will not do something; `code` is a stable reason code (also the message
/// catalog key suffix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refusal {
    pub code: &'static str,
    pub provider: Provider,
}

/// The feature table (§3.1, §3.6). Every `Yes` names the real provider test it rests on.
pub fn support(provider: Provider, feature: Feature) -> Support {
    use Feature::*;
    use Support::*;
    match provider {
        // Real tests: weavr-adapter tests/real_providers.rs (claude_*), run on request.
        Provider::ClaudeCode => match feature {
            FindSession | AskInSession | MatchAnswer | WaitWhenBusy | ReadOnly
            | NoContextPollution | ResumeContext => Yes,
        },
        // Real tests: tests/real_providers.rs (agy_*). No fork: questions run in a new
        // conversation in the session's folder, so not in the live session.
        Provider::Antigravity => match feature {
            MatchAnswer | WaitWhenBusy | ReadOnly | NoContextPollution => Yes,
            FindSession | AskInSession | ResumeContext => No,
        },
        // Real tests: tests/real_providers.rs (opencode_*), with 2.0.32; that a busy conversation
        // can be copied was tried by hand. It is asked in a copy of the conversation only when
        // the command line in the terminal names it.
        Provider::OpenCode => match feature {
            AskInSession | MatchAnswer | WaitWhenBusy | ReadOnly | NoContextPollution
            | ResumeContext => Yes,
            FindSession => No,
        },
        // Not installed on the test machine: nothing is claimed (WR-TEST-10).
        Provider::Codex => Unverified,
    }
}

/// Whether questions may go to this provider: only with a verified read-only mode (D-3).
pub fn can_answer(provider: Provider) -> Result<(), Refusal> {
    if support(provider, Feature::ReadOnly).usable() {
        Ok(())
    } else {
        Err(Refusal {
            code: "read_only_unverified",
            provider,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn unverified_behaves_like_no() {
        assert!(!Support::Unverified.usable());
        assert!(!Support::No.usable());
        assert!(Support::Yes.usable());
    }

    #[test]
    fn only_verified_read_only_providers_answer() {
        assert!(can_answer(Provider::ClaudeCode).is_ok());
        assert!(can_answer(Provider::Antigravity).is_ok());
        assert!(can_answer(Provider::OpenCode).is_ok());
        let codex = Provider::Codex;
        assert_eq!(support(codex, Feature::ReadOnly), Support::Unverified);
        assert_eq!(
            can_answer(codex),
            Err(Refusal {
                code: "read_only_unverified",
                provider: codex
            })
        );
    }

    /// Its window does not say which conversation is open, unless its command line does.
    #[test]
    fn opencode_does_not_claim_to_find_the_conversation() {
        assert_eq!(
            support(Provider::OpenCode, Feature::FindSession),
            Support::No
        );
        assert_eq!(
            support(Provider::OpenCode, Feature::AskInSession),
            Support::Yes
        );
    }

    #[test]
    fn antigravity_does_not_claim_the_live_session() {
        assert_eq!(
            support(Provider::Antigravity, Feature::AskInSession),
            Support::No
        );
        assert_eq!(
            support(Provider::Antigravity, Feature::NoContextPollution),
            Support::Yes
        );
        assert_eq!(
            support(Provider::ClaudeCode, Feature::AskInSession),
            Support::Yes
        );
    }
}
