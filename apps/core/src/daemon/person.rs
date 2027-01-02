//! Which requests only a person may make (OQ-19, WR-SEC-08): what changes a team, an account, a
//! device or a share, and what lets something out of this computer. A program started from a
//! session is refused, whichever surface it uses, or none.

use crate::ipc::Request;

/// Every request is named, so that a new one is not forgotten here. When in doubt, it is a
/// person's.
pub(super) fn only(request: &Request) -> bool {
    match request {
        Request::Grant { .. }
        | Request::Revoke { .. }
        | Request::RevokeSession { .. }
        | Request::PersonCheck
        | Request::Describe { .. }
        | Request::InboxAccept { .. }
        | Request::InboxDecline { .. }
        | Request::InboxRelease { .. }
        | Request::InboxDiscard { .. }
        | Request::TalkSend { .. }
        | Request::TalkRead { .. }
        | Request::TalkCommands { .. }
        | Request::TalkGiven { .. }
        | Request::ComputerConfirm { .. }
        | Request::CodeShow { .. }
        | Request::CodeEnter { .. }
        | Request::RemoteSet { on: true }
        | Request::RemoteApproval { on: true, .. }
        | Request::RemoteMessages { on: true, .. }
        | Request::RemoteNotices { on: true }
        | Request::RemotePair
        | Request::DecidedInBrowser
        | Request::ShowsSign
        | Request::LoginStart { .. }
        | Request::LoginWait { .. }
        | Request::Logout
        | Request::Accounts
        | Request::AccountUse { .. }
        | Request::AccountAdd { .. }
        | Request::AccountRemove { .. }
        | Request::ReloadAccount
        | Request::DeviceRename { .. }
        | Request::DeviceRemove { .. }
        | Request::TeamCreate { .. }
        | Request::TeamUse { .. }
        | Request::TeamJoin { .. }
        | Request::TeamInvite { .. }
        | Request::TeamUninvite { .. }
        | Request::TeamRole { .. }
        | Request::TeamRemove { .. }
        | Request::TeamLeave { .. }
        | Request::TeamTransfer { .. }
        | Request::TeamRename { .. }
        | Request::TeamDelete { .. }
        | Request::UpdateNow
        | Request::UpdateAutomatic { .. }
        | Request::HistoryBarSet { .. }
        | Request::AwakeSet { .. }
        | Request::Artifacts
        | Request::Servers
        | Request::ServerSet { .. }
        | Request::ServerShow { .. }
        | Request::ServerStart { .. }
        | Request::AgentEntries
        | Request::AgentEntrySet { .. }
        | Request::AgentEntryRemove { .. }
        | Request::AgentEntriesAll { .. }
        | Request::StartEntry { .. }
        | Request::ShellCommandRead { .. }
        | Request::TokenCounts { .. }
        | Request::CountTokens { .. }
        | Request::Jobs
        | Request::JobSet { .. }
        | Request::JobDelete { .. }
        | Request::JobRun { .. }
        | Request::ArtifactsSet { .. }
        | Request::ArtifactPin { .. }
        | Request::ArtifactDelete { .. }
        | Request::ReadNotesSet { .. }
        | Request::Usage { .. }
        | Request::ToolVersions
        | Request::ChatOpen { .. }
        | Request::ChatClose { .. }
        | Request::ChatRead { .. }
        | Request::ChatSay { .. }
        | Request::ChatAnswer { .. }
        | Request::ChatMode { .. }
        | Request::ChatStop { .. }
        | Request::ChatOffers { .. }
        | Request::ChatModel { .. }
        | Request::CountAsk
        | Request::CountAnswer { yes: true, .. }
        | Request::CountApp { .. } => true,
        Request::LinkStatus
        | Request::Shutdown { .. }
        | Request::Hello { .. }
        | Request::ListSessions
        | Request::Resolve { .. }
        | Request::StartSession { .. }
        | Request::StartAgain { .. }
        | Request::StartAgent { .. }
        | Request::Terminate { .. }
        | Request::Rename { .. }
        | Request::Attach { .. }
        | Request::Resize { .. }
        | Request::StopDaemon
        | Request::OpenWorkspace { .. }
        | Request::ListWorkspaces
        | Request::RenameWorkspace { .. }
        | Request::OrderWorkspaces { .. }
        | Request::ForgetWorkspace { .. }
        | Request::SaveLayout { .. }
        | Request::GoingOn { .. }
        | Request::MayAsk
        | Request::PersonHere
        | Request::Stages
        | Request::Work { .. }
        | Request::Questions
        | Request::AgentStages
        | Request::OpenQuestions
        | Request::AskRemote { .. }
        | Request::Conversation { .. }
        | Request::Conversations
        | Request::CancelRequest { .. }
        | Request::Inbox
        | Request::InboxShow { .. }
        | Request::Talk { .. }
        | Request::Computers { .. }
        | Request::RemoteStatus {}
        | Request::RemoteSet { on: false }
        | Request::RemoteForget { .. }
        | Request::RemoteRename { .. }
        | Request::RemoteApproval { on: false, .. }
        | Request::RemoteMessages { on: false, .. }
        | Request::RemoteNotices { on: false }
        | Request::AccountCheck
        | Request::Devices
        | Request::DeviceFind { .. }
        | Request::Teams
        | Request::TeamFind { .. }
        | Request::TeamMembers { .. }
        | Request::TeamInvites { .. }
        | Request::TeamSessions
        | Request::Grants
        | Request::SharesHere
        | Request::Agents
        | Request::AgentFeatures { .. }
        | Request::AskAgent { .. }
        | Request::AgentTools
        | Request::AgentExplain { .. }
        | Request::AgentTemplate { .. }
        | Request::UpdateStatus { .. }
        // Refused of anybody else, see `usage`.
        | Request::UsageTold { .. }
        | Request::HistoryBar
        | Request::Awake
        | Request::ReadNotes
        | Request::CountStatus
        | Request::CountAnswer { yes: false, .. }
        // Refused as unknown, whoever asks.
        | Request::Unsupported => false,
    }
}
