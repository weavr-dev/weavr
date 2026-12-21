//! Weavr command line, terminal interface and local service.

pub mod attach;
pub mod client;
pub mod commands;
pub mod daemon;
pub mod ipc;
pub mod messages;
pub mod output;
pub mod paths;
mod platform;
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
