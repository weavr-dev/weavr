//! Weavr command line, terminal interface and local service.

use clap::Parser;

/// Top-level command line of `weavr`.
#[derive(Debug, Parser)]
#[command(name = "weavr", version, about)]
pub struct Cli {}
