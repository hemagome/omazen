# Release validation report

## 1.7.0 release validation on 2026-12-28

The full local release gate passed on Omarchy 4.6.3-1 and native Zen
1.28b-1 with Rust 1.101.0. All critical contrast checks passed across 25
palettes. Seven advisory groups remain for muted text, accent text and
scrollbars. The headless surface checks and Hyprland screenshot comparisons
passed, including live palette changes, disable and re-enable.

A disposable home and one empty Zen profile exercised an upgrade from the
1.6.5 release binary to 1.7.0 using the installed native program loader.
The installer retained one timestamped application backup and replaced
both owned versioned stylesheets. After startup the log recorded
`BRIDGE_LOADED version=1.7.0`, `WATCHER_READY backend=inotify`,
`PALETTE_APPLIED` and `CHROME_CSS_APPLIED` with the Jade Horse accent
`#8bcbb1`. Both doctor formats passed with zero failures and zero warnings
(21 checks for this single profile).

A temporary probe confirmed the active scope and accent in the Places
Library, Passwords and Developer Tools debugging page, plus the Print and
common dialog documents loaded in isolated frames. Passwords and debugging
also reported the versioned 1.7.0 content stylesheet. These checks verified
palette propagation without entering credentials, printing or submitting a
dialog. The probe was confined to the disposable profile.

## Native Zen surface validation on 2026-12-28

The Arch installation and the SHA-256 verified Linux x86-64 CI archive of
Zen 1.28b matched the same package inventory. The headless surface check
passed locally with each build. It uses the production bridge and styles
with temporary profiles. A separate negative check against a temporary
inventory detected an added stylesheet, a removed stylesheet and a changed
window. No user profile or Boost data was changed.

| Exercise | Evidence |
|---|---|
| Native Settings, keyboard shortcuts, language subdialog, About, Boost editor and receive dialog | Computed colors with two distinct dark palettes, a light palette and re-enable. Disabling removed the scope and accent from every document. Representative backgrounds returned to native styling. |
| Address bar | A selected local `about:pref` result was checked in the first dark palette. Off-screen result elements exercise subsequent changes. |
| Link sharing confirmation and Boost sharing | Opened and cancelled real dialogs with test data. No upload or import. |
| Integrations, capture controls and Library | Checked the settings button pseudo-element, capture swatch and open Library text without connecting accounts or capturing user pages. |
| Link card, Library toggle and media preview, browser and developer toolbars | Off-screen elements using Zen's own styles in the live chrome document. The developer variant checks its inherited background variable. |

The language dialog represents the Settings subdialog stack. The other
allowlisted Settings dialogs, provider-specific integration content, the
Boost editing workflow and actual link sharing were not exercised end to
end. The existing compositor-backed test separately checks
`about:preferences` and surrounding chrome.

## Pre-release CLI validation on 2026-12-28

Omarchy `4.6.3-1` with native `zen-browser-bin 1.28b-1` (build
`20261222114315`, x86-64) passed the local release gate with Rust `1.101.0`
and the committed dependency lock. The contrast checks passed with seven
non-blocking warning groups. The rendered-pixel test and disposable Zen
profile under Hyprland covered chrome, Settings, live dark-to-light changes and disabling
and re-enabling the palette. Little Zen was not separately retested.
The candidate CLI reported 27 passing checks on the installed system.
The CI archive digest comes from the GitHub release asset metadata for
`zen.linux-x86_64.tar.xz`. Local visual tests used the Arch package.

A local diagnostic benchmark compared `5c52c7f` with the candidate using
the same Rust 1.101.0 release profile and lockfile. Each of `bridge.log.1`
and `bridge.log` contained 1,600 synthetic `PALETTE_APPLIED` lines in a
temporary state directory with an isolated home. After 10 warmups, 100
alternating measurements per binary gave median wall times of 1.34 ms and
0.84 ms respectively for `doctor`, including process startup. This measures
diagnostics with nearly full logs and an incomplete installation. It does
not measure live theme switching.

## 1.6.5 local deployment

Date: 2026-12-11 (America/Mexico_City; logs use UTC)

Review feedback was addressed before merging PR #6: the bridge now probes its
chrome stylesheet diagnostic on `<body>`, because Zen pins the root accent in
Little Zen windows, and `setup` installs the versioned stylesheets and modules
before the bridge. A disposable Little Zen probe confirmed the fix: each
palette change logs `CHROME_CSS_APPLIED` for both the main and the Little Zen
window. Without the fix, only the main window confirmed. The release gate and
both CI jobs passed on the merged head with Rust `1.100.1`.

`install.sh` activated `1.6.5` over `1.6.4` and updated both detected
profiles, reusing identical files and the Omarchy hook. It removed the owned
`v1.6.4` styles and retained the previous application at
`~/.local/share/omazen.backup.20261211T185634Z.85622`. The installer ran while
Zen was still open: the running `1.6.4` bridge kept the palette applied, and
`doctor` reported the expected bridge-version mismatch until Zen was closed
normally and reopened. The installed executable's SHA-256 matches the tested
release binary:
`f3d4dc7980f051549a1bc712f8df7863fa9a4cd1784540d35af2bd4485597686`.

After the restart, the live log recorded `BRIDGE_LOADED version=1.6.5`, the
active palette application, `CHROME_CSS_APPLIED primary=#8bcbb1` and
`WATCHER_READY backend=inotify`, with no error or `WATCHER_FALLBACK`.
`omazen doctor` and `omazen doctor --json` report **zero failures and zero
warnings** (27 passing checks), including Zen `1.26b` as fully validated on
Omarchy `4.6.1`. A live disable/enable reapplied the palette without
restarting Zen. Dark/light switching and Settings were covered by the
compositor-backed integration on the same Zen build rather than by changing
the desktop theme. The common dialog, Library, Passwords, Print and
Developer Tools surfaces were not manually re-audited for this release.

## 1.6.5 compatibility validation: Omarchy 4.6.1 and Zen 1.26b

Date: 2026-12-11 (America/Mexico_City)

Environment: Omarchy `4.6.1-1`, native `zen-browser-bin 1.26b-1`, x86-64.
Zen reports build ID `20261210081844`, source stamp
`e5d2b101785807439474e49e9b8c96e96d6179b7`. Before this update the installed
`1.6.4` `omazen doctor` reported zero failures and the one expected warning
that Zen `1.26b` is an unvalidated candidate.

The installed `browser/omni.ja` was inspected: all 20 `--zen-*` variables used
by the `1.6.4` stylesheets remain defined across its 35 `zen-styles` CSS files.
Zen `1.26b` introduces **Little Zen**, a compact `navigator:browser` window
(`zen-little-window.css`) with its own `--zen-little-window-*` colors, which
`1.6.4` did not map. Little Zen windows are also "unsynced" blank windows:
Zen's gradient generator writes `--zen-primary-color`, `--toolbox-textcolor`
and `--toolbar-color-scheme` on their root as inline `!important`
declarations, which no stylesheet can override. Without a fix the
"Opened in Little Zen" introduction kept Zen's navy accent instead of the
palette accent.

Release `1.6.5` maps the Little Zen color variables to the palette and
re-declares the three pinned properties on the root's children. A disposable
profile probe using the installed program loader opened a real Little Zen
window and recorded computed styles and `grim` captures:

- dark palette: introduction background equals the accent, with the derived
  accent foreground; the open-in-space control, shortcut badge, muted label
  and container pill use the palette tokens;
- live switch to light: every value followed the new palette without a
  restart, and the toolbar color scheme became `light`;
- `omazen disable`: Zen's stock Little Zen values returned exactly.

The URL-bar-only Little Zen mode reuses the themed `.urlbar-background` and
was not separately captured.

The complete `tests/release-gate.sh` passed with Rust/Cargo `1.99.1`,
including the new Little Zen CSS contract and the `1.26b` doctor recognition.
It was then repeated after moving the toolchain, minimum supported Rust
version, CI/release workflows, installer and contributor guide to Rust/Cargo
`1.100.1` (`20ddd0171` / `3acc79c0c`) and passed again unchanged. The
lockfile carries the latest crates.io releases of every dependency
(`sha2 0.11.3`, `digest 0.11.3`, `block-buffer 0.12.2`, `cpufeatures 0.3.2`,
`hybrid-array 0.4.16`, `crypto-common 0.2.2`, `typenum 1.20.1`, `cfg-if 1.0.5`,
`libc 0.2.191`, `const-oid 0.10.3`); all remain MIT/Apache-2.0 licensed and
require at most Rust 1.88.
Critical palette contrast checks passed; the seven existing advisory warning
groups remain. The rendered-pixel smoke initially failed on its scrollbar
thumb, both with and without these changes: Zen `1.26b` follows GTK overlay
scrolling in headless captures, so the thumb was hidden. The disposable smoke
profile now pins classic scrollbars; the thumb then renders the expected
palette color. The compositor-backed integration passed for dark/light
palettes, live switching, disable/enable and WindowActor-backed Settings state.

CI now pins Zen `1.26b`, using SHA-256
`2996c430c1d3e69cc0e18d562d42beaf10749a6b44c8f9104e145cee1e7f951d`
from the official `zen-browser/desktop` release asset metadata; CI verifies it
before extraction. The validation used disposable profiles and did not modify
the active Omazen installation or Zen profiles.

## 1.6.4 release validation

Date: 2026-11-12 (America/Mexico_City)

The complete `tests/release-gate.sh` passed for Omazen `1.6.4` on x86-64 with
Rust/Cargo `1.99.1` (`58cf8f9c3` / `5f94df478`), including the updated locked
`const-oid 0.10.3`. Static analysis, release consistency, Rust formatting and
Clippy with warnings denied, five unit tests, CLI contract/parity tests,
disposable lifecycle and JavaScript regressions all passed. Critical palette
contrast checks passed across 24 installed palettes; the seven existing
advisory contrast warning groups remain.

Rendered-pixel smoke and the compositor-backed Zen integration passed on the
installed Omarchy `4.5.0-3` and native Zen `1.24.2b-1`. Coverage includes
dark/light browser chrome and Settings, live palette changes, disable/enable
without restarting Zen, and WindowActor-backed Settings state. The test used a
disposable profile and did not install or alter the active Omazen application.

## PR #5 compatibility validation

Date: 2026-11-12 (America/Mexico_City)

Environment: Omarchy `4.5.0-3`, native `zen-browser-bin 1.24.2b-1`, Omazen
`1.6.3`, x86-64. Zen reports build ID `20261111122308`, source stamp
`f384dac1c21f997ffe2ec389752fef8ecd9e4e04`, and Gecko `160.0`. The installed
`zen-browser-container.css` still defines
`--zen-transparent-browser-background` on `.browserSidebarContainer` and uses
it on `browser[type="content"][transparent="true"]`; it also retains the
fixed opaque content-browser background the merged CSS overrides.

The merged PR #5 stylesheet was loaded in a disposable Zen profile using the
installed program loader. Its selectors passed the `tests/test.sh` CSS contract
checks. The rendered-pixel smoke passed, and its compositor-backed integration
passed for dark and light palettes, live palette switching, disable/enable
without restarting Zen, and WindowActor-backed Settings state. The browser
integration proves the loader and current CSS run on this version. The new-tab
and pre-paint selectors were checked by the CSS contract tests and against the
installed Zen stylesheet; the compositor test does not assert a dedicated
empty-tab pixel.

`omazen doctor --json` on the active installation reports zero failures and
one warning because the installed `1.6.3` executable predates Zen `1.24.2b`.
The `1.6.3` CI workflow remains pinned to its verified Zen `1.24b` archive.
Validation used a disposable profile and did not modify the active Omazen or
Zen profiles.

## 1.6.3 release qualification

Date: 2026-10-30 (America/Mexico_City)

The complete `tests/release-gate.sh` passes for Omazen `1.6.3` with Rust
`1.99.1`, `sha2 0.11.1`, ThinLTO and symbol stripping. This includes pinned
ShellCheck/actionlint, release consistency, formatting, Clippy with warnings
denied, 5 unit tests, all 26 CLI contracts, disposable lifecycle/JavaScript
regressions, critical contrast checks and real Zen rendered-pixel plus
compositor-backed dark/light and disable/enable integration. The existing
seven advisory contrast warning groups remain; no critical contrast check fails.

The local x86-64 release executable is a stripped ELF of 665,824 bytes
(650.2 KiB), with SHA-256
`65db86a04b952dd8123c342fd7c33647f2b10b579b0998baa03ab8cf24601cdd`.
The benchmark runner also passes a disposable smoke check against the new
release. Its published version freezes the baseline compiler defaults so a
future run can compare against the newly adopted profile correctly.

Zen `1.24b` is now the validated diagnostic/CI pin. The CI archive digest
`323f2682e73e38247a51fbcc75e5628ed2bb9b404db00cf9cf16af329a916fae`
was obtained from the official `zen-browser/desktop` release asset metadata;
CI verifies it before extraction.

The browser runtime changes from `1.6.2` are release identifiers and stylesheet
paths. Focused Settings/live-state coverage reuses the unchanged historical
Library/Print/Passwords surface baseline; those auxiliary surfaces were not
manually re-audited for this CLI/compiler update.

The optimized `1.6.3` build was then installed over `1.6.2` with Zen closed.
Both profiles were updated, obsolete owned `v1.6.2` styles were removed and
the previous application was retained at
`~/.local/share/omazen.backup.20261031T054042Z.183451`. The installed executable
matches the tested SHA-256 above. After reopening Zen, the live log confirms
bridge `1.6.3`, Nord palette/CSS application and the inotify watcher.
Both doctor formats report **zero failures and zero warnings**. The desktop
theme remains Nord.

## Release compiler profile experiment

Date: 2026-10-30 (America/Mexico_City)

Nine isolated builds of the current Rust `1.99.1` / `sha2 0.11.1` CLI passed
all 26 CLI contracts. The strip, ThinLTO, FatLTO, size-s and size-z candidates
also passed the disposable lifecycle and JavaScript regression suite.
The [profile study](benchmarks/release-profiles-2026-10-30/report.md) records
73,416 timed invocations across an initial comparison and independent tmpfs
and Btrfs confirmations. The baseline binary matches the active installation
exactly. During that experiment, no candidate replaced the installed executable and
no release profile was added to Cargo.toml. Release `1.6.3` subsequently adopts
the measured ThinLTO/symbol-stripping configuration.

## Local deployment of the Rust 1.99.1 / SHA-2 0.11 update

Date: 2026-10-30 (America/Mexico_City; deployment logs use UTC on 2026-10-31)

The complete `tests/release-gate.sh` passed before deployment, including
pinned static analysis, Rust `1.99.1` checks, 5 unit tests, 26 CLI contracts,
lifecycle regressions, critical palette contrast, rendered-pixel smoke and
compositor-backed dark/light and disable/enable integration. Contrast retains
the seven documented advisory warning groups.

An initial full-gate attempt exposed a capture race: bridge/navigation events
could precede Settings rendering. The visual test now checks the loaded
document and waits, with a bounded retry, for the expected palette pixels in
both window and Settings captures. The complete gate passed with this fix.

Zen was closed normally, then `install.sh` activated the tested Omazen
`1.6.2` executable in place of `1.6.1`, updated both detected profiles and
removed their owned `v1.6.1` styles. The compatible program loader and identical
Omarchy hook were reused. The previous application is retained at
`~/.local/share/omazen.backup.20261031T051311Z.57626`.

The installed executable's SHA-256 matches the tested release binary:
`d81446c19214fd15c00f00fb6afb888ae910b2a5d2e19e5078a7aa2d6468e9d4`.
After reopening Zen, the live log recorded `BRIDGE_LOADED version=1.6.2`,
`PALETTE_APPLIED accent=#81a1c1 mode=dark`, `CHROME_CSS_APPLIED` and
`WATCHER_READY backend=inotify`. `omazen doctor --json` reports zero failures
and the one expected Zen `1.24b` version-pin warning; no current bridge error
is recorded. Omazen is enabled and the Nord desktop palette is retained.

## SHA-2 0.11 migration validation

Date: 2026-10-30 (America/Mexico_City)

The Omazen `1.6.2` source tree now uses `sha2 = "0.11"`, locked to
`0.11.1`, with Rust `1.99.1`. The upgrade required changing the final digest
formatting: the new array type does not implement `LowerHex`. The file
hashing function still emits exactly 64 lowercase hexadecimal characters.

`tests/rust.sh` passes formatting, Clippy with warnings denied, 5 unit tests,
the locked release build, all 26 CLI contract cases and the disposable
lifecycle/JavaScript regressions. The added file-hash test verifies known
SHA-256 results for empty input, `abc` and one million `a` bytes (spanning
multiple 64 KiB reads), plus the missing-file error. Existing lifecycle
tests verify owned-file hashes against `sha256sum`, installation integrity,
repair, update recovery and uninstall. Pinned ShellCheck/actionlint,
`tests/syntax.sh` and `git diff --check` also pass.

The updated graph removes `generic-array` and `version_check`, introduces
`hybrid-array` and `const-oid`, and upgrades the RustCrypto buffer/digest
dependencies. Exact versions and licenses were checked against the downloaded
package manifests and recorded in [the dependency record](rust-dependencies.md).
All retained licenses are MIT/Apache-2.0 compatible. No dependency requires
a compiler newer than the selected Rust `1.99.1` toolchain.

This validation rebuilt the source CLI and used disposable test installations;
it did not deploy to the user's active installation or repeat browser visual
tests, since browser runtime files did not change.

## Rust 1.99.1 toolchain revalidation

Date: 2026-10-30 (America/Mexico_City)

The Omazen `1.6.2` source tree passes `tests/rust.sh` with Rust
`1.99.1 (58cf8f9c3 2026-10-13)` and Cargo
`1.99.1 (5f94df478 2026-08-27)`: formatting, Clippy with warnings denied,
4 unit tests, the locked release build, 26 CLI contract cases and the
disposable lifecycle/JavaScript regressions all pass. `tests/syntax.sh`,
the pinned ShellCheck/actionlint checks and `git diff --check` also pass.

The toolchain file, mise configuration, Cargo minimum compiler version,
installer, Rust checks, CI/release workflows and current development guides
now agree on `1.99.1`. The lockfile also updates `cfg-if` to `1.0.5` and
`libc` to `0.2.191`; their manifests retain `MIT OR Apache-2.0` licensing
and require compilers older than the selected toolchain. The dependency
record reflects those versions.

The checks used the installed toolchain binaries and a temporary Cargo home;
missing locked dependencies were downloaded there before the offline test
run. `mise exec -- rustc --version` and `mise exec -- cargo --version` also
resolve to `1.99.1`. This source/build revalidation did not repeat browser
visual tests or deploy the rebuilt CLI. Earlier test results below retain
the compiler versions with which they were actually recorded.

## 1.5.0 Rust CLI release

Date: 2026-08-27
Release: Omazen `1.5.0`

Omazen `1.5.0` installs the complete CLI as a direct Rust executable and removes
the obsolete Bash implementation. The migration preserves the v1.4.1 command,
state, ownership and rollback contracts through versioned SHA-256 fixtures
generated from the retired Bash implementation. It also retains the shared
`inotifywait` fast path and automatic polling fallback.

The complete `tests/release-gate.sh` passed for `1.5.0`: pinned static analysis,
release consistency, Rust formatting and linting, unit tests, 26 CLI contract
cases, the disposable lifecycle suite, critical palette contrast checks,
rendered-pixel coverage and the real Zen integration sequence for dark/light
palettes plus live disable/enable. The contrast checker retained its seven
documented advisory warning groups and reported no critical failure.

## Current compatibility revalidation

Date: 2026-10-30 (America/Mexico_City; test logs use UTC on 2026-10-31)

Result: **local compatibility checks passed** on Omarchy `4.0.6-1`
(Quattro) with native `zen-browser-bin 1.24b-1`. Zen reports build ID
`20261029123729`, source stamp
`f75390aa2b797ddc3524ff9ed52ceb32a839f9fa`, and Gecko `159.0`.

The live installation runs Omazen `1.6.1`, enabled with the Nord palette.
`omazen doctor --json` reports zero failures and one warning: Zen `1.24b`
is newer than its validated-version pin. Both detected profiles pass the
owned runtime integrity checks; the active bridge records `BRIDGE_LOADED`,
`PALETTE_APPLIED`, `CHROME_CSS_APPLIED` and `WATCHER_READY backend=inotify`
with no current bridge error. The repository under test is Omazen `1.6.2`.
The published CLI version checks and CI browser pin are unchanged by this
documentation-only revalidation.

| Check | Result |
|---|---|
| Rust `1.99.0` formatting, Clippy, unit tests and release build (`tests/rust.sh`) | Pass; 4 unit tests and all 26 CLI contract cases |
| Disposable lifecycle and JavaScript regressions (included in `tests/rust.sh`) | Pass; setup, repair, ownership conflicts, update recovery, enable/disable and uninstall |
| Shell/JavaScript syntax and release consistency (`tests/syntax.sh`) | Pass |
| Palette contrast (`node tests/contrast.mjs`) | Critical checks pass on 23 palettes; 7 existing advisory warning groups remain |
| Production CSS rendered-pixel smoke (`tests/visual-smoke.sh`) | Pass; document, header, card, button, input, scroll content and thumb |
| Real Zen loader and compositor-backed integration (invoked by the smoke test) | Pass; dark/light browser chrome and Settings, live dark-to-light palette change, disable/enable without restart, and persisted WindowActor palette preferences |
| Installed Zen styles | Inspected 36 `zen-styles` CSS files from `browser/omni.ja`; all 19 Omazen-referenced `--zen-*` variables remain present |

The visual test used a disposable profile and state directory with production
repository bridge files and the installed program loader. Desktop access was
required: the initial restricted attempt rendered the headless fixture but
could not connect to Wayland/Hyprland; rerunning with desktop access passed
the complete visual sequence. Rust checks used the already installed
`1.99.0` toolchain and a temporary Cargo home with the existing dependency
cache, avoiding the unrelated mise/rustup launcher issues.

The contact sheet below preserves the disposable-profile captures, scaled
for documentation: dark and light on the top row, disabled and re-enabled
on the bottom row. A second complete integration run also passed using a
temporary copy of `tests/visual-integration.sh` with its four capture-settle
delays increased from 0.5 to 3 seconds. These captures come from that second
run, allowing Settings to finish its initial load before the dark capture.
The committed test script was not modified.

![Zen 1.24b dark, light, disabled and re-enabled integration captures](images/validation-2026-10-30/integration.png)

This is a focused compatibility revalidation, not a repeat of the exhaustive
historical surface audit or the complete release gate. No live-profile
install/uninstall, browser restart, light-to-dark transition, or separate
Library/Print/Passwords review was performed. The user's existing profiles,
installed Omazen and Nord desktop theme were retained.

## Previous compatibility revalidation (2026-10-10)

Date: 2026-10-10

The installed environment is Omarchy `4.0.4-1` (Quattro) with native
`zen-browser-bin 1.23.2b-1`. Zen reports build ID `20261009073723`, source
stamp `185e856f68a451dc71988e988bc080c56452ea66`, and Gecko `157.0.1`.

The installed browser's production CSS smoke test passes, including document
surfaces, controls, inputs, scroll content and the scrollbar thumb. The Zen
`zen-styles` files retain the Omazen dependency variables and selectors. The
disposable lifecycle suite also passes. The installed bridge is active and
applies the current palette with no recorded error. Zen `1.23.2b` was released
on 2026-10-09 with Library and session/sidebar fixes; no Omazen selector or
bridge breakage was observed.

The compositor-backed visual integration capture was not available in this
session because the Hyprland socket is unavailable; this is an environment
limitation, not a reported Zen styling failure.

## Previous compatibility revalidation

Date: 2026-09-05

The installed environment is Omarchy `4.0.2-1` (Quattro) with native
`zen-browser-bin 1.22b-1`. Zen reports build ID `20260904060728`, source stamp
`c2a638b7f735c7e7d4ee22e0182c8f6a16da93e5`, and Gecko `155.0.1`.

The installed browser's production CSS smoke test passes, including document
surfaces, controls, inputs, scroll content and the scrollbar thumb. The Rust
build, unit tests, disposable lifecycle suite, syntax, release-consistency and
palette contrast checks also pass against this Zen version. The installed
bridge is active and applies the current palette with no recorded error.

The compositor-backed visual integration suite remains unavailable in this
session because `hyprctl` does not return parseable JSON; this is an environment
limitation, not a reported Zen styling failure.

## Historical compatibility revalidation

Date: 2026-08-31

The installed environment is now Omarchy `4.0.2-1` (Quattro) with native
`zen-browser-bin 1.21.16b-1`. Zen reports build ID `20260828113729`, source
stamp `f4d9821fd777663660b099127b4f2d8399c7fd2c`, and Gecko `154.0.1`.

The Rust build, unit tests, disposable lifecycle suite, read-only and release
consistency checks, palette contrast checks, and rendered-pixel smoke test all
pass against this installed Zen version. `omazen doctor` reports zero failures
and zero warnings and now identifies Zen `1.21.16b` as the fully validated
version. The compositor-backed visual integration suite could not complete on
this session because `hyprctl` did not return parseable JSON; that is an
environment limitation, not a reported Zen styling failure.

The local deployment gate updated the installed `1.4.1` release on Omarchy
`4.0.1-1` with `zen-browser-bin 1.21.15b-1`. Setup upgraded both detected
profiles, removed their owned `v1.4.1` stylesheet copies, installed the
`v1.5.0` copies and retained the previous application as a timestamped backup.
After opening Zen, the bridge logged `BRIDGE_LOADED version=1.5.0`,
`WATCHER_READY backend=inotify`, `PALETTE_APPLIED` and `CHROME_CSS_APPLIED`.
Both `omazen doctor` formats reported zero failures and zero warnings.

The full Rust migration qualification additionally exercised 1, 4 and 8 Zen
windows, forced watcher fallback, six complete theme changes with restoration
and four ten-minute idle samples. Detailed raw data and results are retained in
the [live migration report](benchmarks/rust-migration/live/report.md).

## 1.4.1 maintenance release

Omazen `1.4.1` separates stable repository stylesheet sources from their
release-versioned installed paths. The repository contains only
`omazen-chrome.css` and `omazen-content.css`; setup copied them to the two
detected Zen profiles as `omazen-chrome-v1.4.1.css` and
`omazen-content-v1.4.1.css`, then removed the owned `v1.4.0` profile copies.
SHA-256 checks confirmed that both installed files were byte-identical to their
canonical sources.

The complete `tests/release-gate.sh` passed for `1.4.1`: pinned static analysis,
release consistency, syntax, the 12-scenario disposable lifecycle suite,
critical palette contrast checks, rendered-pixel smoke coverage and the real
Zen integration sequence for dark/light palettes plus live disable/enable. The
contrast checker retained its seven documented advisory warning groups and
reported no critical failure.

The local update was installed over `1.4.0` on Omarchy `4.0.1-1` with
`zen-browser-bin 1.21.15b-1`. After a complete Zen restart, the bridge logged
`BRIDGE_LOADED version=1.4.1`, `PALETTE_APPLIED`, `CHROME_CSS_APPLIED` and
`WATCHER_READY backend=inotify` with no current error or watcher fallback.
Both `omazen doctor` formats reported zero failures and zero warnings.

## 1.3.1 maintenance release

Date: 2026-08-25
Release: Omazen `1.3.1`

This maintenance release fixes the native XUL context-menu active-row state so
its hover background and text use the Omazen selection and foreground palette
instead of Zen's native blue highlight.

The complete `tests/release-gate.sh` passed: static analysis, release
consistency, all 12 disposable lifecycle scenarios, rendered-pixel smoke and
whitespace checks. The real installation updated both detected Zen profiles,
removed the owned `1.3.0` styles, retained the timestamped application backup,
and synchronized the active palette. After a normal Zen restart, `omazen
doctor --json` reported bridge `1.3.1` loaded with zero failures and zero
warnings.

## 1.1.1 maintenance release

Omazen `1.1.1` contains release automation, test and documentation updates,
plus versioned identifiers for the unchanged runtime. The automated
`tests/release-gate.sh` passed for this release. No new live browser
qualification was required; the validated `1.1.0` runtime baseline below
remains applicable.

## Validated 1.1.0 runtime baseline

Date: 2026-08-24
Release: Omazen `1.1.0`

## Result

Omazen `1.1.0` passed the automated and live release gates. The qualification
repeated the surfaces and state transitions most affected by the hardened
bridge, observer, palette and installation lifecycle. The exhaustive `1.0.0`
surface pass and its screenshots remain below as the visual baseline; the PoC
remains available only as historical evidence for the original backend
decision.

The final state is Omazen installed and enabled, Zen running bridge `1.1.0`,
`omazen doctor` reporting zero failures and warnings, and the original Osaka
Jade theme restored.

## 1.1.0 release qualification

| Gate | Observation | Result |
|---|---|---|
| Staged update | `./install.sh` removed both profiles' obsolete `v1.0.0` styles, activated `1.1.0`, and retained the previous application as `omazen.backup.20260824T185458Z.110154`. | Pass |
| Restart and bridge | After Zen was restarted, the log recorded `BRIDGE_LOADED version=1.1.0`, `PALETTE_APPLIED`, and `CHROME_CSS_APPLIED`; the final doctor run reported `0 failure(s), 0 warning(s)`. | Pass |
| Live dark/light | Osaka Jade changed to Catppuccin Latte in PID `6485`; the bridge logged `accent=#1e66f5 mode=light` and applied chrome CSS without restarting Zen. Returning to Osaka Jade logged `accent=#509475 mode=dark` in the same PID. | Pass |
| Disable/enable | `disable` logged `DISABLED` and produced the expected doctor warning. `enable` reapplied the light palette and returned doctor to zero warnings without changing PID `6485`. | Pass |
| Representative surfaces | Inspected Settings in both modes, Passwords with an empty profile, Debugging, the clear-data dialog, Library and Print. The destructive dialog and Print were cancelled; no credentials, browsing data, PDF or print job were touched. | Pass |
| Automated gate | `tests/syntax.sh`, all 12 functional scenarios, `tests/visual-smoke.sh`, and `git diff --check` passed after the live review. | Pass |

Together, the exhaustive `1.0.0` baseline and the focused `1.1.0`
requalification cover dark and light palettes, live palette changes in both
directions, live disable/enable, normal Zen restarts, every Settings subsection
visible in the tested build, dialogs, Library, Passwords, Print, Developer
Tools, web scrollbars, and real update/uninstall/clean-install exercises.

## Environment

| Component | Observed value |
|---|---|
| Omazen | `1.1.0` |
| Omarchy | `4.0.0-1` (Quattro) |
| Zen package | `zen-browser-bin 1.21.15b-1` |
| Zen build ID | `20260818101929` |
| Gecko milestone | `154.0` |
| fx-autoconfig | loader `0.10.16`, commit `dfdab5684faffc112b76ccb1d8cab7f75da0102c` |
| Dark palette | Osaka Jade: `mode=dark`, `accent=#509475`, `background=#111c18` |
| Light palette | Catppuccin Latte: `mode=light`, `accent=#1e66f5`, `background=#eff1f5` |
| Zen profiles | 2 profiles from the active `profiles.ini` |

## Current compatibility environment

Updated: 2026-08-25

The system used for current compatibility checks has been updated from Omarchy
`4.0.0-1` to Omarchy `4.0.1` (Quattro). The full live qualification above is
historical and remains labeled with the version on which it was executed; the
Zen, fx-autoconfig and Omazen runtime versions are unchanged.

## Combined functional matrix

| Area | Exercise and observation | Result |
|---|---|---|
| Dark theme | Started with Osaka Jade and inspected browser chrome, Settings controls, text, focus states, cards and scrollbars. | Pass |
| Light theme | Switched to Catppuccin Latte and repeated the same surface checks. | Pass |
| Live theme change | The `1.0.0` baseline passed both directions. In `1.1.0`, Osaka Jade → Catppuccin Latte → Osaka Jade kept Zen PID `6485` and logged the expected light and dark `PALETTE_APPLIED` plus `CHROME_CSS_APPLIED` events. | Pass |
| Disable and enable | Both releases logged `DISABLED`, reverted open chrome, and reapplied the current palette on enable without changing the tested Zen PID. The final `1.1.0` doctor run returned to zero warnings. | Pass |
| Zen restart | The `1.0.0` baseline restart passed, and the `1.1.0` deployment restart subsequently logged `BRIDGE_LOADED version=1.1.0`, `PALETTE_APPLIED` and `CHROME_CSS_APPLIED`. | Pass |
| Settings | Opened all 16 subsections visible in this build: Look and Feel, Tab Management, Keyboard Shortcuts, Zen Mods, Account and sync, Home and startup, Search, Privacy and security, Passwords and autofill, Appearance, Downloads, Tabs and browsing, Accessibility, Languages, Permissions and data, and About Zen. | Pass |
| Dialogs | Opened the Clear browsing data and cookies modal, checked the surface, labels, checkboxes, selector and primary/secondary actions, then cancelled it without deleting data. | Pass |
| Library | Opened the separate Library window and checked History, Downloads, Tags, bookmark tree, toolbar, search and empty state. | Pass |
| Passwords | Opened `about:logins` and checked its search, list/sidebar, empty state and Sync action. The tested profile contained zero saved passwords, so no credential data was displayed or captured. | Pass |
| Print | Opened Print on the local scrollbar fixture; checked preview, destination, orientation, pages, color mode, More settings, system-dialog link and Save/Cancel actions. No print or PDF job was submitted. | Pass |
| More Tools | Opened the Inspector from Developer Tools and checked the docked toolbox, tabs, notification bar, DOM tree, rules and computed/layout panels. Disable/enable was also exercised while the toolbox was open. | Pass |
| Web scrollbars | Opened the local `file:` fixture with deliberate vertical and horizontal overflow. The browser-provided thumb/track followed the Omazen palette while the document background and content retained their native colors. | Pass |
| Automated regression suite | `tests/test.sh` completed all 12 TAP scenarios, including runtime repair and conflicts, strict doctor checks, palette failure handling, observer filtering and cleanup, staged update recovery, backup and uninstall. | Pass |
| Real update | The `1.0.0` qualification update passed. The `1.1.0` staged update additionally removed obsolete versioned styles, created `~/.local/share/omazen.backup.20260824T185458Z.110154`, synchronized the palette and completed with zero doctor failures after restart. | Pass |
| Real uninstall | In the `1.0.0` baseline, closed Zen, ran `./uninstall.sh`, and verified that the command link, application copy, state, hook, owned profile runtime and three owned program files were absent. The `1.1.0` equivalent also passes in the disposable lifecycle suite. | Pass |
| Clean install | In the `1.0.0` baseline, installed from an uninstalled state, verified source/installed SHA-256 equality for all three program files, and reopened Zen successfully. The `1.1.0` clean-install path also passes in the disposable lifecycle suite. | Pass |

## Exhaustive 1.0.0 visual baseline

### Dark and light Settings

| Osaka Jade (dark) | Catppuccin Latte (light) |
|---|---|
| ![Dark Settings](images/validation-2026-08-24/dark-settings.png) | ![Light Settings](images/validation-2026-08-24/light-settings.png) |

### Every visible Settings subsection

![Light Settings subsection contact sheet](images/validation-2026-08-24/light-settings-subsections.png)

### Auxiliary surfaces

| Dialog | Library | Passwords |
|---|---|---|
| ![Clear browsing data dialog](images/validation-2026-08-24/light-common-dialog.png) | ![Library window](images/validation-2026-08-24/light-library.png) | ![Passwords](images/validation-2026-08-24/light-passwords.png) |

| Print | More Tools / Developer Tools | Web scrollbars |
|---|---|---|
| ![Print preview](images/validation-2026-08-24/light-print.png) | ![Developer Tools](images/validation-2026-08-24/light-more-tools.png) | ![Web scrollbar fixture](images/validation-2026-08-24/light-web-scrollbars.png) |

### Live state and restart

| Disabled | Re-enabled | After restart |
|---|---|---|
| ![Omazen disabled](images/validation-2026-08-24/light-disabled.png) | ![Omazen enabled](images/validation-2026-08-24/light-enabled.png) | ![Omazen after Zen restart](images/validation-2026-08-24/light-after-restart.png) |

### Automated rendered-pixel smoke test

The repository also contains a fast, repeatable browser smoke test for the
production content stylesheet:

```bash
tests/visual-smoke.sh
```

It starts the installed `zen-browser` binary with a disposable profile,
loads `tests/fixtures/visual-smoke.html`, captures a fixed `1000x768` viewport
and checks the rendered pixels for the document surface, header, card, action
button, input, scroll content and scrollbar thumb. It then invokes
`tests/visual-integration.sh` when Wayland/Hyprland capture tools are available.
That integration pass copies the production fx-autoconfig runtime into another
disposable profile, boots a real Zen window on `about:preferences`, captures
the browser chrome and Settings regions for dark/light palettes, exercises
live palette changes plus disable/enable, verifies persisted palette
preferences and compares captures with a bounded ImageMagick tolerance. It
never uses the live profile or network. To retain the capture for review:

```bash
OMAZEN_KEEP_VISUAL_OUTPUT=1 \
OMAZEN_VISUAL_OUTPUT_DIR=/tmp/omazen-visual-capture \
  tests/visual-smoke.sh
```

### Automated palette contrast check

`node tests/contrast.mjs` scans all available Omarchy `colors.toml` files and
uses the same WCAG relative-luminance implementation as the runtime-derived
accent button foreground. Primary button text and selection text are enforced
at 4.5:1; link, muted-text and scrollbar combinations are emitted as
warnings until their surface-specific semantics are finalized. In CI without
an Omarchy installation, two edge-case fixtures exercise both black and white
accent foreground fallbacks. `--strict` promotes all warning groups to
failures for a local accessibility audit.

## Reproduction checklist

1. Record `omazen status`, `omazen doctor`, the current theme, Zen version and Zen PID.
2. Open Settings and visit every visible subsection listed in the matrix.
3. With Zen open, switch once to a palette with the opposite `mode`; verify the PID is unchanged and wait for both `PALETTE_APPLIED` and `CHROME_CSS_APPLIED`.
4. Run `omazen disable`, verify native styling returns, then run `omazen enable` and verify the palette returns without a PID change.
5. Exercise the non-destructive auxiliary surfaces: cancel dialogs and Print, do not save or delete credentials/data, and close Library normally.
6. Open `tests/fixtures/web-scrollbars.html`; verify both overflow axes and confirm that page content is not recolored.
7. Close the last Zen window normally, reopen it, and require a new `BRIDGE_LOADED` plus successful CSS application in `bridge.log`.
8. Run `tests/test.sh` for the disposable lifecycle.
9. For a release qualification on a test machine, run the real update, uninstall and clean install; verify exact owned paths before each destructive step and finish with `omazen doctor` plus a normal Zen start.

## Final state

The test machine was left in the supported state:

- Omazen `1.1.0` installed and enabled.
- Zen running with bridge `1.1.0` loaded.
- `omazen doctor`: `0 failure(s), 0 warning(s)` after the live release review.
- Original Osaka Jade theme restored and applied live.
- The `1.1.0` pre-update application backup remains at `~/.local/share/omazen.backup.20260824T185458Z.110154` for recovery.
