//! Feedback export: annotations as numbered Markdown a coding agent reads without a schema.
//!
//! `# Annotations on <name>`, then the general comment about the whole document if there is
//! one, then one `## Annotation N (line X)` per annotation in document order: what kind of
//! note it is, the quoted text, the body as a blockquote, and one `Image: <absolute path>`
//! line per attached image. Deleted text is fenced so quoted markdown cannot escape. A
//! thread is its passage and its messages labeled by author; one whose passage is gone
//! comes last, marked as such.

use std::fmt::Write as _;
use std::ops::Range;

use plannotator_tui_schema::thread::{Author, messages};
use plannotator_tui_schema::{Annotation, Kind, Thread};

/// One annotation placed in the document, as the exporter needs it.
pub(crate) struct Entry<'a> {
    pub(crate) annotation: &'a Annotation,
    /// The annotated source text, as the agent should read it.
    pub(crate) quote: String,
    /// 1-based source line span of the annotated range; `None` where source lines mean
    /// nothing to the reader (a terminal review), and the heading omits them.
    pub(crate) lines: Option<(usize, usize)>,
}

/// The body with no detached threads; the app always goes through
/// `feedback_with_detached`.
#[cfg(test)]
pub(crate) fn feedback(name: &str, entries: &[Entry<'_>]) -> String {
    feedback_with_detached(name, None, entries, &[])
}

/// `feedback`, led by the general comment and followed by threads whose passage no longer
/// resolves.
pub(crate) fn feedback_with_detached(
    name: &str,
    general: Option<&Annotation>,
    entries: &[Entry<'_>],
    detached: &[&Annotation],
) -> String {
    if general.is_none() && entries.is_empty() && detached.is_empty() {
        return "No annotations.".to_owned();
    }
    let mut out = format!("# Annotations on {name}\n\n");
    if let Some(general) = general {
        let _ = writeln!(out, "## General feedback\n> {}", quote_lines(general.body.trim()));
        write_images(&mut out, general);
        out.push('\n');
    }
    for (i, entry) in entries.iter().enumerate() {
        let quoted = entry.quote.as_str();
        let line_label = match entry.lines {
            Some((a, b)) if a == b => format!(" (line {a})"),
            Some((a, b)) => format!(" (lines {a}\u{2013}{b})"),
            None => String::new(),
        };
        let _ = writeln!(out, "## Annotation {}{line_label}", i + 1);
        if let Some(name) = &entry.annotation.author_name {
            let _ = writeln!(out, "From: {name}");
        }
        if is_thread(entry.annotation) {
            write_thread(&mut out, &single_line(quoted), entry.annotation);
            continue;
        }
        let body = entry.annotation.body.trim();
        match entry.annotation.anchor.kind() {
            Kind::Delete => {
                out.push_str("Remove this:\n");
                out.push_str(&fenced(quoted));
                let _ = writeln!(out, "> {}", if body.is_empty() { "I don't want this." } else { body });
            }
            Kind::LooksGood => {
                let _ = writeln!(out, "Looks good: \"{}\"", single_line(quoted));
                if !body.is_empty() {
                    let _ = writeln!(out, "> {}", quote_lines(body));
                }
            }
            Kind::Comment | Kind::General => {
                let _ = writeln!(out, "Comment on: \"{}\"", single_line(quoted));
                let _ = writeln!(out, "> {}", quote_lines(body));
            }
        }
        write_images(&mut out, entry.annotation);
        for reply in &entry.annotation.replies {
            let who = reply.author.as_deref().unwrap_or("reply");
            let _ = writeln!(out, "- **Reply ({who}):** {}", reply.body.replace('\n', "\n  "));
        }
        out.push('\n');
    }
    for (i, annotation) in detached.iter().enumerate() {
        let _ = writeln!(out, "## Annotation {} (passage since changed)", entries.len() + i + 1);
        write_thread(&mut out, &single_line(annotation.anchor.rendered()), annotation);
    }
    out
}

fn is_thread(annotation: &Annotation) -> bool {
    Thread::of(annotation).ok().flatten().is_some()
}

fn write_thread(out: &mut String, quote: &str, annotation: &Annotation) {
    let resolved = Thread::of(annotation).ok().flatten().is_some_and(|t| t.resolved);
    let state = if resolved { " (resolved)" } else { "" };
    let _ = writeln!(out, "Thread on: \"{quote}\"{state}");
    for message in messages(annotation) {
        let who = match message.author {
            Author::User => "user",
            Author::Agent => "agent",
            Author::Note => "user, for you (not answered in the thread)",
        };
        let _ = writeln!(out, "- **{who}:** {}", message.body.trim().replace('\n', "\n  "));
    }
    write_images(out, annotation);
    out.push('\n');
}

/// A whole line per path, so a path with spaces needs no quoting or escaping.
fn write_images(out: &mut String, annotation: &Annotation) {
    for image in &annotation.plannotator_tui.images {
        let _ = writeln!(out, "Image: {image}");
    }
}

/// A fence longer than any backtick run inside the text, so quoted markdown cannot escape.
fn fenced(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{text}\n{fence}\n")
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn quote_lines(text: &str) -> String {
    text.replace('\n', "\n> ")
}

/// The source text under `range`, less the line breaks at `joins`: breaks a wrapper
/// inserted inside a token, which were never in the text the reader saw printed.
pub(crate) fn quote(source: &str, range: &Range<usize>, joins: &[usize]) -> String {
    let text = source.get(range.clone()).unwrap_or("");
    text.char_indices()
        .filter(|(offset, _)| joins.binary_search(&(range.start + offset)).is_err())
        .map(|(_, ch)| ch)
        .collect()
}

/// 1-based line numbers of the first and last byte of `range`.
pub(crate) fn line_span(source: &str, range: &Range<usize>) -> (usize, usize) {
    let line_at = |offset: usize| source.get(..offset).map_or(1, |s| s.matches('\n').count() + 1);
    (line_at(range.start), line_at(range.end.saturating_sub(1).max(range.start)))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]
mod tests {
    use super::*;
    use plannotator_tui_schema::{Anchor, SourceRange, State};

    fn annotation(source: &str, quote: &str, kind: Kind, body: &str) -> (Annotation, Range<usize>) {
        let start = source.find(quote).expect("present");
        let range = start..start + quote.len();
        let source_range = SourceRange { start, end: range.end, version: "v".into() };
        let annotation = Annotation {
            id: "a".into(),
            document_id: String::new(),
            anchor: Anchor::new(quote, source, source_range, kind, None),
            body: body.into(),
            author: None,
            author_name: None,
            state: State::Open,
            attachments: Vec::new(),
            plannotator_tui: plannotator_tui_schema::NoteExtras::default(),
            created_at: String::new(),
            updated_at: String::new(),
            replies: Vec::new(),
            other: std::collections::BTreeMap::default(),
        };
        (annotation, range)
    }

    #[test]
    fn export_matches_the_agent_facing_shape() {
        let source = "# Title\n\nShip the login page by Friday.\n\nDrop the `legacy` path.\n";
        let (comment, r1) = annotation(source, "login page", Kind::Comment, "Which page?\nBe specific.");
        let (delete, r2) = annotation(source, "Drop the `legacy` path.", Kind::Delete, "");
        let entries = [
            Entry { annotation: &comment, lines: Some(line_span(source, &r1)), quote: source[r1].to_owned() },
            Entry { annotation: &delete, lines: Some(line_span(source, &r2)), quote: source[r2].to_owned() },
        ];
        let out = feedback("plan.md", &entries);
        assert_eq!(
            out,
            "# Annotations on plan.md\n\n\
             ## Annotation 1 (line 3)\nComment on: \"login page\"\n> Which page?\n> Be specific.\n\n\
             ## Annotation 2 (line 5)\nRemove this:\n```\nDrop the `legacy` path.\n```\n> I don't want this.\n\n"
        );
    }

    #[test]
    fn general_feedback_comes_before_the_numbered_annotations() {
        let source = "# Title\n\nShip the login page by Friday.\n";
        let (comment, range) = annotation(source, "login page", Kind::Comment, "Which page?");
        let general =
            Annotation { anchor: Anchor::general(), body: "Too long.\nCut it.".into(), ..comment.clone() };
        let entries = [Entry {
            annotation: &comment,
            lines: Some(line_span(source, &range)),
            quote: source[range].to_owned(),
        }];
        assert_eq!(
            feedback_with_detached("plan.md", Some(&general), &entries, &[]),
            "# Annotations on plan.md\n\n\
             ## General feedback\n> Too long.\n> Cut it.\n\n\
             ## Annotation 1 (line 3)\nComment on: \"login page\"\n> Which page?\n\n"
        );
    }

    #[test]
    fn general_feedback_alone_is_still_feedback() {
        let (comment, _) = annotation("text\n", "text", Kind::Comment, "");
        let general = Annotation { anchor: Anchor::general(), body: "Fine overall.".into(), ..comment };
        assert_eq!(
            feedback_with_detached("plan.md", Some(&general), &[], &[]),
            "# Annotations on plan.md\n\n## General feedback\n> Fine overall.\n\n"
        );
    }

    #[test]
    fn the_general_comment_lists_its_images() {
        let (mut comment, _) = annotation("text\n", "text", Kind::Comment, "");
        comment.plannotator_tui.images = vec!["/shots/overview.png".into()];
        let general = Annotation { anchor: Anchor::general(), body: "Fine overall.".into(), ..comment };
        assert_eq!(
            feedback_with_detached("plan.md", Some(&general), &[], &[]),
            "# Annotations on plan.md\n\n## General feedback\n> Fine overall.\nImage: /shots/overview.png\n\n"
        );
    }

    #[test]
    fn a_thread_lists_its_images_after_its_messages() {
        let source = "Ship the login page.\n";
        let (mut thread, range) = annotation(source, "login page", Kind::Comment, "Which page?");
        Thread::default().store_on(&mut thread).expect("thread");
        thread.plannotator_tui.images = vec!["/shots/login.png".into()];
        let entries = [Entry { annotation: &thread, lines: None, quote: source[range].to_owned() }];
        let out = feedback("plan.md", &entries);
        assert!(
            out.contains("Thread on: \"login page\"\n- **user:** Which page?\nImage: /shots/login.png\n"),
            "{out}"
        );
    }

    #[test]
    fn an_entry_without_lines_has_no_line_label() {
        let source = "$ ls\n";
        let (comment, range) = annotation(source, "ls", Kind::Comment, "why");
        let entries = [Entry { annotation: &comment, lines: None, quote: source[range].to_owned() }];
        assert_eq!(
            feedback("terminal · w1:p1", &entries),
            "# Annotations on terminal · w1:p1\n\n## Annotation 1\nComment on: \"ls\"\n> why\n\n"
        );
    }

    #[test]
    fn a_resolved_thread_is_sent_marked_resolved() {
        let source = "Ship the login page.\n";
        let (mut thread, range) = annotation(source, "login page", Kind::Comment, "Which page?");
        Thread { resolved: true, ..Thread::default() }.store_on(&mut thread).expect("thread");
        let entries = [Entry { annotation: &thread, lines: None, quote: source[range].to_owned() }];
        let out = feedback("plan.md", &entries);
        assert!(out.contains("Thread on: \"login page\" (resolved)\n- **user:** Which page?"), "{out}");
    }

    #[test]
    fn a_note_in_a_thread_tells_the_main_agent_it_is_for_it() {
        let source = "Ship the login page.\n";
        let (mut thread, range) = annotation(source, "login page", Kind::Comment, "Which page?");
        Thread::default().store_on(&mut thread).expect("thread");
        let mut note: plannotator_tui_schema::Reply = serde_json::from_value(serde_json::json!({
            "id": "n1", "annotation_id": "", "body": "Rename it too.", "author": "user",
            "created_at": "", "updated_at": "", "plannotator_tui_for": "main"
        }))
        .expect("reply");
        note.annotation_id.clone_from(&thread.id);
        thread.replies.push(note);
        let entries = [Entry { annotation: &thread, lines: None, quote: source[range].to_owned() }];
        let out = feedback("plan.md", &entries);
        assert!(
            out.contains(
                "- **user:** Which page?\n- **user, for you (not answered in the thread):** Rename it too."
            ),
            "{out}"
        );
    }

    #[test]
    fn each_attached_image_is_one_line_with_its_path() {
        let source = "see the header\n";
        let (mut comment, range) = annotation(source, "header", Kind::Comment, "match this");
        comment.plannotator_tui.images = vec!["/shots/before.png".into(), "/shots/after shot.png".into()];
        let entries = [Entry { annotation: &comment, lines: Some((1, 1)), quote: source[range].to_owned() }];
        assert_eq!(
            feedback("plan.md", &entries),
            "# Annotations on plan.md\n\n## Annotation 1 (line 1)\nComment on: \"header\"\n> match this\n\
             Image: /shots/before.png\nImage: /shots/after shot.png\n\n"
        );
    }

    #[test]
    fn fences_grow_past_embedded_backticks() {
        assert!(fenced("has ``` inside").starts_with("````\n"));
    }
}
