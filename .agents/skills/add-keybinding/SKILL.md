---
name: add-keybinding
description: Add, modify, or remove a keyboard shortcut in min across Windows, macOS, and Linux. Use when asked to change keybindings, add hotkeys, or update shortcut behavior.
---

# Add or modify a keybinding

Keep `src/keybindings.rs` as the single source of truth. Every shortcut change must stay in sync across Windows and Unix.

## Steps

1. Update `src/keybindings.rs`:
   - Add a variant to `KeyAction` if introducing a new action.
   - Add or confirm the virtual key constant in `mod vk` (Windows `VK_*` values).
   - Add, edit, or remove the entry in `BINDINGS`.
2. Handle the new `KeyAction` variant in `BrowserState::handle_action` inside `src/main.rs`.
3. Update the non-Windows JS bridge (`KEYBINDING_FALLBACK_SCRIPT`) inside `src/ui.rs`:
   - Confirm `mapVk(e)` maps the key to the same `VK_*` value.
   - Confirm the `isHandled` condition includes the new modifier + key combination so `preventDefault()` and IPC forwarding trigger on macOS (`Cmd` or `Ctrl`) and Linux (`Ctrl`).
4. Keep editing shortcuts (`Ctrl+C`, `Ctrl+V`, `Ctrl+X`, `Ctrl+A`, `Ctrl+Z`, `Ctrl+Y`) unintercepted so forms and auth inputs work normally.
5. Update the keybindings table in `README.md` (no em-dashes or en-dashes).
6. Verify:
   - Stop any running `min-browser.exe`.
   - Run `cargo build --release --locked` and confirm zero errors and zero warnings.
   - Check Windows-only vs non-Windows `#[cfg(...)]` gating so macOS and Linux CI stay green.
