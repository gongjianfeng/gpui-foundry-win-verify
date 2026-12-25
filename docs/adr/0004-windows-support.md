# ADR 0004 — Windows support

- Status: accepted
- Date: 2026-12-25

## Context

The template treated Windows as experimental: single-instance hand-off was
Unix-only, tooling assumed bash, and no Windows target or CI job existed.
Windows 10/11 x64 developers should get the same supported experience as
macOS and Linux users across all three presets.

## Decision

- Supported platforms are macOS 15+ (Xcode Command Line Tools), Linux
  (Ubuntu 24.04, x86_64 and aarch64) and Windows 10/11 x64
  (`x86_64-pc-windows-msvc`, MSVC). Windows ARM64 is not supported. All three
  presets are supported on every platform.
- Single-instance hand-off keeps one shared JSON-line protocol (64 KiB
  request cap, 2 s timeout, acknowledgement and error responses) and adds
  platform backends: a Unix domain socket on macOS/Linux and a named pipe on
  Windows. The Windows backend uses `interprocess` 2.4.11 and `widestring`
  1.2.1, added as Windows-target dependencies of the standard/full presets
  only; `unsafe_code = "forbid"` and `deny.toml` are unchanged.
- Windows endpoint names are derived per user from the data directory
  (`\\.\pipe\<app-id>-<16 hex>`, FNV-1a 64 over the UTF-16 data directory);
  `APP_INSTANCE_SOCKET` overrides it as a full `\\.\pipe\<name>` path and
  `XDG_RUNTIME_DIR` is ignored. The listener uses
  `FILE_FLAG_FIRST_PIPE_INSTANCE`, rejects remote clients and carries a DACL
  for the current user, LocalSystem and built-in administrators
  (`D:P(A;;GA;;;CO)(A;;GA;;;SY)(A;;GA;;;\x42\x41)`; the source escapes the
  administrators alias so `typos` does not flag it). Cross-user pipe access is
  a known limitation: a refused connection degrades to a warning and a
  standalone primary window, and is not exercised in CI.
- Scripts stay bash-only and run through Git for Windows (Git Bash); `mise`
  inline tasks run through `cmd /c`; `.gitattributes` pins LF line endings so
  formatting gates pass on Windows. Template and generated-project CI gain a
  `test-windows` job on `windows-2025` running clippy `-D warnings`, build and
  nextest (excluding the `screens` binary).
- Screenshot baselines remain rendered and compared only in the Linux
  container: gpui 0.3 has no headless renderer on Windows, so the `screens`
  target skips there with a reason and the Windows CI job excludes it.
- The full preset's cargo-dist config adds `x86_64-pc-windows-msvc` on
  `windows-2025`, publishing a zip (`<app>-x86_64-pc-windows-msvc.zip`) and
  its `.sha256` alongside the Linux archives and macOS `.app` zip. There is no
  Windows installer and no code signing in this phase.
- Registering `app://` URLs with the operating system stays out of scope on
  every platform.

## Consequences

- A Windows 10/11 x64 developer can generate, build, lint, test and release
  all three presets with the same gates as on macOS and Linux.
- Windows-only tests run only on the Windows CI job; locally they are
  type-checked with `cargo check --target x86_64-pc-windows-msvc`.
- Cross-user DACL behavior, Windows ARM64 and native Windows screenshot
  rendering remain unverified or out of scope.
- Standard/full `Cargo.lock` carries the Windows-only packages inside the
  preset conditional so minimal's `--locked` builds stay valid.
