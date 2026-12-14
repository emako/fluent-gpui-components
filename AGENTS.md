# Fluent GPUI Workspace Guide

This workspace hosts the pure-Rust GPUI Fluent Design (WinUI 3) component library (`fluent-gpui-components`) and its interactive showcase (`fluent-gpui-gallery`), refactored from the Project Xent vendor repositories under `vendor/` (`fluxent`, `oxent`, `cwinrt`, `xent-core`, `xent-kit`). `vendor/microsoft-ui-xaml` is the WinUI 3 source submodule. `vendor/community-toolkit-windows` is the Windows Community Toolkit Gallery source, including its nested `tooling` submodule.

## Upstream Vendor Provenance (Commit SHAs)

- **`vendor/fluxent`** (`https://github.com/Project-Xent/fluxent.git`, fork `https://github.com/emako/fluxent.git`):
  - Commit SHA: `330985260e9c735ed247e0198edee0d9d5a704de`
  - Date: `2026-11-30 16:38:55 +0800`
  - Subject: `fix: include stdlib.h where flux_host_txn.c uses malloc and free`
- **`vendor/oxent`** (`https://github.com/Project-Xent/oxent.git`, fork `https://github.com/emako/oxent.git`):
  - Commit SHA: `48ba926ac749d5b2f8b49e89b4122c69305c81db`
  - Date: `2026-11-30 16:02:28 +0800`
  - Subject: `feat: on_move for TabView and the SplitView page after the official sample`
- **`vendor/cwinrt`** (`https://github.com/Project-Xent/cwinrt.git`):
  - Commit SHA: `85a5e6135f572cd889d58bc9a4592aab7bf7021d`
  - Date: `2026-11-30 14:00:07 +0800`
  - Subject: `chore: version 0.4.1`
- **`vendor/xent-core`** (`https://github.com/Project-Xent/xent-core.git`):
  - Commit SHA: `7297b90b8528e223e2a40dc1a511193d675f8595`
  - Date: `2026-11-30 14:00:05 +0800`
  - Subject: `chore: version 0.4.1`
- **`vendor/xent-kit`** (`https://github.com/Project-Xent/xent-kit.git`):
  - Commit SHA: `bc2a38517bd3d0b6b98a84aa5c2063b1f7f6f806`
  - Date: `2026-11-30 16:02:26 +0800`
  - Subject: `feat: tab move event and payload`
- **`vendor/microsoft-ui-xaml`** (`https://github.com/microsoft/microsoft-ui-xaml.git`):
  - Commit SHA: `e07a84fb6b69dd1fb674470dcc767889a8137159`
  - Date: `2026-12-08 10:55:10 -0800`
  - Subject: `Don't fail fast when SetTitleBar gets an element that isn't in the live tree yet (#12957)`
- **`vendor/community-toolkit-windows`** (`https://github.com/CommunityToolkit/Windows.git`):
  - Commit SHA: `141e405ebd79545e9a8436c87a1069a01db355b1`
  - Date: `2026-12-08 14:00:19 -0800`
  - Subject: `Make TokenizingTextBox and RichSuggestBox items bindable under AOT (#923)`
  - Nested `tooling` (`https://github.com/CommunityToolkit/Tooling-Windows-Submodule.git`): `93c6518ea3a295d08f57c6796f89d3dfd834c23c` (`2026-12-07 11:38:03 -0800`, `Remove MSB4011 suppressions by fixing the duplicate imports (#333)`). The Gallery shell is `tooling/CommunityToolkit.App.Shared` and `tooling/ProjectHeads/AllComponents/Wasdk/CommunityToolkit.App.Wasdk.csproj`. Control samples stay in this repo under `components/`.

See `src/fluent-gpui-components/AGENTS.md` for detailed module mapping, architecture, and sync instructions.

## Fluent System Icons font

Icons do not use a machine-installed Segoe font. The GPUI text system loads the TTF files under `src/fluent-gpui-components/fonts/`, registered in `fluent_gpui_components::init`.

Pinned source: `https://github.com/microsoft/fluentui-system-icons` commit `a3de63245b4fa49c30e20d9838593a105affe774` (2026-11-22, `feat(react-icons-file-type): add DocuWorks file type icon`).

| File | Family name |
| --- | --- |
| `fonts/FluentSystemIcons-Regular.ttf` | `FluentSystemIcons-Regular` |
| `fonts/FluentSystemIcons-Filled.ttf` | `FluentSystemIcons-Filled` |

Regular is what `icon.rs` uses (`ic_fluent_*_20_regular`). Filled is loaded alongside it; the Details header sort mark uses the filled caret.

`FLUENT_ICONS` in `src/fluent-gpui-components/icon.rs` is the **complete** Regular 20px set, plus the PascalCase aliases (`flux_icon.h`, caption, caret, weather). Never shrink it back to the `flux_icon.h` subset.

When the user asks to update the fluentui-system-icons font, download **only** the Regular and Filled TTF files from the latest commit on `main` into `fonts/`. Do not `git clone` the repository. Do not download css, html, woff, or woff2, and do not commit the JSON.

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
3. Rebuild the whole `FLUENT_ICONS` table from that same `$sha` (steps below). A font update always rebuilds the table, including when old codepoints did not move, because new glyphs still have to be added.
4. Refresh `paint_sort_caret` in `src/fluent-gpui-components/controls/details_header/mod.rs` when `ic_fluent_caret_up_20_filled` changes. Its outline is inlined there; the codepoint map for that check is `fonts/FluentSystemIcons-Filled.json` from the same `$sha`, downloaded to a temp path and not committed. See `src/fluent-gpui-components/AGENTS.md`.
5. Record the new commit SHA, date, and subject in this section and in `src/fluent-gpui-components/AGENTS.md`. Update the commit SHA in the `FLUENT_ICONS` doc comment to the same value.

### Rebuilding `FLUENT_ICONS`

Follow this whenever the font SHA changes, or when the user says the icon table is incomplete. If they did not ask to move the font, keep the TTFs and download the JSON for the SHA already pinned above. Do not leave a hand-trimmed subset.

1. Download only `fonts/FluentSystemIcons-Regular.json` from that SHA to a temp file. Do not put it in the repo.

```powershell
curl.exe -L --fail --retry 3 -o "$env:TEMP\fluent-regular.json" "https://github.com/microsoft/fluentui-system-icons/raw/$sha/fonts/FluentSystemIcons-Regular.json"
```

2. Before rewriting `icon.rs`, copy every current `FLUENT_ICONS` entry whose name starts with an ASCII uppercase letter (`Accept`, `ChromeClose`, `WeatherSunny`, and the rest). These are the aliases. Keep each alias name and codepoint.
3. From the JSON, take every key matching `ic_fluent_*_20_regular`. The map key is the name with the `ic_fluent_` prefix and the `_20_regular` suffix removed (`add`, `chevron_down`). The value is that glyph's codepoint. Skip every other size (`10`, `12`, `16`, `24`, `28`, `32`, `48`) and every filled name. Filled glyphs live in the other font and must not be inserted into this table.
4. Merge aliases back in. Stems are lowercase, so they do not collide with PascalCase aliases. If a name ever appears in both, keep the JSON codepoint and say which alias lost.
5. If an alias codepoint is missing from the new Regular font, point that alias at the `*_20_regular` stem of the same icon when one exists (`ZoomOut` → `zoom_out`). Otherwise keep the old codepoint and report it.
6. Sort the merged table by Rust `str` order (byte order; for these ASCII keys that is the same as Python `sorted`). `resolve_icon_glyph` binary-searches with `binary_search_by_key`. Leave that lookup in place. The names must be strictly increasing, with no duplicates.
7. Replace the whole array in `icon.rs`. Each row is `("name", "\u{CODE}"),` with `CODE` in uppercase hex and at least four digits (`F109`, `E000`, `F0F35`). Keep the doc comment that describes the stem keys, the PascalCase aliases, and the sort. Set its commit SHA to the JSON's commit.
8. Update `icon_table_lists_every_20_regular_glyph_in_order`: the lowercase-leading key count equals the number of `*_20_regular` entries; `FLUENT_ICONS.len()` equals that count plus the preserved alias count; the first and last names match the newly sorted table.
9. Do not add a generator script or the JSON to the repo. Run `cargo fmt --all`, then `cargo test -p fluent-gpui-components --lib icon::`.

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

## Focus Visual Rules (Do Not Regress)

- **Never draw focus rects on pointer/mouse click** ("white box after clicking" bug):
  - In WinUI 3 and `vendor/fluxent` (`flux_input_setfocus(..., show_focus_rect)`), `focus_stroke_outer` is pure white (`#FFFFFF`) in Dark mode and dark ink in Light mode, and the focus visual is **keyboard-only** (`focus_visible` / `keyboard_focus`).
  - Calling `window.focus(&focus_handle, cx)` on mouse down and then gating the focus border only on `focus.is_focused(window)` causes a white/black border to appear around clicked items.
  - Every focusable collection/item control MUST track a separate `keyboard_focus: bool` flag (like `ListViewStore` and `TreeStore`): clear it to `false` on every mouse down/up, set it to `true` only on keyboard navigation, and render the focus visual only when `focus.is_focused(window) && keyboard_focus`.
- **GPUI borders stroke inward — expand focus rects outward so they never cover inner chrome (like the 3px selection pill)**:
  - In `vendor/fluxent` (`flux_rec_focus_rect`), `FLUX_FOCUS_OUTER_PAD = 2px` (`thick = 2px`) and `FLUX_FOCUS_INNER_PAD = 1px` (`thick = 1px`) stroke *outside* the item background `ib`.
  - In GPUI, `.border_2()` + inner `.border_1()` stroke *inward* (total 3px). Placing that overlay at `ib.x` covers a `3px`-wide selection pill at `ib.x` completely. Always outset the focus overlay by `3px` outside `ib` so it sits around `ib` and never obscures the pill or content.

## Fluent Selection Visual Rules (Do Not Regress)

- **Never use an accent outline / full-box accent border to indicate selection on list items or card rows**:
  - In WinUI 3 / Fluent Design, list and card rows communicate selection through a **subtle surface fill shift** (`subtle_fill_secondary` / `card_bg_default`) paired with the **animated 3px vertical `accent_default` selection pill** on the leading edge — never a full `accent_default` border ring around the row. (Full accent borders belong only to thumbnail/tile grids such as `GridView`, not vertical list rows.)
  - Card borders must stay neutral (`card_stroke_default` or none) across rest, hover, and selected states. Reserve visible outline rings exclusively for keyboard-only focus (`focus_stroke_outer` / `focus_stroke_inner` when `keyboard_focus` is true).
- **Preserve Fluent selection pill motion on custom rows**:
  - Do not hard-toggle a static vertical bar on selection changes. Drive the leading selection pill with `ListItemState::pill_progress` / `ListItemState::pill_height(...)` for height (`FluentAnimator::step_scalar`, `OutCubic`: grows from the center on selection, shortens on press) and `ListItemState::pill_opacity` for the 83ms linear fade. Deselected rows keep that height and fade out. They do not collapse the bar to zero. Snap the height back to zero only after the fade finishes, so the next selection can grow in again.

## Popup Hit-Testing Rules (Do Not Regress)

- **Every floating surface must block the controls painted under it** ("clicking a ComboBox item opens the ComboBox behind it" bug):
  - GPUI hit-testing is flat. A hitbox only hides the hitboxes beneath it when it sets `HitboxBehavior::BlockMouse` (`.occlude()`). Without it, every control under the pointer counts as hovered, so a click inside a popup also clicks, presses, or drags whatever sits behind it.
  - Call `.occlude()` on the root surface of every `deferred(anchored(...))` popup, flyout, menu, teaching tip, and dialog smoke layer. `cx.stop_propagation()` on mouse down is not a substitute: hover styles, `on_hover`, mouse up, scroll, and the title bar's window-control hit test still reach the controls behind.
  - Floating popups need `.occlude()`, not `.block_mouse_except_scroll()`. The OS caption hit test (`WindowControlArea::Drag` / `Min` / `Max` / `Close`) still sees hitboxes behind `BlockMouseExceptScroll`, so a popup over the title bar would drag the window instead of taking the click.
  - In-tree overlays that cover sibling content (an overlay `SplitView` pane, a light-dismiss scrim) need `.occlude()` or `.block_mouse_except_scroll()` too. Blocking also hides the overlay's own ancestors, so do not add it to children whose ancestors depend on `on_hover` (such as `FlipView`'s nav buttons).
- **Gate window-level mouse listeners on a hitbox**: a `window.on_mouse_event` handler must check `hitbox.is_hovered(window)`, never raw `bounds.contains(&ev.position)`, or popups and dialogs above it cannot occlude it.
