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
```

## Agent Workflow

- **After every code change**, automatically build `fluent-gpui-gallery` (`cargo build -p fluent-gpui-gallery`) so `target\debug\fluent-gpui-gallery.exe` is always up to date before finishing the turn.
- On Windows, if linking fails because a previous `fluent-gpui-gallery.exe` process is still running and locks the binary (`Access is denied`), terminate the running process first (`Stop-Process -Name fluent-gpui-gallery -Force -ErrorAction SilentlyContinue`) and re-run `cargo build -p fluent-gpui-gallery`.
