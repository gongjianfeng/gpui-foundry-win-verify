# Security Policy

## Supported versions

Only the latest `main` revision is supported. This project is a template
skeleton; treat each generated copy as its own product with its own policy.

## Reporting a vulnerability

Please do not open a public issue for a vulnerability. Report it privately to
the maintainers (for a generated project, use the private security contact of
the repository owner; for the gpui-foundry template, open a private advisory
on the template repository). Include steps to reproduce, affected revision
and impact. You should receive an acknowledgement within a few business days.

## Design notes relevant to security

- The app stores data only in the per-user data directory (`notes.json`,
  `settings.json`, `prefs.json`) and makes
  no network requests by default (update checks are off unless enabled and the
  bundled fetcher stays offline).
- Environment hooks do not expose secrets: `APP_DATA_DIR` redirects the data
  directory, `APP_THEME` overrides the start-up theme, and `APP_DRY_RUN` skips
  every file write. They are read process-locally and never logged.
- The app's `driver` cargo feature is opt-in and off by default; the upstream
  driver only starts in debug builds with `GPUI_KIT_DRIVER` set. Do not enable
  `driver` / `driver-in-release` in release builds: the driver can capture
  screenshots and drive input.
- File writes use temporary files plus `sync_all` and rename (`app_core::fsio`),
  so crashes do not leave half-written files.
- `unsafe_code` is forbidden workspace-wide.
- Dependencies are pinned through `Cargo.lock`; `gpui-kit` is pinned exactly.
- CI workflows use minimal `permissions` and pin every action to a commit SHA.
- Do not put credentials or tokens in `settings.json`, environment variables
  or test fixtures. When an option is added that reads secrets, document the
  storage expectations here.

## Dependency updates

Dependency updates are reviewed like code: Renovate opens a weekly gpui-kit PR
(`.github/renovate.json`, Mondays UTC) with release notes and a checklist, but
never automerges. Read the upstream release notes, run `mise run check` and
`mise run screens`, and review any changed baseline PNGs before merging. See
`docs/upgrading.md` for the gpui-kit upgrade discipline.
