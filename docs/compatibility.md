# Compatibility

## Official support scope

The official Omazen compatibility contract is **Omarchy Quattro + the native Arch
`zen-browser-bin` package** installed at `/opt/zen-browser-bin`. Compatibility
claims below apply only to that combination. Omazen does not claim support for
other Zen packaging formats or for Firefox.

`OMAZEN_ACTIVE_COLORS` together with `OMAZEN_SKIP_THEME_HOOK=1` is a narrow
integration interface for external palette providers. It skips only the
Omarchy hook; all browser, palette, ownership and diagnostic checks remain in
effect. Using that interface does not make the external desktop environment
part of Omazen's official support contract.

After a successful `setup`, Omazen persists the provider mode and active colors
path under its state directory. Explicit environment variables override the
persisted values for that invocation. External providers still own the timing
of subsequent `omazen sync` calls.

The event-driven path uses the fixed `/usr/bin/inotifywait` binary supplied by
`inotify-tools`. Its absence does not break palette synchronization: the bridge
logs `WATCHER_FALLBACK` and retains the previous 250 ms polling path. This
watcher behavior is independent of `OMAZEN_SKIP_THEME_HOOK`; an external
provider that invokes `omazen sync` produces the same atomic event as the
Omarchy hook.

## Compatibility contract

| Target | Contract |
|---|---|
| Omarchy 4.6.3-1 / Quattro | Locally validated 2026-12-28 with native Zen 1.28b-1 |
| Omarchy 4.6.1-1 / Quattro | Supported; locally validated 2026-12-11 with native Zen 1.26b-1 |
| Omarchy 4.5.0-3 / Quattro RS | Previously validated 2026-11-12; remains in the supported 4.x line |
| Omarchy 4.0.6 / Quattro | Previously validated 2026-10-30; remains in the supported 4.x line |
| Omarchy 3.x and earlier | Incompatible; rejected by `omazen setup` and `omazen doctor` |
| `zen-browser-bin 1.28b-1` | Locally validated 2026-12-28 with Omarchy 4.6.3-1. Current CI pin |
| `zen-browser-bin 1.26b-1` | Supported; locally validated 2026-12-11 with Omarchy 4.6.1-1, including Little Zen windows |
| `zen-browser-bin 1.24.2b-1` | Previously validated 2026-11-12; remains recognized as supported |
| `zen-browser-bin 1.24b-1` | Previously validated 2026-10-30; remains recognized as supported |
| Native `zen-browser-bin` Zen >= 1.20 | Compatibility candidate; `omazen doctor` warns unless it matches a fully validated version above |
| Native Zen < 1.20 | Rejected by `omazen setup` and `omazen doctor` |

The full live qualification was first performed on Omarchy `4.0.0-1`, then
revalidated on Omarchy `4.0.6` with native Zen `1.24b` on 2026-10-30 and on
Omarchy `4.5.0-3` with native Zen `1.24.2b-1` on 2026-11-12. Omarchy
`4.6.1-1` with native Zen `1.26b-1` passed the
rendered-pixel smoke and compositor-backed integration on 2026-12-11, including
live dark-to-light changes and disable/enable. A dedicated disposable-profile
probe also opened a Little Zen window and verified its computed colors and
captures for dark, light and disabled states.

The development CLI recognizes `1.24b`, `1.24.2b`, `1.26b` and `1.28b`.
The released `1.6.5` CLI still warns about `1.28b`. The latest
[local validation](validation.md) covered browser chrome, Settings and live
palette changes. The [selector audit](#selector-maintenance) checks 95
`--zen-*` names in the current development stylesheets against Zen `1.28b`.

The candidate range is native `zen-browser-bin` Zen `>=1.20`; being in that
range means setup may proceed, not that the version is stable or covered by the
release guarantee.

### New and unknown Zen versions

A native Zen version `>=1.20` that is not listed as fully validated is treated
as an **unknown compatibility candidate**. Omazen allows setup to proceed and
`omazen doctor` emits a warning, but the version must not be described as
supported until it has been tested. After every package update, run:

```bash
omazen doctor
omazen setup   # only if doctor reports owned loader files missing
```

An unknown build may keep the bridge working while changing Zen's private
selectors or internal pages. Such changes can cause partial styling or a
broken integration; they are compatibility issues to diagnose and validate,
not a promise made by this release. A version below `1.20`, or a version that
cannot be detected, is not a candidate and is rejected.

### Explicit exclusions

The following are outside the supported scope and have no support commitment:

- Zen Flatpak.
- Firefox.
- Zen AppImage, tarball, source builds, or other non-native package formats.

## Package updates

The privileged autoconfig bootstrap necessarily resides in the Zen application directory. A `zen-browser-bin` upgrade can replace it. Omazen does not edit package-owned files in the background, install an automatic root hook, or fetch a moving upstream branch. After an upgrade:

```bash
omazen doctor
omazen setup   # only if doctor reports owned loader files missing
```

The setup operation is idempotent. It reuses an intact compatible loader, updates only Omazen-owned profile files, and never overwrites `userChrome.css`, `userContent.css` or `user.js`.

## Selector maintenance

Run both checks before accepting a new Zen version. Python 3 reads the
packaged archive locally. The live check uses the release CLI, the Zen
launcher on PATH and its installed autoconfig loader with a disposable
profile. Both checks run in CI and in `tests/release-gate.sh`.

```bash
python3 tests/zen-css-audit.py
cargo build --release --locked
tests/visual-integration.sh --surfaces
```

The audit defaults to `/opt/zen-browser-bin` and accepts an extracted program
directory as its positional argument. It compares the version, every CSS
file and the XHTML documents under `zen-components/windows/` in
`browser/omni.ja` with `tests/fixtures/zen-css.json`. The Zen 1.28b baseline
contains 630 stylesheets (42 in `zen-styles`) and six native documents.
The recursive `zen-styles` counts in the official 1.24b and 1.26b archives
were 36 and 41 respectively.

Review additions, removals and changed hashes, including new windows,
local color definitions, shadow roots and changes to dynamic markup. A hash
difference may be cosmetic. The name scan checks for missing variables and
component identifiers, including references in Zen scripts. It excludes the
older `zenCKS*` and `zenThemeMarketplaceAutoUpdate` selectors retained for
classic preferences. Name presence alone cannot establish which rule wins.
Extend the live assertions and review the [validation scope](validation.md)
when a surface changes. Keep the native window type and URL checks exact.

After reviewing the package, run `python3 tests/zen-css-audit.py --write-baseline`
against that same directory, inspect the diff and update the version and
verified archive digest in CI. Re-run both tests. The audit never refreshes
the inventory automatically.

## Known product boundaries

- Browser chrome, URL bar, tabs, sidebar, workspace controls, popups, split containers, Glance containers, Little Zen windows and relevant internal pages are targeted.
- Zen 1.26b themes unsynced windows, including Little Zen, with inline `!important` root properties (`--zen-primary-color`, `--toolbox-textcolor`, `--toolbar-color-scheme`). Omazen re-declares them on the root's children; the root element itself keeps Zen's values. The per-container color of the Little Zen container pill is left to Zen.
- Ordinary website content is deliberately not recolored; only vertical and horizontal scrollbar colors are mapped to the active palette.
- A web page's `<select>` dropdown is content UI even though Firefox renders it as a chrome `menupopup`. It keeps Zen's stock palette so it continues to follow the page's own color scheme.
- Zen Boost storage is deliberately not mutated.
- No WebExtension/native-messaging alternative is shipped because the privileged backend has proven reliable and the alternate backend has not demonstrated equivalent Zen-specific coverage.
