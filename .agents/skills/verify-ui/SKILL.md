---
name: verify-ui
description: Capture screenshots of the running min-browser window off-screen on Windows without stealing focus or sending global keystrokes. Use after UI, CSS, font, overlay, or theme changes to visually verify the result.
compatibility: Windows with PowerShell (pwsh) and a built target/release/min-browser.exe binary.
---

# Verify UI off-screen

Never use `SetForegroundWindow`, `SendKeys`, or `CopyFromScreen`. They interrupt the user and can type into the wrong window.

## Steps

1. Ensure `target/release/min-browser.exe` is freshly built (stop any running instance first).
2. Run the capture script:

   ```pwsh
   pwsh -NoProfile -ExecutionPolicy Bypass -File .agents/skills/verify-ui/scripts/capture.ps1 -OutPath <temp-png>
   ```

   Optional flags:
   - `-Query "rust lang"` clicks inside the visible start-page input and types into the WebView via `PostMessage` so autocomplete suggestions can be verified off-screen.
   - `-WaitMs 1200` controls the delay after typing before capturing.

3. Open the saved PNG and inspect layout, typography (`Outfit`), padding, scrollbar color, border alignment, and contrast.
4. Delete any temporary PNG when done so the repository stays clean.
