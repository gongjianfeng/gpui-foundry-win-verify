//! Approved-baseline comparison for standard/full screenshots.
//!
//! Comparing and approving happen only when `CI` is set: `tools/screens.sh`
//! sets `CI=1` inside the Linux container and GitHub Actions sets it too, so a
//! bare local run writes `target/screens/` renders without touching the
//! approved copies under `crates/app/tests/screens/linux/`. Approval is an
//! explicit `GPUI_STACK_SHOTS=update` (`mise run screens -- update`).
//!
//! Thresholds follow the design review:
//!
//! - `PIXEL_TOLERANCE`: a pixel changed when any channel differs by more.
//! - `CHANGED_SHARE`: checking fails above this share of changed pixels and
//!   writes `target/screens/<name>.diff.png` (changed pixels red, the rest at
//!   one third brightness).
//! - `UPDATE_SHARE`: an update rewrites the baseline only above this share.
//!   It is an order of magnitude below `CHANGED_SHARE` so real small changes
//!   are still written out for human review, while render noise does not churn
//!   the files.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use image::{Rgba, RgbaImage};

use super::{ci_set, screens_dir};

/// Per-channel difference above which a pixel counts as changed.
pub const PIXEL_TOLERANCE: u8 = 24;
/// Share of changed pixels above which a comparison fails.
pub const CHANGED_SHARE: f64 = 0.002;
/// Share of changed pixels above which an update rewrites the baseline.
pub const UPDATE_SHARE: f64 = 0.0003;
/// Approved baselines only exist for the Linux container renderer.
const BASELINE_OS: &str = "linux";

/// Comparison/approval behavior for one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `CI` is unset: save the render only, never compare or approve.
    SaveOnly,
    /// `CI` is set: compare against the approved baseline and fail on drift.
    Compare,
    /// `CI` and `GPUI_STACK_SHOTS=update`: rewrite changed baselines.
    Update,
}

/// Why an approved baseline cannot be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaselineProblem {
    /// No baseline PNG exists for this screen yet.
    Missing,
    /// The approved baseline has a different pixel size.
    Size {
        /// Dimensions of the approved baseline.
        approved: (u32, u32),
        /// Dimensions of the captured render.
        captured: (u32, u32),
    },
}

/// What should happen (and, after `process`, what did happen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decision {
    /// Outside CI: only `target/screens/` receives the render.
    SaveOnly,
    /// Update mode with a missing or resized baseline: write it.
    WriteBaseline(BaselineProblem),
    /// Update mode with a real change: rewrite the baseline and keep a diff.
    Approve {
        /// Share of changed pixels.
        share: f64,
    },
    /// Update mode within `UPDATE_SHARE`: leave the baseline alone.
    Unchanged {
        /// Share of changed pixels.
        share: f64,
    },
    /// Compare mode within `CHANGED_SHARE`: the render matches.
    Pass {
        /// Share of changed pixels.
        share: f64,
    },
    /// Compare mode with no usable baseline: fail and ask for an update.
    FailBaseline(BaselineProblem),
    /// Compare mode above `CHANGED_SHARE`: fail and write a diff image.
    FailChanged {
        /// Share of changed pixels.
        share: f64,
    },
}

/// Returns whether `GPUI_STACK_SHOTS` asks to approve new baselines.
pub fn is_update_flag(value: Option<&str>) -> bool {
    value == Some("update")
}

/// Resolves the run mode from `CI` and `GPUI_STACK_SHOTS`.
pub fn resolve_mode(ci_present: bool, shots: Option<&str>) -> Mode {
    if !ci_present {
        Mode::SaveOnly
    } else if is_update_flag(shots) {
        Mode::Update
    } else {
        Mode::Compare
    }
}

/// Share of pixels that changed, or `None` when the sizes differ.
pub fn changed_share(baseline: &RgbaImage, current: &RgbaImage) -> Option<f64> {
    if baseline.dimensions() != current.dimensions() {
        return None;
    }
    let total = u64::from(current.width()) * u64::from(current.height());
    if total == 0 {
        return Some(0.0);
    }
    let changed = baseline
        .pixels()
        .zip(current.pixels())
        .filter(|(approved, captured)| pixel_changed(**approved, **captured))
        .count();
    #[allow(clippy::cast_precision_loss)]
    Some(changed as f64 / total as f64)
}

/// Whether any channel differs by more than `PIXEL_TOLERANCE`.
fn pixel_changed(approved: Rgba<u8>, captured: Rgba<u8>) -> bool {
    approved
        .0
        .iter()
        .zip(captured.0.iter())
        .any(|(left, right)| left.abs_diff(*right) > PIXEL_TOLERANCE)
}

/// Builds the review image: changed pixels pure red, unchanged pixels dimmed.
pub fn diff_image(baseline: &RgbaImage, current: &RgbaImage) -> RgbaImage {
    assert_eq!(
        baseline.dimensions(),
        current.dimensions(),
        "a diff requires equal dimensions"
    );
    let mut diff = RgbaImage::new(current.width(), current.height());
    for (x, y, captured) in current.enumerate_pixels() {
        let approved = baseline.get_pixel(x, y);
        let pixel = if pixel_changed(*approved, *captured) {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([captured[0] / 3, captured[1] / 3, captured[2] / 3, 255])
        };
        diff.put_pixel(x, y, pixel);
    }
    diff
}

/// Decides what to do with a captured image without touching the filesystem.
pub fn evaluate(baseline: Option<&RgbaImage>, current: &RgbaImage, mode: Mode) -> Decision {
    if mode == Mode::SaveOnly {
        return Decision::SaveOnly;
    }
    let problem = match baseline {
        None => Some(BaselineProblem::Missing),
        Some(approved) if approved.dimensions() != current.dimensions() => {
            Some(BaselineProblem::Size {
                approved: approved.dimensions(),
                captured: current.dimensions(),
            })
        }
        Some(_) => None,
    };
    if let Some(problem) = problem {
        return if mode == Mode::Update {
            Decision::WriteBaseline(problem)
        } else {
            Decision::FailBaseline(problem)
        };
    }
    let approved = baseline.expect("the baseline problem check found a baseline");
    let share = changed_share(approved, current).expect("dimensions were checked");
    if mode == Mode::Update {
        if share > UPDATE_SHARE {
            Decision::Approve { share }
        } else {
            Decision::Unchanged { share }
        }
    } else if share > CHANGED_SHARE {
        Decision::FailChanged { share }
    } else {
        Decision::Pass { share }
    }
}

/// Name of the failure diff written to `target/screens/`.
pub fn diff_file_name(file_name: &str) -> String {
    let stem = file_name.strip_suffix(".png").unwrap_or(file_name);
    format!("{stem}.diff.png")
}

/// Applies the decision for one screen, writing baselines and diffs as needed.
pub fn process(
    file_name: &str,
    baseline_dir: &Path,
    target_dir: &Path,
    current: &RgbaImage,
    mode: Mode,
) -> Decision {
    if mode == Mode::SaveOnly {
        return Decision::SaveOnly;
    }
    let path = baseline_dir.join(file_name);
    let baseline = load_baseline(&path);
    match evaluate(baseline.as_ref(), current, mode) {
        Decision::WriteBaseline(problem) => {
            write_baseline(&path, current);
            Decision::WriteBaseline(problem)
        }
        Decision::Approve { share } => {
            let approved = baseline
                .as_ref()
                .expect("approving a change finds an equal-size baseline");
            save_diff(target_dir, file_name, &diff_image(approved, current));
            write_baseline(&path, current);
            Decision::Approve { share }
        }
        Decision::FailChanged { share } => {
            let approved = baseline
                .as_ref()
                .expect("a failed comparison finds an equal-size baseline");
            save_diff(target_dir, file_name, &diff_image(approved, current));
            Decision::FailChanged { share }
        }
        other => other,
    }
}

/// Compares or approves one saved render, printing and panicking on failures.
pub fn check(file_name: &str, current: &RgbaImage) {
    let mode = resolve_mode(ci_set(), env::var("GPUI_STACK_SHOTS").ok().as_deref());
    let baseline_dir = baseline_dir();
    let target_dir = screens_dir();
    let decision = process(file_name, &baseline_dir, &target_dir, current, mode);
    match decision {
        Decision::SaveOnly => {
            println!(
                "screens: {file_name}: not compared (CI is unset); render saved to {}",
                target_dir.display()
            );
        }
        Decision::WriteBaseline(problem) => {
            println!(
                "screens: {file_name}: wrote approved baseline ({problem:?}) to {}",
                baseline_dir.join(file_name).display()
            );
        }
        Decision::Approve { share } => {
            println!(
                "screens: {file_name}: approved {share:.5} changed (> {UPDATE_SHARE}); \
                 rewrote {} and kept the diff at {}",
                baseline_dir.join(file_name).display(),
                target_dir.join(diff_file_name(file_name)).display()
            );
        }
        Decision::Unchanged { share } => {
            println!(
                "screens: {file_name}: {share:.5} changed (<= {UPDATE_SHARE}); \
                 baseline unchanged"
            );
        }
        Decision::Pass { share } => {
            println!(
                "screens: {file_name}: matches baseline ({share:.5} changed <= {CHANGED_SHARE})"
            );
        }
        Decision::FailBaseline(problem) => {
            panic!(
                "screens: {file_name}: approved baseline is unusable ({problem:?}); \
                 approve it with GPUI_STACK_SHOTS=update (`mise run screens -- update`)"
            );
        }
        Decision::FailChanged { share } => {
            panic!(
                "screens: {file_name}: {share:.5} of pixels changed (> {CHANGED_SHARE}); \
                 see {}; approve it with GPUI_STACK_SHOTS=update (`mise run screens -- update`)",
                target_dir.join(diff_file_name(file_name)).display()
            );
        }
    }
}

fn baseline_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/screens")
        .join(BASELINE_OS)
}

fn load_baseline(path: &Path) -> Option<RgbaImage> {
    image::open(path).ok().map(|image| image.to_rgba8())
}

fn write_baseline(path: &Path, image: &RgbaImage) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create approved baseline directory");
    }
    image.save(path).expect("write approved baseline");
}

fn save_diff(target_dir: &Path, file_name: &str, diff: &RgbaImage) {
    fs::create_dir_all(target_dir).expect("create target/screens");
    diff.save(target_dir.join(diff_file_name(file_name)))
        .expect("write diff image");
}

#[test]
fn thresholds_and_mode_gates_match_the_spec() {
    assert_eq!(PIXEL_TOLERANCE, 24);
    assert_eq!(CHANGED_SHARE, 0.002);
    assert_eq!(UPDATE_SHARE, 0.0003);
    assert_eq!(super::SETTLE, 8);
    assert_eq!(resolve_mode(false, None), Mode::SaveOnly);
    assert_eq!(resolve_mode(false, Some("update")), Mode::SaveOnly);
    assert_eq!(resolve_mode(true, None), Mode::Compare);
    assert_eq!(resolve_mode(true, Some("update")), Mode::Update);
    assert_eq!(resolve_mode(true, Some("UPDATE")), Mode::Compare);
    assert_eq!(resolve_mode(true, Some("1")), Mode::Compare);
    assert!(is_update_flag(Some("update")));
    assert!(!is_update_flag(Some("")));
    assert!(!is_update_flag(None));
}

#[test]
fn changed_share_ignores_differences_within_tolerance_and_reports_dimension_changes() {
    let base = image(10, 10, [100, 100, 100, 255]);
    let mut close = base.clone();
    close.put_pixel(0, 0, Rgba([124, 124, 124, 255]));
    assert_eq!(changed_share(&base, &close), Some(0.0));

    let mut just_over = base.clone();
    just_over.put_pixel(0, 0, Rgba([125, 100, 100, 255]));
    let share = changed_share(&base, &just_over).unwrap();
    assert!((share - 0.01).abs() < f64::EPSILON);

    let smaller = image(9, 10, [100, 100, 100, 255]);
    assert_eq!(changed_share(&base, &smaller), None);
}

#[test]
fn diff_image_paints_changed_pixels_red_and_dims_unchanged_pixels() {
    let base = image(2, 2, [200, 150, 90, 255]);
    let mut current = base.clone();
    current.put_pixel(1, 1, Rgba([0, 0, 0, 255]));

    let diff = diff_image(&base, &current);
    assert_eq!(diff.dimensions(), (2, 2));
    assert_eq!(diff.get_pixel(1, 1), &Rgba([255, 0, 0, 255]));
    assert_eq!(diff.get_pixel(0, 0), &Rgba([200 / 3, 150 / 3, 90 / 3, 255]));
}

#[test]
fn missing_or_resized_baselines_fail_compare_and_are_written_by_update() {
    let current = image(10, 10, [255, 255, 255, 255]);
    assert_eq!(
        evaluate(None, &current, Mode::Compare),
        Decision::FailBaseline(BaselineProblem::Missing)
    );
    assert_eq!(evaluate(None, &current, Mode::SaveOnly), Decision::SaveOnly);
    assert_eq!(
        evaluate(None, &current, Mode::Update),
        Decision::WriteBaseline(BaselineProblem::Missing)
    );

    let resized = image(5, 10, [255, 255, 255, 255]);
    let problem = BaselineProblem::Size {
        approved: (5, 10),
        captured: (10, 10),
    };
    assert_eq!(
        evaluate(Some(&resized), &current, Mode::Compare),
        Decision::FailBaseline(problem)
    );
    assert_eq!(
        evaluate(Some(&resized), &current, Mode::Update),
        Decision::WriteBaseline(problem)
    );
}

#[test]
fn compare_fails_only_above_changed_share() {
    let base = image(1000, 1000, [255, 255, 255, 255]);
    let at_limit = with_changed(&base, 0..2000);
    let share = changed_share(&base, &at_limit).unwrap();
    assert!((share - CHANGED_SHARE).abs() < 1e-12);
    assert_eq!(
        evaluate(Some(&base), &at_limit, Mode::Compare),
        Decision::Pass { share }
    );

    let over = with_changed(&base, 0..2001);
    assert!(matches!(
        evaluate(Some(&base), &over, Mode::Compare),
        Decision::FailChanged { share } if share > CHANGED_SHARE
    ));
    assert!(matches!(
        evaluate(Some(&base), &over, Mode::Update),
        Decision::Approve { .. }
    ));
}

#[test]
fn update_rewrites_only_above_update_share_and_keeps_small_changes() {
    let base = image(1000, 1000, [255, 255, 255, 255]);
    let at_limit = with_changed(&base, 0..300);
    let share = changed_share(&base, &at_limit).unwrap();
    assert!((share - UPDATE_SHARE).abs() < 1e-12);
    assert_eq!(
        evaluate(Some(&base), &at_limit, Mode::Update),
        Decision::Unchanged { share }
    );
    assert_eq!(
        evaluate(Some(&base), &at_limit, Mode::Compare),
        Decision::Pass { share }
    );

    let over = with_changed(&base, 0..301);
    assert!(matches!(
        evaluate(Some(&base), &over, Mode::Update),
        Decision::Approve { share } if share > UPDATE_SHARE
    ));
    assert!(matches!(
        evaluate(Some(&base), &over, Mode::Compare),
        Decision::Pass { .. }
    ));
}

#[test]
fn process_only_touches_baselines_in_ci_and_writes_diffs_on_failure() {
    use crate::common::TempDir;

    let dir = TempDir::new("approved");
    let baselines = dir.path().join("baselines");
    let targets = dir.path().join("target");
    let current = image(10, 10, [255, 255, 255, 255]);
    let file_name = "notes.png";

    assert_eq!(
        process(file_name, &baselines, &targets, &current, Mode::SaveOnly),
        Decision::SaveOnly
    );
    assert!(!baselines.join(file_name).exists());
    assert!(!targets.join("notes.diff.png").exists());

    assert_eq!(
        process(file_name, &baselines, &targets, &current, Mode::Compare),
        Decision::FailBaseline(BaselineProblem::Missing)
    );
    assert!(!baselines.join(file_name).exists());

    assert_eq!(
        process(file_name, &baselines, &targets, &current, Mode::Update),
        Decision::WriteBaseline(BaselineProblem::Missing)
    );
    assert_eq!(
        image::open(baselines.join(file_name))
            .unwrap()
            .to_rgba8()
            .as_raw(),
        current.as_raw()
    );

    assert!(matches!(
        process(file_name, &baselines, &targets, &current, Mode::Compare),
        Decision::Pass { .. }
    ));

    let changed = image(10, 10, [0, 0, 0, 255]);
    assert!(matches!(
        process(file_name, &baselines, &targets, &changed, Mode::Compare),
        Decision::FailChanged { .. }
    ));
    assert!(targets.join("notes.diff.png").exists());
    assert_eq!(
        image::open(baselines.join(file_name))
            .unwrap()
            .to_rgba8()
            .as_raw(),
        current.as_raw()
    );

    fs::remove_file(targets.join("notes.diff.png")).unwrap();
    assert!(matches!(
        process(file_name, &baselines, &targets, &changed, Mode::Update),
        Decision::Approve { .. }
    ));
    assert_eq!(
        image::open(baselines.join(file_name))
            .unwrap()
            .to_rgba8()
            .as_raw(),
        changed.as_raw()
    );
    assert!(targets.join("notes.diff.png").exists());
}

#[test]
fn diff_file_name_inserts_diff_before_png() {
    assert_eq!(diff_file_name("notes.png"), "notes.diff.png");
    assert_eq!(diff_file_name("notes-dark.png"), "notes-dark.diff.png");
}

fn image(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba(color))
}

/// Copies `base` with the first `count` pixels (row-major) turned black.
fn with_changed(base: &RgbaImage, count: impl IntoIterator<Item = u32>) -> RgbaImage {
    let mut out = base.clone();
    let width = out.width();
    for index in count {
        out.put_pixel(index % width, index / width, Rgba([0, 0, 0, 255]));
    }
    out
}
