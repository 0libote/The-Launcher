# Metadata and artwork

Metadata downloading is built into the launcher. No extension installation is required. Providers include the local Epic and Xbox catalogs, Steam Store and optional SteamGridDB. Provider preferences belong to the library, separately from workspace layouts and skins.

## Everyday use

Open **Preferences → Metadata** to choose fields and artwork provider. **Save preferences** persists defaults in `metadata.json`. Automatic filling uses local store information first. On Epic and Xbox refreshes, visible owned or installed games without descriptions can use Steam title search. Unlinked digital titles are sent to Steam for matching, including local game names on save or bulk fill. Only a unique exact match after case, whitespace and trademark normalization is accepted. An unmatched store title waits a day before another automatic search. Refresh manually to retry sooner. Physical copies require a manual match.

**Fill missing information for library** follows saved preferences and skips unlinked subscription-only catalog entries. **Fill missing covers** can also use store posters without Steam IDs. A cover-only fill never assigns a Steam identity. Existing covers, explicit store logo selections and edits made during downloads are preserved.

The status bar shows the current title and remaining count. **Stop fetching** stops after the in-flight request; already saved results remain. Network/decode work runs in Rust blocking workers. Results persist atomically per game, and the frontend refreshes each completed game. A short 500 ms gap separates queued requests; rate-limit warnings and network errors stop the queue, while the cover-only queue reports unavailable covers and continues. Closing the app stops the remaining UI-owned queue.

Select a game and choose **Find metadata**. Search Steam, pick the correct result, or fetch an already linked identity. Matching records a separate Steam metadata ID and leaves the launch target unchanged. The explicit replacement checkbox can refresh existing fields; request-time baselines preserve fields edited while downloads run. Removed games or changed matches cannot receive stale results. Titles, favorites, tags, hidden state, launch options and history are not replaced by metadata providers.

Choose **Artwork** in game details to select a local cover, switch to the store logo or platform icon, or browse cover/background/logo candidates. Previews download through the same trusted-host, bounded native decoder as selected images. The SteamGridDB key field retains a session-only value; clear it to forget that UI copy. A dispatched worker retains its own copy until completion. No key is saved in backups or settings.

## Providers and fields

| Provider | Available now | Authentication |
| --- | --- | --- |
| Epic and Xbox | Cached descriptions, developers and portrait covers where available. Xbox also supplies publishers, categories and release dates. | Local client cache |
| Steam Store | Short description, developer, publisher, genres, features (Steam categories like Single-player), displayed release date, age rating (`required_age`), Metacritic critic score, and a store-page link; official portrait covers, hero/store backgrounds and logo | None; independent of Steam account import |
| SteamGridDB | Up to six static portrait cover, hero, or logo choices for a Steam app ID | Personal API key in a password field, retained only for the current app session |

Playnite parity fields in this slice: description, developers, publishers, genres, features, links, age rating, critic score, series (manual), release date, community tags (manual-only user labels, never overwritten by providers), cover, background, and logo with per-field source attribution. Tags stay manual so provider refreshes cannot erase user labels.

Artwork defaults to **Steam official**. Choose **SteamGridDB first, Steam fallback** to prefer community artwork during automatic/individual downloads. When SteamGridDB is unavailable or has no supported asset, the downloader tries Steam. SteamGridDB candidates are ranked by community score, best first: the automatic downloader takes the best-ranked asset, and the manual artwork browser lists the same order with each score shown on the label. Duplicate image URLs appear once. The manual artwork browser queries the source you select and reports its errors directly; it does not silently mix providers. Selecting a preview replaces just that artwork field. The manual picker works independently of the automatic field checkboxes.

SteamGridDB's key is separate from a Steam Web API account key. Obtain one from [SteamGridDB preferences](https://www.steamgriddb.com/profile/preferences/api). It is sent only as a Bearer header to the fixed SteamGridDB API origin, never to artwork CDNs. It is never serialized, printed in errors, or stored in the library/workspace. Clearing the key field clears the UI's session copy; an already dispatched worker owns its copy until that job ends. No bundled developer key is used.

Information is currently English, with US storefront search. Release dates preserve the provider's display text, including "Coming soon". HTML is reduced to plain text; the launcher does not execute or display remote HTML. Provider names are stored per field; SteamGridDB image selections also retain the returned artist name. Sources can be inspected under **Metadata sources** in game details. The game details modal and right-hand pane display downloaded information, backgrounds, and logos, alongside launch and edit controls.

## Local storage and network limits

`Game.metadata` is a backward-compatible, defaulted schema-1 object. Visible store posters load on demand when automatic cover downloads are enabled. Their URLs live in `metadata.store_cover` and use the same bounded native image cache. Explicitly filled covers use `Game.cover`. Artwork is decoded, resized to at most 1920×1920, encoded as PNG, and atomically cached under `artwork/` beside `library.json`. The frontend requests bounded JPEG and PNG thumbnails through Tauri; it cannot read arbitrary local files. A 256-entry LRU cache and nearby-card requests bound retained artwork. Back up the library **and** artwork directory to retain downloaded images. Existing locally selected covers remain external references.

Requests have 8-second connection and 15-second total timeouts, no redirects, a 2 MiB JSON limit, and a 16 MiB artwork limit. Image decoding permits PNG/JPEG only, dimensions up to 4096×4096, and a 64 MiB allocation limit. HTTPS media hosts are restricted to Steam CDN hosts, `cdn2.steamgriddb.com`, `cdn1.epicgames.com` and `store-images.s-microsoft.com`; SVG, WebP, GIF, animation, and arbitrary remote URLs are not supported. SteamGridDB requests exclude NSFW/humor artwork. This filter depends on provider labels.

In **Preferences → Library & backups**, choose **Clean unused artwork cache**, then confirm removal. The result appears in the dialog. Cleanup checks cover, background and logo references across the entire current library, including hidden games. It considers only files named with 16 lowercase hexadecimal digits and a `.png` extension directly inside `artwork/`. Other locations and nested folders stay untouched. Keep a separate copy of the artwork folder if an older backup still needs those images.

## Playnite reference and extension direction

[Playnite's metadata guide](https://api.playnite.link/docs/manual/library/games/metadata.html) lists name, description, genres, release date, developers/publishers, platform, community rating, tags, cover, background, links, and more, with automatic download after import, bulk/single download, and manual editing. This slice covers the Steam-fillable subset (description, developers, publishers, genres, features, links, age rating, critic score, release date, cover, background, logo) plus manual-only tags and series, with the same preservation rules: in-flight edits win, removals cannot misattach data, and tags are never overwritten.

Its [provider configuration guide](https://api.playnite.link/docs/manual/features/extensionsSupport/installingExtensions.html) describes ordered providers stopping at the first result. The [Steam metadata implementation](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/SteamLibrary/SteamShared/MetadataProvider.cs) separates store data from portrait covers, background variants, and logos. Those behaviors informed this original Rust implementation.

SteamGridDB endpoint/filter/auth behavior follows its [official API](https://www.steamgriddb.com/api/v2) and [official wrapper source](https://github.com/SteamGridDB/node-steamgriddb/blob/master/src/index.ts). Steam's Store endpoints and CDN paths are public but do not have the same stability guarantee as the documented Steamworks Web API. Provider changes can require launcher updates.

This is the first built-in provider slice, not Playnite's full extension system. It has no IGDB/LaunchBox/ScreenScraper providers, arbitrary per-field provider ordering, external plugin loading, credentials vault, non-Steam catalogue identities, screenshot/video/icon downloading, or metadata-driven collection filters. New providers should return the existing typed `Fetched`/`ImageChoice` values; they must not modify launch targets or workspace settings. Add another provider when its actual authentication, matching, field, and licensing requirements are implemented, rather than shipping inactive provider choices.
