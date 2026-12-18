# fluent-gpui-components

Pure-Rust [Fluent Design](https://learn.microsoft.com/windows/apps/design/) (WinUI 3) components for [GPUI](https://gpui.rs), plus an interactive gallery.

The library is a zero-FFI rewrite of the C and Rust-binding reference trees in [`vendor/fluxent`](https://github.com/Project-Xent/fluxent) and [`vendor/oxent`](https://github.com/Project-Xent/oxent). Widgets, color tokens, metrics, the Segoe Fluent Icons table, and the WinUI 3 motion timings live in Rust and render through GPUI (`gpui-pre` 0.3.12).

## Crates

| Path | Package | Role |
| --- | --- | --- |
| `src/fluent-gpui-components` | `fluent-gpui-components` | Component library |
| `src/fluent-gpui-gallery` | `fluent-gpui-gallery` | Gallery application |

`fluent-gpui-components` covers the WinUI 3 control families used by the gallery: buttons and toggles, text input, status and progress, layout, navigation, menus and dialogs, collections, date and time, media, and a window title bar. Theme (light, dark, and backdrop), the type ramp, and per-frame motion live beside the controls.

## Build

Rust 1.85 or newer (edition 2024). The gallery uses Segoe UI and Segoe Fluent Icons when those fonts are installed.

`vendor/` is not a Cargo dependency. Clone it only if you want the upstream trees locally.

```powershell
cargo check --workspace
cargo test --workspace
cargo run -p fluent-gpui-gallery
```

To fetch the reference submodules:

```powershell
git submodule update --init
```

Those checkouts are pinned in `.gitmodules`:

| Submodule | Upstream | Commit |
| --- | --- | --- |
| `vendor/fluxent` | https://github.com/Project-Xent/fluxent.git | `330985260e9c735ed247e0198edee0d9d5a704de` |
| `vendor/oxent` | https://github.com/Project-Xent/oxent.git | `48ba926ac749d5b2f8b49e89b4122c69305c81db` |

## Gallery releases

Push a new tag starting with a digit or `v` on the commit you want to release.
For example, to publish `0.1.0` from HEAD, run

```powershell
git tag 0.1.0
git push origin 0.1.0
```

GitHub Actions builds the Windows x64 gallery and publishes a GitHub Release with generated
notes and `fluent-gpui-gallery-windows-x64.zip` containing the executable and license.
Tags such as `0.1.0-rc.1` and `v0.1.0-rc.1` produce prereleases.
Moving or deleting a tag skips publication.

## Using the library

```toml
[dependencies]
fluent-gpui-components = "0.1.0"
gpui = { package = "gpui-pre", version = "=0.3.12" }
```

Call `fluent_gpui_components::init` once while building the GPUI `App`, then use the exported controls, `FluentTheme`, and `FluentText`.

## License

[0BSD](LICENSE). Copyright (C) 2026 ema.
