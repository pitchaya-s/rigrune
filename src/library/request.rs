use crate::{Catalog, Target, package};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::PathBuf};
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub(crate) enum Request {
    Expire,
    Preferences,
    SetPreferences {
        changes: serde_json::Map<String, serde_json::Value>,
    },
    Usage {
        harnesses: Option<Vec<String>>,
    },
    Accounts {
        harnesses: Option<Vec<String>>,
    },
    Versions {
        harnesses: Vec<String>,
        #[serde(default)]
        check: bool,
    },
    Upgrade {
        tool: String,
        installed: String,
        latest: String,
    },
    SignIn(super::accounts::signin::Request),
    AccountAction {
        provider: String,
        operation: String,
        email: Option<String>,
        service: Option<String>,
    },
    Batch {
        version: u64,
        rows: Vec<crate::deploy::batch::Selection>,
        review: Option<String>,
    },
    Outcome {
        id: String,
    },
    Scan,
    Digests {
        version: u64,
    },
    Inspect {
        id: String,
    },
    Configure {
        id: String,
        expected: String,
        fields: std::collections::BTreeMap<String, String>,
    },
    Edit {
        id: String,
        expected: String,
        text: String,
        review: Option<String>,
    },
    External {
        id: String,
    },
    Search {
        query: String,
        #[serde(default)]
        mcp: bool,
        source: Option<String>,
        #[serde(default)]
        page: u32,
    },
    Install {
        version: u64,
        group: String,
        source: Option<PathBuf>,
        name: Option<String>,
        repo: String,
        revision: Option<String>,
        #[serde(default)]
        paths: BTreeSet<String>,
    },
    Browse {
        name: Option<String>,
        file: Option<String>,
        repo: String,
        revision: Option<String>,
        #[serde(default)]
        paths: BTreeSet<String>,
    },
    Pack {
        group: String,
    },
    Merge {
        group: String,
        package: package::Package,
        review: Option<String>,
    },
    Export {
        ids: BTreeSet<String>,
    },
    Update {
        source: PathBuf,
        package: package::Package,
        version: u64,
    },
    Import {
        package: package::Package,
        group: String,
        version: u64,
    },
    Save {
        version: u64,
        catalog: Catalog,
    },
    Restore {
        id: String,
    },
    Refresh {
        target: Target,
        #[serde(default)]
        adopt: bool,
        exclude: Option<BTreeSet<String>>,
        review: Option<String>,
    },
    Switch {
        minutes: Option<u32>,
        target: Target,
        #[serde(default)]
        adopt: bool,
        #[serde(default)]
        exclude: BTreeSet<String>,
        enable: bool,
        review: Option<String>,
    },
}
