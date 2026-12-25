//! About page and opt-in update checks (standard/full).
//!
//! [`AboutInfo`] reads static application metadata from Cargo and the
//! optional `BUILD_COMMIT` environment variable (injected at compile time by
//! `build.rs` in the full preset). The version row renders
//! [`AboutInfo::version_with_commit`], so it includes the commit SHA. Update
//! checks are **off by default**: [`UpdateState`] only calls the injected
//! [`UpdateFetcher`] after the user enables them, and the bundled
//! [`NoNetworkFetcher`] never touches the network. Tests inject a fake fetcher
//! through `AppView` to exercise the available, up-to-date and failure paths.
//!
//! The update preference lives under `update_checks` in `settings.json`;
//! `app.rs` reads and persists it and passes localized labels into
//! [`AboutPage`], so this module never references `settings` or `i18n`.

use std::rc::Rc;

use gpui_kit::base::TestTextExt as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, button::Button};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, IntoElement, RenderOnce, TestSupportExt as _, Window, div};
use serde_json::Value;

/// Key in `settings.json` enabling update checks. A missing key means off.
pub const SETTING_KEY: &str = "update_checks";

/// Static application metadata shown on the About page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutInfo {
    /// Application name (the workspace `APP_ID`).
    pub name: &'static str,
    /// Workspace package version.
    pub version: &'static str,
    /// SPDX license expression.
    pub license: &'static str,
    /// Build commit injected at compile time, or `"dev"` for local builds.
    pub commit: &'static str,
}

impl AboutInfo {
    /// Reads the metadata bundled into this binary.
    ///
    /// `BUILD_COMMIT` is read at compile time; the full preset's `build.rs`
    /// sets it to the commit SHA (CI variable, local git SHA or `dev`), so
    /// bug reports identify the exact build.
    #[must_use]
    pub fn bundled() -> Self {
        Self {
            name: app_core::APP_ID,
            version: env!("CARGO_PKG_VERSION"),
            license: env!("CARGO_PKG_LICENSE"),
            commit: option_env!("BUILD_COMMIT").unwrap_or("dev"),
        }
    }

    /// Version text shown on the About page, including the build commit (for
    /// example `0.1.0 (abc1234)` or `0.1.0 (dev)`).
    ///
    /// Update checks still compare the bare [`AboutInfo::version`]; only the
    /// displayed text appends the commit.
    #[must_use]
    pub fn version_with_commit(&self) -> String {
        format!("{} ({})", self.version, self.commit)
    }
}

/// Source of the latest available release version.
pub trait UpdateFetcher {
    /// Returns the latest release version (for example `"0.2.0"`).
    ///
    /// # Errors
    ///
    /// Returns a human-readable message when the version cannot be fetched.
    fn latest_version(&self) -> Result<String, String>;
}

/// Default fetcher for the scaffold: update checks stay completely offline.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoNetworkFetcher;

impl UpdateFetcher for NoNetworkFetcher {
    fn latest_version(&self) -> Result<String, String> {
        Err("no update source is configured".to_owned())
    }
}

/// Outcome of the most recent update check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    /// No check has run yet.
    #[default]
    Idle,
    /// A check was requested while update checks were disabled.
    Disabled,
    /// The running version is current.
    UpToDate {
        /// The version that was checked.
        version: String,
    },
    /// A newer version is available.
    Available {
        /// The latest version reported by the fetcher.
        version: String,
    },
    /// The check failed.
    Failed {
        /// Human-readable failure message.
        message: String,
    },
}

/// Update-check preference and last result.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateState {
    enabled: bool,
    status: UpdateStatus,
}

impl UpdateState {
    /// Reads the stored preference; anything other than `true` means off.
    #[must_use]
    pub fn from_setting(value: Option<&Value>) -> Self {
        Self {
            enabled: value.and_then(Value::as_bool).unwrap_or(false),
            status: UpdateStatus::Idle,
        }
    }

    /// Returns whether update checks are enabled.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Returns the outcome of the last check.
    #[must_use]
    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    /// Enables or disables update checks. Disabling clears the last result.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.status = UpdateStatus::Idle;
        }
    }

    /// Runs a check against `fetcher` and returns whether the fetcher ran.
    ///
    /// When update checks are disabled the fetcher is not called and the
    /// status becomes [`UpdateStatus::Disabled`].
    pub fn check(&mut self, current: &str, fetcher: &dyn UpdateFetcher) -> bool {
        if !self.enabled {
            self.status = UpdateStatus::Disabled;
            return false;
        }
        self.status = match fetcher.latest_version() {
            Ok(latest) if is_newer(&latest, current) => UpdateStatus::Available { version: latest },
            Ok(_) => UpdateStatus::UpToDate {
                version: current.to_owned(),
            },
            Err(message) => UpdateStatus::Failed { message },
        };
        true
    }
}

/// Returns whether `candidate` has higher semantic-version precedence than
/// `current`.
///
/// Build metadata is ignored and prerelease identifiers follow semantic-version
/// rules (`0.2.0-alpha < 0.2.0`, numeric identifiers compare numerically and
/// sort before non-numeric ones). A version that cannot be parsed never counts
/// as an update, so a malformed or non-semver tag cannot produce a false
/// "update available" notice.
fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate.precedence(&current).is_gt(),
        _ => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Version<'a> {
    core: [u64; 3],
    prerelease: Vec<&'a str>,
}

impl Version<'_> {
    fn precedence(&self, other: &Self) -> std::cmp::Ordering {
        let core = self.core.cmp(&other.core);
        if core != std::cmp::Ordering::Equal {
            return core;
        }
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (false, false) => {
                for (left, right) in self.prerelease.iter().zip(&other.prerelease) {
                    let ordering = compare_identifier(left, right);
                    if ordering != std::cmp::Ordering::Equal {
                        return ordering;
                    }
                }
                self.prerelease.len().cmp(&other.prerelease.len())
            }
        }
    }
}

fn compare_identifier(left: &str, right: &str) -> std::cmp::Ordering {
    match (numeric_identifier(left), numeric_identifier(right)) {
        (Some(left), Some(right)) => left.cmp(&right),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => left.cmp(right),
    }
}

fn numeric_identifier(identifier: &str) -> Option<u64> {
    if identifier.bytes().all(|byte| byte.is_ascii_digit()) {
        identifier.parse().ok()
    } else {
        None
    }
}

/// Parses a dotted numeric version with an optional leading `v`, optional
/// prerelease suffix and ignored build metadata.
///
/// One to three numeric core components are accepted (`1`, `1.2`, `1.2.3`);
/// missing components default to zero.
fn parse_version(input: &str) -> Option<Version<'_>> {
    let trimmed = input.trim();
    let trimmed = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, prerelease) = match without_build.split_once('-') {
        Some((core, prerelease)) => (core, Some(prerelease)),
        None => (without_build, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut numbers = [0_u64; 3];
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        numbers[index] = part.parse().ok()?;
    }
    let prerelease = match prerelease {
        None => Vec::new(),
        Some(text) => {
            let identifiers: Vec<&str> = text.split('.').collect();
            if identifiers.iter().any(|identifier| identifier.is_empty()) {
                return None;
            }
            identifiers
        }
    };
    Some(Version {
        core: numbers,
        prerelease,
    })
}

/// Labels shown on the About page, supplied by `app.rs` from i18n.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AboutLabels {
    /// Page title.
    pub title: &'static str,
    /// Version row label.
    pub version: &'static str,
    /// License row label.
    pub license: &'static str,
    /// Build commit row label.
    pub build: &'static str,
    /// Update checks control label.
    pub update_checks: &'static str,
    /// Enabled state.
    pub on: &'static str,
    /// Disabled state.
    pub off: &'static str,
    /// Check button label (the localized action label).
    pub check_updates: &'static str,
    /// Back button label.
    pub back: &'static str,
}

impl AboutLabels {
    /// Formats the update toggle for the current enabled state.
    #[must_use]
    pub fn update_toggle(&self, enabled: bool) -> String {
        let state = if enabled { self.on } else { self.off };
        format!("{}: {state}", self.update_checks)
    }
}

/// Callback invoked when an About page button is clicked.
pub type AboutHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Full-window About page with the update-check controls.
#[derive(IntoElement)]
pub struct AboutPage {
    info: AboutInfo,
    update_enabled: bool,
    status: String,
    labels: AboutLabels,
    on_check: AboutHandler,
    on_toggle: AboutHandler,
    on_back: AboutHandler,
}

impl AboutPage {
    /// Builds the page from metadata, the current update state, localized
    /// text and handlers supplied by `app.rs`.
    #[must_use]
    pub fn new(
        info: AboutInfo,
        update_enabled: bool,
        status: impl Into<String>,
        labels: AboutLabels,
        on_check: AboutHandler,
        on_toggle: AboutHandler,
        on_back: AboutHandler,
    ) -> Self {
        Self {
            info,
            update_enabled,
            status: status.into(),
            labels,
            on_check,
            on_toggle,
            on_back,
        }
    }
}

impl RenderOnce for AboutPage {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let muted_foreground = theme.muted_foreground;
        let labels = self.labels;
        let info = self.info;
        let version = info.version_with_commit();
        let status = self.status;
        let update_enabled = self.update_enabled;
        let toggle_label = labels.update_toggle(update_enabled);
        let on_check = self.on_check;
        let on_toggle = self.on_toggle;
        let on_back = self.on_back;

        let row = |id: &'static str, label: &'static str, value: &str| {
            let text = format!("{label}: {value}");
            div()
                .id(id)
                .test_support()
                .aria_label(text.clone())
                .test_text(text.clone())
                .flex()
                .gap_2()
                .child(div().text_color(muted_foreground).child(label))
                .child(text)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(border)
                    .child(div().text_lg().test_text(labels.title).child(labels.title))
                    .child(Button::new("about-back").label(labels.back).on_click(
                        move |event, window, cx| {
                            on_back(event, window, cx);
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .child(
                        div()
                            .id("about-name")
                            .test_support()
                            .aria_label(info.name)
                            .test_text(info.name)
                            .text_2xl()
                            .child(info.name),
                    )
                    .child(row("about-version", labels.version, &version))
                    .child(row("about-license", labels.license, info.license))
                    .child(row("about-build", labels.build, info.commit))
                    .child(div().flex().items_center().gap_2().child(
                        Button::new("update-toggle").label(toggle_label).on_click(
                            move |event, window, cx| {
                                on_toggle(event, window, cx);
                            },
                        ),
                    ))
                    .child(
                        Button::new("check-updates")
                            .label(labels.check_updates)
                            .disabled(!update_enabled)
                            .on_click(move |event, window, cx| {
                                on_check(event, window, cx);
                            }),
                    )
                    .child(
                        div()
                            .id("update-status")
                            .test_support()
                            .aria_label(status.clone())
                            .test_text(status.clone())
                            .text_sm()
                            .text_color(muted_foreground)
                            .child(status),
                    ),
            )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeFetcher {
        calls: Cell<usize>,
        result: Result<String, String>,
    }

    impl FakeFetcher {
        fn ok(version: &str) -> Self {
            Self {
                calls: Cell::new(0),
                result: Ok(version.to_owned()),
            }
        }

        fn err(message: &str) -> Self {
            Self {
                calls: Cell::new(0),
                result: Err(message.to_owned()),
            }
        }
    }

    impl UpdateFetcher for FakeFetcher {
        fn latest_version(&self) -> Result<String, String> {
            self.calls.set(self.calls.get() + 1);
            self.result.clone()
        }
    }

    #[test]
    fn update_checks_are_off_by_default() {
        let default_state = UpdateState::default();
        assert!(!default_state.enabled());
        assert_eq!(default_state.status(), &UpdateStatus::Idle);
        assert!(!UpdateState::from_setting(None).enabled());
        assert!(!UpdateState::from_setting(Some(&serde_json::json!(false))).enabled());
        assert!(!UpdateState::from_setting(Some(&serde_json::json!("yes"))).enabled());
        assert!(UpdateState::from_setting(Some(&serde_json::json!(true))).enabled());
    }

    #[test]
    fn disabled_checks_never_call_the_fetcher() {
        let fetcher = FakeFetcher::ok("9.9.9");
        let mut state = UpdateState::default();
        assert!(!state.check("0.1.0", &fetcher));
        assert_eq!(fetcher.calls.get(), 0);
        assert_eq!(state.status(), &UpdateStatus::Disabled);
    }

    #[test]
    fn enabled_checks_report_available_current_and_failed() {
        let mut state = UpdateState::default();
        state.set_enabled(true);

        let newer = FakeFetcher::ok("0.2.0");
        assert!(state.check("0.1.0", &newer));
        assert_eq!(newer.calls.get(), 1);
        assert_eq!(
            state.status(),
            &UpdateStatus::Available {
                version: "0.2.0".to_owned()
            }
        );

        let same = FakeFetcher::ok("0.1.0");
        assert!(state.check("0.1.0", &same));
        assert_eq!(
            state.status(),
            &UpdateStatus::UpToDate {
                version: "0.1.0".to_owned()
            }
        );

        let older = FakeFetcher::ok("0.0.9");
        assert!(state.check("0.1.0", &older));
        assert_eq!(
            state.status(),
            &UpdateStatus::UpToDate {
                version: "0.1.0".to_owned()
            }
        );

        let failed = FakeFetcher::err("offline");
        assert!(state.check("0.1.0", &failed));
        assert_eq!(
            state.status(),
            &UpdateStatus::Failed {
                message: "offline".to_owned()
            }
        );

        state.set_enabled(false);
        assert_eq!(state.status(), &UpdateStatus::Idle);
    }

    #[test]
    fn versions_compare_by_semver_precedence() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer(" 0.2.0 ", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.1.0", "0.1"));
        assert!(!is_newer("1.0.0+build.5", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0+build.5"));
    }

    #[test]
    fn prerelease_versions_never_masquerade_as_newer() {
        // A prerelease sorts before its own release.
        assert!(!is_newer("0.2.0-alpha", "0.2.0"));
        assert!(!is_newer("0.1.0-alpha", "0.2.0"));
        assert!(is_newer("0.2.0", "0.2.0-alpha"));
        assert!(is_newer("0.2.0-alpha.2", "0.2.0-alpha.1"));
        assert!(!is_newer("0.2.0-alpha.1", "0.2.0-alpha.2"));
        // Numeric identifiers sort before alphanumeric ones.
        assert!(is_newer("1.0.0-alpha.beta", "1.0.0-alpha.1"));
        assert!(!is_newer("1.0.0-alpha.1", "1.0.0-alpha.beta"));
        // Prefix ordering: alpha < beta < rc.
        assert!(is_newer("1.0.0-beta", "1.0.0-alpha"));
        assert!(is_newer("1.0.0-rc.1", "1.0.0-beta.11"));
        assert!(!is_newer("1.0.0-beta", "1.0.0-rc.1"));
    }

    #[test]
    fn unparsable_versions_never_report_an_update() {
        assert!(!is_newer("nightly", "stable"));
        assert!(!is_newer("stable", "stable"));
        assert!(!is_newer("0.2.0", "not-a-version"));
        assert!(!is_newer("not-a-version", "0.2.0"));
        assert!(!is_newer("0.2.0", ""));
        assert!(!is_newer("", "0.2.0"));
        assert!(!is_newer("1.2.3.4", "1.2.3"));
        assert!(!is_newer("1.2.3-", "1.2.2"));
        assert!(!is_newer("1.2.3-alpha..1", "1.2.2"));
    }

    #[test]
    fn bundled_info_comes_from_crate_metadata() {
        let info = AboutInfo::bundled();
        assert_eq!(info.name, app_core::APP_ID);
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.license, env!("CARGO_PKG_LICENSE"));
        assert!(info.license.contains("MIT"));
        assert_ne!(info.commit, "");
        assert_eq!(
            info.version_with_commit(),
            format!("{} ({})", info.version, info.commit)
        );
    }

    #[test]
    fn version_display_includes_injected_commit_or_dev_fallback() {
        let with_sha = AboutInfo {
            name: "demo",
            version: "0.1.0",
            license: "MIT OR Apache-2.0",
            commit: "abc1234",
        };
        assert_eq!(with_sha.version_with_commit(), "0.1.0 (abc1234)");
        assert_eq!(with_sha.version, "0.1.0");

        let fallback = AboutInfo {
            commit: "dev",
            ..with_sha
        };
        assert_eq!(fallback.version_with_commit(), "0.1.0 (dev)");
    }

    #[test]
    fn default_fetcher_stays_offline() {
        assert!(NoNetworkFetcher.latest_version().is_err());
    }

    #[test]
    fn labels_format_the_update_toggle() {
        let labels = AboutLabels {
            title: "About",
            version: "Version",
            license: "License",
            build: "Build",
            update_checks: "Update checks",
            on: "On",
            off: "Off",
            check_updates: "Check for Updates",
            back: "Back",
        };
        assert_eq!(labels.update_toggle(false), "Update checks: Off");
        assert_eq!(labels.update_toggle(true), "Update checks: On");
    }
}
