//! Note domain model.
//!
//! Pure data types shared by the core services and the desktop app. Nothing in
//! this module touches the filesystem or a UI toolkit.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Stable identifier for a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoteId(u64);

impl NoteId {
    /// Creates a note identifier from its numeric value.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for NoteId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// A single note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Stable identifier, unique within a document.
    pub id: NoteId,
    /// Short display title; may be empty while the user is typing.
    pub title: String,
    /// Plain-text body.
    pub body: String,
    /// Last modification time as a Unix timestamp in seconds.
    pub updated_at: i64,
}

impl Note {
    /// Creates a note with the given fields.
    #[must_use]
    pub fn new(
        id: NoteId,
        title: impl Into<String>,
        body: impl Into<String>,
        updated_at: i64,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            body: body.into(),
            updated_at,
        }
    }

    /// Returns the title, or `"(Untitled)"` when the title is blank.
    #[must_use]
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            "(Untitled)"
        } else {
            &self.title
        }
    }
}

/// Versioned on-disk document: a list of notes.
///
/// The JSON shape is `{"version": 1, "notes": [...]}`. A missing `version` or
/// `notes` field defaults to the current version and an empty list, which keeps
/// hand-written files and older documents loadable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesDocument {
    #[serde(default = "current_version")]
    version: u32,
    #[serde(default)]
    pub(crate) notes: Vec<Note>,
}

const CURRENT_VERSION: u32 = 1;

const fn current_version() -> u32 {
    CURRENT_VERSION
}

impl Default for NotesDocument {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            notes: Vec::new(),
        }
    }
}

impl NotesDocument {
    /// Creates an empty document.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a document from an existing list of notes.
    #[must_use]
    pub fn with_notes(notes: Vec<Note>) -> Self {
        Self {
            version: CURRENT_VERSION,
            notes,
        }
    }

    /// Returns the document format version.
    #[must_use]
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Returns the notes in display order.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Returns true when there are no notes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// Returns the number of notes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.notes.len()
    }

    /// Looks up a note by identifier.
    #[must_use]
    pub fn get(&self, id: NoteId) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    /// Returns the index of a note in display order.
    #[must_use]
    pub fn position(&self, id: NoteId) -> Option<usize> {
        self.notes.iter().position(|note| note.id == id)
    }

    /// Returns the identifier a newly created note should use.
    ///
    /// This is one past the highest id currently in the document, so ids are
    /// unique among existing notes.
    #[must_use]
    pub fn next_id(&self) -> NoteId {
        let highest = self
            .notes
            .iter()
            .map(|note| note.id.get())
            .max()
            .unwrap_or(0);
        NoteId::new(highest.saturating_add(1))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn display_title_falls_back_for_blank_titles() {
        let note = Note::new(NoteId::new(1), "  ", "body", 0);
        assert_eq!(note.display_title(), "(Untitled)");
        let titled = Note::new(NoteId::new(2), "Hello", "body", 0);
        assert_eq!(titled.display_title(), "Hello");
    }

    #[test]
    fn next_id_is_one_past_the_highest_existing_id() {
        let document = NotesDocument::with_notes(vec![
            Note::new(NoteId::new(3), "a", "", 0),
            Note::new(NoteId::new(7), "b", "", 0),
        ]);
        assert_eq!(document.next_id(), NoteId::new(8));
        assert_eq!(NotesDocument::new().next_id(), NoteId::new(1));
    }

    #[test]
    fn lookups_report_missing_ids() {
        let note = Note::new(NoteId::new(5), "a", "b", 42);
        let document = NotesDocument::with_notes(vec![note.clone()]);
        assert_eq!(document.get(NoteId::new(5)), Some(&note));
        assert_eq!(document.get(NoteId::new(6)), None);
        assert_eq!(document.position(NoteId::new(5)), Some(0));
        assert_eq!(document.position(NoteId::new(6)), None);
        assert_eq!(document.len(), 1);
        assert!(!document.is_empty());
    }

    #[test]
    fn json_defaults_missing_fields_and_round_trips() {
        let empty: NotesDocument = serde_json::from_str("{}").unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.version(), CURRENT_VERSION);

        let document = NotesDocument::with_notes(vec![Note::new(
            NoteId::new(1),
            "Title",
            "Body",
            1_700_000_000,
        )]);
        let json = serde_json::to_string(&document).unwrap();
        let parsed: NotesDocument = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, document);
        assert_eq!(NoteId::new(9).to_string(), "9");
    }
}
