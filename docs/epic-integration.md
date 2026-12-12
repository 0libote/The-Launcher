# Epic Games integration

On Windows, The Launcher checks Epic’s local data after opening the saved library and when you return to the window. The **Epic** collection has a refresh button and a shortcut to the official Epic library. Your existing Epic Games Launcher sign-in populates its local catalog as part of normal use.

The scan reads two files under `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data`:

- `Manifests\*.item` supplies installed games. An installed entry needs an existing installation folder and a completed install. The scan excludes engine tools, plugins, and non-launchable add-ons.
- `Catalog\catcache.bin` supplies cached Windows game titles and Epic app IDs. The Launcher reads metadata only. The cache is machine-wide and can lag Epic’s current library, including after an account switch. Epic checks entitlement when you install.

Entries merge by Epic AppName, with the local manifest taking precedence when both sources know the same game. Custom names, favorites, hidden flags, artwork, and play history survive refreshes. A malformed cache leaves the installed-game scan usable. The optional custom manifest folder in **Import games** scans that folder only.

**Play** opens the game via Epic’s registered launch protocol. **Install with Epic** opens Epic’s install flow for the selected app ID. Epic owns its install dialog, download, and progress, so The Launcher checks periodically after the handoff and marks the game installed after it finds a completed manifest. **Open Epic library** opens Epic’s library directly if the client’s per-game install dialog is unavailable.

## References

- Playnite’s [installed manifest scan](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/EpicLibrary.cs), [account authentication](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/Services/EpicAccountClient.cs), and [client handoff](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/EpicGameController.cs). Playnite uses a separate sign-in for its private account sync and opens the Epic library for installs because the per-game protocol can show the legacy installer UI.
- [Backloggery’s catalog parser](https://greasyfork.org/en/scripts/386681-backloggery-interop/code) and [PlayGrid’s catalog cache instructions](https://www.playgrids.app/connect-epic-playgrid/) document the local cache format and its use after Epic sign-in.
