# The Launcher

A personal game shelf with a Svelte 5 / TypeScript interface and a Tauri 2 / Rust desktop core. Browse your PC collection, bring Steam, Epic, Xbox, GOG, Ubisoft Connect, EA and Battle.net games together, and launch games from one place. Inspired by Playnite’s unified library and the tactile appeal of physical game shelves; this is an independent implementation.

**Status: desktop rewrite implemented; Windows runtime and installer validation remain.** The previous Rune renderer has been replaced. Existing schema-1 library data and its location are retained. This is not yet a signed, release-ready distribution.

## Using the unified library

- **Continue playing** on All games shows up to four installed, playable games with recorded launch dates. Cycle cases with the arrows or controller shoulder buttons, then choose Play or Details. If there is no history, the dashboard shows the first games in your library. Click the section heading to collapse it. List view keeps this area hidden.
- **Filters** combines multiple platforms with genre, tag, favorite status, availability and recorded play history. Search also matches developers, publishers and series. Select a tag such as Co-op, choose Installed, name the collection and click **Save collection**. Matching games appear automatically. Open Filters again to update, rename or remove the collection without deleting any games.
- **Right-click** a card or focus it and press **Shift+F10** to play, install, manage artwork, edit metadata or choose a store copy. In Details, select **Prefer this copy on this device** to change the default for that title. An explicit selection takes priority. Only copies matching the active filters participate.
- On Windows, the refresh icon next to **Import games** opens **Refresh game libraries**. Refresh one source or all six. Steam scans auto-detected local folders, Epic and Xbox check local installs and caches, and Game Pass refreshes the current market. Use Import games for custom paths and Steam account imports. Use the Xbox shelf to sign in and sync purchases.

Saved collections, preferred copies and the collapsed state are device-specific browsing preferences. They stay out of library backups. The demo keeps them in the current tab.

## Windows storefronts and activity

Choose **Import games** and select **EA**, **Battle.net**, **GOG** or **Ubisoft Connect**. **Refresh all** includes all four. These integrations cover registered Windows installations only. EA and GOG run the registered game executable directly, so titles requiring extra client arguments may need to be opened in their store. Ubisoft Connect and Battle.net dispatch through the client. Battle.net looks for Blizzard uninstall registrations with a supported product code (including WoW, Overwatch, Hearthstone, Diablo III and Diablo IV). Reinstall missing games through the store and refresh to make them playable again. Existing titles, artwork, tracking and favorites stay attached to each store ID.

Open **Game details → Activity** to set Backlog, Playing, Paused, Completed or Dropped. Use **Filters → Game progress** to save a collection for any of these states. Use **Log minutes** for a session ending now, including play on a console or a physical copy. Progress changes alone do not add time.

- Direct PC, EA and GOG launches measure the lifetime of the process started by The Launcher. Keep The Launcher open until the game exits. A bootstrapper that exits early only contributes its own runtime.
- Windows external tracking is on by default. Leave The Launcher open and **refresh existing libraries once** to populate game folders. Change **Preferences → Metadata → Track games started outside The Launcher** to disable detection. Every five seconds the launcher matches local process paths against registered executables or game folders. It saves only matching activity, with checkpoints every minute and a final update on exit. Closing the launcher can lose the last partial minute. Detection starts when first observed and can miss very short, protected or ambiguous processes. Folder matching may include other tools in the same directory.
- Store shortcuts count launch requests. If a matching game appears within two minutes, its detected session replaces the request. Install requests and catalog pages do not count. Steam refreshes available local activity when you return to the Windows launcher.
- Session history shows the latest 30 entries per copy. Launch counts and logged time are cumulative. Playtime and Most played use the larger of the imported store total and local total, avoiding duplicate credit for overlapping sessions. The app cannot determine exact overlap.
- Library backups include progress and activity. Older builds may not read libraries containing the new store targets.

## What you can do

- Browse boxed games in grid and shelf views or use the compact list. The dashboard and details show a disc alongside digital games and disc releases, or a cartridge for physical cartridges. Physical copies remain catalog-only.
- Browse grid, list, and shelf views; search titles, genres, and tags; filter favorites, recently played, installed games, and stores.
- Resume the last collection, sort, Installed filter, selection, scroll position and desktop window size. Unsaved searches and open dialogs reset on startup.
- Browse matching Steam, Epic, Xbox, GOG, Ubisoft Connect, EA and Battle.net copies on one card. Choose **Store copy** in game details to switch between them, or turn on **Separate copies**. Refreshes summarize additions and installation changes.
- Catalogue physical and retro games with a platform and media format. Browse **Physical** or search for a system or format. These records need no executable.
- Add and edit executable entries, arguments, working directories, tags, and series. Favorite, hide, restore, or remove entries without deleting game files.
- On Windows, The Launcher reads installed games and cached ownership from the Epic and Xbox apps, including games you have never installed. Sync Xbox purchases through Microsoft sign-in, or browse the local Epic library and regional PC and console Game Pass catalogs. Console-only games are browse-only. Uninstalled PC games open the store’s install flow, and refreshes preserve custom titles, favorites, and covers.
- Import installed Steam games, with an optional session-only API key for your Steam account library.
- Launch through the executable or the correct store client. Known uninstalled Steam entries request installation, without recording a played timestamp.
- Use Epic and Xbox store details and covers, automatically match unique Steam titles, and fill missing covers in bulk. Preview ranked SteamGridDB artwork, choose local PNG/JPEG covers or show the store logo. Clean unused downloaded images in **Preferences → Library & backups**.
- Change named layouts, colors, cover sizes, navigation/details placement, and default view in **Preferences**. Changes preview live; Cancel restores the previous appearance.
- Export and restore a validated backup of library entries, workspace, and metadata preferences. Game files and artwork files are not included.
- Browse with keyboard controls, a controller, or the mouse. The responsive browser layout prepares the interface for a later mobile catalogue; it is not a server implementation.

Real libraries start empty. The explicit browser demo shows a catalogue of real store games with hotlinked artwork; demo edits stay in that tab. The app uses system fonts; no remote font service or art is required to browse offline.

## Earlier browser demo screenshots

![Library grid with continue-playing rail](docs/screenshots/rewrite/library-grid.png)
![Game page with banner hero and information rail](docs/screenshots/rewrite/game-details.png)
![Shelf view](docs/screenshots/rewrite/library-shelf.png)

Captured from the explicit browser demo (`bun run dev:web`, then open `http://localhost:1420/?demo`). All captures live in `docs/screenshots/rewrite/`.

## Develop

Install Rust (the version is pinned in `rust-toolchain.toml`) and Bun (pinned in `package.json`). On Windows, install Visual Studio Build Tools with Desktop development with C++ and a Windows SDK. Tauri requires WebView2 on Windows; the NSIS installer uses Tauri’s default WebView2 installation handling.

```sh
bun install --frozen-lockfile
bun run dev
bun run check
bun run build
```

`bun run dev` starts Vite and the native Tauri app. `bun run build` produces a release executable and an unsigned Windows NSIS installer under `target/release/`. Bun/Node and a development server are not shipped with the installed app. Native Windows controls provide window dragging, minimizing, maximizing, and closing.

For frontend development without native prerequisites:

```sh
bun run dev:web
```

Open `http://localhost:1420/?demo`. Demo edits stay in that browser tab’s session storage and never touch the real library. Without `?demo`, a plain browser displays a desktop-app explanation and an empty library. There is no Docker API or synchronization yet.

Linux is a development host. Native Linux builds require Tauri’s GTK/WebKit development packages; see [development](docs/development.md). `cargo test --lib` and `bun run check` test the Rust core without those GUI packages.

## Data and safety

The existing data location is preserved: `%LOCALAPPDATA%\TheLauncher\data\library.json` on Windows. **Preferences → Library & backups → Open library folder** opens the actual location. The adjacent `workspace.json`, `metadata.json`, and `artwork/` retain presentation, provider preferences, and downloaded art.

The lifetime OS lock prevents competing instances. Edits save an atomic replacement before updating memory; overlapping mutations are serialized. Damaged or newer library files stop startup with a recovery error instead of being overwritten. Close the app before manual edits and keep backups.

Arguments go one per line; values containing spaces stay unquoted. Launching uses argument vectors rather than shell strings and does not elevate permissions. Success means the OS accepted dispatch, not that a game finished loading. Choose **Most played** to sort by imported playtime. Game details show playtime and achievements when available. Each store copy keeps its own history. The launcher does not time running processes. Closing it leaves games running.

## Validation and direction

- [Rewrite report, screenshots, performance and limitations](docs/rewrite-report.md)
- [Architecture](docs/architecture.md)
- [Development and Windows smoke tests](docs/development.md)
- [Roadmap](docs/roadmap.md)
- [Appearance and workspace](docs/customization.md)
- [Visual design](docs/design.md)
- [Library format](docs/library-format.md)
- [Metadata](docs/metadata.md)
- [Steam](docs/steam-integration.md), [Epic](docs/epic-integration.md), [Xbox](docs/xbox-integration.md)

The next product steps are external emulator profiles, then an optional Docker-hosted mobile catalogue. Browser emulation and remote streaming are later integrations. A distribution license has not been chosen; choose one before publishing releases.
