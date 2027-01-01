//! What a project is made of, and what in the library is about that. The
//! rules in `rules.json` come from stack-analyser. `own.json` adds to them.
mod choices;
mod manifests;
mod reader;
mod shelf;
mod words;

pub(crate) use choices::refresh;
pub(crate) use reader::{Stack, read, skipped};
pub(crate) use shelf::{Fit, Found, Here, Level, Shelf};
