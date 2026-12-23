# min

A keyboard-driven browser in Rust. No toolbar, no buttons, no tab strip.

![min demo](assets/demo.gif)

`min` wraps the system WebView (`wry` + `tao`) in a frameless window so sites get the whole viewport. You open pages, switch hidden tabs, and search Google from shortcuts and one compact command palette.

## What you get

- Every site renders edge to edge with no browser chrome or DevTools.
- The start page shows just the logo and search field. Type to search or press Down to show up to four distinct recent entries. For visible HTTPS sites, min loads icons directly from the site without a referrer.
- Tabs stay hidden inside one window. A spare tab stays warmed in the background so `Ctrl+N` appears right away, and at most one empty home tab stays open at a time.
- Google is the default search engine, with live autocomplete via `WinHTTP` on Windows and `curl` on macOS and Linux.
- Cookies, `localStorage`, `IndexedDB`, and sessions persist across restarts in one shared profile. OAuth popups open with the same session.
- Built-in ad blocking on Windows filters subresource requests against the AdGuard DNS filter (cached locally and refreshed daily via `WinHTTP`, with a small built-in fallback list). Top-level navigations, localhost, and common auth/CAPTCHA domains are never blocked.
- `Ctrl+L` / `Ctrl+K` opens a blurred command palette with open tabs, recent searches, and Google suggestions.
- Drag the window from the top 24px of any page (or empty space on the home screen). Double-click there to maximize or restore.
- The start page and app share the white [orca icon](assets/min-orca.ico). The logo and variable `Outfit` font are embedded for offline rendering. The stripped Windows release binary is about 1.4 MiB.
- On Windows, it also enables WebView2 DirectComposition (D3D11) GPU flags, matches the DWM window border and dark/light tone to each site's theme color, and intercepts keys through `AcceleratorKeyPressed`.

## Keybindings

On macOS, `Cmd` works in place of `Ctrl`.

| Shortcut | Action |
| --- | --- |
| `Ctrl+N` / `Ctrl+T` | Open a new hidden tab (or jump to the existing empty home tab) |
| `Ctrl+W` | Close the current tab (exits on the last tab) |
| `Ctrl+Shift+W` | Close the window |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+1..9` | Jump to a tab by index |
| `Ctrl+L` / `Ctrl+K` | Toggle the command palette |
| `Up` / `Down` / `Enter` | Navigate and select results. Down opens the list on the start page |
| `Ctrl+R` / `F5` | Reload |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `F11` | Toggle fullscreen |
| `Esc` | Dismiss start page results or close the command palette |

Windows intercepts shortcuts through WebView2's `AcceleratorKeyPressed` hook, so they work inside cross-origin iframes too. macOS and Linux forward shortcuts from a capture-phase `keydown` listener to the same Rust resolver.

### Adding a shortcut

Everything lives in [`src/keybindings.rs`](src/keybindings.rs):

1. Add a variant to `KeyAction` if you need a new action.
2. Add an entry to `BINDINGS`.
3. Handle the variant in `BrowserState::handle_action` inside [`src/main.rs`](src/main.rs).

## Install & build

Prebuilt binaries for Windows (`x86_64`), macOS (`arm64` / `x86_64`), and Linux (`x86_64`) are on [Releases](https://github.com/uchkunr/min/releases).

Windows 11 already includes WebView2 Runtime, so run `min-<version>-windows-x86_64.exe` directly. On macOS and Linux, extract the archive and run `./min-browser` (Linux needs WebKitGTK 4.1 runtime libraries).

To build from source (on Linux, install `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, and `libsoup-3.0-dev` first):

```sh
cargo build --release

# Windows
.\target\release\min-browser.exe

# macOS / Linux
./target/release/min-browser
```

## Local data

Cookies, site storage, and recent searches live in the OS local data directory:

- Windows: `%LOCALAPPDATA%\min-browser\`
- macOS: `~/Library/Application Support/min-browser/`
- Linux: `~/.local/share/min-browser/`

Inside that folder:

```text
profile/       # shared WebView user data (cookies, auth sessions)
recent.json    # recent URLs and searches
adblock.txt    # cached AdGuard DNS filter list (Windows, refreshed every 24h)
```

## Layout

```text
src/
  main.rs         # window, tab manager, spare tab pool, event loop
  adblock.rs      # AdGuard DNS filter loader and domain matcher
  json_viewer.rs  # dark zero-button JSON viewer
  progress.rs     # native 2px top loading progress line
  keybindings.rs  # shortcut table
  navigation.rs   # URL detection and Google Search fallback
  history.rs      # persistent recent items
  suggest.rs      # Google autocomplete (WinHTTP / curl)
  platform.rs     # Windows DWM border sync, WebView2 settings, keyboard hook
  ui.rs           # home screen, command palette, drag, theme-color, key bridge
assets/
  Outfit.woff2    # variable Outfit font
  outfit.b64      # base64 font embedded at compile time
  demo.gif        # demo recording
```

## License

[MIT](LICENSE)
