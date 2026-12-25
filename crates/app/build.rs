//! Build script: injects `BUILD_COMMIT` into the crate at compile time.
//!
//! The About page shows `<version> (<commit>)` so bug reports identify the
//! exact build. Resolution order is:
//!
//! 1. `BUILD_COMMIT` (explicit override, for example from a packaging script)
//! 2. `GITHUB_SHA` (GitHub Actions)
//! 3. `GITHUB_REF` when it already is a commit SHA (not a branch or tag ref)
//! 4. `git rev-parse --short=7 HEAD` when the project root is a git checkout
//! 5. `dev`
//!
//! Hex values longer than seven characters are shortened to seven. A source
//! tarball without `.git` and without CI variables still builds and reports
//! `dev`.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// Short commit prefix shown in the app (matches `git rev-parse --short`).
const SHORT_SHA_LEN: usize = 7;

fn main() {
    emit_rerun_directives();
    let commit = resolve_commit(|name| std::env::var(name).ok(), git_short_head);
    println!("cargo:rustc-env=BUILD_COMMIT={commit}");
}

/// Picks the commit injected as `BUILD_COMMIT`.
fn resolve_commit(
    env: impl Fn(&str) -> Option<String>,
    git: impl Fn() -> Option<String>,
) -> String {
    for name in ["BUILD_COMMIT", "GITHUB_SHA"] {
        if let Some(commit) = env(name).as_deref().and_then(as_commit) {
            return commit;
        }
    }
    if let Some(commit) = env("GITHUB_REF").as_deref().and_then(commit_from_ref) {
        return commit;
    }
    git()
        .as_deref()
        .and_then(as_commit)
        .unwrap_or_else(|| "dev".to_owned())
}

/// Trims a value and shortens a hex SHA to seven characters.
fn as_commit(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() > SHORT_SHA_LEN && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return trimmed.get(..SHORT_SHA_LEN).map(str::to_owned);
    }
    Some(trimmed.to_owned())
}

/// Accepts `GITHUB_REF` only when it already is a full or short SHA.
fn commit_from_ref(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.len() >= SHORT_SHA_LEN && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return as_commit(trimmed);
    }
    None
}

/// Reads `git rev-parse --short=7 HEAD` when the project root itself is the
/// git checkout, so an unrelated parent repository is never picked up.
fn git_short_head() -> Option<String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let project_root = manifest_dir.parent()?.parent()?;
    let top_level = git_output(manifest_dir, &["rev-parse", "--show-toplevel"])?;
    if !same_dir(project_root, Path::new(top_level.trim())) {
        return None;
    }
    git_output(manifest_dir, &["rev-parse", "--short=7", "HEAD"])
}

fn same_dir(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn git_output(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// Tells Cargo when to rerun: on env changes and on a new commit. `HEAD` only
/// changes when switching branches, so the current branch ref is watched too.
fn emit_rerun_directives() {
    println!("cargo:rerun-if-env-changed=BUILD_COMMIT");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-env-changed=GITHUB_REF");
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    emit_git_path(manifest_dir, "HEAD");
    emit_git_path(manifest_dir, "packed-refs");
    if let Some(symref) = git_output(manifest_dir, &["rev-parse", "--symbolic-full-name", "HEAD"]) {
        let symref = symref.trim();
        if symref.starts_with("refs/") {
            emit_git_path(manifest_dir, symref);
        }
    }
}

fn emit_git_path(dir: &Path, name: &str) {
    if let Some(path) = git_path(dir, name) {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

/// Resolves a path inside the git dir with `git rev-parse --git-path`, which
/// also works in linked worktrees. Returns `None` for nonexistent paths.
fn git_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--git-path", name])
        .current_dir(dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8(output.stdout).ok()?;
    let path = PathBuf::from(raw.trim());
    let path = if path.is_absolute() {
        path
    } else {
        dir.join(path)
    };
    path.exists().then_some(path)
}
