# fluent-gpui-components — Agent & Maintainer Guide

## Overview

`fluent-gpui-components` is a **pure-Rust Fluent Design (WinUI 3) component library for GPUI**, accompanied by the interactive showcase application in `../fluent-gpui-gallery`.

## Upstream Vendor Provenance (Commit SHAs)

`vendor/microsoft-ui-xaml` pins the WinUI 3 source for checking control behavior. `vendor/community-toolkit-windows` pins the Windows Community Toolkit Gallery (`https://github.com/CommunityToolkit/Windows.git`, `141e405ebd79545e9a8436c87a1069a01db355b1`, nested `tooling` at `93c6518ea3a295d08f57c6796f89d3dfd834c23c`). It is a reference checkout, not a port source.

| Vendor Repo | Upstream / Fork URL | Commit SHA | Commit Date | Commit Subject |
| --- | --- | --- | --- | --- |
| `vendor/microsoft-ui-xaml` | `https://github.com/microsoft/microsoft-ui-xaml.git` | `e07a84fb6b69dd1fb674470dcc767889a8137159` | `2026-12-08 10:55:10 -0800` | `Don't fail fast when SetTitleBar gets an element that isn't in the live tree yet (#12957)` |

## Workspace Layout

```text
Cargo.toml                      # Workspace root (excludes vendor/)
AGENTS.md                       # Workspace provenance & build guide
vendor/                         # git submodules (microsoft-ui-xaml, community-toolkit-windows)
src/
├── fluent-gpui-components/     # Pure-Rust Fluent Design GPUI library
│   ├── AGENTS.md               # This file
│   ├── Cargo.toml
│   ├── lib.rs
│   ├── theme.rs                # FluentTheme, Light/Dark palettes, Backdrop, metrics
│   ├── icon.rs                 # Fluent System Icons table & FontIcon
│   ├── fonts/                  # FluentSystemIcons Regular + Filled TTF (see below)
│   ├── typography.rs           # WinUI 3 Type Ramp & FluentText
│   ├── motion.rs               # Cubic-bezier solver, durations, tweens
│   └── controls/               # one directory per control (`<name>/mod.rs`)
│       ├── mod.rs
│       ├── datetime.rs         # CalendarDate, ClockTime, shared paint
│       ├── interaction.rs      # hover/press, focus ring, text measure, chevron
│       ├── picker_flyout.rs    # shared DatePicker / TimePicker flyout
│       ├── primitives.rs       # popup geometry and control chrome
│       ├── text_input/         # TextInputState
│       ├── image/              # FluentImage and its image store
│       ├── button/             # Button, IconButton
│       ├── toggle_button/
│       ├── repeat_button/
│       ├── hyperlink_button/
│       ├── dropdown_button/
│       ├── split_button/       # SplitButton, ToggleSplitButton
│       ├── checkbox/
│       ├── radio_button/
│       ├── radio_buttons/
│       ├── toggle_switch/
│       ├── slider/
│       ├── combo_box/
│       ├── rating_control/
│       ├── color_picker/
│       ├── text_box/           # TextBox, PasswordBox
│       ├── number_box/
│       ├── auto_suggest_box/
│       ├── info_badge/
│       ├── info_bar/
│       ├── progress_bar/
│       ├── progress_ring/
│       ├── tooltip/
│       ├── card/
│       ├── divider/
│       ├── expander/
│       ├── split_view/
│       ├── pager/
│       ├── scroll_bar/
│       ├── scroll_viewer/
│       ├── breadcrumb_bar/
│       ├── navigation_view/
│       ├── selector_bar/
│       ├── tab_view/
│       ├── menu_flyout/
│       ├── menu_bar/
│       ├── command_bar/
│       ├── content_dialog/
│       ├── teaching_tip/
│       ├── list_view/
│       ├── list_box/
│       ├── grid_view/
│       ├── flip_view/
│       ├── pips_pager/
│       ├── refresh_container/
│       ├── tree_view/
│       ├── details_header/
│       ├── calendar_view/
│       ├── date_picker/
│       ├── time_picker/
│       ├── looping_selector/
│       ├── person_picture/
│       ├── motion_surface/
│       ├── title_bar/
│       ├── drag_drop/
│       └── theme_ripple/
└── fluent-gpui-gallery/        # Interactive 49-page WinUI 3 Gallery binary
    ├── Cargo.toml
    ├── main.rs
    ├── gallery_pages.rs
    ├── state.rs
    └── pages/
```

## Build, Test & Run

Run from the repository root:

```powershell
cargo check --workspace
cargo test --workspace
cargo run -p fluent-gpui-gallery
cargo fmt --all
```

## Fluent System Icons font

Do not depend on a machine-installed Segoe Fluent Icons font. `fluent_gpui_components::init` loads the TTF files in `fonts/` with `text_system().add_fonts`.

Pinned source: `https://github.com/microsoft/fluentui-system-icons` commit `a3de63245b4fa49c30e20d9838593a105affe774` (2026-11-22, `feat(react-icons-file-type): add DocuWorks file type icon`).

| File | Family name | Role |
| --- | --- | --- |
| `fonts/FluentSystemIcons-Regular.ttf` | `FluentSystemIcons-Regular` | `ICON_FONT_FAMILY` and `icon.rs` (`ic_fluent_*_20_regular`) |
| `fonts/FluentSystemIcons-Filled.ttf` | `FluentSystemIcons-Filled` | Solid glyphs, including the Details header sort mark |

`controls/details_header/mod.rs` inlines the `ic_fluent_caret_up_20_filled` outline (U+E2BD) so the sort mark can rotate. Refresh those points in `paint_sort_caret` when the Filled caret glyph changes.

When the user asks to update the fluentui-system-icons font, or says `FLUENT_ICONS` is incomplete, follow the workspace root `AGENTS.md` section **Fluent System Icons font** and its subsection **Rebuilding `FLUENT_ICONS`**. That procedure replaces the whole table with every `ic_fluent_*_20_regular` glyph from `FluentSystemIcons-Regular.json` at the pinned commit, then puts the PascalCase aliases back. Download only the Regular and Filled TTF files into `fonts/`. Download the JSON to a temp file and do not commit it. Do not `git clone` the repository, and do not download css, html, woff, or woff2.

```powershell
$sha = (Invoke-RestMethod "https://api.github.com/repos/microsoft/fluentui-system-icons/commits/main").sha
$dest = "src/fluent-gpui-components/fonts"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
foreach ($name in @("FluentSystemIcons-Regular.ttf", "FluentSystemIcons-Filled.ttf")) {
    curl.exe -L --fail --retry 3 -o "$dest/$name" "https://github.com/microsoft/fluentui-system-icons/raw/$sha/fonts/$name"
}
```

Then:

1. Confirm each download is a real TTF (a few megabytes, not an HTML error page).
2. Pass both files to `text_system().add_fonts` in `init`. Keep the family names `FluentSystemIcons-Regular` and `FluentSystemIcons-Filled`.
3. Rebuild all of `FLUENT_ICONS` from `FluentSystemIcons-Regular.json` at that same `$sha`, using **Rebuilding `FLUENT_ICONS`** in the workspace root `AGENTS.md`. Do this even when existing codepoints did not move. Download `FluentSystemIcons-Filled.json` from that `$sha` only to refresh `paint_sort_caret` when the filled caret glyph changes.
4. Record the new commit SHA, date, and subject here and in the workspace root `AGENTS.md`, and in the `FLUENT_ICONS` doc comment.

## Focus Visual Rules (Do Not Regress)

- **Keyboard-only focus visual**: Never render `focus_stroke_outer` / `focus_stroke_inner` solely from `focus.is_focused(window)`. Pointer clicks call `window.focus(...)` so keyboard shortcuts work, which otherwise draws a white focus box in Dark mode after every click. Gate focus visuals on `focus.is_focused(window) && keyboard_focus`, resetting `keyboard_focus = false` on mouse down/up and setting `keyboard_focus = true` only on keyboard navigation.
- **Outset focus rects outside `ib`**: GPUI borders stroke inward. A 2px outer + 1px inner border placed at `ib.x` is 3px wide and completely hides a 3px selection pill at `ib.x`. Always expand the focus overlay outward around `ib` (`ib.x - 3.0`) so it never covers selection pills.

## Fluent Selection Visual Rules (Do Not Regress)

- **No full-box accent selection border on list/card rows**: In WinUI 3 / Fluent Design, vertical list items and custom card rows indicate selection via subtle surface fill + the animated 3px leading `accent_default` selection pill, never an `accent_default` border around the entire row. Keep card strokes neutral (`card_stroke_default` or none) in selected state.
- **Keep Fluent selection pill motion**: Animate the leading pill with `ListItemState::pill_progress` / `ListItemState::pill_height(...)` (`FluentAnimator::step_scalar`, `OutCubic` grow from center and press shorten) and `ListItemState::pill_opacity` (83ms linear fade). Deselected rows keep their height and fade out. Do not collapse the bar to zero. Snap the height to zero only after the fade finishes so the next selection grows in again.

## Popup Hit-Testing Rules (Do Not Regress)

- **Occlude every floating surface**: GPUI hit-testing is flat, and a hitbox hides the ones beneath it only with `HitboxBehavior::BlockMouse` (`.occlude()`). Call `.occlude()` on the root surface of every `deferred(anchored(...))` popup, flyout, menu, teaching tip, and dialog smoke layer, or a click inside it also lands on the control behind it. `cx.stop_propagation()` on mouse down still leaves hover, mouse up, scroll, and the title bar's window-control hit test going through.
- **Use `.occlude()` for floating popups, not `.block_mouse_except_scroll()`**: the OS caption hit test (`WindowControlArea`) still sees hitboxes behind `BlockMouseExceptScroll`, so a popup over the title bar would drag the window.
- **Block in-tree overlays over sibling content** (overlay `SplitView` pane, light-dismiss scrim) with `.occlude()` or `.block_mouse_except_scroll()`. Blocking also hides the overlay's ancestors, so skip it where an ancestor depends on `on_hover` (such as `FlipView`'s nav buttons).
- **Gate window-level mouse listeners on a hitbox**: check `hitbox.is_hovered(window)` in `window.on_mouse_event` handlers, never raw `bounds.contains(&ev.position)`.
