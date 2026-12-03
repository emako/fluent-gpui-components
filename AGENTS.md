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
