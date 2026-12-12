# Development and validation

## Prerequisites

Use the Rust toolchain in `rust-toolchain.toml` and Bun version in `package.json`. Commit both `Cargo.lock` and `bun.lock` when dependencies change. Windows native development needs MSVC Build Tools (Desktop development with C++ and a Windows SDK) and WebView2. The Tauri CLI is a local development dependency.

For native Linux development, install the distribution equivalents of `build-essential`, `pkg-config`, `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, and `patchelf`. Linux remains a development host rather than a supported release target. The current validation environment lacks these development libraries and has no sudo.

## Commands

```sh
bun install --frozen-lockfile
bun run dev                  # Vite plus native Tauri app
bun run dev:web              # UI only; open /?demo for synthetic fixtures
bun run check                # Svelte, frontend unit tests/build, Rust fmt/Clippy/tests
bun run test:ui              # Browser workflows, accessibility and mocked desktop contract
bun run build                # Native release + Windows NSIS installer on Windows
```

`cargo test --lib` and default Cargo checks need no GUI packages. The desktop binary requires `--features desktop`; release binaries also enable `custom-protocol` so assets are embedded rather than depending on Vite. `tauri.conf.json` enables it for Tauri CLI commands. Run `cargo clippy --features desktop --all-targets -- -D warnings` and `cargo test --features desktop --all-targets` on a machine with native prerequisites. Use `cargo build --features desktop,custom-protocol --release` for an executable without installer bundling.

Browser tests use `CHROMIUM_PATH` when set, otherwise Microsoft Edge on Windows or `/usr/bin/chromium` on Linux. They launch an isolated test browser and reuse/start Vite. Install a supported Chromium browser before running them. They never use your real library. Mocked IPC tests verify frontend wiring, not native IPC execution.

## UI system

The interface uses Tailwind CSS v4 (`@tailwindcss/vite` in `vite.config.ts`),
`bits-ui` headless primitives, `lucide-svelte` icons, and
`class-variance-authority` variants, mirroring the T3 Code stack. `style.css`
defines `@theme inline` tokens bound to the skin CSS variables, so utilities
like `bg-surface` or `text-muted` follow light/dark skins and custom themes.
Shared pieces live in `frontend/components/ui/` (`Button` with
`primary`/`secondary`/`ghost`/`danger`/`icon` variants) with `cn()` in
`frontend/lib/utils.ts` for class merging. Dialogs use `bits-ui` Dialog with
the same modal contract; keep the `Modal` props stable and put new generic
controls in `ui/` rather than hand-rolled CSS. The overlay sits above the
sticky topbar. The desktop window is frameless (`decorations: false` in
`tauri.conf.json`) with its own themed `Titlebar.svelte` (Tauri-only drag
region plus minimize/maximize/close through `lib/api.ts`); the browser demo
hides it.

## Screenshots and benchmarks

With the development server on port 1420, `bun run screenshots` writes fixture captures to `docs/screenshots/rewrite/`. Set `CHROMIUM_PATH` when needed.

For production measurements, first run `bun run build:web`, then `bunx vite preview --host 127.0.0.1 --port 1421 --strictPort` in another terminal, then `node scripts/performance.mjs`. `BENCHMARK_URL` overrides the default URL. Results go to `docs/performance/rewrite.json`. The script samples 100/1,000/5,000 synthetic entries three times, includes fonts/navigation in ready time, measures search with automation overhead, and reports JS heap and renderer idle task time over five seconds after a one-second settling period. These are browser measurements, not total-process memory, GPU usage, or Windows startup benchmarks. The demo caps fixture generation at 10,000 entries.

## Windows CI

`.github/workflows/windows.yml` runs core/frontend checks, native desktop Clippy/tests, and a full MSVC/NSIS build. It uploads an unsigned installer artifact with seven-day retention; it does not publish a release. Actions are pinned to verified release commits, with Dependabot checking the pins monthly. The workflow still needs its first hosted run; local GNU cross-checks do not prove MSVC packaging.

## Windows smoke test

1. Back up existing data. Start the rewrite with a schema-1 library and workspace; confirm names, favorites, hidden flags, artwork and layouts survive. Confirm corrupt/future libraries show an error without resetting files. Try a second instance.
2. Check empty state, search, all views, installed/source/favorite filters, tags, long titles, and 100%/150%/200% DPI. Resize/move/maximize/Snap across monitors. Check dialog clipping at the minimum window size.
3. Add a trusted `.exe` in a Unicode path containing spaces. Validate separate arguments and working directory, edit/save/restart, and reject duplicates. Move the executable and confirm launch fails without removing it.
4. With physical Windows store clients, check startup and focus refresh with Epic installs, a cached uninstalled Epic game, and Xbox installs on multiple drives. Check that Windows utilities do not appear as new Xbox entries. Check Most played against local Steam and Epic totals. After Xbox sign-in, check the activity count or service warning and compare a played title with the Xbox app. Check that a missing total displays Unavailable. Compare the Game Pass shelf to the regional catalogs. Switch between matching PC and console versions with Store copy. Check that a console-only title has no Windows launch action and that a subscription-only title appears in Game Pass and stays out of Xbox even after installation. Open the Epic and Xbox install dialogs, finish an install there, return to The Launcher, and confirm the matching entry changes to Play with its previous settings and play history. Repeat with Steam’s manual import and install flow. Try launching offline with a saved catalog.
5. Match a non-Steam title, fetch information, choose local/provider artwork, inspect sources/background/logo, replace explicitly, stop a queue, and simulate offline/rate limits. Check that edits during requests survive.
6. Preview/save/cancel skins and named layouts, including hidden navigation and right details. Check keyboard focus, Escape, slash/Ctrl+K, Tab, arrow rows, and controller reconnect/confirm/back. Test with a real screen reader.
7. Export/restore a backup. Try damaged and future versions, write failures, and an export destination matching the live library. Keep a separate copy: backups contain references, not game/artwork binaries. Restore stages files and attempts rollback on IO failure; it is not a power-loss-proof multi-file transaction.
8. Install/uninstall the unsigned NSIS build on a clean Windows machine. Verify WebView2 handling, app-data preservation, startup and recovery messages, and executable dispatch. Installer signing/updating and distribution license remain release work.

## Commit identity

Always commit as `0libote <79215282+0libote@users.noreply.github.com>`. Check both Git config fields before the first commit in a fresh environment and stop if either differs. Never commit as T3 Code or `t3@t3code.local`.

### Library regression checks on Windows

- Import Game Pass with a specific market, refresh and reopen. Check that each product appears once on the Game Pass shelf, plan filters match the details panel and Windows region can be restored.

- Resize, maximize and reopen the launcher. Restore the normal window on a smaller display. Check a sorted collection scrolled beyond the first 80 cards.
- Check a shared title on two stores. Switch copies and confirm that Play or Install goes to the chosen store. Finish an installation, refresh and verify the counts.
- Add two physical copies of one title. Rename one, export and restore, then verify their individual formats and the absence of a launch action.
- Fill missing covers with a mix of manually selected, hidden and unmatched entries. Confirm cleanup preserves referenced images, including hidden games and logos. Use a disposable library for cleanup tests.

### Library layout checks

- At 760 by 560, check sidebar scrolling, cover size in Grid and Shelf, and keyboard selection under the sticky header. List view omits the cover slider.
- Set navigation to Right and game details to Side panel. Check filters, long titles and the close button on a game without background art. In dialog mode, check the store selector and scroll down to verify the close button stays accessible.
- Preview Light and cancel, then save Light and reopen. Check that controls, scrollbars and dialogs match the saved theme.
- Press Ctrl+K or / to select the search text. Down focuses the first result, Enter opens its details and Escape clears the query. Check that clearing with the mouse keeps focus in search.
- Expand Launch options at minimum height. Save and Cancel should stay visible and validation messages should appear in view. In Preferences, check Left, Right, Home and End on the section tabs.

### Unified library regression checks

- Feature a different recently played game, check Details and collapse the section. Reopen and verify that it stays collapsed. Search and List view should leave the library grid or list unobstructed.
- Save a collection with two platforms and a tag, then edit the tag on one game. Check that membership updates. Rename and remove the collection and verify that both games remain.
- Open the card menu with right-click and Shift+F10. Prefer a non-installed copy, select a different game and reopen the first. Verify that Installed still limits choices to installed copies.
- In a disposable Windows library, open Refresh game libraries and test each source and Refresh all. Check per-store counts and errors with one source unavailable. Steam should use local auto-detection without requiring an account key.

### Windows installed store and session checks

- Run `cargo test --lib installed_stores -- --include-ignored --nocapture` for read-only local registry discovery. The ignored test prints counts or unavailable-client messages without importing anything.
- In a disposable library, import registered EA, Battle.net, GOG and Ubisoft Connect games twice. Verify persisted favorites and progress, store grouping, and a missing installation after refresh. Compare GOG dispatch to the registered executable and Ubisoft dispatch to the client.
- Launch a trusted direct executable and keep the launcher open. On exit check for one timed history row and updated playtime. Launch a store shortcut and check that the untimed row becomes a single detected session when the game starts within two minutes. Start a game outside the launcher, check the minute checkpoint and exit total, then disable external tracking in Preferences and verify a new external start adds no time. Install requests must leave history unchanged.
- Log minutes on a physical copy, save a Playing filter, then mark the game Completed. Verify the collection updates and the history survives restart and backup restore.
