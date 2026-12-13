# Library format, version 1

The app owns `library.json`. Close it and back up the file before editing. Paths below are examples; they must point to programs on the machine using the library.

```json
{
  "schema_version": 1,
  "games": [
    {
      "name": "A local game",
      "target": {
        "kind": "executable",
        "path": "C:\\Games\\Example\\game.exe",
        "arguments": ["--profile", "My Profile"],
        "working_directory": null
      },
      "favorite": false,
      "last_launched": null
    },
    {
      "name": "A Steam game",
      "target": { "kind": "steam", "app_id": 10 },
      "favorite": true,
      "last_launched": 1700000000
    },
    {
      "name": "An Epic game",
      "target": {
        "kind": "epic",
        "app_name": "Fortnite",
        "catalog_namespace": "fn",
        "catalog_item_id": "abc"
      },
      "installed": true
    },
    {
      "name": "An Xbox game",
      "target": { "kind": "xbox", "package_id": "Publisher.Game_abc!App" },
      "installed": true
    },
    {
      "name": "A physical game",
      "target": {
        "kind": "physical",
        "id": "b3e1a2c4-5d6f-47a8-9b0c-d1e2f3a4b5c6",
        "platform": "Super Nintendo",
        "format": "Cartridge"
      }
    }
  ]
}
```

| Field | Contract |
| --- | --- |
| `schema_version` | Required integer; only 1 is supported. Newer versions cause a startup error. |
| `games` | Required list, stored in addition/import order. |
| `name` | Nonempty display name. |
| `target.kind` | `executable`, `steam`, `epic`, `xbox`, `xbox_store`, or `physical`. Older builds cannot open files containing target kinds they do not recognize. Back up your library before adding the first physical copy if you plan to downgrade. |
| `target.id` | Stable catalogue ID for `physical` entries, generated once by the UI (UUID). Renames and platform corrections keep the same ID; handles are `physical:<lowercased-id>`. 1–64 letters, digits, dashes or underscores. |
| `target.platform` | Console/system for `physical` entries (for example `Super Nintendo`). Nonempty, 64 characters or fewer, matched by search. |
| `target.format` | Media format for `physical` entries (for example `Cartridge`, `Disc`). Nonempty, 64 characters or fewer, matched by search. |
| `target.path` | Absolute executable path, canonicalized when saved through the UI. Existence is checked on launch, not load. |
| `target.arguments` | Required vector of separate literal argument strings for executables. No shell parsing. |
| `target.working_directory` | Optional folder for executable targets; null/omitted uses the executable’s parent. |
| `target.app_id` | Positive 32-bit Steam application ID. |
| `target.app_name` | Nonempty Epic AppName (for example `Fortnite`). `catalog_namespace`/`catalog_item_id` default empty for sideloaded manifests and fall back to the app-only launch URL. |
| `target.package_id` | Xbox AppsFolder moniker `<FamilyName>!<AppId>` (for example `Publisher.Game_abc!App`). Shape is checked at launch. |
| `target.product_id` | Microsoft Store product ID, required for `xbox_store` and optional for `xbox` entries. `package_families` lists matching package families, `package_id` stores a discovered AppsFolder ID when known, and `game_pass` records catalog membership and `game_pass_plans` lists supported PC tiers. `account_owned` records a PC purchase from the latest successful Xbox account import. Older catalog records default to an empty tier list and no account ownership. |
| `favorite` | Boolean, defaults to false when absent. |
| `installed` | Optional boolean. Steam/Epic/Xbox imports set it. False opens the store installation flow for a store-backed entry. Null/absent preserves legacy launch behavior. Physical copies leave it null; they never launch. |
| `cover` | Optional local PNG/JPEG path. Manual selections are external references; downloaded covers point into the local `artwork/` cache. Missing files show a store logo or platform icon. The legacy `generated_cover` flag now requests this icon and prevents automatic cover replacement. |
| `metadata` | Defaulted object containing `steam_app_id` (optional metadata-only match for executables and store games outside Steam), `description`, `developers`, `publishers`, `genres`, `features` (Steam categories), `tags` (manual-only user labels), `links` (store page), `age_rating`, `series` (manual), `critic_score` (Steam Metacritic), `release_date`, optional local `background`/`logo` paths, and per-field `sources` map. Missing fields default empty. See [metadata](metadata.md). |
| `hidden` | Boolean, defaults false. Store games (Steam/Epic/Xbox) hide instead of deleting; hidden games remain in the library and are excluded from automatic metadata work. Manual entries (executables, physical copies) delete. |
| `last_launched` | Optional Unix timestamp in seconds, defaults to null when absent. Records dispatch, not play duration. Physical copies never dispatch, so theirs stays null. |

Do not share your library publicly without reviewing paths and launch arguments; these may contain personal folder names or other private values. Metadata can use public Steam data without credentials; optional Steam account import and SteamGridDB require separate session-only keys. No keys are stored here. There is no automatic migration in version 1. Unknown JSON fields are currently ignored by Serde and will not survive a save; do not use them to store custom metadata.
