mod catalog;
mod cli;
mod compat;
mod deploy;
mod hooks;
mod inventory;
mod jsonc;
mod library;
mod mcp;
mod memory;
mod native;
mod package;
mod permissions;
mod secrets;
mod system;

use catalog::Catalog;
use deploy::Target;
use library::{Library, Request, State};

fn main() -> anyhow::Result<()> {
    cli::run()
}

#[cfg(test)]
mod tests;
