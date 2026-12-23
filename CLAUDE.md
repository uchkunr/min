# CLAUDE.md

@AGENTS.md

## Working notes

- Run `cargo build --release --locked` to verify changes on Windows (stop any running `min-browser.exe` first).
- Before editing shortcuts, UI capture scripts, or release configuration, read the matching skill under `.agents/skills/`.
- Keep edits minimal and avoid adding new crates when native OS APIs (`windows` WinHTTP/DWM/GDI on Windows, `curl` on Unix) cover the job.
- Do not touch `%LOCALAPPDATA%\min-browser\profile\` unless explicitly asked; it holds real user auth sessions.
