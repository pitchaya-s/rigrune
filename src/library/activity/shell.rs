//! Takes a line that ran in a shell apart into its commands, just well enough
//! to say what each one starts with.

/// The words of every command in a line, also those inside `$(…)`, `bash -c`
/// and programs that start another one.
pub(super) fn commands(line: &str) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    split(line, 0, &mut found);
    found
}

/// The same for a program that was started with these words.
pub(super) fn program(words: Vec<String>) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    keep(words, 0, &mut found);
    found
}

/// Words that mean something to the shell itself, before a command.
const KEYWORDS: [&str; 13] = [
    "if", "then", "elif", "else", "while", "until", "do", "time", "!", "{", "exec", "command",
    "builtin",
];
/// Lines that start with one of these run nothing.
const NOTHING: [&str; 9] = [
    "for", "case", "esac", "fi", "done", "select", "function", "}", "in",
];

fn split(line: &str, depth: u8, found: &mut Vec<Vec<String>>) {
    if depth > 6 {
        return;
    }
    let chars = line.chars().collect::<Vec<_>>();
    let mut words = Vec::<String>::new();
    let mut word = None::<String>;
    let mut skip_word = false;
    let mut at = 0;
    let mut ends = Vec::<String>::new();
    macro_rules! end_word {
        () => {
            if let Some(word) = word.take()
                && !std::mem::take(&mut skip_word)
            {
                words.push(word);
            }
        };
    }
    macro_rules! end_command {
        () => {
            end_word!();
            keep(std::mem::take(&mut words), depth, found);
        };
    }
    while at < chars.len() {
        let c = chars[at];
        let next = chars.get(at + 1).copied();
        match c {
            '\\' => {
                // A line break after a backslash is nothing at all.
                if next != Some('\n') {
                    word.get_or_insert_default().extend(next);
                }
                at += 1;
            }
            '\'' => {
                let end = chars[at + 1..].iter().position(|c| *c == '\'');
                let end = end.map_or(chars.len(), |end| at + 1 + end);
                word.get_or_insert_default()
                    .extend(&chars[at + 1..end.min(chars.len())]);
                at = end;
            }
            '"' => {
                let word = word.get_or_insert_default();
                at += 1;
                while at < chars.len() && chars[at] != '"' {
                    match (chars[at], chars.get(at + 1)) {
                        ('\\', Some(c)) => {
                            word.push(*c);
                            at += 1;
                        }
                        ('$', Some('(')) | ('`', _) => {
                            at = inner(&chars, at, depth, found);
                            word.push('$');
                        }
                        (c, _) => word.push(c),
                    }
                    at += 1;
                }
            }
            '$' if next == Some('(') => {
                at = inner(&chars, at, depth, found);
                word.get_or_insert_default().push('$');
            }
            '`' => {
                at = inner(&chars, at, depth, found);
                word.get_or_insert_default().push('$');
            }
            '#' if word.is_none() => {
                while at + 1 < chars.len() && chars[at + 1] != '\n' {
                    at += 1;
                }
            }
            '<' if next == Some('<') && chars.get(at + 2) != Some(&'<') => {
                end_word!();
                at += 2;
                while matches!(chars.get(at), Some('-' | ' ')) {
                    at += 1;
                }
                let end = chars[at..]
                    .iter()
                    .take_while(|c| !c.is_whitespace() && !";|&)<>".contains(**c))
                    .collect::<String>();
                at += end.chars().count();
                ends.push(end.replace(['\'', '"', '\\'], ""));
                continue;
            }
            '<' | '>' => {
                // The number before a redirection belongs to it.
                if word
                    .as_ref()
                    .is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()))
                {
                    word = None;
                }
                end_word!();
                while matches!(chars.get(at + 1), Some('>' | '<' | '&' | '|')) {
                    at += 1;
                }
                skip_word = true;
                while chars.get(at + 1) == Some(&' ') {
                    at += 1;
                }
            }
            '&' if next == Some('>') => {}
            '\n' if !ends.is_empty() => {
                end_command!();
                // What comes next is text, up to each of the names.
                for end in ends.drain(..) {
                    loop {
                        let line = chars[at + 1..]
                            .iter()
                            .take_while(|c| **c != '\n')
                            .collect::<String>();
                        at += 1 + line.chars().count();
                        if at >= chars.len() || line.trim_matches('\t') == end {
                            break;
                        }
                    }
                }
                continue;
            }
            ';' | '|' | '&' | '\n' | '(' | ')' => {
                end_command!();
            }
            c if c.is_whitespace() => end_word!(),
            c => word.get_or_insert_default().push(c),
        }
        at += 1;
    }
    end_command!();
}

/// Read `$(…)` or a pair of backticks from `at`, and return where it ends.
fn inner(chars: &[char], at: usize, depth: u8, found: &mut Vec<Vec<String>>) -> usize {
    let (start, end) = if chars[at] == '`' {
        let end = chars[at + 1..].iter().position(|c| *c == '`');
        (at + 1, end.map_or(chars.len(), |end| at + 1 + end))
    } else {
        let mut open = 0;
        let mut quote = None;
        let end = (at + 1..chars.len()).find(|i| {
            match (chars[*i], quote) {
                (c, Some(q)) if c == q => quote = None,
                (_, Some(_)) => {}
                (c @ ('\'' | '"'), None) => quote = Some(c),
                ('(', None) => open += 1,
                (')', None) => open -= 1,
                _ => {}
            }
            open == 0
        });
        (at + 2, end.unwrap_or(chars.len()))
    };
    // `$((1 + 2))` is a sum.
    if chars.get(start) != Some(&'(') || chars[at] == '`' {
        let text = chars[start.min(end)..end].iter().collect::<String>();
        split(&text, depth + 1, found);
    }
    end
}

/// Keep a command without what only prepares it.
fn keep(words: Vec<String>, depth: u8, found: &mut Vec<Vec<String>>) {
    let assigns = |word: &str| {
        word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    let mut words = &words[..];
    while let [first, rest @ ..] = words {
        let options = |mut rest: &[String], values: &[&str]| {
            while let [option, more @ ..] = rest
                && option.starts_with('-')
            {
                let value = values.contains(&option.as_str()) && !more.is_empty();
                rest = &more[usize::from(value)..];
            }
            words.len() - rest.len()
        };
        let skip = match first.as_str() {
            word if KEYWORDS.contains(&word) || assigns(word) => 1,
            word if NOTHING.contains(&word) => return,
            "env" | "nohup" | "setsid" => options(rest, &["-u"]),
            "nice" => options(rest, &["-n"]),
            "stdbuf" => options(rest, &["-o", "-e", "-i"]),
            "timeout" => options(rest, &["-s", "-k"]) + 1,
            "xargs" => options(rest, &["-I", "-n", "-P", "-L", "-d", "-a"]),
            shell
                if ["bash", "sh", "zsh", "fish"]
                    .contains(&shell.rsplit('/').next().unwrap_or(shell)) =>
            {
                let script = rest.iter().position(|word| {
                    word.starts_with('-') && !word.starts_with("--") && word.ends_with('c')
                });
                if let Some(script) = script.and_then(|at| rest.get(at + 1)) {
                    split(script, depth + 1, found);
                    return;
                }
                break;
            }
            _ => break,
        };
        words = &words[skip.min(words.len())..];
    }
    if !words.is_empty() {
        found.push(words.to_vec());
    }
}

/// Programs whose first words say what they do, and how many of them.
const DEEP: [(&str, usize); 63] = [
    ("git", 1),
    ("gh", 2),
    ("glab", 2),
    ("npm", 1),
    ("pnpm", 1),
    ("yarn", 1),
    ("bun", 1),
    ("npx", 1),
    ("bunx", 1),
    ("pnpx", 1),
    ("deno", 1),
    ("cargo", 1),
    ("rustup", 1),
    ("go", 1),
    ("make", 1),
    ("just", 1),
    ("pip", 1),
    ("pip3", 1),
    ("pipx", 1),
    ("uv", 1),
    ("uvx", 1),
    ("poetry", 1),
    ("conda", 1),
    ("gem", 1),
    ("bundle", 1),
    ("composer", 1),
    ("dotnet", 1),
    ("mvn", 1),
    ("gradle", 1),
    ("./gradlew", 1),
    ("docker", 1),
    ("podman", 1),
    ("docker-compose", 1),
    ("kubectl", 1),
    ("helm", 1),
    ("terraform", 1),
    ("tofu", 1),
    ("pulumi", 1),
    ("ansible", 1),
    ("aws", 2),
    ("gcloud", 2),
    ("az", 2),
    ("gsutil", 1),
    ("vercel", 1),
    ("netlify", 1),
    ("fly", 1),
    ("flyctl", 1),
    ("heroku", 1),
    ("railway", 1),
    ("supabase", 1),
    ("firebase", 1),
    ("wrangler", 1),
    ("stripe", 1),
    ("twine", 1),
    ("brew", 1),
    ("apt", 1),
    ("apt-get", 1),
    ("dnf", 1),
    ("pacman", 0),
    ("systemctl", 1),
    ("launchctl", 1),
    ("sudo", 1),
    ("rigrune", 1),
];

/// Commands that deserve a rule, and why. Those with the most to lose come
/// first. Everything that starts with one of these belongs to it.
const RISKS: [(&str, &str); 73] = [
    ("sudo", "Runs as administrator"),
    ("doas", "Runs as administrator"),
    ("git push --force", "Replaces commits on the server"),
    ("git push -f", "Replaces commits on the server"),
    (
        "git push --force-with-lease",
        "Replaces commits on the server",
    ),
    ("terraform destroy", "Deletes servers"),
    ("tofu destroy", "Deletes servers"),
    ("pulumi destroy", "Deletes servers"),
    ("terraform apply", "Changes servers"),
    ("tofu apply", "Changes servers"),
    ("pulumi up", "Changes servers"),
    ("kubectl delete", "Deletes from a cluster"),
    ("kubectl apply", "Changes a cluster"),
    ("helm uninstall", "Deletes from a cluster"),
    ("helm upgrade", "Changes a cluster"),
    ("helm install", "Changes a cluster"),
    ("gh repo delete", "Deletes a repository"),
    ("dropdb", "Deletes a database"),
    ("mkfs", "Erases a disk"),
    ("dd", "Writes to disks"),
    ("shutdown", "Turns off the computer"),
    ("reboot", "Restarts the computer"),
    ("rm -rf", "Deletes folders"),
    ("rm -fr", "Deletes folders"),
    ("rm -r", "Deletes folders"),
    ("git reset --hard", "Throws away changes"),
    ("git clean", "Deletes files Git doesn't know"),
    ("git checkout --", "Throws away changes"),
    ("git checkout .", "Throws away changes"),
    ("git restore", "Throws away changes"),
    ("git stash drop", "Throws away changes"),
    ("git stash clear", "Throws away changes"),
    ("git branch -D", "Deletes a branch"),
    ("npm publish", "Publishes a package"),
    ("pnpm publish", "Publishes a package"),
    ("yarn publish", "Publishes a package"),
    ("bun publish", "Publishes a package"),
    ("cargo publish", "Publishes a package"),
    ("uv publish", "Publishes a package"),
    ("poetry publish", "Publishes a package"),
    ("twine upload", "Publishes a package"),
    ("gem push", "Publishes a package"),
    ("docker push", "Publishes an image"),
    ("gh release create", "Publishes a release"),
    ("gh release delete", "Deletes a release"),
    ("gh pr merge", "Merges a pull request"),
    ("vercel deploy", "Changes a website"),
    ("vercel --prod", "Changes a website"),
    ("netlify deploy", "Changes a website"),
    ("fly deploy", "Changes servers"),
    ("wrangler deploy", "Changes a website"),
    ("firebase deploy", "Changes a website"),
    ("git push", "Sends commits to the server"),
    ("aws", "Reaches your AWS account"),
    ("gcloud", "Reaches your Google Cloud account"),
    ("az", "Reaches your Azure account"),
    ("psql", "Reaches a database"),
    ("mysql", "Reaches a database"),
    ("mongosh", "Reaches a database"),
    ("redis-cli", "Reaches a database"),
    ("ssh", "Reaches another computer"),
    ("scp", "Reaches another computer"),
    ("docker system prune", "Deletes images and containers"),
    ("docker volume rm", "Deletes data of containers"),
    ("crontab", "Changes scheduled jobs"),
    ("chmod -R", "Changes who can use files"),
    ("chown", "Changes who owns files"),
    ("rm", "Deletes files"),
    ("kill", "Stops programs"),
    ("pkill", "Stops programs"),
    ("killall", "Stops programs"),
    ("curl", "Goes online"),
    ("wget", "Goes online"),
];

/// Builtins and programs that only print, wait or move between folders.
const QUIET: [&str; 33] = [
    "cd", "echo", "export", "set", "unset", "true", "false", ":", "exit", "return", "wait",
    "printf", "test", "[", "[[", "pwd", "local", "read", "shift", "source", ".", "trap", "sleep",
    "pushd", "popd", "declare", "alias", "eval", "break", "continue", "type", "ulimit", "date",
];

/// The place of a command among those that deserve a rule, and why.
pub(super) fn risk(start: &str) -> Option<(usize, &'static str)> {
    let known = |(_, (words, _)): &(usize, &(&str, &str))| begins(start, words);
    let found = RISKS.iter().enumerate().filter(known);
    let (at, (_, why)) = found.max_by_key(|(_, (words, _))| words.len())?;
    Some((at, why))
}

fn begins(command: &str, words: &str) -> bool {
    let rest = command.strip_prefix(words);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// The first words of a command, as many as say what it does. None for what
/// nobody needs a rule for.
pub(super) fn start(words: &[String]) -> Option<String> {
    let program = words.first()?.as_str();
    if QUIET.contains(&program) || program.contains(['$', '*', '=']) {
        return None;
    }
    let mut words = &words[1..];
    // `git -C folder push` is still a push.
    while program == "git"
        && let [option, _, rest @ ..] = words
        && matches!(option.as_str(), "-C" | "-c")
    {
        words = rest;
    }
    let said = words.join(" ");
    let whole = format!("{program} {said}");
    let risks = RISKS.iter().map(|(words, _)| *words);
    let risk = risks
        .filter(|risk| begins(&whole, risk))
        .max_by_key(|risk| risk.len());
    let deep = DEEP.iter().find(|(name, _)| *name == program);
    let plain = |word: &&String| {
        word.starts_with(|c: char| c.is_ascii_alphabetic())
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_:".contains(c))
    };
    let depth = match (deep.map_or(0, |(_, depth)| *depth), words.first()) {
        (1, Some(word)) if program == "docker" && word == "compose" => 2,
        (1, Some(word)) if program == "uv" && matches!(word.as_str(), "pip" | "tool") => 2,
        (1, Some(word)) if word == "run" && program != "docker" && program != "podman" => 2,
        (depth, _) => depth,
    };
    let mut start = program.to_owned();
    for word in words.iter().take_while(plain).take(depth) {
        start = start + " " + word;
    }
    match risk {
        Some(risk) if risk.len() > start.len() => Some(risk.into()),
        _ => Some(start),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(line: &str) -> Vec<String> {
        commands(line)
            .iter()
            .filter_map(|words| start(words))
            .collect()
    }

    #[test]
    fn a_line_comes_apart_into_its_commands() {
        for (line, expected) in [
            ("git status", &["git status"][..]),
            (
                "cd x && git push --force origin main",
                &["git push --force"],
            ),
            ("git push origin main --force", &["git push"]),
            ("git -C ../a push", &["git push"]),
            (
                "A=1 B='x y' npm run build | tee log",
                &["npm run build", "tee"],
            ),
            ("rm -rf \"$DIR\"; ls", &["rm -rf", "ls"]),
            ("rm -f a.txt", &["rm"]),
            ("echo 'rm -rf / && sudo x' # sudo y", &[]),
            ("echo \"$(git rev-parse HEAD)\"", &["git rev-parse"]),
            (
                "bash -lc 'cd /tmp && sudo apt-get install x'",
                &["sudo apt-get"],
            ),
            (
                "timeout 60 cargo test --locked 2>&1 > out.txt",
                &["cargo test"],
            ),
            ("find . -name x -print0 | xargs -0 -n 1 rm", &["find", "rm"]),
            ("for f in *; do rm \"$f\"; done", &["rm"]),
            (
                "if git diff --quiet; then gh pr merge 3; fi",
                &["git diff", "gh pr merge"],
            ),
            (
                "cat > a.sh <<'EOF'\nsudo rm -rf /\nEOF\nchmod +x a.sh",
                &["cat", "chmod"],
            ),
            ("python3 - <<EOF && ls\nimport os\nEOF", &["python3", "ls"]),
            ("docker compose up -d", &["docker compose up"]),
            ("$CMD x; \"$BIN\" y", &[]),
            ("ls 2>/dev/null >&2", &["ls"]),
            ("a \\\n  --b c", &["a"]),
            ("echo $((1 + 2)); id", &["id"]),
            ("x \"unfinished", &["x"]),
            ("x $(unfinished", &["unfinished", "x"]),
        ] {
            assert_eq!(starts(line), expected, "{line}");
        }
    }

    #[test]
    fn each_risk_is_its_own_start() {
        for (command, _) in RISKS {
            let words = command.split(' ').map(str::to_owned).collect::<Vec<_>>();
            assert_eq!(start(&words).as_deref(), Some(command));
            assert!(risk(command).is_some());
        }
        assert_eq!(risk("git push").unwrap().1, "Sends commits to the server");
        assert!(risk("git pushy").is_none() && risk("rmdir").is_none());
    }
}
