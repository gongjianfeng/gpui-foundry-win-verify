//! Integration tests for the headless core.
//!
//! This is the only test binary of the crate (`autotests = false`). It covers
//! the note lifecycle end to end: reversible edits, JSON persistence and the
//! injectable `fsio` faults, all without linking a UI toolkit.

#![allow(clippy::unwrap_used)]

mod common;

mod single_instance;

use std::time::{Duration, Instant};

use app_core::{
    domain::{Note, NoteId, NotesDocument},
    edit::Edit,
    fsio::{self, Fault::FullDisk, Faults, FsioError},
    notes::{NotesStore, StoreError},
    paths::AppPaths,
};
use common::TempDir;

#[test]
fn notes_lifecycle_persists_create_edit_and_delete() {
    let dir = TempDir::new("lifecycle");
    let paths = AppPaths::from_root(dir.path());
    let store = NotesStore::new(paths.notes_file());

    // Create.
    let mut document = store.load().unwrap();
    assert!(document.is_empty());
    let id = document.next_id();
    store
        .apply(
            &mut document,
            &Edit::Insert {
                index: 0,
                note: Note::new(id, "Shopping", "milk", 1_700_000_000),
            },
        )
        .unwrap();

    // Edit.
    store
        .apply(
            &mut document,
            &Edit::Update {
                id,
                title: "Shopping list".into(),
                body: "milk, eggs".into(),
                updated_at: 1_700_000_100,
            },
        )
        .unwrap();

    // A fresh store sees the persisted edit.
    let reloaded = NotesStore::new(paths.notes_file()).load().unwrap();
    assert_eq!(reloaded, document);
    let note = reloaded.get(id).unwrap();
    assert_eq!(note.title, "Shopping list");
    assert_eq!(note.body, "milk, eggs");
    assert_eq!(note.updated_at, 1_700_000_100);

    // Delete.
    assert_eq!(document.next_id(), NoteId::new(2));
    store.apply(&mut document, &Edit::Remove { id }).unwrap();
    assert!(
        NotesStore::new(paths.notes_file())
            .load()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn undo_redo_accounts_round_trip_against_the_persisted_document() {
    let dir = TempDir::new("undo-redo");
    let store = NotesStore::new(dir.path().join("notes.json"));
    let mut document = NotesDocument::new();

    let first = Edit::Insert {
        index: 0,
        note: Note::new(NoteId::new(1), "A", "a", 1),
    };
    let second = Edit::Insert {
        index: 0,
        note: Note::new(NoteId::new(2), "B", "b", 2),
    };
    let inverse_first = store.apply(&mut document, &first).unwrap();
    let inverse_second = store.apply(&mut document, &second).unwrap();
    assert_eq!(document.notes()[0].id, NoteId::new(2));

    // Undo both edits by applying their inverses; each apply returns the edit
    // that redoes it.
    let redo_second = store.apply(&mut document, &inverse_second).unwrap();
    let redo_first = store.apply(&mut document, &inverse_first).unwrap();
    assert!(document.is_empty());
    assert_eq!(redo_first, first);
    assert_eq!(redo_second, second);

    // Redo both edits in the order the redo stack replays them and persist.
    store.apply(&mut document, &redo_first).unwrap();
    store.apply(&mut document, &redo_second).unwrap();
    assert_eq!(document.notes()[0].id, NoteId::new(2));
    store.save(&document).unwrap();
    let restored = NotesStore::new(dir.path().join("notes.json"))
        .load()
        .unwrap();
    assert_eq!(restored, document);
}

#[test]
fn full_disk_fault_rolls_back_and_keeps_the_previous_json() {
    let dir = TempDir::new("fault-full");
    let path = dir.path().join("notes.json");
    let mut document = NotesDocument::with_notes(vec![Note::new(NoteId::new(1), "Old", "data", 1)]);
    NotesStore::new(&path).save(&document).unwrap();
    let before = document.clone();

    let failing = NotesStore::with_faults(&path, Faults::full_disk());
    let error = failing
        .apply(
            &mut document,
            &Edit::Update {
                id: NoteId::new(1),
                title: "New".into(),
                body: "data".into(),
                updated_at: 2,
            },
        )
        .unwrap_err();
    assert!(matches!(error, StoreError::Io(FsioError::FullDisk { .. })));
    assert_eq!(document, before);
    assert_eq!(NotesStore::new(&path).load().unwrap(), before);
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, vec!["notes.json"]);
}

#[test]
fn io_fault_on_sync_is_reported_and_slow_disk_is_observable() {
    let dir = TempDir::new("fault-io");
    let path = dir.path().join("notes.json");

    let io_error = fsio::write_atomic_with(
        &path,
        b"payload",
        &Faults::io_on_sync(std::io::ErrorKind::PermissionDenied),
    )
    .unwrap_err();
    match io_error {
        FsioError::Io { op, source, .. } => {
            assert_eq!(op, "sync");
            assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
        }
        FsioError::FullDisk { .. } => panic!("expected an I/O error"),
    }
    assert!(!path.exists());

    let delay = Duration::from_millis(15);
    let started = Instant::now();
    fsio::write_atomic_with(&path, b"slow", &Faults::slow_write(delay)).unwrap();
    assert!(started.elapsed() >= delay);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "slow");
}

#[test]
fn full_disk_fault_variant_is_injectable_directly() {
    let dir = TempDir::new("fault-variant");
    let path = dir.path().join("file.txt");
    let faults = Faults {
        write: Some(FullDisk),
        sync: None,
        rename: None,
    };
    assert!(matches!(
        fsio::write_atomic_with(&path, b"x", &faults),
        Err(FsioError::FullDisk { .. })
    ));
}

#[test]
fn paths_override_and_file_names_are_stable() {
    let dir = TempDir::new("paths");
    let paths = AppPaths::from_root(dir.path());
    assert_eq!(paths.notes_file(), dir.path().join("notes.json"));
    assert_eq!(paths.settings_file(), dir.path().join("settings.json"));

    let resolved = AppPaths::resolve_with("demo-app", |key| {
        (key == "APP_DATA_DIR").then(|| std::ffi::OsString::from(dir.path()))
    });
    assert_eq!(resolved, paths);
}
