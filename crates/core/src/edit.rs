//! Reversible edits.
//!
//! Every [`Edit::apply`] mutates a [`NotesDocument`] and returns the edit that
//! undoes it. Applying the returned inverse restores the previous document,
//! which is the foundation for undo/redo stacks and for rolling back an edit
//! when persisting it fails.

use std::{error::Error, fmt, mem};

use crate::domain::{Note, NoteId, NotesDocument};

/// A reversible mutation of a [`NotesDocument`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// Insert `note` at `index` (in display order). Inverse: [`Edit::Remove`].
    Insert {
        /// Insertion index; must not exceed the current note count.
        index: usize,
        /// Note to insert.
        note: Note,
    },
    /// Remove the note with `id`. Inverse: [`Edit::Insert`] at its old index.
    Remove {
        /// Identifier of the note to remove.
        id: NoteId,
    },
    /// Replace a note's title, body and timestamp.
    /// Inverse: [`Edit::Update`] carrying the previous values.
    Update {
        /// Identifier of the note to update.
        id: NoteId,
        /// New title.
        title: String,
        /// New body.
        body: String,
        /// New Unix timestamp in seconds.
        updated_at: i64,
    },
}

/// Error returned when an edit cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// No note with this identifier exists.
    NotFound(NoteId),
    /// A note with this identifier already exists.
    DuplicateId(NoteId),
    /// The insertion index is past the end of the document.
    IndexOutOfBounds {
        /// Requested index.
        index: usize,
        /// Current note count.
        len: usize,
    },
}

impl fmt::Display for EditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(id) => write!(formatter, "note {id} was not found"),
            Self::DuplicateId(id) => write!(formatter, "note {id} already exists"),
            Self::IndexOutOfBounds { index, len } => {
                write!(
                    formatter,
                    "insert index {index} is out of bounds for {len} notes"
                )
            }
        }
    }
}

impl Error for EditError {}

impl Edit {
    /// Applies this edit to `document` and returns the inverse edit.
    ///
    /// On error the document is left unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`EditError::NotFound`] when an update or remove targets a
    /// missing note, [`EditError::DuplicateId`] when an insert reuses an id,
    /// and [`EditError::IndexOutOfBounds`] when an insert index is past the end.
    pub fn apply(&self, document: &mut NotesDocument) -> Result<Self, EditError> {
        match self {
            Self::Insert { index, note } => {
                if document.get(note.id).is_some() {
                    return Err(EditError::DuplicateId(note.id));
                }
                if *index > document.notes.len() {
                    return Err(EditError::IndexOutOfBounds {
                        index: *index,
                        len: document.notes.len(),
                    });
                }
                document.notes.insert(*index, note.clone());
                Ok(Self::Remove { id: note.id })
            }
            Self::Remove { id } => {
                let Some(index) = document.position(*id) else {
                    return Err(EditError::NotFound(*id));
                };
                let note = document.notes.remove(index);
                Ok(Self::Insert { index, note })
            }
            Self::Update {
                id,
                title,
                body,
                updated_at,
            } => {
                let Some(note) = document.notes.iter_mut().find(|note| note.id == *id) else {
                    return Err(EditError::NotFound(*id));
                };
                let previous_title = mem::replace(&mut note.title, title.clone());
                let previous_body = mem::replace(&mut note.body, body.clone());
                let previous_updated_at = mem::replace(&mut note.updated_at, *updated_at);
                Ok(Self::Update {
                    id: *id,
                    title: previous_title,
                    body: previous_body,
                    updated_at: previous_updated_at,
                })
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn sample_document() -> NotesDocument {
        NotesDocument::with_notes(vec![
            Note::new(NoteId::new(1), "One", "first", 10),
            Note::new(NoteId::new(2), "Two", "second", 20),
        ])
    }

    #[test]
    fn insert_and_remove_are_inverses() {
        let mut document = sample_document();
        let edit = Edit::Insert {
            index: 0,
            note: Note::new(NoteId::new(3), "Three", "third", 30),
        };
        let inverse = edit.apply(&mut document).unwrap();
        assert_eq!(document.notes()[0].id, NoteId::new(3));
        assert_eq!(inverse, Edit::Remove { id: NoteId::new(3) });
        let redo = inverse.apply(&mut document).unwrap();
        assert_eq!(redo, edit);
        assert_eq!(document, sample_document());
    }

    #[test]
    fn update_returns_previous_values_and_restores_them() {
        let mut document = sample_document();
        let edit = Edit::Update {
            id: NoteId::new(2),
            title: "Changed".into(),
            body: "new body".into(),
            updated_at: 99,
        };
        let inverse = edit.apply(&mut document).unwrap();
        assert_eq!(
            inverse,
            Edit::Update {
                id: NoteId::new(2),
                title: "Two".into(),
                body: "second".into(),
                updated_at: 20,
            }
        );
        assert_eq!(document.get(NoteId::new(2)).unwrap().title, "Changed");
        inverse.apply(&mut document).unwrap();
        assert_eq!(document, sample_document());
    }

    #[test]
    fn undo_redo_stack_round_trips_a_sequence() {
        let mut document = sample_document();
        let original = document.clone();
        let edits = [
            Edit::Insert {
                index: 2,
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
        let mut undo_stack = Vec::new();
        for edit in &edits {
            undo_stack.push(edit.apply(&mut document).unwrap());
        }
        let final_document = document.clone();
        let mut redo_stack = Vec::new();
        while let Some(inverse) = undo_stack.pop() {
            redo_stack.push(inverse.apply(&mut document).unwrap());
        }
        assert_eq!(document, original);
        while let Some(edit) = redo_stack.pop() {
            undo_stack.push(edit.apply(&mut document).unwrap());
        }
        assert_eq!(document, final_document);
    }

    #[test]
    fn invalid_edits_leave_the_document_unchanged() {
        let mut document = sample_document();
        let before = document.clone();
        assert_eq!(
            Edit::Remove { id: NoteId::new(9) }.apply(&mut document),
            Err(EditError::NotFound(NoteId::new(9)))
        );
        assert_eq!(
            Edit::Insert {
                index: 0,
                note: Note::new(NoteId::new(1), "dup", "", 0),
            }
            .apply(&mut document),
            Err(EditError::DuplicateId(NoteId::new(1)))
        );
        assert_eq!(
            Edit::Insert {
                index: 3,
                note: Note::new(NoteId::new(4), "late", "", 0),
            }
            .apply(&mut document),
            Err(EditError::IndexOutOfBounds { index: 3, len: 2 })
        );
        assert_eq!(
            Edit::Update {
                id: NoteId::new(9),
                title: String::new(),
                body: String::new(),
                updated_at: 0,
            }
            .apply(&mut document),
            Err(EditError::NotFound(NoteId::new(9)))
        );
        assert_eq!(document, before);
    }
}
