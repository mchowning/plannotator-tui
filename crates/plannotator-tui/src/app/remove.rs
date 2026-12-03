//! Removing notes: `x` in the rail, on a block, a table row or a list item asks before
//! anything is deleted.

use std::ops::Range;

use anyhow::Result;
use plannotator_tui_schema::{Annotation, Thread};
use ratatui::crossterm::event::KeyEvent;

use super::{App, Mode};
use crate::keys::{self, Action};

/// What a pending `x` would remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Removal {
    /// One rail note, by annotation id.
    Note(String),
    /// Every note on this source range, those covering it from before included.
    /// What `x` was pressed on ("block", "row", "item") names it in the question and status.
    Within(Range<usize>, &'static str),
}

fn is_thread(annotation: &Annotation) -> bool {
    Thread::of(annotation).ok().flatten().is_some()
}

impl App {
    /// `x` or `Del` in the rail.
    pub(super) fn ask_remove_selected_note(&mut self) {
        if let Some(id) = self.rail_selected_id() {
            self.mode = Mode::ConfirmRemove(Removal::Note(id));
        }
    }

    /// `x` on the selected table row or list item, else the selected block. Asks only when
    /// there is something to remove.
    pub(super) fn ask_remove_in_block(&mut self) {
        let Some(block) = self.open.doc.blocks.get(self.selected) else { return };
        let (range, on) = match self.selected_part() {
            Some((_, range)) => (range, block.kind.part_noun()),
            None => (block.range.clone(), "block"),
        };
        if self.notes_within(&range).is_empty() {
            self.status = Some(format!("no notes on this {on}"));
        } else {
            self.mode = Mode::ConfirmRemove(Removal::Within(range, on));
        }
    }

    fn notes_within(&self, range: &Range<usize>) -> Vec<&Annotation> {
        self.open
            .store
            .placed()
            .into_iter()
            .filter(|p| crate::doc::covers(p.range, range))
            .map(|p| p.annotation)
            .collect()
    }

    /// The footer's question for `removal`.
    pub(super) fn removal_question(&self, removal: &Removal) -> String {
        let question = match removal {
            Removal::Note(id) => {
                let thread = self.rail().iter().any(|e| &e.annotation.id == id && e.thread.is_some());
                if thread {
                    "remove this thread and its conversation?".to_owned()
                } else {
                    "remove this note?".to_owned()
                }
            }
            Removal::Within(range, on) => {
                let notes = self.notes_within(range);
                let threads = notes.iter().filter(|a| is_thread(a)).count();
                match (notes.len(), threads) {
                    (1, 1) => format!("remove the thread on this {on} and its conversation?"),
                    (1, _) => format!("remove the note on this {on}?"),
                    (n, 0) => format!("remove the {n} notes on this {on}?"),
                    (n, 1) => format!("remove the {n} notes on this {on}, 1 of them a thread?"),
                    (n, t) => format!("remove the {n} notes on this {on}, {t} of them threads?"),
                }
            }
        };
        let answers = [(Action::Yes, "remove"), (Action::No, "keep")]
            .into_iter()
            .filter_map(|(action, label)| self.keys.labelled(action, label))
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        format!(" {question} {answers}")
    }

    /// `yes` or `confirm` removes; `no` or `back` keeps; every other key does nothing.
    pub(super) fn confirm_remove_key(&mut self, key: KeyEvent) -> Result<()> {
        match self.keys.action(&key, keys::CONFIRM_REMOVE) {
            Some(Action::Yes | Action::Confirm) => match std::mem::replace(&mut self.mode, Mode::Browse) {
                Mode::ConfirmRemove(removal) => self.remove(&removal),
                _ => Ok(()),
            },
            Some(Action::No | Action::Back) => {
                self.mode = Mode::Browse;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn remove(&mut self, removal: &Removal) -> Result<()> {
        match removal {
            Removal::Note(id) => {
                if self.open.store.remove(id)? {
                    self.mark_unsent();
                    self.status = Some("annotation removed".into());
                    self.clamp_rail_cursor();
                    self.sync_tree_counts();
                }
            }
            Removal::Within(range, on) => {
                let removed = self.open.store.remove_covering(&self.open.doc, range)?;
                if removed > 0 {
                    self.mark_unsent();
                    self.sync_tree_counts();
                }
                self.status = Some(format!("removed {removed} annotation(s) on {on}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
