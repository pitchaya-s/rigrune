//! Words for what most commands take in the same way, so that each argument
//! says what it is and a command only describes its own.

pub(super) fn explained(command: clap::Command, parent: &str) -> clap::Command {
    let name = command.get_name().to_owned();
    command
        .mut_args(|mut arg| {
            if arg
                .get_default_values()
                .iter()
                .any(|value| value.is_empty())
            {
                arg = arg.hide_default_value(true);
            }
            let id = arg.get_id().as_str().to_owned();
            let collection = id == "group" || parent == "collection" && id == "name";
            if collection {
                arg = arg.value_name("COLLECTION");
            }
            let value = arg.get_value_names().and_then(|names| names.first());
            let value = value.map(|name| name.to_string()).unwrap_or_default();
            if arg.get_help().is_some() {
                return arg;
            }
            match about(parent, &name, &id, &value) {
                "" => arg,
                about => arg.help(about),
            }
        })
        .mut_subcommands(|command| explained(command, &name))
}

fn about(parent: &str, command: &str, id: &str, value: &str) -> &'static str {
    match (parent, command, id) {
        // Its own meaning in one command.
        ("collection", "create", "name") => "What to call it",
        ("collection", "rename", "to") => "Its new name. Parent/Child moves it inside Parent",
        ("collection", "move", "to") => {
            "The folder, made if you don't have it. Leave it out for the top level"
        }
        ("collection", "icon", "icon") => "An icon's name, such as rocket",
        ("collection", "color", "color") => "Such as #335577",
        ("account", "label", "label") => "What to show instead of the name",
        ("account", "label", "plan") => "Only for the account with this plan",
        ("account", _, "name") => "A saved account, as rigrune accounts shows it",
        ("account", _, "session") => "The session that rigrune account login --detach printed",
        ("budget", "set", "amount") => "Dollars a month",
        ("budget", "set", "threshold") => "Alert at this percentage of the limit",
        ("budget", "price", "input") => "Dollars for a million input tokens",
        ("budget", "price", "output") => "Dollars for a million output tokens",
        ("budget", "price", "cached") => {
            "Dollars for a million cached input tokens. Without it they have no price"
        }
        ("budget", _, "model") => "A model as rigrune usage --by model shows it",
        ("harness", "order", _) => "Names from rigrune harnesses, first to last",
        ("settings", "set", "value") => "One of the values that rigrune settings lists",
        ("settings", ..) => "A name from rigrune settings",
        ("machine", "add", "address") => "USER@HOST, with :PORT when it isn't 22",
        ("machine", "pair", "code") => "The code from rigrune pair",
        ("machine", "pair", "name") => "What to call the machine. Defaults to its host name",
        ("mcp", "consolidate", "others") => "Servers that start the same thing",
        ("mcp", "consolidate", "mode") => "Whether each project gets its own process",
        ("mcp", "consolidate", "idle") => "Shut down after this many seconds without clients",
        ("mcp", "connect", "key") => "The server's key from its deployed settings",
        ("mcp", "connect", "client") => "The harness's name for rigrune mcp status",
        ("sync", "disconnect", "repository") => "A name from rigrune sync list",
        ("sync", "connect", "collections") => {
            "Collections to send. Leave them out to only get what is there"
        }
        ("hook", "run", "from") => "The harness it was written for",
        ("hook", "run", "to") => "The harness that runs it",
        ("hook", "run", "command") => "The hook's command, after --",
        (_, "label", "tag") => "Add a tag. Repeat for several",
        (_, "label", "untag") => "Take a tag away. Repeat for several",
        (_, "label", "favorite") => "Add it to favorites, or take it out",
        (_, "label", "icon") => "An icon's name, or \"\" for the usual one",
        (_, "label", "color") => "Such as #335577, or \"\" for the usual one",
        (_, "list", "favorites") => "Only favorites",
        (_, "filter", "name") => "What to call the search",
        (_, "filter", "query") => "Words from a name, path or description, or a #tag",
        (_, "filter", "delete") => "Delete it",
        (_, "path", "paths") => "Folders on this machine",
        (_, "path", "remove") => "Take them out again. Their files stay",
        (_, "root", "key") => "The usual folder in Home, such as .codex or .config/opencode",
        (_, "root", "path") => "Where that folder is now",
        (_, "search", "query") => "What to look for",
        (_, "search", "source") => "Only this directory",
        (_, "search", "mcp") => "MCP servers from the registry",
        (_, "search", "hide_owned") => "Leave out what you already have",
        (_, "search", "similar") => "What is close to this resource",
        (_, "search" | "recommend", "limit") => "Show at most this many",
        (_, "search", "page") => "Which page of results",
        (_, "browse" | "install", "repo") => "OWNER/NAME on GitHub",
        (_, "browse" | "install", "revision") => "A branch, tag or commit",
        (_, "browse" | "install", "path") => {
            "A resource's path in the repository. Repeat for several"
        }
        (_, "browse" | "install", "name") => "A skill's name, instead of its path",
        (_, "browse", "file") => "Print this file",
        (_, "install", "source") => "Update this import, as listed by rigrune imports",
        (_, "install-mcp", "name") => "What to call the server",
        (_, "install-mcp", "url") => "Its https address",
        (_, "accounts", "identities") => "Merge the same account on several machines",
        (_, "accounts", "search") => "Words from a name, provider or plan",
        (_, "accounts", "status") => "Only accounts with this status",
        (_, "accounts", "sort") => "Sort by this",
        (_, "usage", "days") => "How many days to go back",
        (_, "usage", "month") => "Since the start of this month",
        (_, "usage", "by") => "What each row is",
        (_, "versions", "check") => "Look for newer versions online",
        (_, "upgrade", "yes") => "Upgrade without asking",
        (_, "batch", "apply") => "Make the changes, with the token that an earlier run printed",
        (_, "outcome", "id") => "The token from the review",
        (_, "update", "source") => "The import's folder, as listed by rigrune imports",
        (_, "create", "kind") => "What to create",
        (_, "completions", "shell") => "The shell you use",
        (_, "install" | "install-mcp" | "add" | "import", "group") => "Collection to add it to",
        // The same everywhere.
        (.., "all_machines") => "Include the machines you added",
        (.., "project") => "A project's path, or the end of it",
        (.., "version") => "Stop if the library changed since this version from rigrune catalog",
        (.., "expected") => "Stop if the file changed since this revision",
        (.., "alias") => "A name from rigrune machines",
        (.., "harness") => "A name from rigrune harnesses, such as claude",
        (.., "harnesses") => "Names from rigrune harnesses. Leave them out for all",
        _ => match value {
            "COLLECTION" => "A name from rigrune collections",
            "SERVER" | "RESOURCE" => "A name, path or ID",
            _ => "",
        },
    }
}
