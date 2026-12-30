# fluent-gpui-components

Pure-Rust [Fluent Design](https://learn.microsoft.com/windows/apps/design/) (WinUI 3) components for [GPUI](https://gpui.rs), plus an interactive gallery.

The library implements the controls in Rust using the reference trees in [`vendor/fluxent`](https://github.com/Project-Xent/fluxent) and [`vendor/oxent`](https://github.com/Project-Xent/oxent). Widgets, color tokens, metrics, the bundled Fluent System Icons table, and the WinUI 3 motion timings live in Rust and render through GPUI (`gpui-pre` 0.3.12).

## Crates

| Path | Package | Role |
| --- | --- | --- |
| `src/fluent-gpui-components` | `fluent-gpui-components` | Component library |
| `src/fluent-gpui-gallery` | `fluent-gpui-gallery` | Gallery application |

`fluent-gpui-components` covers the WinUI 3 control families used by the gallery: buttons and toggles, text input, status and progress, layout, navigation, menus and dialogs, collections, date and time, media, and a window title bar. Theme (light, dark, and backdrop), the type ramp, and per-frame motion live beside the controls.

## Build

The Windows build was verified with Rust 1.96.0 and edition 2024. The gallery uses Segoe UI for text and registers the bundled Fluent System Icons fonts at startup.

`vendor/` is not a Cargo dependency. Clone it only if you want the upstream trees locally.

```powershell
cargo check --workspace
cargo test --workspace
cargo run -p fluent-gpui-gallery
```

Fetch the reference submodules with

```powershell
git submodule update --init
```

The workspace pins the following reference revisions.

| Submodule | Upstream | Commit |
| --- | --- | --- |
| `vendor/fluxent` | https://github.com/Project-Xent/fluxent.git | `330985260e9c735ed247e0198edee0d9d5a704de` |
| `vendor/oxent` | https://github.com/Project-Xent/oxent.git | `48ba926ac749d5b2f8b49e89b4122c69305c81db` |
| `vendor/microsoft-ui-xaml` | https://github.com/microsoft/microsoft-ui-xaml.git | `e07a84fb6b69dd1fb674470dcc767889a8137159` |

## Gallery visual tests

The [additional WinUI and Toolkit captures](tools/toolkit-parity/README.md) include paired native and GPUI frames and Gallery input replays in both themes. Compare the RangeSelector thumb storyboard in [light](tools/toolkit-parity/RangeMotion-Light.webp) or [dark](tools/toolkit-parity/RangeMotion-Dark.webp). Run `tools/toolkit-parity/extra.ps1` on Windows to rebuild the WebPs and validation manifest.

The [gallery visual test](src/fluent-gpui-gallery/visual_tests.rs) captures both themes and checks interactions. It requires an interactive Windows session with DirectX, so the default test run skips it. Run it explicitly with

```powershell
cargo test -p fluent-gpui-gallery visual_tests::render_gallery_evidence -- --ignored --exact
```

Captures go to `target/acceptance/` by default. Set `FLUENT_ACCEPTANCE_DIR` to choose another directory. To include the optional Windows media or WebView2 checks, set `FLUENT_TEST_MEDIA` or `FLUENT_TEST_WEBVIEW2` to `1` before running the test.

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
