# min

A keyboard-driven browser written in Rust with no toolbar, no buttons, and no visible tab strip.

![min start screen](assets/screenshot.png)

`min` wraps the system WebView (`wry` + `tao`, using WebView2 on Windows) in a frameless GPU-composited window. Every site gets the full viewport. Navigation, search, and hidden tab switching happen through keybindings and a single compact command palette.

## What it does

- Zero chrome: no buttons, address bar, tab bar, status bar, or DevTools
- Full GPU compositing through WebView2 DirectComposition (D3D11)
- Hidden tabs inside a single window, with a pre-warmed spare tab so `Ctrl+N` opens instantly (at most one empty home tab stays open at a time)
- Google as the default search engine with live autocomplete fetched via WinHTTP
- Persistent auth profile (cookies, localStorage, IndexedDB, sessions) and native OAuth popup support sharing the same session
- Smooth blurred command palette overlay (`Ctrl+L` / `Ctrl+K`) with open tabs, recent searches, and Google suggestions
- Frameless window dragging from the top 24px of any page (or empty space on the home screen), double-click to maximize/restore
- Dynamic Windows 11 DWM border and dark/light tone matched to each site's theme color
- Embedded variable `Outfit` font for offline UI rendering
- Release binary size is ~1.27 MB

## Keybindings

| Shortcut | Action |
| --- | --- |
| `Ctrl+N` / `Ctrl+T` | Open a new hidden tab (or jump to the existing empty home tab) |
| `Ctrl+W` | Close the current tab (exits when closing the last tab) |
| `Ctrl+Shift+W` | Close the window immediately |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+1` – `Ctrl+9` | Switch directly to tab by index |
| `Ctrl+L` / `Ctrl+K` | Toggle the command palette |
| `Ctrl+R` / `F5` | Reload |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `F11` | Toggle fullscreen |
| `Esc` | Close the command palette |

### Adding keybindings

All shortcuts live in [`src/keybindings.rs`](src/keybindings.rs):

1. Add a variant to `KeyAction` (if adding a new action).
2. Add an entry to `BINDINGS`.
3. Handle the variant in `BrowserState::handle_action` inside [`src/main.rs`](src/main.rs).

Shortcuts are intercepted via WebView2's `AcceleratorKeyPressed` hook, so they work even when a page or cross-origin iframe has focus.

## Build

Requires Rust. Prebuilt binaries for Windows, macOS (`arm64` / `x86_64`), and Linux (`x86_64`) are published on [Releases](https://github.com/uchkunr/min/releases).

On Windows 11, WebView2 Runtime is preinstalled. On Linux, install `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, and `libsoup-3.0-dev`.

```powershell
cargo build --release
.\target\release\min-browser.exe
```

## Local data

Session cookies, site storage, and recent searches are stored under:

```text
%LOCALAPPDATA%\min-browser\
  profile\       # Shared WebView2 user data (cookies, auth sessions)
  recent.json    # Recent URLs and searches
```

## Project layout

```text
src/
  main.rs         # Window, tab manager, pre-warmed spare tab, event loop
  keybindings.rs  # Editable shortcut table
  navigation.rs   # URL detection and Google Search fallback
  history.rs      # Persistent recent items
  suggest.rs      # Native WinHTTP Google autocomplete client
  platform.rs     # DWM border sync, WebView2 settings, keyboard hook
  ui.rs           # Home screen, command palette, drag & theme-color script
assets/
  Outfit.woff2    # Variable Outfit font
  outfit.b64      # Base64-encoded font embedded at compile time
  screenshot.png  # README screenshot
```

## License

[MIT](LICENSE)
