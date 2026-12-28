mod catalog;
mod cli;
mod compat;
mod config;
mod deploy;
mod hooks;
mod inventory;
mod jsonc;
mod library;
mod mcp;
mod memory;
mod native;
mod package;
mod patch;
mod permissions;
mod secrets;
mod stack;
mod system;

use catalog::Catalog;
use deploy::Target;
use library::{Library, Request, State};

fn main() -> anyhow::Result<()> {
    cli::run().map_err(|error| {
        let locked = error.chain().any(|cause| {
            cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::ReadOnlyFilesystem)
        });
        match locked {
            true => error.context(
                "RigRune can't write here. If the sandbox of a coding agent stopped it, \
                 approve this command to run outside the sandbox",
            ),
            false => error,
        }
    })
}

#[cfg(test)]
mod tests;
