//! `MEMORY.md`, with one line for each note: `- [Title](file.md) — what it's
//! about`. Claude Code writes it, and people do too, so anything else in it
//! stays as it is.

use std::ops::Range;

/// How much of it Claude Code reads when a session starts. What comes after
/// is as good as gone.
pub const LINES: usize = 200;
pub const BYTES: usize = 25_000;

pub struct Line<'a> {
    pub title: &'a str,
    pub file: &'a str,
    pub about: &'a str,
}

/// A list item that starts with a link to a note.
pub fn line(text: &str) -> Option<Line<'_>> {
    let item = text.trim_start();
    let item = ["- ", "* ", "+ "].iter().find_map(|m| item.strip_prefix(m));
    let link = item?.trim_start().trim_start_matches("**");
    let (title, rest) = link.strip_prefix('[')?.split_once("](")?;
    let (file, about) = rest.split_once(')')?;
    let file = file.trim().trim_start_matches("./");
    let about = about.trim_start_matches(['*', ' ', '—', '–', '-', ':']);
    Some(Line {
        title: title.trim(),
        file: file
            .strip_prefix('<')
            .map_or(file, |f| f.trim_end_matches('>')),
        about: about.trim(),
    })
}

/// Where the item for `file` is: its line, and what is indented below that.
/// Lines for other notes are items of their own, also below it.
pub fn item(text: &str, file: &str) -> Option<Range<usize>> {
    let mut found: Option<(Range<usize>, usize)> = None;
    let mut at = 0;
    for row in text.split_inclusive('\n') {
        let depth = row.len() - row.trim_start().len();
        let (of, start) = (line(row).map(|l| l.file), at);
        at += row.len();
        match &mut found {
            None if of == Some(file) => found = Some((start..at, depth)),
            None => (),
            Some((item, above)) if of.is_none() && !row.trim().is_empty() && depth > *above => {
                item.end = at;
            }
            Some(_) => break,
        }
    }
    found.map(|(item, _)| item)
}

/// The index without the item for `file`.
pub fn without(text: &str, file: &str) -> String {
    let mut text = text.to_owned();
    while let Some(item) = item(&text, file) {
        text.replace_range(item, "");
    }
    text
}

/// The index with this item for `file`: in place of the old one, or at the
/// end.
pub fn with(text: &str, file: &str, new: &str) -> String {
    let mut out = text.to_owned();
    match item(text, file) {
        Some(item) => {
            let end = item.end - usize::from(text[item.clone()].ends_with('\n'));
            out.replace_range(item.start..end, new);
        }
        None => {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out += new;
            out.push('\n');
        }
    }
    out
}

/// The index with another description of `file`. None when its line says
/// something else than the old one.
pub fn described(text: &str, file: &str, old: &str, new: &str) -> Option<String> {
    let start = line_of(text, file).filter(|l| l.about == old)?.about;
    let at = start.as_ptr() as usize - text.as_ptr() as usize;
    Some(format!("{}{new}{}", &text[..at], &text[at + old.len()..]))
}

pub fn line_of<'a>(text: &'a str, file: &str) -> Option<Line<'a>> {
    text.lines().filter_map(line).find(|line| line.file == file)
}

/// The part that Claude Code reads.
pub fn read(text: &str) -> &str {
    let lines = text.split_inclusive('\n').take(LINES).map(str::len);
    let end = lines.sum::<usize>().min(BYTES);
    &text[..text.floor_char_boundary(end)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Notes\n\nBuild with make.\n- [Commit rules](commits.md) — small ones\n  and signed\n- [Ports](./ports.md): 3000 is taken\n  - [Old](old.md)\n* **[Style](style.md)** - plain\n\nSee [ports](ports.md) too.\n";

    #[test]
    fn an_index_loses_only_the_line_for_one_note() {
        let found = TEXT.lines().filter_map(line);
        let found = found
            .map(|l| (l.title, l.file, l.about))
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                ("Commit rules", "commits.md", "small ones"),
                ("Ports", "ports.md", "3000 is taken"),
                ("Old", "old.md", ""),
                ("Style", "style.md", "plain"),
            ]
        );
        assert_eq!(
            without(TEXT, "commits.md"),
            TEXT.replace(
                "- [Commit rules](commits.md) — small ones\n  and signed\n",
                ""
            )
        );
        assert_eq!(
            without(TEXT, "ports.md"),
            TEXT.replace("- [Ports](./ports.md): 3000 is taken\n", "")
        );
        assert_eq!(without(TEXT, "gone.md"), TEXT);
    }

    #[test]
    fn a_line_goes_where_the_old_one_was_or_to_the_end() {
        let new = "- [Ports](ports.md) — ask first";
        assert_eq!(
            with(TEXT, "ports.md", new),
            TEXT.replace("- [Ports](./ports.md): 3000 is taken", new)
        );
        assert_eq!(
            with("- [A](a.md)", "ports.md", new),
            format!("- [A](a.md)\n{new}\n")
        );
        assert_eq!(with("", "ports.md", new), format!("{new}\n"));
        // Only a line that repeats the old description gets the new one.
        assert_eq!(
            described(TEXT, "ports.md", "3000 is taken", "4000 is"),
            Some(TEXT.replace("3000 is taken", "4000 is"))
        );
        assert_eq!(described(TEXT, "ports.md", "3000", "4000 is"), None);
    }

    #[test]
    fn only_the_start_of_a_long_index_is_read() {
        let long = "- [A](a.md)\n".repeat(LINES + 5);
        assert_eq!(read(&long).lines().count(), LINES);
        let wide = "é".repeat(BYTES);
        assert_eq!(read(&wide).len(), BYTES);
        assert_eq!(read(TEXT), TEXT);
    }
}
