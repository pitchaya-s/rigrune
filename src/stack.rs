//! What a project is made of, and what in the library is about that. The
//! rules in `rules.json` come from stack-analyser. `own.json` adds to them.
mod manifests;
mod reader;
mod shelf;
mod words;

pub(crate) use reader::read;
pub(crate) use shelf::{Candidate, FOLDER, Here, Popular, Shelf, choose, contested};
