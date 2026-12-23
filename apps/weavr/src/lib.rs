//! Weavr command line and terminal interface: surfaces of the local service, `weavr-core`.

mod access;
pub mod agents;
pub mod attach;
mod browsers;
pub mod commands;
mod inbox;
mod login;
mod mcp;
pub mod messages;
pub mod output;
pub mod settings;
mod skill;
mod team;
pub mod tui;
mod update;

/// The local contract: speaking to the service, starting it, and where it keeps its state.
pub use weavr_client as ipc;
pub mod client {
    pub use weavr_client::{connect_or_start, update_alone};
}
pub mod paths {
    pub use weavr_client::StatePaths;
}

/// The account as every surface may read it; only the service writes it.
pub mod account {
    pub use weavr_client::{Account, account_file, load_account as load};
}

/// What the relay said instead of doing it.
mod remote {
    pub use weavr_client::RelayError as RemoteError;
}

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Top-level command line of `weavr`.
#[derive(Debug, Parser)]
#[command(name = "weavr", version, about)]
#[command(after_help = "Without a command, weavr opens its interface in this folder.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List sessions.
    Sessions {
        #[arg(long)]
        json: bool,
    },
    /// Start, terminate or rename a session.
    Session {
        #[command(subcommand)]
        action: SessionAction,
    },
    /// Open or list workspaces.
    Workspace {
        #[command(subcommand)]
        action: WorkspaceAction,
    },
    /// List the AI agents running in sessions on this computer.
    Agents {
        #[command(subcommand)]
        action: Option<AgentsAction>,
        #[arg(long)]
        json: bool,
    },
    /// Ask an agent a question. A session here by name or id is asked in a separate read-only
    /// run; a teammate's shared session, @login/session, once its owner accepts the question.
    Ask {
        target: String,
        question: String,
        #[arg(long)]
        json: bool,
        /// Seconds to wait for the answer.
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    /// Teach the AI tools on this computer to use Weavr: how to find the agent that knows and
    /// ask it. Without an action, shows where the skill is installed.
    Skill {
        #[command(subcommand)]
        action: Option<SkillAction>,
        #[arg(long)]
        json: bool,
    },
    /// Serve Weavr's tools to a local AI agent over MCP (standard input and output).
    Mcp,
    /// Log this computer in to a Weavr relay (optional; local use needs no account).
    Login {
        /// The relay's address, for example https://weavr.example.org.
        #[arg(long)]
        server: Option<String>,
        /// This computer's name in the account; the computer name by default.
        #[arg(long)]
        name: Option<String>,
        /// Development relays only: log in as this name without GitHub.
        #[arg(long, hide = true)]
        dev: Option<String>,
    },
    /// Log out: remove this computer from the account. Local sessions stay.
    Logout,
    /// Which account and computer this is; "local use" without an account.
    Whoami,
    /// This account's computers.
    Devices {
        #[command(subcommand)]
        action: Option<DevicesAction>,
        #[arg(long)]
        json: bool,
    },
    /// Let teammates see your sessions and ask their agents (needs an account): one session,
    /// a workspace, or everything on this computer.
    #[command(
        group = clap::ArgGroup::new("what").required(true).args(["session", "workspace", "everything"]),
        override_usage = "weavr grant [OPTIONS] <GRANTEE> <SESSION|--workspace [<FOLDER>]|--everything>"
    )]
    Grant {
        /// Who: @login, or `everyone` for the whole team.
        grantee: String,
        /// Which session: its name or id.
        session: Option<String>,
        /// Every session in a workspace, later ones too; the current folder by default.
        #[arg(long, value_name = "FOLDER", num_args = 0..=1, default_missing_value = ".")]
        workspace: Option<PathBuf>,
        /// Every session on this computer, later ones too.
        #[arg(long)]
        everything: bool,
        /// See it in the team list, see its state, and ask its agent; you accept every
        /// question, and your agent's answer then goes back by itself.
        #[arg(long)]
        ask: bool,
        /// One capability at a time instead of the bundle: discover, status or ask.
        #[arg(long = "capability", value_name = "NAME")]
        capabilities: Vec<String>,
        /// How long, for example 30m, 4h or 7d, or `unlimited`; 1h by default.
        #[arg(long)]
        duration: Option<String>,
        /// Have questions answered in a separate read-only run without asking you; every one of
        /// those answers still waits for your approval.
        #[arg(long)]
        auto_accept: bool,
        #[arg(long)]
        team: Option<String>,
        /// Save without asking.
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Grants you gave and grants you got.
    Grants {
        #[arg(long)]
        json: bool,
    },
    /// Take a grant back: `@login session`, one capability of it, or `--all session`. With
    /// --workspace or --everything the session is left out.
    Revoke {
        #[arg(num_args = 0..=2, value_name = "@LOGIN SESSION")]
        targets: Vec<String>,
        /// What was shared as a workspace; the current folder by default.
        #[arg(long, value_name = "FOLDER", num_args = 0..=1, default_missing_value = ".")]
        workspace: Option<PathBuf>,
        /// What was shared as everything on this computer.
        #[arg(long, conflicts_with = "workspace")]
        everything: bool,
        #[arg(long)]
        capability: Option<String>,
        /// Everyone's grants of it.
        #[arg(long)]
        all: bool,
    },
    /// Questions teammates sent to your sessions: accept or decline them.
    Inbox {
        #[command(subcommand)]
        action: Option<InboxAction>,
        #[arg(long)]
        json: bool,
    },
    /// A question you sent to a teammate: its state and answer, or cancel it.
    Conversation {
        #[command(subcommand)]
        action: ConversationAction,
    },
    /// Reach this computer's terminals from your own browser (needs an account): state,
    /// connected and paired browsers.
    Remote {
        #[command(subcommand)]
        action: Option<RemoteAction>,
        #[arg(long)]
        json: bool,
    },
    /// Your teams; the active one is marked (needs an account).
    Teams {
        #[arg(long)]
        json: bool,
    },
    /// Create a team, invite people and manage members (needs an account).
    Team {
        #[command(subcommand)]
        action: TeamAction,
    },
    /// Install the newest Weavr now. It also comes by itself, unless you turn that off.
    Update {
        /// Only say whether there is a newer one.
        #[arg(long, conflicts_with_all = ["on", "off"])]
        check: bool,
        /// Let new versions come by themselves.
        #[arg(long, conflicts_with = "off")]
        on: bool,
        /// Install new versions only when you ask.
        #[arg(long)]
        off: bool,
        #[arg(long)]
        json: bool,
    },
    /// Login and relay link state.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Manage the local service.
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum SessionAction {
    /// Start a program in a new session; without a program, the default shell.
    Start {
        /// What to call it; the program's name by default.
        #[arg(long)]
        name: Option<String>,
        /// The folder it starts in; the current one by default.
        #[arg(long, value_name = "FOLDER")]
        cwd: Option<PathBuf>,
        #[arg(long)]
        json: bool,
        /// The program and its arguments, after `--`.
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// Stop a session's process.
    Terminate {
        target: String,
        #[arg(long)]
        yes: bool,
    },
    /// Show a session in this terminal; Ctrl+B then d detaches and leaves it running.
    Attach { target: String },
    /// Give a session a new name; its id stays the same.
    Rename { target: String, alias: String },
    /// Say in one line what a session looks after, so that agents and teammates who see its name
    /// know whom to ask.
    Describe {
        target: String,
        #[arg(required_unless_present = "clear")]
        text: Option<String>,
        /// Take the description back.
        #[arg(long, conflicts_with = "text")]
        clear: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum DevicesAction {
    /// Give a computer a new name.
    Rename { device: String, name: String },
    /// Remove a computer from the account; its link closes at once.
    Remove {
        device: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum InboxAction {
    /// The question, who asks, and the draft if there is one.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Put it to the agent open in that terminal; its answer is sent back by itself.
    Accept { id: String },
    /// Turn the question down; the asker is not told why.
    Decline { id: String },
    /// Send the draft, as it is or with --text; it cannot be taken back.
    Release {
        id: String,
        /// The answer to send instead of the draft (your edited version).
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Throw the draft away; the asker sees the question declined.
    Discard { id: String },
}

#[derive(Debug, Subcommand)]
pub enum ConversationAction {
    /// The questions this computer sent, the newest first.
    List {
        #[arg(long)]
        json: bool,
    },
    /// The question's state and, when it came, the answer.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Cancel a question still waiting; an answer already delivered stays.
    Cancel { id: String },
}

/// Team commands act on the active team unless `--team` names another.
#[derive(Debug, Subcommand)]
pub enum TeamAction {
    /// Create a team; you become its owner.
    Create {
        name: String,
        #[arg(long)]
        json: bool,
    },
    /// Make a team the one commands act on.
    Use { team: String },
    /// Teammates' sessions shared with you, with their state when you may see it.
    Sessions {
        #[arg(long)]
        json: bool,
    },
    /// The team's members and their roles.
    Members {
        #[arg(long)]
        team: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Invite someone (@login) or, with --open, whoever has the code first.
    Invite {
        login: Option<String>,
        #[arg(long)]
        open: bool,
        /// How long the invite is valid, for example 24h or 7d.
        #[arg(long)]
        expires: Option<String>,
        #[arg(long)]
        team: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Invites not used yet.
    Invites {
        #[arg(long)]
        team: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Cancel an invite that was not used yet.
    Uninvite {
        invite: String,
        #[arg(long)]
        team: Option<String>,
    },
    /// Join a team with an invite code or link.
    Join { code: String },
    /// Change a member's role: admin or member.
    Role {
        login: String,
        role: String,
        #[arg(long)]
        team: Option<String>,
    },
    /// Remove a member from the team.
    Remove {
        login: String,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        team: Option<String>,
    },
    /// Leave the team.
    Leave {
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        team: Option<String>,
    },
    /// Hand ownership to another member; you stay on as admin.
    Transfer {
        login: String,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        team: Option<String>,
    },
    /// Give the team a new name.
    Rename {
        name: String,
        #[arg(long)]
        team: Option<String>,
    },
    /// Delete the team for everyone; asks you to type its name.
    Delete {
        /// The team's name, to confirm without a prompt.
        #[arg(long)]
        confirm: Option<String>,
        #[arg(long)]
        team: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum RemoteAction {
    /// Let your paired browsers reach this computer.
    On,
    /// Cut connected browsers and let none in.
    Off,
    /// Show a code that introduces a browser, and wait for it.
    Pair,
    /// Forget a paired browser, by name or id.
    Forget { browser: String },
}

#[derive(Debug, Subcommand)]
pub enum SkillAction {
    /// Write the skill where the installed tools look for it, or bring it up to date.
    Install {
        /// Also replace a copy that was changed by hand.
        #[arg(long)]
        force: bool,
    },
    /// Take the skill away again.
    Remove {
        /// Also remove a copy that was changed by hand.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum AgentsAction {
    /// What the adapter of a session's agent can do.
    Features {
        target: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum WorkspaceAction {
    /// Open a folder as a workspace in the terminal interface; the current folder by default.
    Open { path: Option<PathBuf> },
    /// List stored workspaces, most recently used first.
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum DaemonAction {
    /// Stop the local service and every session it runs.
    Stop {
        #[arg(long)]
        yes: bool,
    },
    /// Run the local service in this process (started automatically).
    #[command(hide = true)]
    Run,
}
