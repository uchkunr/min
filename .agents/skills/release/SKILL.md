---
name: release
description: Prepare, tag, and verify a cross-platform GitHub Release (Windows, macOS arm64/x86_64, Linux x86_64) for min. Use when asked to cut a new version or ship a release.
compatibility: Requires git, gh CLI authenticated with repo scope, and Cargo.
---

# Release workflow

## Steps

1. Confirm working tree is clean (`git status`) and you are on `main`.
2. Bump `version` in `Cargo.toml` to match the target semver `X.Y.Z`.
3. Update `Cargo.lock` and verify a clean Windows release build (stop any running `min-browser.exe` first):

   ```sh
   cargo build --release
   ```

4. Audit platform guards before pushing:
   - Windows-only methods (`with_additional_browser_args`, `with_environment`, `AcceleratorKeyPressed`, DWM/GDI/WinHTTP) must be behind `#[cfg(windows)]`.
   - Confirm `.github/workflows/release.yml` matches the Linux packages required by `wry` (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev`, `libx11-dev`, `pkg-config`).
5. Commit with a lowercase conventional message, tag, and push:

   ```sh
   git add Cargo.toml Cargo.lock
   git commit -m "chore: release vX.Y.Z"
   git tag vX.Y.Z
   git push origin main --tags
   ```

6. Verify CI and release assets:
   - Run `gh run list --limit 3` and confirm the tag push triggered `Release`. (If a simultaneous `main` + tag push ever misses the tag trigger, run `gh workflow run Release --ref vX.Y.Z`.)
   - Wait for all 4 build targets (`windows-x86_64`, `macos-arm64`, `macos-x86_64`, `linux-x86_64`) and the `release` job to pass.
   - Run `gh release view vX.Y.Z` and confirm all 4 binaries plus `SHA256SUMS.txt` are attached.
