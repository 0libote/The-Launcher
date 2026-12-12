use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Executable {
        path: PathBuf,
        arguments: Vec<String>,
        working_directory: Option<PathBuf>,
    },
    Ea {
        id: String,
        path: PathBuf,
    },
    Battlenet {
        id: String,
    },
    Gog {
        id: u64,
        path: PathBuf,
    },
    Ubisoft {
        id: u64,
    },
    Steam {
        app_id: u32,
    },
    Epic {
        app_name: String,
        #[serde(default)]
        catalog_namespace: String,
        #[serde(default)]
        catalog_item_id: String,
    },
    Xbox {
        package_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        product_id: Option<String>,
    },
    XboxStore {
        product_id: String,
        package_id: Option<String>,
        package_families: Vec<String>,
        game_pass: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        account_owned: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        console_only: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        game_pass_plans: Vec<crate::game_pass::Plan>,
    },
    /// A non-launchable owned copy (physical cartridge/disc, retro tape).
    /// Identity is the stable catalogue `id`, never the display name, so
    /// renames and platform corrections keep the same handle.
    Physical {
        id: String,
        platform: String,
        format: String,
    },
    GamePass {
        product_id: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Game {
    #[serde(default)]
    pub metadata: crate::metadata::GameMetadata,
    pub name: String,
    pub target: Target,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub last_launched: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<bool>,
    #[serde(default)]
    pub hidden: bool,
}

impl Game {
    /// Stable entry handle for the frontend. Vector indices shift on
    /// remove/reorder, so commands resolve games through this identity:
    /// store-backed entries by their store key, executables by path.
    /// Case follows the same rules as duplicate detection (ASCII-insensitive
    /// on Windows for executables, store keys always).
    pub fn handle(&self) -> String {
        match &self.target {
            Target::Ea { id, .. } => format!("ea:{id}"),
            Target::Battlenet { id } => format!("battlenet:{id}"),
            Target::Gog { id, .. } => format!("gog:{id}"),
            Target::Ubisoft { id } => format!("ubisoft:{id}"),
            Target::Steam { app_id } => format!("steam:{app_id}"),
            Target::Epic { app_name, .. } => format!("epic:{}", app_name.to_ascii_lowercase()),
            Target::Xbox { package_id, .. } => format!("xbox:{}", package_id.to_ascii_lowercase()),
            Target::XboxStore { product_id, .. } => {
                format!("xbox-store:{}", product_id.to_ascii_uppercase())
            }
            Target::Physical { id, .. } => {
                format!("physical:{}", id.to_ascii_lowercase())
            }
            Target::GamePass { product_id } => {
                format!("gamepass:{}", product_id.to_ascii_lowercase())
            }
            Target::Executable { path, .. } => {
                let text = path.to_string_lossy();
                if cfg!(windows) {
                    format!("exe:{}", text.to_ascii_lowercase())
                } else {
                    format!("exe:{text}")
                }
            }
        }
    }

    pub fn source(&self) -> &'static str {
        match self.target {
            Target::Executable { .. } => "PC",
            Target::Ea { .. } => "EA",
            Target::Battlenet { .. } => "Battle.net",
            Target::Gog { .. } => "GOG",
            Target::Ubisoft { .. } => "Ubisoft Connect",
            Target::Steam { .. } => "Steam",
            Target::Epic { .. } => "Epic",
            Target::Xbox { .. } | Target::XboxStore { .. } => "Xbox",
            Target::GamePass { .. } => "Game Pass",
            Target::Physical { .. } => "Physical",
        }
    }

    /// Non-launchable catalogue records have no dispatch target.
    pub fn launchable(&self) -> bool {
        match self.target {
            Target::Physical { .. }
            | Target::XboxStore {
                console_only: true, ..
            } => false,
            Target::Ea { .. }
            | Target::Battlenet { .. }
            | Target::Ubisoft { .. }
            | Target::Gog { .. } => self.installed == Some(true),
            _ => true,
        }
    }

    /// Store-backed entries hide instead of deleting, like Steam does today.
    /// Manual entries (executables, physical copies) delete.
    pub fn hides_instead_of_removing(&self) -> bool {
        !self.hidden
            && !matches!(
                self.target,
                Target::Executable { .. } | Target::Physical { .. }
            )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Library {
    pub schema_version: u32,
    pub games: Vec<Game>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            schema_version: 1,
            games: vec![],
        }
    }
}
impl Library {
    /// Resolve a stable [`Game::handle`] to its current index. Handles
    /// survive removals and reordering; indices do not leave this function.
    pub fn index_of(&self, handle: &str) -> Option<usize> {
        self.games.iter().position(|game| game.handle() == handle).or_else(|| {
            let package = handle.strip_prefix("xbox:")?;
            self.games.iter().position(|game| {
                matches!(&game.target, Target::XboxStore { package_id: Some(id), .. } if id.eq_ignore_ascii_case(package))
            })
        })
    }

    pub fn load(path: &Path) -> Result<Self> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).context("Cannot read library"),
        };
        let library: Self = serde_json::from_slice(&data).context(
            "Library is damaged; restore a backup or repair the JSON. It has not been overwritten",
        )?;
        if library.schema_version != 1 {
            bail!(
                "Unsupported library version {}. Update the launcher; your file has not been changed",
                library.schema_version
            );
        }
        library.validate()?;
        Ok(library)
    }

    pub fn validate(&self) -> Result<()> {
        let mut handles = std::collections::HashSet::new();
        for game in &self.games {
            validate_game(game)?;
            if !handles.insert(game.handle()) {
                bail!(
                    "Library contains duplicate game entries; repair the file or restore a backup"
                );
            }
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .context("Library path needs a parent directory")?;
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(&serde_json::to_vec_pretty(self)?)?;
        temp.as_file().sync_all()?;
        temp.persist(path)
            .context("Cannot replace library; previous file is unchanged")?;
        Ok(())
    }

    // Save first, then publish the new state to the UI.
    pub fn change<T>(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let mut next = self.clone();
        let result = edit(&mut next)?;
        if next != *self {
            next.validate()?;
            next.save(path)?;
            *self = next;
        }
        Ok(result)
    }

    pub fn add(&mut self, game: Game) -> Result<()> {
        validate_game(&game)?;
        if self
            .games
            .iter()
            .any(|g| same_target(&g.target, &game.target))
        {
            bail!("This game is already in your library");
        }
        self.games.push(game);
        Ok(())
    }
}
fn same_target(a: &Target, b: &Target) -> bool {
    match (a, b) {
        (Target::Ea { id: a, .. }, Target::Ea { id: b, .. })
        | (Target::Battlenet { id: a }, Target::Battlenet { id: b }) => a == b,
        (Target::Gog { id: a, .. }, Target::Gog { id: b, .. })
        | (Target::Ubisoft { id: a }, Target::Ubisoft { id: b }) => a == b,
        (Target::Steam { app_id: a }, Target::Steam { app_id: b }) => a == b,
        (Target::Epic { app_name: a, .. }, Target::Epic { app_name: b, .. }) => {
            a.eq_ignore_ascii_case(b)
        }
        (Target::Xbox { package_id: a, .. }, Target::Xbox { package_id: b, .. }) => {
            a.eq_ignore_ascii_case(b)
        }
        (Target::XboxStore { product_id: a, .. }, Target::XboxStore { product_id: b, .. }) => {
            a.eq_ignore_ascii_case(b)
        }
        (Target::GamePass { product_id: a }, Target::GamePass { product_id: b }) => {
            a.eq_ignore_ascii_case(b)
        }
        (Target::Executable { path: a, .. }, Target::Executable { path: b, .. }) => {
            if cfg!(windows) {
                a.to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy())
            } else {
                a == b
            }
        }
        (Target::Physical { id: a, .. }, Target::Physical { id: b, .. }) => {
            a.eq_ignore_ascii_case(b)
        }
        _ => false,
    }
}
/// Stable catalogue IDs are case-insensitive handles generated once by the
/// UI (UUID). They survive renames and platform corrections.
fn validate_physical_id(id: &str) -> Result<()> {
    if id.is_empty() {
        bail!("Physical copies need a catalogue ID");
    }
    if id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("Catalogue ID must be 1-64 letters, digits, dashes or underscores");
    }
    Ok(())
}
pub fn validate_game(game: &Game) -> Result<()> {
    if game.name.trim().is_empty() {
        bail!("Give the game a name");
    }
    match &game.target {
        Target::Gog { id, .. } | Target::Ubisoft { id }
            if *id == 0 || *id > 9_007_199_254_740_991 =>
        {
            bail!("Invalid game ID")
        }
        Target::Ea { id, .. }
            if id.is_empty()
                || id.len() > 128
                || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') =>
        {
            bail!("Invalid EA ID")
        }
        Target::Battlenet { id } if crate::installed_stores::battle_code(id).is_none() => {
            bail!("Unsupported Battle.net product")
        }
        Target::Ea { path, .. } | Target::Gog { path, .. }
            if !path.is_absolute()
                || !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) =>
        {
            bail!("Invalid game executable")
        }
        Target::Steam { app_id: 0 } => bail!("Steam app ID must be positive"),
        Target::Epic {
            app_name,
            catalog_namespace: _,
            catalog_item_id: _,
        } if app_name.trim().is_empty() => bail!("Epic app name must not be empty"),
        Target::Xbox { package_id, .. } if package_id.trim().is_empty() => {
            bail!("Xbox package ID must not be empty")
        }
        Target::XboxStore { product_id, .. }
        | Target::Xbox {
            product_id: Some(product_id),
            ..
        } if !crate::game_pass::valid_product_id(product_id) => {
            bail!("Invalid Microsoft Store product ID")
        }
        Target::GamePass { product_id }
            if product_id.len() != 12 || !product_id.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            bail!("Microsoft Store product ID must be 12 letters or digits")
        }
        Target::Executable { path, .. } if !path.is_absolute() => {
            bail!("Executable path must be absolute")
        }
        Target::Physical {
            id,
            platform,
            format,
        } => {
            validate_physical_id(id)?;
            if platform.trim().is_empty() {
                bail!("Physical copies need a platform");
            }
            if platform.trim().chars().count() > 64 {
                bail!("Platform must be 64 characters or fewer");
            }
            if format.trim().is_empty() {
                bail!("Physical copies need a format");
            }
            if format.trim().chars().count() > 64 {
                bail!("Format must be 64 characters or fewer");
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(id: u32) -> Game {
        Game {
            metadata: Default::default(),
            name: "Test".into(),
            target: Target::Steam { app_id: id },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: None,
            hidden: false,
        }
    }
    #[test]
    fn duplicate_entries_on_disk_are_rejected_without_rewriting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let broken = Library {
            schema_version: 1,
            games: vec![game(10), game(10)],
        };
        let bytes = serde_json::to_vec(&broken).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(Library::load(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn round_trip_and_duplicate_protection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let mut library = Library::load(&path).unwrap();
        library.change(&path, |l| l.add(game(10))).unwrap();
        assert_eq!(Library::load(&path).unwrap(), library);
        assert!(library.change(&path, |l| l.add(game(10))).is_err());
        assert_eq!(library.games.len(), 1);
    }
    #[test]
    fn failed_write_keeps_memory_and_existing_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("occupied");
        fs::create_dir(&path).unwrap();
        let mut library = Library::default();
        assert!(library.change(&path, |l| l.add(game(10))).is_err());
        assert!(library.games.is_empty());
        assert!(path.is_dir());
    }
    #[test]
    fn damaged_and_future_data_are_never_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        for data in ["broken", r#"{"schema_version":2,"games":[]}"#] {
            fs::write(&path, data).unwrap();
            assert!(Library::load(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), data);
        }
    }
    #[test]
    fn hidden_defaults_to_visible_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        fs::write(
            &path,
            r#"{"schema_version":1,"games":[{"name":"Game","target":{"kind":"steam","app_id":42}}]}"#,
        )
        .unwrap();
        let mut library = Library::load(&path).unwrap();
        assert!(!library.games[0].hidden);
        library
            .change(&path, |l| {
                l.games[0].hidden = true;
                Ok(())
            })
            .unwrap();
        assert!(Library::load(&path).unwrap().games[0].hidden);
    }
    #[test]
    fn epic_and_xbox_targets_validate_dedupe_and_round_trip() {
        let epic = |app: &str| Game {
            metadata: Default::default(),
            name: "Epic game".into(),
            target: Target::Epic {
                app_name: app.into(),
                catalog_namespace: "fn".into(),
                catalog_item_id: "abc".into(),
            },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: Some(true),
            hidden: false,
        };
        let xbox = |package: &str| Game {
            metadata: Default::default(),
            name: "Xbox game".into(),
            target: Target::Xbox {
                package_id: package.into(),
                product_id: None,
            },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: Some(true),
            hidden: false,
        };
        assert_eq!(epic("Fortnite").source(), "Epic");
        assert_eq!(xbox("Fam!App").source(), "Xbox");
        assert!(epic("Fortnite").hides_instead_of_removing());
        assert!(xbox("Fam!App").hides_instead_of_removing());
        assert!(same_target(
            &epic("Fortnite").target,
            &epic("fortnite").target
        ));
        assert!(same_target(
            &xbox("Fam!App").target,
            &xbox("fam!app").target
        ));
        assert!(!same_target(&epic("A").target, &xbox("A!App").target));
        assert!(validate_game(&epic(" ")).is_err());
        assert!(
            validate_game(&xbox("no-bang")).is_ok(),
            "shape checked at launch, not load"
        );
        assert!(validate_game(&xbox(" ")).is_err());

        // Legacy libraries without the new targets or metadata fields load.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        fs::write(
            &path,
            r#"{"schema_version":1,"games":[{"name":"Legacy","target":{"kind":"steam","app_id":42},"metadata":{"description":"kept"}}]}"#,
        )
        .unwrap();
        let library = Library::load(&path).unwrap();
        assert_eq!(library.games[0].metadata.description, "kept");
        assert!(library.games[0].metadata.features.is_empty());

        // New targets persist.
        let mut library = Library::default();
        library.add(epic("Fortnite")).unwrap();
        library.add(xbox("Fam!App")).unwrap();
        assert!(library.add(epic("FORTNITE")).is_err());
        library.save(&path).unwrap();
        let reloaded = Library::load(&path).unwrap();
        assert_eq!(reloaded.games.len(), 2);
        assert_eq!(reloaded, library);
    }

    #[test]
    fn physical_records_use_stable_ids_and_round_trip() {
        let disc = |id: &str| Game {
            metadata: Default::default(),
            name: "Chrono Trigger".into(),
            target: Target::Physical {
                id: id.into(),
                platform: "Super Nintendo".into(),
                format: "Cartridge".into(),
            },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: None,
            hidden: false,
        };
        assert_eq!(disc("AbC-123").handle(), "physical:abc-123");
        assert_eq!(disc("AbC-123").source(), "Physical");
        assert!(!disc("AbC-123").launchable());
        assert!(!disc("AbC-123").hides_instead_of_removing());
        assert!(same_target(
            &disc("AbC-123").target,
            &disc("abc-123").target
        ));
        assert!(!same_target(&disc("abc-123").target, &disc("other").target));
        // Identity survives renames and platform corrections.
        let mut renamed = disc("AbC-123");
        renamed.name = "Chrono Trigger (repro)".into();
        assert_eq!(renamed.handle(), disc("abc-123").handle());

        // Blank/oversized fields and bad IDs are rejected.
        for target in [
            Target::Physical {
                id: " ".into(),
                platform: "SNES".into(),
                format: "Cartridge".into(),
            },
            Target::Physical {
                id: "bad id!".into(),
                platform: "SNES".into(),
                format: "Cartridge".into(),
            },
            Target::Physical {
                id: "ok-id".into(),
                platform: " ".into(),
                format: "Cartridge".into(),
            },
            Target::Physical {
                id: "ok-id".into(),
                platform: "SNES".into(),
                format: " ".into(),
            },
        ] {
            assert!(
                validate_game(&Game {
                    metadata: Default::default(),
                    name: "Name".into(),
                    target,
                    favorite: false,
                    last_launched: None,
                    cover: None,
                    installed: None,
                    hidden: false,
                })
                .is_err()
            );
        }

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let mut library = Library::default();
        library.add(disc("abc-123")).unwrap();
        assert!(library.add(disc("ABC-123")).is_err(), "IDs deduplicate");
        library.save(&path).unwrap();
        let reloaded = Library::load(&path).unwrap();
        assert_eq!(reloaded, library);

        // Legacy libraries without physical entries still load.
        fs::write(
            &path,
            r#"{"schema_version":1,"games":[{"name":"Legacy","target":{"kind":"steam","app_id":42}}]}"#,
        )
        .unwrap();
        assert_eq!(Library::load(&path).unwrap().games.len(), 1);
    }
}
