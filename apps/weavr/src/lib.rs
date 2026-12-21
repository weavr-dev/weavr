//! Weavr command line, terminal interface and local service.

pub mod ipc;
pub mod paths;

use clap::Parser;

/// Top-level command line of `weavr`.
#[derive(Debug, Parser)]
#[command(name = "weavr", version, about)]
pub struct Cli {}
