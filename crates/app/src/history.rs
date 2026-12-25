//! Undo/redo history (standard/full).
//!
//! [`History`] keeps the inverse [`Edit`] values returned by
//! [`app_core::edit::Edit::apply`] (and by `NotesModel`'s mutation helpers).
//! Undoing applies the recorded inverse edit and pushes the returned inverse
//! onto the redo stack; redoing does the same in the other direction. The
//! document stays the source of truth for state, so the history only ever
//! holds core edits and never mutates notes itself.
//!
//! Only `app.rs` wires this module to the notes model, the action registry
//! and the UI.

use app_core::edit::Edit;

/// Undo/redo stacks of reversible core edits.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    /// Creates an empty history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the inverse of an edit that was just applied.
    ///
    /// Recording a new edit clears the redo stack, as in any undoable editor.
    pub fn record(&mut self, inverse: Edit) {
        self.undo.push(inverse);
        self.redo.clear();
    }

    /// Returns whether there is an edit to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Returns whether there is an undone edit to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undoes the most recent edit by applying its inverse through `apply`.
    ///
    /// `apply` must return the inverse of the edit it applied (normally
    /// `Edit::apply` or a notes model helper). Returns `Ok(false)` when there
    /// is nothing to undo. If `apply` fails, the stacks are left unchanged so
    /// the edit stays available.
    ///
    /// # Errors
    ///
    /// Returns the error produced by `apply` unchanged.
    pub fn undo<E>(&mut self, apply: impl FnOnce(&Edit) -> Result<Edit, E>) -> Result<bool, E> {
        step(&mut self.undo, &mut self.redo, apply)
    }

    /// Redoes the most recently undone edit through `apply`.
    ///
    /// Returns `Ok(false)` when there is nothing to redo. If `apply` fails,
    /// the stacks are left unchanged so the edit stays available.
    ///
    /// # Errors
    ///
    /// Returns the error produced by `apply` unchanged.
    pub fn redo<E>(&mut self, apply: impl FnOnce(&Edit) -> Result<Edit, E>) -> Result<bool, E> {
        step(&mut self.redo, &mut self.undo, apply)
    }
}

/// Moves the top edit from `from` to `to` by applying it through `apply`.
///
/// On success the inverse returned by `apply` becomes the new top of `to` (so
/// the reverse direction can replay it). On failure the original edit is put
/// back, leaving both stacks unchanged.
fn step<E>(
    from: &mut Vec<Edit>,
    to: &mut Vec<Edit>,
    apply: impl FnOnce(&Edit) -> Result<Edit, E>,
) -> Result<bool, E> {
    let Some(edit) = from.pop() else {
        return Ok(false);
    };
    match apply(&edit) {
        Ok(inverse) => {
            to.push(inverse);
            Ok(true)
        }
        Err(error) => {
            from.push(edit);
            Err(error)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use app_core::{
        domain::{Note, NoteId, NotesDocument},
        edit::EditError,
    };

    fn sample_document() -> NotesDocument {
        NotesDocument::with_notes(vec![
            Note::new(NoteId::new(1), "One", "first", 10),
            Note::new(NoteId::new(2), "Two", "second", 20),
        ])
    }

    fn apply(document: &mut NotesDocument, edit: &Edit) -> Result<Edit, EditError> {
        edit.apply(document)
    }

    #[test]
    fn undo_and_redo_round_trip_core_edits() {
        let mut document = sample_document();
        let original = document.clone();
        let mut history = History::new();
        assert!(!history.can_undo());
        assert!(!history.can_redo());

        let edits = [
            Edit::Insert {
                index: 0,
                note: Note::new(NoteId::new(3), "Three", "third", 30),
            },
            Edit::Update {
                id: NoteId::new(1),
                title: "Uno".into(),
                body: "first".into(),
                updated_at: 40,
            },
            Edit::Remove { id: NoteId::new(2) },
        ];
        for edit in &edits {
            let inverse = apply(&mut document, edit).unwrap();
            history.record(inverse);
        }
        let final_document = document.clone();

        while history.can_undo() {
            assert!(history.undo(|edit| apply(&mut document, edit)).unwrap());
        }
        assert_eq!(document, original);
        assert!(!history.undo(|edit| apply(&mut document, edit)).unwrap());
        assert!(history.can_redo());

        while history.can_redo() {
            assert!(history.redo(|edit| apply(&mut document, edit)).unwrap());
        }
        assert_eq!(document, final_document);
        assert!(!history.redo(|edit| apply(&mut document, edit)).unwrap());
    }

    #[test]
    fn recording_a_new_edit_clears_the_redo_stack() {
        let mut document = sample_document();
        let mut history = History::new();
        let edit = Edit::Update {
            id: NoteId::new(1),
            title: "Uno".into(),
            body: "first".into(),
            updated_at: 40,
        };
        let inverse = apply(&mut document, &edit).unwrap();
        history.record(inverse);
        assert!(history.undo(|edit| apply(&mut document, edit)).unwrap());
        assert!(history.can_redo());

        let edit = Edit::Update {
            id: NoteId::new(1),
            title: "Dos".into(),
            body: "first".into(),
            updated_at: 50,
        };
        let inverse = apply(&mut document, &edit).unwrap();
        history.record(inverse);
        assert!(!history.can_redo());
        assert!(history.can_undo());
    }

    #[test]
    fn failed_apply_leaves_the_history_untouched() {
        let mut document = sample_document();
        let mut history = History::new();
        let edit = Edit::Update {
            id: NoteId::new(1),
            title: "Changed".into(),
            body: "first".into(),
            updated_at: 30,
        };
        let inverse = apply(&mut document, &edit).unwrap();
        history.record(inverse);

        let failed: Result<bool, &str> = history.undo(|_| Err("disk full"));
        assert_eq!(failed, Err("disk full"));
        assert!(history.can_undo());
        assert!(!history.can_redo());

        assert!(history.undo(|edit| apply(&mut document, edit)).unwrap());
        assert_eq!(document, sample_document());
        assert!(history.can_redo());
    }
}
