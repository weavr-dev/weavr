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

/// The feature table (§3.1, §3.6), which each tool fills in for itself.
pub fn support(provider: Provider, feature: Feature) -> Support {
    crate::tools::of(provider).support(feature)
}

/// The feature table for the version that is installed. A "yes" rests on a test with a version, so
/// it does not hold for one that was not tried and does not show the same.
pub fn support_here(provider: Provider) -> impl Fn(Feature) -> Support {
    let tool = crate::tools::of(provider);
    let as_tried = tool.is_as_tried(&crate::program::program(provider)) == Some(true);
    move |feature| match tool.support(feature) {
        Support::Yes if !as_tried => Support::Unverified,
        support => support,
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
