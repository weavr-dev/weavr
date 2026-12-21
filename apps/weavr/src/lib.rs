//! Weavr command line, terminal interface and local service.

pub mod account;
pub mod agents;
pub mod attach;
pub mod client;
pub mod commands;
pub mod daemon;
pub mod ipc;
mod link;
mod mcp;
pub mod messages;
pub mod output;
pub mod paths;
mod platform;
mod remote;
pub mod tui;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Top-level command line of `weavr`.
#[derive(Debug, Parser)]
#[command(name = "weavr", version, about, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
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
    /// Ask the agent running in a session a question; it answers read-only.
    Ask {
        target: String,
        question: String,
        #[arg(long)]
        json: bool,
        /// Seconds to wait for the answer.
        #[arg(long, default_value_t = 300)]
        timeout: u64,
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
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long)]
        json: bool,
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
