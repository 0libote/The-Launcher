# Architecture

## Decision: web UI, native Rust services

The Launcher uses Tauri 2 with a Svelte 5 / TypeScript interface, built by Vite and Bun. Rust retains library persistence, process dispatch, store discovery, metadata providers, bounded image decoding, and workspace validation. Rune is replaced, rather than wrapped or shipped alongside the new interface.

The earlier fully-Rust/no-webview constraint has been superseded by the product goals: easier visual iteration, a lightweight desktop game shelf, and a future responsive browser catalogue. Tauri uses the system webview; Bun is a development tool, not a shipped runtime. A smaller frontend bundle does not prove lower desktop memory use: Windows runtime measurement remains necessary.

## Boundaries

- `frontend/App.svelte`: library navigation and orchestration, search/sort/filter, keyboard and controller input, progress and errors.
- `frontend/components/`: covers, game details, forms, dialogs, and appearance/provider preferences. `frontend/components/ui/` holds shared primitives (buttons); icons come from `lucide-svelte` through `Icon.svelte`.
- `frontend/lib/model.ts`: typed frontend data and pure browsing operations.
- `frontend/lib/shelves.ts` validates local collection rules and applies them to the current library before store copies are grouped. The filter dialog and library share the same matching logic. No game records are copied into a saved collection.
- `frontend/lib/utils.ts`: `cn()` class merging (Tailwind-aware) for component variants.
- `frontend/lib/api.ts`: the single desktop transport boundary. Components do not import Tauri APIs. A later server transport can reuse the screens without giving browsers local process access.
- `frontend/lib/artwork.ts`: lazy thumbnail requests, eight in-flight requests, 256-entry LRU cache.
- `src/main.rs`: existing data location, single-instance lock, fail-safe startup, Tauri command registration.
- `src/desktop.rs`: validated application services and Tauri commands. Pure services compile/test without GUI libraries; native commands are behind the `desktop` feature.
- `src/installed_stores.rs` reads local Windows registration for GOG, Ubisoft Connect, EA and Battle.net. EA and GOG verify an executable inside the installation directory. Battle.net resolves a supported product ID to a fixed client argument. Uninstall strings are never executed. Partial scans preserve unrelated installation flags.
- `src/activity.rs` owns per-copy progress, launch counts, logged time and a bounded history under game metadata. These fields default on legacy records. Direct children are reaped off the runtime. A commit acknowledgement prevents a short-lived child from finishing before its start record exists. A unique token ties the completion to its original record across path edits. Store dispatch records an untimed request.
- On Windows, `src/monitor.rs` samples process image paths every five seconds. The most specific unambiguous path wins. Game folders come from store imports and use the optional metadata field `install_root`. Direct child PIDs are excluded and recent store requests are reused. A launch gate coordinates sampling with dispatch and direct completion. Checkpoints use the existing write gate, persisting cumulative seconds once a minute and on disappearance. Unmatched process data stays transient.
- `src/store_cache.rs` reads the Epic v2 JSON files and Xbox app SQLite cache on desktop. It joins products by store identity and fills missing fields. It never reads tokens or changes the source caches.
- `src/library.rs`, `launch.rs`, `steam.rs`, `epic.rs`, `xbox.rs`, `game_pass.rs`, `metadata.rs`, `workspace.rs`: retained native domains and their fixture tests.

The default Cargo feature set tests the Rust core without GTK/WebKit. `bun run dev` and `bun run build` enable the desktop feature through the Tauri configuration. No local HTTP server is required in the installed app. Docker hosting and synchronization are future work, not an embedded desktop web server.

## Data and launching

The data directory remains `ProjectDirs::from("", "", "TheLauncher")`. Existing schema-1 JSON libraries and workspace/provider files remain readable. The frontend identifies entries by launch-target identity, never sorted vector indices. Physical copies use a stable catalogue ID. Store copies keep their provider handles. Svelte tracks the library as a single snapshot. Publish a new library and games array for updates, including individual metadata results. The browsing layer groups matching titles after filtering, without changing saved games.

`frontend/lib/browsing.ts` groups case-insensitive, trimmed title matches across Steam, Epic, Xbox, GOG, Ubisoft Connect, EA and Battle.net. Xbox titles also ignore trademark marks and trailing platform labels. PC, Xbox One, Xbox Series X|S and generic console versions can share a card. Multiple matches from the same platform or conflicting Steam IDs keep entries separate. An explicit selection takes precedence over a preferred copy, which in turn precedes the usual sort and installed-copy defaults. Preferred copies are stored by target identity. Continue playing takes its candidates from the visible representatives and requires an installed launchable target with a recorded launch date. Favorites, history, hiding, artwork and removal apply to the selected copy. Platform filters let users manage individual providers.

Saved filters, preferred copies, the Continue playing collapse setting and other browsing preferences live in webview local storage and in tab-scoped session storage for the demo. Restoring a long list renders the saved slice before applying its scroll offset. Window dimensions are bounded by the current screen and app minimum. Backups omit device-specific browsing and window state.

Edits validate and save an atomic replacement before publishing state. A lifetime OS file lock prevents competing app instances. Invalid/newer libraries stop startup instead of resetting the collection. Launching uses typed targets and argument vectors, without shell interpolation or elevation. Success means dispatch accepted, not proof a game started; closing the app leaves games running.

Imports merge by store identity and preserve custom titles, favorites, hidden flags and artwork. Network/scanning/image work runs off the UI thread. Metadata uses request-time baselines to preserve edits made during fetches. Account and artwork API keys are session inputs, never persisted. Epic uses the newest local account library and catalog. Xbox reads cached permanent entitlements and checks uncertain PC compatibility against the public Store catalog. Xbox purchase sync uses an in-memory device-code session and saves only imported game data. Game Pass combines the regional PC feeds with the unfiltered Essential, Premium and Ultimate feeds. Products absent from all PC feeds are marked console-only unless a local PC install establishes compatibility. The Xbox shelf includes purchases and local installs outside Game Pass. The Game Pass shelf includes all current listings, including purchases. The Windows interface opens the saved library before background store refreshes.

On Windows, manual Game Pass imports and background refreshes share one catalog and Xbox Store product identity. The default market follows Windows. A successful manual import saves the selected market in webview local storage for later refreshes. An unmatched legacy manual listing upgrades in place when its product is fetched. If a store copy already exists, preserve both records and show only the store copy in Game Pass. Legacy listings remain accessible in All games and carry no verified plan membership. Catalog presence does not prove entitlement. Opening an install page does not count as playing a game.

Artwork is read through bounded Rust decoding and returned as JPEG or PNG thumbnails, not unrestricted filesystem URLs. Missing covers use the same local store icons as the navigation rail. Only nearby covers are requested; list/grid/shelf screens progressively render entries. Browsing, filtering, and selection stay local and usable offline.

## Desktop versus browser

A browser without Tauri displays an empty explanatory screen. The explicit `?demo` mode uses synthetic fixture entries, public store artwork and tab-scoped session storage; it cannot read or overwrite a real collection. It exists for UI development, screenshots, and performance testing. It is not the Docker server or synchronization implementation.

Future server ownership records must separate catalogue information, owned copies, and device-specific availability. A phone must be able to list a physical cartridge or remote game without pretending it has a Windows launch path. Start the eventual server with read-only published catalogue access; leave local launching in the desktop agent.

## Verification boundaries

Svelte diagnostics, browser workflow/accessibility tests, Rust service tests, production bundle measurements, and cross-compilation are separate evidence. Browser tests do not prove native IPC/window/dialog behavior. Cross-compilation does not validate Windows runtime behavior. See `development.md` and `rewrite-report.md` for measured results and remaining release gates.
