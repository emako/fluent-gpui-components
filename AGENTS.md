# Fluent GPUI Workspace Guide

This workspace hosts the pure-Rust GPUI Fluent Design (WinUI 3) component library (`fluent-gpui-components`) and its interactive showcase (`fluent-gpui-gallery`), refactored from the two vendor repositories under `vendor/` (git submodules of the Project Xent upstreams).

## Upstream Vendor Provenance (Commit SHAs)

- **`vendor/fluxent`** (`https://github.com/Project-Xent/fluxent.git`, fork `https://github.com/emako/fluxent.git`):
  - Commit SHA: `330985260e9c735ed247e0198edee0d9d5a704de`
  - Date: `2026-11-30 16:38:55 +0800`
  - Subject: `fix: include stdlib.h where flux_host_txn.c uses malloc and free`
- **`vendor/oxent`** (`https://github.com/Project-Xent/oxent.git`, fork `https://github.com/emako/oxent.git`):
  - Commit SHA: `48ba926ac749d5b2f8b49e89b4122c69305c81db`
  - Date: `2026-11-30 16:02:28 +0800`
  - Subject: `feat: on_move for TabView and the SplitView page after the official sample`

See `src/fluent-gpui-components/AGENTS.md` for detailed module mapping, architecture, and sync instructions.

## Fluent System Icons font

Icons do not use a machine-installed Segoe font. The GPUI text system loads the TTF files under `src/fluent-gpui-components/fonts/`, registered in `fluent_gpui_components::init`.

Pinned source: `https://github.com/microsoft/fluentui-system-icons` commit `a3de63245b4fa49c30e20d9838593a105affe774` (2026-11-22, `feat(react-icons-file-type): add DocuWorks file type icon`).

| File | Family name |
| --- | --- |
| `fonts/FluentSystemIcons-Regular.ttf` | `FluentSystemIcons-Regular` |
| `fonts/FluentSystemIcons-Filled.ttf` | `FluentSystemIcons-Filled` |

Regular is what `icon.rs` uses today (`ic_fluent_*_20_regular`). Filled is loaded alongside it; the Details header sort mark uses the filled caret.

When the user asks to update the fluentui-system-icons font, download **only** the Regular and Filled TTF files from the latest commit on `main`. Do not `git clone` the repository, and do not download the rest of `fonts/` (css, html, json, woff, woff2).

```powershell
$sha = (Invoke-RestMethod "https://api.github.com/repos/microsoft/fluentui-system-icons/commits/main").sha
$dest = "src/fluent-gpui-components/fonts"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
foreach ($name in @("FluentSystemIcons-Regular.ttf", "FluentSystemIcons-Filled.ttf")) {
    curl.exe -L --fail --retry 3 -o "$dest/$name" "https://github.com/microsoft/fluentui-system-icons/raw/$sha/fonts/$name"
}
```

Then:

1. Confirm each file is a TTF (size should be on the order of a few megabytes, not an HTML error page).
2. Register both byte buffers in `fluent_gpui_components::init` via `text_system().add_fonts`. Family names stay `FluentSystemIcons-Regular` and `FluentSystemIcons-Filled`.
3. If glyph codepoints moved, download only `fonts/FluentSystemIcons-Regular.json` and `fonts/FluentSystemIcons-Filled.json` from that same `$sha` and refresh `icon.rs`. Do not clone the repo for that either.
4. Record the new commit SHA, date, and subject in this section and in `src/fluent-gpui-components/AGENTS.md`.

## Common Commands

```powershell
cargo check --workspace
cargo test --workspace
cargo build -p fluent-gpui-gallery
cargo run -p fluent-gpui-gallery
cargo fmt --all
```

## Formatting

Workspace crates use rustfmt's Rust Style Guide defaults, pinned in the root `rustfmt.toml`:

- `max_width = 100`
- `use_small_heuristics = "Default"` (chain and call width 60)
- `newline_style = "Unix"`
- 4 spaces, no tabs

`edition = "2024"` in each crate's `Cargo.toml` selects style edition 2024. Do not copy `vendor/oxent/rustfmt.toml` (`max_width = 120`, `use_small_heuristics = "Max"`); that file applies only under `vendor/oxent`.

After editing `.rs` files, run `cargo fmt --all` from the repository root. Do not hand-wrap to match upstream or vendor style.

## Agent Workflow

- **After every code change**, rebuild and relaunch `fluent-gpui-gallery` before finishing the turn:
  1. Stop any running gallery so the linker can overwrite the binary: `Stop-Process -Name fluent-gpui-gallery -Force -ErrorAction SilentlyContinue`
  2. Build: `cargo build -p fluent-gpui-gallery`
  3. When the build succeeds, start it in the background and do not wait for the GUI process to exit: `Start-Process -FilePath "target\debug\fluent-gpui-gallery.exe"`
- If linking still fails with `Access is denied` because the binary stayed locked, stop the process again, rebuild, then launch.
