# AGENTS.md

Minimal, keyboard-driven desktop browser built with Rust, `tao` 0.38, and `wry` 0.58.

## Commands

```sh
cargo check
cargo build --release --locked
```

On Windows, stop any running `min-browser.exe` before building release (the linker cannot overwrite a locked binary).

## Non-obvious invariants

- Keep Windows-only dependencies and APIs behind `#[cfg(windows)]`. This includes `webview2-com`, `windows`, `with_additional_browser_args`, `with_environment`, DWM attributes, and `AcceleratorKeyPressed`.
- Match `windows` (`0.62`) and `webview2-com` (`0.39`) versions to the versions used by `wry` `0.58.2` so COM types match without duplicate crates.
- All tabs and OAuth popups share one `WebContext` (and on Windows, one cached `ICoreWebView2Environment` via `with_environment`). Never recreate the environment per tab; it stalls `Ctrl+N` for seconds.
- Keep `spare_tab` created with `.with_visible(false).with_focused(false)` so background warming never steals focus.
- Enforce at most one empty home/start tab (`is_start_page == true`) at a time in `create_tab`.
- When switching or creating tabs, show the new tab before hiding the old one, and keep the Win32 window background brush dark (`#0b0b0d`) to prevent white flashes.
- Use `PhysicalPosition::new(0, 0)` with `PhysicalSize` for `content_bounds()` to avoid DPI rounding gaps on the right edge.
- Raise the overlay child HWND to top (`HWND_TOP`) whenever opening the command bar; tabs created after startup otherwise sit above it.
- Keep `NewWindowResponse::Allow` for OAuth/SSO popups so `window.opener` and session cookies remain intact.
- Keep `color-scheme: dark` and transparent `::-webkit-scrollbar-track` in `ui.rs` so Chromium never draws a white scrollbar on the palette list.
- Never use `SendKeys`, `SetForegroundWindow`, or `CopyFromScreen` to verify UI changes. Use the off-screen `verify-ui` skill instead.

## Conventions

- Commits use lowercase English Conventional Commits (`feat: ...`, `fix: ...`, `docs: ...`).
- Keep `README.md` plain and free of em-dashes (`—`) or en-dashes (`–`).
- Edit keybindings through `src/keybindings.rs` as the single source of truth.
- On Linux CI (`ubuntu-24.04`), `wry` `0.58.2` requires `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev`, `libx11-dev`, and `pkg-config`.

## Skills

Repo-local procedures live in `.agents/skills/`:

- `add-keybinding` - add or change a keyboard shortcut across Windows, macOS, and Linux
- `verify-ui` - capture and inspect `min-browser.exe` off-screen without stealing focus
- `release` - tag and ship a 4-target GitHub Release
