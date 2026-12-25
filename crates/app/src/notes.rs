//! Notes view model: the minimal notes-like business layer.
//!
//! [`NotesModel`] owns the in-memory document, the selected note and the
//! `app_core::NotesStore` behind it. Every mutation goes through a reversible
//! `app_core::edit::Edit` and is persisted atomically; if the save fails the
//! in-memory change is rolled back, so the model never diverges from disk.

use std::path::Path;

use app_core::{
    domain::{Note, NoteId, NotesDocument},
    edit::Edit,
    notes::{NotesStore, StoreError},
};

/// In-memory notes document plus selection, persisted on every change.
#[derive(Debug)]
pub struct NotesModel {
    store: NotesStore,
    document: NotesDocument,
    selected: Option<NoteId>,
}

impl NotesModel {
    /// Opens the notes file at `path`, creating an empty model when missing.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be read or is not valid JSON.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::open_with_store(NotesStore::new(path.as_ref()))
    }

    /// Opens a model backed by a caller-built store (used to inject faults).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be read or is not valid JSON.
    pub fn open_with_store(store: NotesStore) -> Result<Self, StoreError> {
        let document = store.load()?;
        let selected = document.notes().first().map(|note| note.id);
        Ok(Self {
            store,
            document,
            selected,
        })
    }

    /// Returns the notes file path.
    #[must_use]
    pub fn store_path(&self) -> &Path {
        self.store.path()
    }

    /// Returns the notes in display order.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        self.document.notes()
    }

    /// Returns the selected note identifier, if any.
    #[must_use]
    pub fn selected(&self) -> Option<NoteId> {
        self.selected
    }

    /// Returns the selected note, if any.
    #[must_use]
    pub fn selected_note(&self) -> Option<&Note> {
        self.selected.and_then(|id| self.document.get(id))
    }

    /// Selects an existing note. Returns false when the id is unknown.
    pub fn select(&mut self, id: NoteId) -> bool {
        if self.document.get(id).is_some() {
            self.selected = Some(id);
            true
        } else {
            false
        }
    }

    /// Applies a raw reversible [`Edit`] and returns its inverse.
    ///
    /// This is the single entry point used by the mutation helpers below and
    /// by the standard/full undo/redo history. Selection follows the edit: an
    /// insert selects the inserted note, and removing the selected note falls
    /// back to the first remaining note.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the edit cannot be applied or the save
    /// fails; a failed save restores the previous document.
    pub fn apply_edit(&mut self, edit: &Edit) -> Result<Edit, StoreError> {
        let inverse = self.store.apply(&mut self.document, edit)?;
        match edit {
            Edit::Insert { note, .. } => self.selected = Some(note.id),
            Edit::Remove { id } => {
                if self.selected == Some(*id) {
                    self.selected = self.document.notes().first().map(|note| note.id);
                }
            }
            Edit::Update { .. } => {}
        }
        Ok(inverse)
    }

    /// Creates a note at the top of the list and selects it, returning the new
    /// note and the inverse edit that removes it.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the new document cannot be saved; the
    /// document is left unchanged in that case.
    pub fn create(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        now: i64,
    ) -> Result<(Note, Edit), StoreError> {
        let note = Note::new(self.document.next_id(), title, body, now);
        let inverse = self.apply_edit(&Edit::Insert {
            index: 0,
            note: note.clone(),
        })?;
        Ok((note, inverse))
    }

    /// Updates a note's title and body, returning the inverse edit.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the id is unknown or the save fails; a
    /// failed save restores the previous text.
    pub fn update(
        &mut self,
        id: NoteId,
        title: impl Into<String>,
        body: impl Into<String>,
        now: i64,
    ) -> Result<Edit, StoreError> {
        self.apply_edit(&Edit::Update {
            id,
            title: title.into(),
            body: body.into(),
            updated_at: now,
        })
    }

    /// Updates the selected note, returning its inverse edit, or `None` when
    /// no note is selected.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the save fails; the previous text is restored.
    pub fn update_selected(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        now: i64,
    ) -> Result<Option<Edit>, StoreError> {
        let Some(id) = self.selected else {
            return Ok(None);
        };
        self.update(id, title, body, now).map(Some)
    }

    /// Deletes a note, returning its inverse edit, or `None` when the id is
    /// unknown.
    ///
    /// If the deleted note was selected, the first remaining note becomes
    /// selected.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the save fails; the note is restored.
    pub fn delete(&mut self, id: NoteId) -> Result<Option<Edit>, StoreError> {
        if self.document.get(id).is_none() {
            return Ok(None);
        }
        self.apply_edit(&Edit::Remove { id }).map(Some)
    }

    /// Deletes the selected note, returning its inverse edit, or `None` when
    /// none is selected.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the save fails; the note is restored.
    pub fn delete_selected(&mut self) -> Result<Option<Edit>, StoreError> {
        match self.selected {
            Some(id) => self.delete(id),
            None => Ok(None),
        }
    }

    /// Reloads the document from disk, keeping the selection when it still exists.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be read or is not valid JSON.
    pub fn reload(&mut self) -> Result<(), StoreError> {
        let document = self.store.load()?;
        self.selected = self
            .selected
            .filter(|id| document.get(*id).is_some())
            .or_else(|| document.notes().first().map(|note| note.id));
        self.document = document;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::test_util::TempDir;
    use app_core::{domain::NoteId, fsio::Faults};

    #[test]
    fn create_edit_and_delete_persist_to_disk() {
        let dir = TempDir::new("model-lifecycle");
        let path = dir.path().join("notes.json");
        let mut model = NotesModel::open(&path).unwrap();
        assert_eq!(model.notes().len(), 0);
        assert!(model.selected().is_none());

        let (first, _) = model.create("First", "body one", 10).unwrap();
        assert_eq!(model.selected(), Some(first.id));
        let (second, _) = model.create("Second", "body two", 20).unwrap();
        assert_eq!(model.notes()[0].id, second.id);
        assert_eq!(model.notes().len(), 2);

        assert!(model.select(first.id));
        assert!(!model.select(NoteId::new(99)));
        assert_eq!(model.selected_note().unwrap().title, "First");

        model.update_selected("Edited", "body edited", 30).unwrap();
        assert_eq!(model.selected_note().unwrap().title, "Edited");

        assert!(model.delete_selected().unwrap().is_some());
        assert_eq!(model.notes().len(), 1);
        assert_eq!(model.selected(), Some(second.id));

        let reopened = NotesModel::open(&path).unwrap();
        assert_eq!(reopened.notes().len(), 1);
        assert_eq!(reopened.notes()[0].title, "Second");
        assert_eq!(reopened.notes()[0].body, "body two");
    }

    #[test]
    fn failed_save_rolls_the_model_back() {
        let dir = TempDir::new("model-rollback");
        let path = dir.path().join("notes.json");
        let mut model = NotesModel::open(&path).unwrap();
        model.create("Keep", "me", 1).unwrap();
        let before: Vec<_> = model.notes().to_vec();

        let mut failing =
            NotesModel::open_with_store(NotesStore::with_faults(&path, Faults::full_disk()))
                .unwrap();
        assert!(failing.create("Lost", "no space", 2).is_err());
        assert_eq!(failing.notes(), before.as_slice());
        assert!(failing.update(before[0].id, "Lost", "no space", 2).is_err());
        assert_eq!(failing.notes(), before.as_slice());
        assert!(failing.delete(before[0].id).is_err());
        assert_eq!(failing.notes(), before.as_slice());
        assert_eq!(NotesModel::open(&path).unwrap().notes(), before.as_slice());
    }

    #[test]
    fn reload_picks_up_external_changes_and_keeps_selection() {
        let dir = TempDir::new("model-reload");
        let path = dir.path().join("notes.json");
        let mut model = NotesModel::open(&path).unwrap();
        let (note, _) = model.create("One", "body", 1).unwrap();
        let store = NotesStore::new(&path);
        let mut document = store.load().unwrap();
        store
            .apply(
                &mut document,
                &Edit::Insert {
                    index: 0,
                    note: Note::new(NoteId::new(2), "Two", "external", 2),
                },
            )
            .unwrap();
        model.reload().unwrap();
        assert_eq!(model.notes().len(), 2);
        assert_eq!(model.selected(), Some(note.id));
    }

    #[test]
    fn mutations_return_core_inverses_and_apply_edit_restores_them() {
        let dir = TempDir::new("model-inverses");
        let path = dir.path().join("notes.json");
        let mut model = NotesModel::open(&path).unwrap();

        let (note, remove_inverse) = model.create("One", "body", 10).unwrap();
        assert_eq!(remove_inverse, Edit::Remove { id: note.id });
        let created = model.notes().to_vec();
        assert_eq!(model.selected(), Some(note.id));

        let restore_inverse = model.apply_edit(&remove_inverse).unwrap();
        assert_eq!(
            restore_inverse,
            Edit::Insert {
                index: 0,
                note: note.clone(),
            }
        );
        assert_eq!(model.notes().len(), 0);
        assert_eq!(model.selected(), None);
        model.apply_edit(&restore_inverse).unwrap();
        assert_eq!(model.notes(), created.as_slice());
        assert_eq!(model.selected(), Some(note.id));

        let update_inverse = model.update_selected("Two", "body2", 20).unwrap().unwrap();
        assert_eq!(
            update_inverse,
            Edit::Update {
                id: note.id,
                title: "One".into(),
                body: "body".into(),
                updated_at: 10,
            }
        );
        let updated = model.notes().to_vec();
        let redo_update = model.apply_edit(&update_inverse).unwrap();
        assert_eq!(
            redo_update,
            Edit::Update {
                id: note.id,
                title: "Two".into(),
                body: "body2".into(),
                updated_at: 20,
            }
        );
        assert_eq!(model.notes(), created.as_slice());
        model.apply_edit(&redo_update).unwrap();
        assert_eq!(model.notes(), updated.as_slice());

        let delete_inverse = model.delete_selected().unwrap().unwrap();
        assert_eq!(
            delete_inverse,
            Edit::Insert {
                index: 0,
                note: updated[0].clone(),
            }
        );
        assert_eq!(model.notes().len(), 0);
        assert_eq!(model.selected(), None);
        let redo_delete = model.apply_edit(&delete_inverse).unwrap();
        assert_eq!(redo_delete, Edit::Remove { id: note.id });
        assert_eq!(model.notes(), updated.as_slice());
        assert_eq!(model.selected(), Some(note.id));
        assert_eq!(NotesModel::open(&path).unwrap().notes(), updated.as_slice());
    }

    #[test]
    fn unknown_ids_are_left_alone() {
        let dir = TempDir::new("model-unknown");
        let mut model = NotesModel::open(dir.path().join("notes.json")).unwrap();
        assert!(model.delete(NoteId::new(7)).unwrap().is_none());
        let missing = Edit::Update {
            id: NoteId::new(7),
            title: String::new(),
            body: String::new(),
            updated_at: 0,
        };
        assert!(model.apply_edit(&missing).is_err());
        assert_eq!(model.notes().len(), 0);
    }
}
