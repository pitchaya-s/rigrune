use crate::{Catalog, Target, package};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub(crate) enum Request {
    Expire,
    McpList,
    McpDoctor {
        id: String,
        project: Option<PathBuf>,
        test: Option<String>,
    },
    /// Try the servers that a reviewed deployment adds.
    McpTry {
        servers: Vec<crate::mcp::shared::Added>,
        /// With the variables of a terminal, after they failed without.
        #[serde(default)]
        again: bool,
    },
    McpStatus,
    McpRestart {
        instance: String,
    },
    McpConsolidate {
        id: String,
        others: BTreeSet<String>,
        #[serde(default)]
        unlink: BTreeSet<String>,
        mode: crate::mcp::shared::Mode,
        idle: u64,
        review: Option<String>,
    },
    McpMode {
        id: String,
        mode: crate::mcp::shared::Mode,
        idle: u64,
        review: Option<String>,
    },
    /// The config a shared server starts from.
    McpConfig {
        id: String,
    },
    /// Review an edited shared config. Repeat with the review to apply it.
    McpEditConfig {
        id: String,
        expected: String,
        text: String,
        review: Option<String>,
    },
    /// Read servers from a pasted config, command or URL. Changes nothing.
    McpRead {
        text: String,
    },
    McpAdd {
        version: u64,
        #[serde(default)]
        group: String,
        servers: Vec<crate::mcp::add::Draft>,
        /// Where they came from, such as a registry entry.
        origin: Option<String>,
    },
    /// Take secrets out of a package before someone shares it, unless this
    /// device's settings leave them in.
    Filter {
        package: package::Package,
    },
    Preferences,
    SetPreferences {
        changes: serde_json::Map<String, serde_json::Value>,
    },
    Usage {
        harnesses: Option<Vec<String>>,
        /// Days of history up to today. Versions without it read 31.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        days: Option<u16>,
    },
    /// What was used lately, and what loads at the start of a session.
    Activity {
        harnesses: Option<Vec<String>>,
    },
    /// What in the library suits projects, from what each one uses.
    Suggest {
        /// Every project that RigRune knows, when left out.
        #[serde(default)]
        folders: Option<Vec<PathBuf>>,
        /// How much to suggest. Versions without it suggest what is normal.
        #[serde(default)]
        level: crate::stack::Level,
    },
    /// About how many tokens everything in some collections takes.
    Weigh {
        groups: BTreeSet<String>,
    },
    Accounts {
        harnesses: Option<Vec<String>>,
    },
    /// When limits refilled, and how much of them was unused.
    Resets {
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
    /// Keep collections the same as in a Git repository.
    Sync(super::sync::Request),
    /// Commands harnesses may not run, or have to ask about first.
    Permissions(crate::permissions::Request),
    /// One configuration for every harness.
    Config(crate::config::Request),
    /// The commands that agents ran lately, and the rules there are for them.
    Commands {
        harnesses: Option<Vec<String>>,
    },
    /// Search and resume the sessions of every harness.
    Sessions(super::sessions::Request),
    /// Ask a harness what else suits a project.
    Ask(super::run::ask::Ask),
    /// What `Ask` asks about a project, and which harnesses it can ask.
    Asking {
        folder: PathBuf,
    },
    /// The models that a harness offers.
    Models {
        harness: String,
    },
    /// Try prompts and see which harnesses open a skill.
    Trial(super::run::trial::Request),
    /// Save, rename or delete a named set of deployments.
    Profile(super::profiles::Request),
    /// Set up a project from its `apm.yml`, or write one.
    Project(package::project::Request),
    /// Notes that Claude Code keeps for itself in each project.
    Memory(crate::memory::Request),
    /// Add or remove a machine. Runs on this computer only.
    Machine(MachineSetup),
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
    /// Match the resources of two machines. The digests come from each one.
    Differences {
        left: package::Side,
        right: package::Side,
        #[serde(default)]
        base: BTreeMap<String, String>,
    },
    /// Put another machine's version in place of the copies here.
    Replace {
        version: u64,
        ids: BTreeSet<String>,
        package: package::Package,
        review: Option<String>,
    },
    /// What `right` changes compared with `left`, file by file.
    Compare {
        left: String,
        right: String,
    },
    /// This version of RigRune and, when asked to check, the newest release.
    /// Runs on this computer only.
    Release {
        #[serde(default)]
        check: bool,
    },
    Inspect {
        id: String,
        /// Show files that hold private account state, read-only.
        #[serde(default)]
        private: bool,
        /// Show only this resource's entry in its file.
        #[serde(default)]
        entry: bool,
    },
    Configure {
        id: String,
        expected: String,
        fields: BTreeMap<String, String>,
    },
    Compat {
        harness: String,
        on: bool,
        review: Option<String>,
        /// Apply at once, without a separate review.
        #[serde(default)]
        now: bool,
    },
    /// Move skills out of a shared folder, into the library, and deploy each
    /// one only to these harnesses.
    Cleanup {
        version: u64,
        keep: BTreeMap<String, BTreeSet<String>>,
        /// The collection that deploys them.
        group: String,
        review: Option<String>,
    },
    DeleteResources {
        version: u64,
        ids: BTreeSet<String>,
        review: Option<String>,
    },
    Edit {
        id: String,
        expected: String,
        text: String,
        review: Option<String>,
        /// `text` is the resource's entry, not the whole file.
        #[serde(default)]
        entry: bool,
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
        #[serde(default)]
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
        /// List what the Claude Code plugin in this folder has instead.
        plugin: Option<String>,
        /// Compare the selected paths with this import instead.
        source: Option<PathBuf>,
        repo: String,
        revision: Option<String>,
        #[serde(default)]
        paths: BTreeSet<String>,
    },
    /// What resources in a repository, or in a package, let an agent do.
    Abilities {
        package: Option<package::Package>,
        #[serde(default)]
        repo: String,
        revision: Option<String>,
        #[serde(default)]
        paths: BTreeSet<String>,
        name: Option<String>,
        /// Only what this import can't do yet.
        source: Option<PathBuf>,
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
        #[serde(default)]
        group: String,
        version: u64,
    },
    /// Start a new skill, agent or command in the library.
    Create {
        version: u64,
        kind: String,
        name: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        group: String,
    },
    /// Put the skill that teaches agents to use RigRune in the library, or
    /// bring it up to date.
    Teach,
    /// Give the library its own copy of what a harness or project has. The
    /// copy takes its place in collections.
    CopyToLibrary {
        version: u64,
        ids: BTreeSet<String>,
    },
    Save {
        version: u64,
        catalog: Catalog,
    },
    /// Save only what changed in the catalog, for [`crate::patch`].
    Change {
        version: u64,
        patch: serde_json::Value,
    },
    /// Rename or move a collection and everything inside it. Its
    /// deployments follow.
    Rename {
        version: u64,
        from: String,
        to: String,
    },
    /// Put collections in a folder, which is a collection too. An empty name
    /// is the top level. Their deployments follow.
    Move {
        version: u64,
        names: Vec<String>,
        folder: String,
    },
    Restore {
        id: String,
    },
    Refresh {
        target: Target,
        #[serde(default)]
        adopt: bool,
        exclude: Option<BTreeSet<String>>,
        /// What to do with different resources already at the destination.
        #[serde(default)]
        existing: crate::deploy::Choices,
        review: Option<String>,
    },
    Switch {
        minutes: Option<u32>,
        target: Target,
        #[serde(default)]
        adopt: bool,
        #[serde(default)]
        exclude: BTreeSet<String>,
        #[serde(default)]
        existing: crate::deploy::Choices,
        enable: bool,
        review: Option<String>,
    },
}

/// Steps for adding and removing machines.
#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub(crate) enum MachineSetup {
    /// Check an address: its host key, if new, and its RigRune version
    Probe {
        address: String,
        name: Option<String>,
    },
    /// Install or update RigRune with Cargo over SSH
    Install {
        alias: String,
        fingerprint: Option<String>,
    },
    /// Trust the checked host key and add the machine
    Connect {
        alias: String,
        fingerprint: Option<String>,
    },
    /// Add a machine with a code from `rigrune pair`
    Pair { code: String, name: Option<String> },
    /// Delete RigRune's settings for a machine and end its pairing
    Forget {
        alias: String,
        identity: Option<String>,
    },
}
