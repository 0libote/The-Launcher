//! Secure Tauri 2 bridge over the existing library/launch/store/metadata APIs.
//!
//! The always-compiled top half is pure service logic: handle-based library
//! mutations, preservation-aware import merges, and backup validation. It has
//! no GUI or Tauri types, so `cargo test --lib` exercises it without any
//! desktop dependencies. The Tauri commands and shared [`AppState`] live
//! behind `cfg(feature = "desktop")`.
//!
//! Rules the bridge follows:
//! - Games resolve through [`Game::handle`] (store identity or executable
//!   path), never through vector indices.
//! - Mutations clone under a short lock, persist inside `spawn_blocking`,
//!   then swap the in-memory state. The mutex is never held over IO/network.
//! - Executable arguments travel as `argv` vectors. There is no shell
//!   expansion and no command exposes arbitrary shell invocation.
//! - Artwork decodes only through the bounded `metadata` helpers
//!   (PNG/JPEG, 16 MiB, 4096 px, 64 MiB allocation budget).
//! - Store API keys are session-only inputs. They are never stored and never
//!   appear in errors or files.

use crate::{
    epic, game_pass,
    launch::{self},
    library::{Game, Library, Target, validate_game},
    metadata::{self, ImageKind},
    steam,
    workspace::Workspace,
    xbox,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Shared shapes (frontend contract)
// ---------------------------------------------------------------------------

/// Outcome of an import scan after it merged into the library.
#[derive(Clone, Debug, Serialize)]
pub struct ImportReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ownership_updated_ms: Option<u64>,
    pub added: usize,
    pub warnings: Vec<String>,
    pub total: usize,
}

/// Outcome of removing an entry. Store-backed entries hide instead of
/// deleting, exactly like the previous shell behavior.
#[derive(Clone, Debug, Serialize)]
pub struct RemoveOutcome {
    pub removed: bool,
    pub hidden: bool,
}

/// Outcome of a launch dispatch. Success means dispatch was accepted, not
/// that the store client started the game.
#[derive(Clone, Debug, Serialize)]
pub struct LaunchReport {
    pub launched: bool,
    pub dispatched: String,
}

/// Title-search hit from the metadata provider.
#[derive(Clone, Debug, Serialize)]
pub struct MetadataMatch {
    pub app_id: u32,
    pub name: String,
}

/// One downloadable artwork candidate. The frontend passes the whole choice
/// back to `metadata_apply_image`; the backend re-validates the URL host.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageChoiceDto {
    pub label: String,
    pub url: String,
    pub source: String,
}

/// Bounded thumbnail (480x720 box) encoded for `<img>` use. Covers and
/// backgrounds travel as JPEG (opaque art, ~7x smaller than PNG); logos stay
/// PNG to preserve transparency.
#[derive(Clone, Debug, Serialize)]
pub struct ThumbnailDto {
    pub width: u32,
    pub height: u32,
    pub mime: String,
    pub image_base64: String,
}

/// Result of a metadata fetch after its baseline-preserving merge.
#[derive(Clone, Debug, Serialize)]
pub struct MetadataFetchResult {
    pub game: Game,
    pub warnings: Vec<String>,
}

/// Summary of an artwork cache cleanup pass. `removed` counts deleted
/// provider cache files; `errors` lists files that could not be removed.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ArtworkCleanupReport {
    pub removed: usize,
    pub errors: Vec<String>,
}

/// Summary of a backup restore. Reported only after every file validated.
#[derive(Clone, Debug, Serialize)]
pub struct BackupSummary {
    pub games: usize,
    pub layouts: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SteamImportInput {
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EpicImportInput {
    #[serde(default)]
    pub manifest_dir: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct XboxImportInput {
    #[serde(default)]
    pub resolve_products: bool,
    #[serde(default)]
    pub appx_json: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MetadataFetchInput {
    pub handle: String,
    pub app_id: Option<u32>,
    #[serde(default)]
    pub replace: bool,
    /// Cover-only bulk fill: text, backgrounds, and logos stay untouched and
    /// existing covers are never replaced, even with `replace` set.
    #[serde(default)]
    pub covers_only: bool,
    #[serde(default)]
    pub api_key: Option<String>,
}

/// Portable backup snapshot. Versioned so future formats fail loudly instead
/// of restoring half-understood data.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupFile {
    pub version: u32,
    pub library: Library,
    pub workspace: Workspace,
    pub settings: metadata::Settings,
}

// ---------------------------------------------------------------------------
// Pure service (always compiled, unit-tested)
// ---------------------------------------------------------------------------

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Build a validated executable game. Paths canonicalize at entry and the
/// launch plan validates the target, mirroring the previous add/edit form.
pub fn build_executable_game(
    name: &str,
    exe_path: &str,
    args: &[String],
    workdir: Option<&str>,
) -> Result<Game> {
    if blank(name) {
        bail!("Give the game a name");
    }
    if blank(exe_path) {
        bail!("Choose an executable file");
    }
    let path = std::fs::canonicalize(exe_path.trim())
        .with_context(|| format!("Cannot open executable: {}", exe_path.trim()))?;
    let working_directory = match workdir {
        Some(dir) if !blank(dir) => Some(
            std::fs::canonicalize(dir.trim())
                .with_context(|| format!("Cannot open working directory: {}", dir.trim()))?,
        ),
        _ => None,
    };
    let game = Game {
        metadata: Default::default(),
        name: name.trim().to_string(),
        target: Target::Executable {
            path,
            arguments: args.to_vec(),
            working_directory,
        },
        favorite: false,
        last_launched: None,
        cover: None,
        installed: None,
        hidden: false,
    };
    launch::plan(&game)?;
    Ok(game)
}

/// Transactional add of an executable entry with duplicate protection.
pub fn add_executable_game(
    library: &mut Library,
    name: &str,
    exe_path: &str,
    args: &[String],
    workdir: Option<&str>,
) -> Result<Game> {
    let game = build_executable_game(name, exe_path, args, workdir)?;
    library.add(game.clone())?;
    Ok(game)
}

/// Manual add of a Steam entry by app ID (imports cover the scanned path).
pub fn add_steam_game(library: &mut Library, app_id: u32, name: &str) -> Result<Game> {
    if app_id == 0 {
        bail!("Steam app ID must be positive");
    }
    if blank(name) {
        bail!("Give the game a name");
    }
    let game = Game {
        metadata: Default::default(),
        name: name.trim().to_string(),
        target: Target::Steam { app_id },
        favorite: false,
        last_launched: None,
        cover: None,
        installed: None,
        hidden: false,
    };
    library.add(game.clone())?;
    Ok(game)
}

/// Transactional edit of an executable entry. Favorites, timestamps, covers,
/// install state, visibility, and metadata survive the edit.
pub fn update_executable_game(
    library: &mut Library,
    handle: &str,
    name: &str,
    exe_path: &str,
    args: &[String],
    workdir: Option<&str>,
) -> Result<Game> {
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    let slot = library.games[index].clone();
    if !matches!(slot.target, Target::Executable { .. }) {
        bail!("Only PC executables can be edited; store entries keep their launch target");
    }
    let fresh = build_executable_game(name, exe_path, args, workdir)?;
    let mut remaining = library.clone();
    remaining.games.remove(index);
    remaining.add(fresh.clone())?;
    let merged = Game {
        favorite: slot.favorite,
        last_launched: slot.last_launched,
        cover: slot.cover,
        installed: slot.installed,
        hidden: slot.hidden,
        metadata: slot.metadata,
        ..fresh
    };
    validate_game(&merged)?;
    library.games[index] = merged.clone();
    Ok(merged)
}

fn add_physical_game(
    library: &mut Library,
    name: &str,
    id: &str,
    platform: &str,
    format: &str,
) -> Result<Game> {
    let game = Game {
        metadata: Default::default(),
        name: name.trim().to_string(),
        target: Target::Physical {
            id: id.trim().to_string(),
            platform: platform.trim().to_string(),
            format: format.trim().to_string(),
        },
        favorite: false,
        last_launched: None,
        cover: None,
        installed: None,
        hidden: false,
    };
    library.add(game.clone())?;
    Ok(game)
}

/// Apply only editor-owned fields; concurrent metadata/favorite edits survive.
pub fn save_editor_game(
    library: &mut Library,
    original: Option<&str>,
    edited: Game,
) -> Result<Game> {
    let mut next = library.clone();
    let mut saved = if let Some(handle) = original {
        let index = next
            .index_of(handle)
            .context("That game is no longer in the library")?;
        match &edited.target {
            Target::Executable {
                path,
                arguments,
                working_directory,
            } => update_executable_game(
                &mut next,
                handle,
                &edited.name,
                &path.to_string_lossy(),
                arguments,
                working_directory
                    .as_ref()
                    .map(|p| p.to_string_lossy())
                    .as_deref(),
            )?,
            Target::Physical {
                platform, format, ..
            } => {
                let game = &mut next.games[index];
                let Target::Physical { id, .. } = &game.target else {
                    bail!("Only physical copies can be edited here");
                };
                game.target = Target::Physical {
                    id: id.clone(),
                    platform: platform.trim().to_string(),
                    format: format.trim().to_string(),
                };
                game.name = edited.name.trim().to_string();
                validate_game(game)?;
                game.clone()
            }
            _ if next.index_of(&edited.handle()) == Some(index) => {
                rename_game(&mut next, handle, &edited.name)?
            }
            _ => bail!("Store launch targets cannot be changed"),
        }
    } else {
        match &edited.target {
            Target::Executable {
                path,
                arguments,
                working_directory,
            } => add_executable_game(
                &mut next,
                &edited.name,
                &path.to_string_lossy(),
                arguments,
                working_directory
                    .as_ref()
                    .map(|p| p.to_string_lossy())
                    .as_deref(),
            )?,
            Target::Physical {
                id,
                platform,
                format,
            } => add_physical_game(&mut next, &edited.name, id, platform, format)?,
            _ => bail!("Use a store import to add a store game"),
        }
    };
    saved.metadata.tags = edited.metadata.tags;
    saved.metadata.series = edited.metadata.series;
    let index = next
        .index_of(&saved.handle())
        .context("Game was not saved")?;
    next.games[index] = saved.clone();
    *library = next;
    Ok(saved)
}

/// Rename any entry without touching its launch target.
pub fn rename_game(library: &mut Library, handle: &str, name: &str) -> Result<Game> {
    if blank(name) {
        bail!("Give the game a name");
    }
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    library.games[index].name = name.trim().to_string();
    validate_game(&library.games[index])?;
    Ok(library.games[index].clone())
}

pub fn set_favorite(library: &mut Library, handle: &str, favorite: bool) -> Result<Game> {
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    library.games[index].favorite = favorite;
    Ok(library.games[index].clone())
}

pub fn set_hidden(library: &mut Library, handle: &str, hidden: bool) -> Result<Game> {
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    library.games[index].hidden = hidden;
    Ok(library.games[index].clone())
}

/// Remove an entry, or hide it when it is store-backed (Steam/Epic/Xbox).
/// Manual entries (executables, physical copies) delete.
pub fn remove_game(library: &mut Library, handle: &str) -> Result<RemoveOutcome> {
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    if library.games[index].hides_instead_of_removing() {
        library.games[index].hidden = true;
        return Ok(RemoveOutcome {
            removed: false,
            hidden: true,
        });
    }
    library.games.remove(index);
    Ok(RemoveOutcome {
        removed: true,
        hidden: false,
    })
}

/// Point an entry at a local cover image. The file decodes through the same
/// bounded helpers as provider artwork, so oversized or hostile files fail
/// before anything persists.
pub fn set_cover_local(library: &mut Library, handle: &str, cover: &str) -> Result<Game> {
    if blank(cover) {
        bail!("Choose a cover image file");
    }
    let path = PathBuf::from(cover.trim());
    metadata::ui_thumbnail_from_file(&path).context("Could not use that cover image")?;
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    library.games[index].metadata.generated_cover = false;
    library.games[index].cover = Some(path);
    Ok(library.games[index].clone())
}

/// Drop a custom cover and its source attribution.
pub fn clear_cover(library: &mut Library, handle: &str) -> Result<Game> {
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    library.games[index].metadata.generated_cover = true;
    library.games[index].cover = None;
    library.games[index].metadata.sources.remove("cover");
    Ok(library.games[index].clone())
}

/// Record a Steam metadata identity on a non-Steam entry without changing
/// its launch target. Steam entries use their store ID and reject this.
pub fn set_steam_id(library: &mut Library, handle: &str, app_id: Option<u32>) -> Result<Game> {
    let index = library
        .index_of(handle)
        .context("That game is no longer in the library")?;
    if matches!(library.games[index].target, Target::Steam { .. }) {
        bail!("Steam entries already use their store ID for metadata");
    }
    if app_id.is_some_and(|id| id == 0) {
        bail!("Steam app ID must be positive");
    }
    library.games[index].metadata.steam_app_id = app_id;
    Ok(library.games[index].clone())
}

/// Resolve which artwork file a thumbnail request means.
pub fn artwork_path(game: &Game, kind: &str) -> Result<Option<PathBuf>> {
    match kind.trim().to_lowercase().as_str() {
        "cover" => Ok(game.cover.clone()),
        "background" => Ok(game.metadata.background.clone()),
        "logo" => Ok(game.metadata.logo.clone()),
        _ => bail!("Unknown artwork field; use cover, background, or logo"),
    }
}

/// Cache identity for a decoded thumbnail. The file length and mtime make a
/// replaced image miss; a handle or kind change misses by construction.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    handle: String,
    kind: String,
    path: PathBuf,
    len: u64,
    mtime: u64,
}

impl ThumbKey {
    pub fn for_file(handle: &str, kind: &str, path: &Path) -> Result<Self> {
        let meta = std::fs::metadata(path)
            .with_context(|| format!("Cover image is unavailable: {}", path.display()))?;
        let mtime = meta
            .modified()
            .map_err(|_| anyhow::anyhow!("Cover image has no timestamp"))?
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Ok(Self {
            handle: handle.to_string(),
            kind: kind.to_string(),
            path: path.to_path_buf(),
            len: meta.len(),
            mtime,
        })
    }
}

/// Bounded in-memory thumbnail store. Decoding a cached art file costs
/// hundreds of milliseconds (measured ~540ms for a 3.8 MiB photo: decode,
/// downscale, PNG re-encode); repeats within a session must not pay it.
/// Oldest entries evict past capacity; file changes miss via [`ThumbKey`].
pub struct ThumbCache {
    map: HashMap<ThumbKey, ThumbnailDto>,
    order: VecDeque<ThumbKey>,
    capacity: usize,
}

impl ThumbCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    pub fn get(&self, key: &ThumbKey) -> Option<ThumbnailDto> {
        self.map.get(key).cloned()
    }

    pub fn insert(&mut self, key: ThumbKey, value: ThumbnailDto) {
        if self.map.insert(key.clone(), value).is_none() {
            // New key: track insertion order and evict the oldest past capacity.
            self.order.push_back(key);
            while self.map.len() > self.capacity {
                if let Some(old) = self.order.pop_front() {
                    self.map.remove(&old);
                } else {
                    break;
                }
            }
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// Encode thumbnail pixels for transfer. Opaque kinds (cover, background)
/// travel as JPEG quality 85 (~7x smaller and ~2x faster to encode than
/// PNG on photo art); logos stay PNG to preserve transparency.
pub fn encode_thumbnail(thumb: &metadata::UiThumbnail, kind: &str) -> Result<(String, Vec<u8>)> {
    use image::ImageEncoder;
    if kind.trim().to_lowercase().as_str() == "logo" {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &thumb.rgba,
                thumb.width,
                thumb.height,
                image::ExtendedColorType::Rgba8,
            )
            .context("Could not encode artwork thumbnail")?;
        return Ok(("image/png".to_string(), png));
    }
    let rgb = image::DynamicImage::ImageRgba8(
        image::RgbaImage::from_raw(thumb.width, thumb.height, thumb.rgba.clone())
            .context("Thumbnail pixels do not match their dimensions")?,
    )
    .to_rgb8();
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85)
        .write_image(
            &rgb,
            thumb.width,
            thumb.height,
            image::ExtendedColorType::Rgb8,
        )
        .context("Could not encode artwork thumbnail")?;
    Ok(("image/jpeg".to_string(), jpg))
}

pub fn parse_image_kind(kind: &str) -> Result<ImageKind> {
    match kind.trim().to_lowercase().as_str() {
        "cover" => Ok(ImageKind::Cover),
        "background" => Ok(ImageKind::Background),
        "logo" => Ok(ImageKind::Logo),
        _ => bail!("Unknown artwork field; use cover, background, or logo"),
    }
}

pub fn parse_artwork_provider(name: &str) -> Result<metadata::ArtworkProvider> {
    match name.trim().to_lowercase().as_str() {
        "steam" => Ok(metadata::ArtworkProvider::Steam),
        "steamgriddb" | "steamgrid_db" | "steamgrid-db" | "sgdb" => {
            Ok(metadata::ArtworkProvider::SteamGridDb)
        }
        _ => bail!("Unknown artwork provider; use steam or steamgriddb"),
    }
}

/// Per-request metadata settings. Cover-only bulk fills force fill-mode:
/// `replace` is ignored so custom or downloaded art is never overwritten.
pub fn settings_for_fetch(
    settings: &metadata::Settings,
    game: &Game,
    covers_only: bool,
    replace: bool,
) -> metadata::Settings {
    let base = if covers_only {
        settings.covers_only()
    } else {
        settings.clone()
    };
    base.for_game(game, replace && !covers_only)
}

/// A cache file name as produced by `metadata::Provider::download`:
/// exactly 16 lowercase hex digits plus `.png`.
fn is_cache_file_name(name: &std::ffi::OsStr) -> bool {
    let Some(text) = name.to_str() else {
        return false;
    };
    let Some((stem, extension)) = text.split_once('.') else {
        return false;
    };
    stem.len() == 16
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && extension == "png"
}

/// Delete cached provider artwork that no game references anymore. Only
/// `Provider::download` file names directly inside the cache directory are
/// candidates: custom art elsewhere, unrecognized files, and referenced
/// images are never touched, and one locked file never stops the pass.
pub fn cleanup_artwork_cache(library: &Library, cache_dir: &Path) -> ArtworkCleanupReport {
    let mut report = ArtworkCleanupReport::default();
    let mut referenced: HashSet<PathBuf> = HashSet::new();
    for game in &library.games {
        let store_path = game
            .metadata
            .store_cover
            .as_ref()
            .filter(|_| game.cover.is_none() && !game.metadata.generated_cover)
            .map(|url| metadata::cached_image_path(cache_dir, url));
        for path in [
            store_path.as_ref(),
            game.cover.as_ref(),
            game.metadata.background.as_ref(),
            game.metadata.logo.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            referenced.insert(path.clone());
            referenced.insert(std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()));
        }
    }
    if cache_dir.is_symlink() {
        report
            .errors
            .push("Skipped linked artwork directory".into());
        return report;
    }
    let entries = match std::fs::read_dir(cache_dir) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                report.errors.push(error.to_string());
            }
            return report;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report.errors.push(error.to_string());
                continue;
            }
        };
        let path = entry.path();
        if !is_cache_file_name(entry.file_name().as_os_str())
            || !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if referenced.contains(&canonical) || referenced.contains(&path) {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => report.removed += 1,
            Err(error) => report.errors.push(format!("{}: {error}", path.display())),
        }
    }
    report
}

// --- Preservation-aware import merges (behavior carried over from the shell) ---

fn apply_steam_activity(
    library: &mut Library,
    activity: &std::collections::HashMap<u32, steam::Activity>,
) {
    for game in &mut library.games {
        apply_steam_game_activity(game, activity);
    }
}

fn apply_steam_game_activity(
    game: &mut Game,
    activity: &std::collections::HashMap<u32, steam::Activity>,
) {
    let Target::Steam { app_id } = game.target else {
        return;
    };
    let Some(stats) = activity.get(&app_id) else {
        return;
    };
    if let Some(minutes) = stats.minutes {
        game.metadata.playtime_seconds = Some(u64::from(minutes) * 60);
    }
    game.last_launched = game
        .last_launched
        .max(stats.last_played.filter(|&t| t > 0).map(u64::from));
}

/// Fold a Steam scan into the library. A clean scan refreshes installed
/// flags; a warned scan preserves them conservatively. Names, favorites,
/// and other user data are never overwritten.
pub fn merge_steam_import(library: &mut Library, imported: &steam::ImportResult) -> Result<usize> {
    let mut added = 0;
    if imported.warnings.is_empty() {
        for game in &mut library.games {
            if matches!(game.target, Target::Steam { .. }) {
                game.installed = Some(false);
            }
        }
    }
    for game in &imported.games {
        if let Some(existing) = library
            .games
            .iter_mut()
            .find(|g| matches!(g.target, Target::Steam { app_id } if app_id == game.app_id))
        {
            if game.installed || imported.warnings.is_empty() {
                existing
                    .metadata
                    .install_root
                    .clone_from(&game.install_location);
                existing.installed = Some(game.installed);
            }
            if existing.cover.is_none() {
                existing.cover = game.cover.clone();
            }
            continue;
        }
        let new_game = Game {
            metadata: metadata::GameMetadata {
                install_root: game.install_location.clone(),
                ..Default::default()
            },
            name: game.name.clone(),
            target: Target::Steam {
                app_id: game.app_id,
            },
            favorite: false,
            last_launched: None,
            cover: game.cover.clone(),
            installed: Some(game.installed),
            hidden: false,
        };
        // The lookup above already checked the Steam duplicate key used by Library::add.
        validate_game(&new_game)?;
        library.games.push(new_game);
        added += 1;
    }
    if imported.activity.len() > 1 {
        apply_steam_activity(library, &imported.activity);
    } else if let Some(&id) = imported.activity.keys().next() {
        for game in &mut library.games {
            if matches!(game.target, Target::Steam { app_id } if app_id == id) {
                apply_steam_game_activity(game, &imported.activity);
            }
        }
    }
    Ok(added)
}

/// Fold an Epic scan into the library. Matching is case-insensitive on the
/// app name so a case-variant reimport updates the entry instead of failing
/// as a duplicate.
pub fn merge_epic_import(library: &mut Library, imported: &epic::ImportResult) -> Result<usize> {
    let mut added = 0;
    let clean = imported.warnings.is_empty();
    if clean {
        for game in &mut library.games {
            if matches!(game.target, Target::Epic { .. }) {
                game.installed = Some(false);
            }
        }
    }
    let mut by_app = (imported.games.len() > 1).then(|| {
        let mut indices = HashMap::with_capacity(imported.games.len());
        for (index, game) in library.games.iter().enumerate() {
            if let Target::Epic { app_name, .. } = &game.target {
                indices
                    .entry(app_name.to_ascii_lowercase())
                    .or_insert(index);
            }
        }
        indices
    });
    for game in &imported.games {
        let installed = game.install_location.is_some();
        let key = game.app_name.to_ascii_lowercase();
        let index = if let Some(indices) = &by_app {
            indices.get(&key).copied()
        } else {
            library.games.iter().position(|g| {
                matches!(&g.target, Target::Epic { app_name, .. } if app_name.eq_ignore_ascii_case(&key))
            })
        };
        if let Some(index) = index {
            let existing = &mut library.games[index];
            if installed || clean {
                existing
                    .metadata
                    .install_root
                    .clone_from(&game.install_location);
                existing.installed = Some(installed);
            }
            if let Target::Epic {
                catalog_namespace,
                catalog_item_id,
                ..
            } = &mut existing.target
                && !game.catalog_namespace.is_empty()
                && !game.catalog_item_id.is_empty()
            {
                catalog_namespace.clone_from(&game.catalog_namespace);
                catalog_item_id.clone_from(&game.catalog_item_id);
            }
            continue;
        }
        let new_game = Game {
            metadata: metadata::GameMetadata {
                install_root: game.install_location.clone(),
                ..Default::default()
            },
            name: game.display_name.clone(),
            target: Target::Epic {
                app_name: game.app_name.clone(),
                catalog_namespace: game.catalog_namespace.clone(),
                catalog_item_id: game.catalog_item_id.clone(),
            },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: Some(installed),
            hidden: false,
        };
        validate_game(&new_game)?;
        if let Some(indices) = &mut by_app {
            indices.insert(key, library.games.len());
        }
        library.games.push(new_game);
        added += 1;
    }
    Ok(added)
}

pub fn merge_xbox_import(library: &mut Library, imported: &xbox::ImportResult) -> Result<usize> {
    let mut added = 0;
    if imported.warnings.is_empty() {
        for game in &mut library.games {
            if matches!(game.target, Target::Xbox { .. } | Target::XboxStore { .. }) {
                game.installed = Some(false);
            }
        }
    }
    for game in &imported.games {
        let package_match =
            library.index_of(&format!("xbox:{}", game.package_id.to_ascii_lowercase()));
        let existing = match (&game.product_id, package_match) {
            (Some(id), package_match) => library
                .index_of(&format!("xbox-store:{id}"))
                .or(package_match
                    .filter(|index| matches!(library.games[*index].target, Target::Xbox { .. }))),
            (None, local) => {
                let family = xbox::package_family(&game.package_id).to_ascii_lowercase();
                let mut matches =
                    library
                        .games
                        .iter()
                        .enumerate()
                        .filter_map(|(index, existing)| {
                            let Target::XboxStore {
                                package_families, ..
                            } = &existing.target
                            else {
                                return None;
                            };
                            package_families.contains(&family).then_some(index)
                        });
                let store = matches.next().filter(|_| matches.next().is_none());
                // Older scans accepted placeholder Store IDs. Fold only a pristine
                // duplicate into an unambiguous matching catalog entry.
                match (local, store) {
                    (Some(old), Some(new))
                        if matches!(&library.games[old].target,Target::Xbox{product_id:Some(id),..} if id=="000000000000")
                            && library.games[old].name == game.name
                            && !library.games[old].favorite
                            && !library.games[old].hidden
                            && library.games[old].last_launched.is_none()
                            && library.games[old].cover.is_none()
                            && library.games[old].metadata == metadata::GameMetadata::default() =>
                    {
                        library.games.remove(old);
                        Some(if old < new { new - 1 } else { new })
                    }
                    _ => local.or(store),
                }
            }
        };
        if let Some(index) = existing {
            let existing = &mut library.games[index];
            match &mut existing.target {
                Target::XboxStore {
                    package_id,
                    console_only,
                    ..
                } => {
                    *console_only = false;
                    *package_id = Some(game.package_id.clone());
                }
                Target::Xbox { product_id, .. } if game.product_id.is_some() => {
                    product_id.clone_from(&game.product_id)
                }
                _ => {}
            }
            existing
                .metadata
                .install_root
                .clone_from(&game.install_location);
            existing.installed = Some(true);
            continue;
        }
        library.add(Game {
            metadata: metadata::GameMetadata {
                install_root: game.install_location.clone(),
                ..Default::default()
            },
            name: game.name.clone(),
            target: Target::Xbox {
                package_id: game.package_id.clone(),
                product_id: game.product_id.clone(),
            },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: Some(true),
            hidden: false,
        })?;
        added += 1;
    }
    Ok(added)
}

pub fn merge_game_pass(library: &mut Library, mut catalog: game_pass::Catalog) -> Result<usize> {
    for product in &mut catalog.games {
        product.console_only = catalog.console_only.contains(&product.id);
        if product.console_only {
            product.package_families.clear();
        }
    }
    let added = upsert_xbox_store_products(library, catalog.games)?;
    for game in &mut library.games {
        if let Target::XboxStore {
            product_id,
            game_pass,
            game_pass_plans,
            console_only,
            package_id,
            ..
        } = &mut game.target
        {
            let id = product_id.to_ascii_uppercase();
            *game_pass = catalog.ids.contains(&id);
            if *game_pass {
                *console_only = package_id.is_none() && catalog.console_only.contains(&id);
            }
            *game_pass_plans = catalog.plans.remove(&id).unwrap_or_default();
        }
    }
    Ok(added)
}

#[cfg(any(feature = "desktop", test))]
fn merge_xbox_purchases(library: &mut Library, products: Vec<game_pass::Product>) -> Result<usize> {
    merge_owned_products(library, products, true)
}

#[cfg(any(feature = "desktop", test))]
fn merge_owned_products(
    library: &mut Library,
    products: Vec<game_pass::Product>,
    authoritative: bool,
) -> Result<usize> {
    let owned: std::collections::HashSet<_> =
        products.iter().map(|product| product.id.clone()).collect();
    let added = upsert_xbox_store_products(library, products)?;
    for game in &mut library.games {
        if let Target::XboxStore {
            product_id,
            account_owned,
            ..
        } = &mut game.target
        {
            *account_owned = (!authoritative && *account_owned)
                || owned.contains(&product_id.to_ascii_uppercase());
        }
    }
    Ok(added)
}

fn upsert_xbox_store_products(
    library: &mut Library,
    products: Vec<game_pass::Product>,
) -> Result<usize> {
    let mut added = 0;
    'products: for product in products {
        for game in &mut library.games {
            if let Target::XboxStore {
                product_id,
                package_families,
                console_only,
                package_id,
                ..
            } = &mut game.target
                // Store handles uppercase only the saved ID.
                && product_id.bytes().map(|b| b.to_ascii_uppercase()).eq(product.id.bytes())
            {
                if !product.console_only || package_id.is_some() {
                    *console_only = false;
                }
                package_families.extend(product.package_families);
                package_families.sort_unstable();
                package_families.dedup();
                continue 'products;
            }
        }
        if let Some(game) = library
            .games
            .iter_mut()
            .find(|existing| match &existing.target {
                Target::Xbox {
                    product_id: Some(id),
                    ..
                } => id.eq_ignore_ascii_case(&product.id),
                Target::Xbox { package_id, .. } => product
                    .package_families
                    .contains(&xbox::package_family(package_id).to_ascii_lowercase()),
                _ => false,
            })
        {
            let Target::Xbox { package_id, .. } = &game.target else {
                unreachable!()
            };
            game.target = Target::XboxStore {
                product_id: product.id,
                package_id: Some(package_id.clone()),
                package_families: product.package_families,
                game_pass: false,
                account_owned: false,
                console_only: false,
                game_pass_plans: Vec::new(),
            };
            continue;
        }
        let target = Target::XboxStore {
            product_id: product.id.clone(),
            package_id: None,
            package_families: product.package_families,
            game_pass: false,
            account_owned: false,
            console_only: product.console_only,
            game_pass_plans: Vec::new(),
        };
        // Upgrade a legacy listing only when no store or installed copy matched.
        if let Some(game) = library.games.iter_mut().find(|game| {
            matches!(&game.target, Target::GamePass { product_id } if product_id.eq_ignore_ascii_case(&product.id))
        }) {
            game.target = target;
            continue;
        }
        library.add(Game {
            metadata: Default::default(),
            name: product.name,
            target,
            favorite: false,
            last_launched: None,
            cover: None,
            installed: Some(false),
            hidden: false,
        })?;
        added += 1;
    }
    Ok(added)
}

/// Attach a requested metadata match without changing launch identity or
/// overwriting a match chosen while the download was in flight.
pub fn apply_metadata_result(
    library: &mut Library,
    baseline: &Game,
    app_id: u32,
    fetched: metadata::Fetched,
    replace: bool,
) -> Result<Game> {
    if app_id == 0 {
        bail!("Steam app ID must be positive");
    }
    if let Target::Steam { app_id: existing } = baseline.target
        && existing != app_id
    {
        bail!("Steam entries keep their own metadata identity");
    }
    let index = library
        .index_of(&baseline.handle())
        .context("That game is no longer in the library")?;
    let game = &mut library.games[index];
    if game.target != baseline.target || metadata::app_id(game) != metadata::app_id(baseline) {
        bail!("Game metadata match changed while fetching; try again");
    }
    let mut matching_baseline = baseline.clone();
    if !matches!(game.target, Target::Steam { .. }) {
        matching_baseline.metadata.steam_app_id = Some(app_id);
        game.metadata.steam_app_id = Some(app_id);
    }
    metadata::apply(game, &matching_baseline, fetched, replace);
    Ok(game.clone())
}

// --- Backup validation (pure; file writes live in the Tauri commands) ---

/// Parse and validate a backup snapshot. Rejects damaged or future data
/// without touching any live file.
pub fn parse_backup(text: &str) -> Result<BackupFile> {
    let backup: BackupFile =
        serde_json::from_str(text).context("Backup is not a valid launcher backup")?;
    if backup.version != 1 {
        bail!(
            "Unsupported backup version {}; file has not been applied",
            backup.version
        );
    }
    if backup.library.schema_version != 1 {
        bail!("Unsupported library version in backup; file has not been applied");
    }
    let mut checked = Library::default();
    for game in &backup.library.games {
        checked.add(game.clone())?;
    }
    backup.workspace.validate()?;
    Ok(backup)
}

/// Stage every restore file before replacing any of them. On an IO failure,
/// roll back replacements already made; the library file is committed last.
pub fn restore_backup_files(data: &std::path::Path, backup: &BackupFile) -> Result<()> {
    let values = vec![
        (
            "workspace.json",
            serde_json::to_vec_pretty(&backup.workspace)?,
        ),
        (
            "metadata.json",
            serde_json::to_vec_pretty(&backup.settings)?,
        ),
        ("library.json", serde_json::to_vec_pretty(&backup.library)?),
    ];
    replace_state_files(data, values)
}

fn replace_state_files(data: &std::path::Path, values: Vec<(&str, Vec<u8>)>) -> Result<()> {
    use std::io::Write;
    let mut staged = Vec::new();
    for (name, bytes) in values {
        let path = data.join(name);
        let old = match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Cannot prepare {} for restore", path.display()));
            }
        };
        let mut temp = tempfile::NamedTempFile::new_in(data)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        staged.push((path, old, temp));
    }
    let mut replaced: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    for (path, old, temp) in staged {
        if let Err(error) = temp.persist(&path) {
            let mut rollback_errors = Vec::new();
            for (previous, bytes) in replaced.into_iter().rev() {
                let result = (|| -> Result<()> {
                    if let Some(bytes) = bytes {
                        let mut temp = tempfile::NamedTempFile::new_in(data)?;
                        temp.write_all(&bytes)?;
                        temp.as_file().sync_all()?;
                        temp.persist(&previous)?;
                    } else {
                        std::fs::remove_file(&previous)?;
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    rollback_errors.push(format!("{}: {error:#}", previous.display()));
                }
            }
            bail!(
                "Restore failed at {}: {error}. Rollback errors: {}",
                path.display(),
                rollback_errors.join("; ")
            );
        }
        replaced.push((path, old));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests for the desktop service (run without GUI dependencies)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn exe_fixture(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, "fixture").unwrap();
        std::fs::canonicalize(&path).unwrap()
    }

    fn exe_library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let exe = exe_fixture(dir.path(), "game.exe");
        let mut library = Library::default();
        library
            .add(Game {
                metadata: Default::default(),
                name: "Game".into(),
                target: Target::Executable {
                    path: exe,
                    arguments: vec!["--level".into(), "1".into()],
                    working_directory: None,
                },
                favorite: true,
                last_launched: Some(42),
                cover: None,
                installed: None,
                hidden: false,
            })
            .unwrap();
        (dir, library)
    }

    #[test]
    fn new_metadata_match_fills_fields_and_late_rematches_are_rejected() {
        let (_dir, mut library) = exe_library();
        let baseline = library.games[0].clone();
        let fetched = metadata::Fetched {
            metadata: metadata::GameMetadata {
                description: "Fetched description".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        library.games[0].metadata.tags = vec!["Edited while fetching".into()];
        let saved =
            apply_metadata_result(&mut library, &baseline, 620, fetched.clone(), false).unwrap();
        assert_eq!(saved.metadata.steam_app_id, Some(620));
        assert_eq!(saved.metadata.description, "Fetched description");
        assert_eq!(saved.target, baseline.target);
        assert_eq!(saved.metadata.tags, vec!["Edited while fetching"]);
        let before = library.clone();
        assert!(apply_metadata_result(&mut library, &baseline, 730, fetched, true).is_err());
        assert_eq!(library, before);
    }

    #[test]
    fn cover_only_fetch_settings_skip_art_and_never_replace_it() {
        let settings = metadata::Settings::default();
        let mut game = Game {
            metadata: Default::default(),
            name: "Covered".into(),
            target: Target::Steam { app_id: 620 },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: None,
            hidden: false,
        };
        // A missing cover is the only requested field; replacement is forced off.
        let request = settings_for_fetch(&settings, &game, true, true);
        assert!(request.download_cover);
        assert!(!request.download_text);
        assert!(!request.download_background);
        assert!(!request.download_logo);
        assert!(request.any_fields());
        // Existing art (custom or downloaded) makes the request a no-op.
        game.cover = Some(PathBuf::from("custom.png"));
        let skipped = settings_for_fetch(&settings, &game, true, true);
        assert!(!skipped.download_cover);
        assert!(!skipped.any_fields());
        // Full fetches keep their explicit replacement semantics.
        assert!(settings_for_fetch(&settings, &game, false, true).download_cover);
        assert!(!settings_for_fetch(&settings, &game, false, false).download_cover);
    }

    fn cover_library(cover: Option<PathBuf>) -> Library {
        Library {
            schema_version: 1,
            games: vec![Game {
                metadata: Default::default(),
                name: "Art".into(),
                target: Target::Steam { app_id: 42 },
                favorite: false,
                last_launched: None,
                cover,
                installed: None,
                hidden: false,
            }],
        }
    }

    #[test]
    fn artwork_cleanup_removes_only_unreferenced_cache_files() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("artwork");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("0123456789abcdef.png"), "unused").unwrap();
        fs::write(cache.join("fedcba9876543210.png"), "referenced").unwrap();
        fs::write(cache.join("notes.txt"), "not cache-named").unwrap();
        fs::write(cache.join("0123456789abc.png"), "wrong length").unwrap();
        fs::write(cache.join("FEDCBA9876543210.png"), "uppercase").unwrap();
        fs::create_dir_all(cache.join("nested")).unwrap();
        fs::write(cache.join("nested").join("aaaaaaaaaaaaaaaa.png"), "nested").unwrap();
        let library = cover_library(Some(cache.join("fedcba9876543210.png")));
        let report = cleanup_artwork_cache(&library, &cache);
        assert_eq!(report.removed, 1);
        assert!(report.errors.is_empty());
        assert!(!cache.join("0123456789abcdef.png").exists());
        assert!(cache.join("fedcba9876543210.png").is_file());
        assert!(cache.join("notes.txt").is_file());
        assert!(cache.join("0123456789abc.png").is_file());
        assert!(cache.join("FEDCBA9876543210.png").is_file());
        assert!(cache.join("nested").join("aaaaaaaaaaaaaaaa.png").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_skips_linked_cache_directories() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("artwork");
        let external = dir.path().join("aaaaaaaaaaaaaaaa.png");
        fs::write(&external, "external").unwrap();
        std::os::unix::fs::symlink(dir.path(), &cache).unwrap();
        let report = cleanup_artwork_cache(&Library::default(), &cache);
        assert_eq!(report.removed, 0);
        assert!(external.exists());
    }

    #[test]
    fn artwork_cleanup_tolerates_missing_references_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("artwork");
        let mut library = cover_library(Some(cache.join("aaaaaaaaaaaaaaaa.png")));
        library.games[0].metadata.background = Some(PathBuf::from("/elsewhere/custom.png"));
        // No cache directory yet: the pass is a no-op, never an error.
        let report = cleanup_artwork_cache(&library, &cache);
        assert_eq!(report.removed, 0);
        assert!(report.errors.is_empty());
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("aaaaaaaaaaaaaaaa.png"), "referenced").unwrap();
        fs::write(cache.join("bbbbbbbbbbbbbbbb.png"), "orphan").unwrap();
        let report = cleanup_artwork_cache(&library, &cache);
        assert_eq!(report.removed, 1);
        assert!(cache.join("aaaaaaaaaaaaaaaa.png").is_file());
        assert!(!cache.join("bbbbbbbbbbbbbbbb.png").exists());
    }

    #[test]
    fn restore_preparation_failure_leaves_existing_library_untouched() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("library.json"), "original library").unwrap();
        fs::write(dir.path().join("workspace.json"), "original workspace").unwrap();
        fs::create_dir(dir.path().join("metadata.json")).unwrap();
        let backup = BackupFile {
            version: 1,
            library: Library::default(),
            workspace: Workspace::default(),
            settings: metadata::Settings::default(),
        };
        assert!(restore_backup_files(dir.path(), &backup).is_err());
        assert_eq!(
            fs::read_to_string(dir.path().join("library.json")).unwrap(),
            "original library"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("workspace.json")).unwrap(),
            "original workspace"
        );
    }

    #[test]
    fn editor_saves_preserve_concurrent_data_and_return_canonical_identity() {
        let (_dir, mut library) = exe_library();
        let original = library.games[0].clone();
        let mut edited = original.clone();
        edited.name = "Edited title".into();
        edited.metadata.tags = vec!["Backlog".into()];
        library.games[0].metadata.description = "Arrived while editing".into();
        library.games[0].favorite = false;
        let saved = save_editor_game(&mut library, Some(&original.handle()), edited).unwrap();
        assert_eq!(saved.metadata.description, "Arrived while editing");
        assert!(!saved.favorite);
        assert_eq!(saved.metadata.tags, vec!["Backlog"]);
        assert_eq!(saved.handle(), original.handle());
        assert_eq!(library.games[0], saved);
    }

    #[test]
    fn handles_are_stable_unique_and_case_aware() {
        let steam = Game {
            metadata: Default::default(),
            name: "S".into(),
            target: Target::Steam { app_id: 10 },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: None,
            hidden: false,
        };
        assert_eq!(steam.handle(), "steam:10");
        let epic = |app: &str| Game {
            metadata: Default::default(),
            name: "E".into(),
            target: Target::Epic {
                app_name: app.into(),
                catalog_namespace: String::new(),
                catalog_item_id: String::new(),
            },
            favorite: false,
            last_launched: None,
            cover: None,
            installed: None,
            hidden: false,
        };
        assert_eq!(epic("Fortnite").handle(), epic("FORTNITE").handle());
        let library = Library {
            schema_version: 1,
            games: vec![steam.clone(), epic("Fortnite")],
        };
        assert_eq!(library.index_of("steam:10"), Some(0));
        assert_eq!(library.index_of("epic:fortnite"), Some(1));
        assert_eq!(library.index_of("steam:11"), None);
    }

    #[test]
    fn add_rejects_duplicates_and_bad_targets() {
        let dir = tempfile::tempdir().unwrap();
        let exe = exe_fixture(dir.path(), "game.exe");
        let mut library = Library::default();
        add_executable_game(
            &mut library,
            "Game",
            &exe.to_string_lossy(),
            &["a b".to_string()],
            None,
        )
        .unwrap();
        assert_eq!(library.games.len(), 1);
        assert!(library.games[0].handle().starts_with("exe:"));
        assert!(
            add_executable_game(&mut library, "Copy", &exe.to_string_lossy(), &[], None).is_err()
        );
        assert_eq!(library.games.len(), 1);
        assert!(
            add_executable_game(&mut library, "  ", &exe.to_string_lossy(), &[], None).is_err()
        );
        assert!(
            add_executable_game(&mut library, "Ghost", "/definitely/missing.exe", &[], None)
                .is_err()
        );
        assert!(add_steam_game(&mut library, 10, "Steam game").is_ok());
        assert!(add_steam_game(&mut library, 10, "Steam copy").is_err());
        assert!(add_steam_game(&mut library, 0, "Zero").is_err());
    }

    #[test]
    fn update_preserves_user_data_and_rejects_duplicates() {
        let (_tmp, mut library) = exe_library();
        let handle = library.games[0].handle();
        let dir = tempfile::tempdir().unwrap();
        let other = exe_fixture(dir.path(), "other.exe");
        let updated = update_executable_game(
            &mut library,
            &handle,
            "Renamed",
            &other.to_string_lossy(),
            &["--new".to_string()],
            None,
        )
        .unwrap();
        assert_eq!(updated.name, "Renamed");
        assert!(updated.favorite, "favorites survive edits");
        assert_eq!(updated.last_launched, Some(42), "timestamps survive edits");
        assert_eq!(
            updated.target,
            Target::Executable {
                path: std::fs::canonicalize(&other).unwrap(),
                arguments: vec!["--new".to_string()],
                working_directory: None,
            }
        );
    }

    #[test]
    fn remove_hides_store_entries_and_deletes_executables() {
        let (_tmp, mut library) = exe_library();
        let exe_handle = library.games[0].handle();
        library
            .add(Game {
                metadata: Default::default(),
                name: "Steam game".into(),
                target: Target::Steam { app_id: 7 },
                favorite: true,
                last_launched: None,
                cover: None,
                installed: None,
                hidden: false,
            })
            .unwrap();
        let steam_handle = "steam:7".to_string();
        let outcome = remove_game(&mut library, &steam_handle).unwrap();
        assert!(!outcome.removed && outcome.hidden);
        assert!(
            library
                .games
                .iter()
                .any(|g| g.handle() == steam_handle && g.hidden)
        );
        assert!(
            library
                .games
                .iter()
                .find(|g| g.handle() == steam_handle)
                .unwrap()
                .favorite
        );
        let outcome = remove_game(&mut library, &exe_handle).unwrap();
        assert!(outcome.removed && !outcome.hidden);
        assert!(library.index_of(&exe_handle).is_none());
        assert!(remove_game(&mut library, &exe_handle).is_err());
    }

    #[test]
    fn steam_merge_validates_new_games_and_reuses_the_first_copy() {
        let mut library = Library::default();
        let game = steam::SteamGame {
            app_id: 7,
            name: "Original".into(),
            installed: false,
            install_location: None,
            cover: None,
        };
        let mut scan = steam::ImportResult {
            games: vec![
                game.clone(),
                steam::SteamGame {
                    name: "Renamed upstream".into(),
                    installed: true,
                    ..game.clone()
                },
            ],
            ..Default::default()
        };
        assert_eq!(merge_steam_import(&mut library, &scan).unwrap(), 1);
        assert_eq!(library.games[0].name, "Original");
        assert_eq!(library.games[0].installed, Some(true));

        scan.games = vec![steam::SteamGame { app_id: 0, ..game }];
        assert!(merge_steam_import(&mut library, &scan).is_err());
        assert_eq!(library.games.len(), 1);
    }

    #[test]
    fn steam_merge_refreshes_clean_and_preserves_warned() {
        let mut library = Library::default();
        library
            .add(Game {
                metadata: Default::default(),
                name: "My Name".into(),
                target: Target::Steam { app_id: 1 },
                favorite: true,
                last_launched: None,
                cover: None,
                installed: Some(true),
                hidden: false,
            })
            .unwrap();
        // Warned scan: existing flags stay, new games still land.
        let warned = steam::ImportResult {
            activity: Default::default(),
            games: vec![steam::SteamGame {
                install_location: None,
                app_id: 1,
                name: "Upstream Name".into(),
                installed: false,
                cover: None,
            }],
            warnings: vec!["one manifest skipped".into()],
        };
        assert_eq!(merge_steam_import(&mut library, &warned).unwrap(), 0);
        let game = &library.games[0];
        assert_eq!(game.name, "My Name", "imports never rename");
        assert!(game.favorite);
        assert_eq!(game.installed, Some(true), "warned scans preserve flags");
        // Clean scan: flags refresh, missing covers fill, new entries arrive.
        let dir = tempfile::tempdir().unwrap();
        let cover = dir.path().join("cover.png");
        fs::write(&cover, "placeholder").unwrap();
        let clean = steam::ImportResult {
            activity: Default::default(),
            games: vec![
                steam::SteamGame {
                    install_location: None,
                    app_id: 1,
                    name: "Upstream Name".into(),
                    installed: true,
                    cover: Some(cover.clone()),
                },
                steam::SteamGame {
                    install_location: None,
                    app_id: 2,
                    name: "New".into(),
                    installed: false,
                    cover: None,
                },
            ],
            warnings: vec![],
        };
        assert_eq!(merge_steam_import(&mut library, &clean).unwrap(), 1);
        let game = library
            .games
            .iter()
            .find(|g| g.handle() == "steam:1")
            .unwrap();
        assert_eq!(game.installed, Some(true));
        assert_eq!(game.cover, Some(cover));
    }

    #[test]
    fn game_pass_matches_local_games_and_retains_edits_when_availability_changes() {
        let product_id = "9P8LR42PTRGJ";
        let installed = xbox::parse_appx(
            r#"{
            "Name":"Local title",
            "PackageFamilyName":"Example_pc",
            "app_user_model_id":"Example_pc!Game"
        }"#,
        );
        let catalog = || game_pass::Catalog {
            console_only: Default::default(),
            plans: Default::default(),
            ids: [product_id.into()].into_iter().collect(),
            games: vec![game_pass::Product {
                console_only: false,
                id: product_id.into(),
                name: "Catalog title".into(),
                package_families: vec!["example_pc".into()],
            }],
        };
        let mut library = Library::default();
        merge_xbox_import(&mut library, &installed).unwrap();
        library.games[0].name = "Custom title".into();
        library.games[0].favorite = true;
        library.games[0].last_launched = Some(42);
        assert_eq!(merge_game_pass(&mut library, catalog()).unwrap(), 0);
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].name, "Custom title");
        assert_eq!(library.games[0].installed, Some(true));
        let handle = library.games[0].handle();
        assert_eq!(library.index_of("xbox:example_pc!game"), Some(0));

        merge_xbox_import(&mut library, &xbox::ImportResult::default()).unwrap();
        assert_eq!(library.games[0].installed, Some(false));
        assert_eq!(merge_xbox_import(&mut library, &installed).unwrap(), 0);
        assert_eq!(library.games[0].installed, Some(true));

        merge_game_pass(
            &mut library,
            game_pass::Catalog {
                console_only: Default::default(),
                plans: Default::default(),
                ids: ["9NNM7PKZN3JF".into()].into_iter().collect(),
                games: Vec::new(),
            },
        )
        .unwrap();
        assert!(matches!(
            library.games[0].target,
            Target::XboxStore {
                game_pass: false,
                ..
            }
        ));
        assert!(library.games[0].favorite);
        assert_eq!(library.games[0].last_launched, Some(42));
        assert_eq!(library.games[0].handle(), handle);
        assert_eq!(library.games.len(), 1);

        let mut legacy = library.clone();
        legacy.games[0].target = Target::GamePass {
            product_id: product_id.to_ascii_lowercase(),
        };
        assert_eq!(merge_game_pass(&mut legacy, catalog()).unwrap(), 0);
        assert_eq!(legacy.games.len(), 1);
        assert_eq!(legacy.games[0].handle(), handle);
        assert!(legacy.games[0].favorite);
        assert_eq!(legacy.games[0].name, "Custom title");

        let mut fresh = Library::default();
        merge_game_pass(&mut fresh, catalog()).unwrap();
        assert_eq!(fresh.games[0].installed, Some(false));
        assert_eq!(merge_xbox_import(&mut fresh, &installed).unwrap(), 0);
        assert_eq!(fresh.games[0].installed, Some(true));
        assert_eq!(fresh.games[0].handle(), handle);
    }

    #[test]
    fn account_purchases_stay_visible_independent_of_game_pass_and_keep_metadata() {
        let mut library = Library::default();
        let product = || game_pass::Product {
            console_only: false,
            id: "9P8LR42PTRGJ".into(),
            name: "Example".into(),
            package_families: vec!["example_pc".into()],
        };
        merge_xbox_purchases(&mut library, vec![product()]).unwrap();
        let game = &mut library.games[0];
        assert_eq!(game.installed, Some(false));
        game.favorite = true;
        game.name = "My Example".into();
        merge_game_pass(
            &mut library,
            game_pass::Catalog {
                console_only: Default::default(),
                ids: ["9P8LR42PTRGJ".into()].into_iter().collect(),
                games: vec![product()],
                plans: Default::default(),
            },
        )
        .unwrap();
        assert_eq!(library.games.len(), 1);
        assert!(matches!(
            library.games[0].target,
            Target::XboxStore {
                account_owned: true,
                game_pass: true,
                ..
            }
        ));
        merge_owned_products(&mut library, Vec::new(), false).unwrap();
        assert!(matches!(
            library.games[0].target,
            Target::XboxStore {
                account_owned: true,
                ..
            }
        ));
        merge_xbox_purchases(&mut library, Vec::new()).unwrap();
        assert!(matches!(
            library.games[0].target,
            Target::XboxStore {
                account_owned: false,
                game_pass: true,
                ..
            }
        ));
        assert!(library.games[0].favorite);
        assert_eq!(library.games[0].name, "My Example");
    }

    #[test]
    fn game_pass_refresh_updates_plan_membership_without_replacing_saved_games() {
        let id = "9P8LR42PTRGJ";
        let mut library = Library::default();
        merge_game_pass(
            &mut library,
            game_pass::Catalog {
                console_only: Default::default(),
                plans: [(
                    id.into(),
                    vec![game_pass::Plan::Pc, game_pass::Plan::Ultimate],
                )]
                .into_iter()
                .collect(),
                ids: [id.into()].into_iter().collect(),
                games: vec![game_pass::Product {
                    console_only: false,
                    id: id.into(),
                    name: "Catalog title".into(),
                    package_families: vec!["example_pc".into()],
                }],
            },
        )
        .unwrap();
        library.games[0].name = "Custom title".into();

        assert_eq!(
            merge_game_pass(
                &mut library,
                game_pass::Catalog {
                    console_only: Default::default(),
                    plans: [(id.into(), vec![game_pass::Plan::Ultimate])]
                        .into_iter()
                        .collect(),
                    ids: [id.into()].into_iter().collect(),
                    games: Vec::new(),
                }
            )
            .unwrap(),
            0
        );
        assert_eq!(library.games[0].name, "Custom title");
        assert!(matches!(&library.games[0].target, Target::XboxStore {
            game_pass: true, game_pass_plans, ..
        } if game_pass_plans == &[game_pass::Plan::Ultimate]));
    }

    #[test]
    fn fixes_only_unedited_placeholder_installations() {
        let mut scan = xbox::ImportResult {
            games: vec![xbox::XboxGame {
                name: "Local".into(),
                package_id: "Example_PC!Game".into(),
                product_id: Some("000000000000".into()),
                install_location: None,
            }],
            warnings: vec![],
        };
        let mut library = Library::default();
        merge_xbox_import(&mut library, &scan).unwrap();
        merge_xbox_purchases(
            &mut library,
            vec![game_pass::Product {
                console_only: false,
                id: "9P8LR42PTRGJ".into(),
                name: "Catalog".into(),
                package_families: vec!["example_pc".into()],
            }],
        )
        .unwrap();
        assert_eq!(library.games.len(), 2);
        scan.games[0].product_id = None;
        let mut edited = library.clone();
        edited.games[0].favorite = true;
        merge_xbox_import(&mut edited, &scan).unwrap();
        assert!(edited.games[0].favorite);
        assert_eq!(edited.games.len(), 2);
        merge_xbox_import(&mut library, &scan).unwrap();
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].installed, Some(true));
        assert_eq!(library.games[0].handle(), "xbox-store:9P8LR42PTRGJ");
    }

    #[test]
    fn console_catalog_is_browse_only_and_distinct_from_ownership() {
        let mut library = Library::default();
        let id = "9P8LR42PTRGJ";
        let product = || game_pass::Product {
            console_only: true,
            id: id.into(),
            name: "Console edition".into(),
            package_families: vec![],
        };
        merge_game_pass(
            &mut library,
            game_pass::Catalog {
                console_only: HashSet::from([id.into()]),
                ids: HashSet::from([id.into()]),
                plans: HashMap::from([(id.into(), vec![game_pass::Plan::Ultimate])]),
                games: vec![product()],
            },
        )
        .unwrap();
        assert!(matches!(
            library.games[0].target,
            Target::XboxStore {
                console_only: true,
                account_owned: false,
                game_pass: true,
                ..
            }
        ));
        assert!(launch::plan(&library.games[0]).is_err());
        merge_xbox_purchases(&mut library, vec![product()]).unwrap();
        assert_eq!(library.games.len(), 1);
        assert!(matches!(
            library.games[0].target,
            Target::XboxStore {
                console_only: true,
                account_owned: true,
                game_pass: true,
                ..
            }
        ));
    }

    #[test]
    fn xbox_store_id_distinguishes_catalog_editions_that_share_one_package() {
        let id = "9P8LR42PTRGJ";
        let other_edition = "9NNM7PKZN3JF";
        let scan = xbox::ImportResult {
            games: vec![xbox::XboxGame {
                name: "Local title".into(),
                package_id: "Example_PC!Game".into(),
                product_id: Some(id.into()),
                install_location: None,
            }],
            warnings: vec![],
        };
        let catalog = || game_pass::Catalog {
            console_only: Default::default(),
            plans: Default::default(),
            ids: [other_edition.into(), id.into()].into_iter().collect(),
            games: [other_edition, id]
                .into_iter()
                .map(|id| game_pass::Product {
                    console_only: false,
                    id: id.into(),
                    name: id.into(),
                    package_families: vec!["example_pc".into()],
                })
                .collect(),
        };

        for catalog_first in [true, false] {
            let mut library = Library::default();
            if catalog_first {
                merge_game_pass(&mut library, catalog()).unwrap();
                merge_xbox_import(&mut library, &scan).unwrap();
            } else {
                merge_xbox_import(&mut library, &scan).unwrap();
                merge_game_pass(&mut library, catalog()).unwrap();
            }
            assert_eq!(library.games.len(), 2);
            assert_eq!(
                library.games[library.index_of(&format!("xbox-store:{id}")).unwrap()].installed,
                Some(true)
            );
            assert_eq!(
                library.games[library
                    .index_of(&format!("xbox-store:{other_edition}"))
                    .unwrap()]
                .installed,
                Some(false)
            );
        }
    }

    #[test]
    fn epic_merge_matches_case_insensitively() {
        let mut library = Library::default();
        library
            .add(Game {
                metadata: Default::default(),
                name: "Fortnite".into(),
                target: Target::Epic {
                    app_name: "Fortnite".into(),
                    catalog_namespace: "fn".into(),
                    catalog_item_id: "abc".into(),
                },
                favorite: false,
                last_launched: None,
                cover: None,
                installed: Some(false),
                hidden: false,
            })
            .unwrap();
        let imported = epic::ImportResult {
            games: vec![epic::EpicGame {
                app_name: "FORTNITE".into(),
                display_name: "Fortnite".into(),
                install_location: Some(PathBuf::from("/games/fn")),
                catalog_namespace: "fn".into(),
                catalog_item_id: "abc".into(),
            }],
            warnings: vec![],
        };
        assert_eq!(merge_epic_import(&mut library, &imported).unwrap(), 0);
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].installed, Some(true));
    }

    #[test]
    fn epic_batch_updates_an_earlier_insert_and_validates_new_rows() {
        let mut library = Library::default();
        let first = epic::EpicGame {
            app_name: "Example".into(),
            display_name: "Original".into(),
            install_location: Some("/games/example".into()),
            catalog_namespace: String::new(),
            catalog_item_id: String::new(),
        };
        let imported = epic::ImportResult {
            games: vec![
                first.clone(),
                epic::EpicGame {
                    app_name: "EXAMPLE".into(),
                    display_name: "Other".into(),
                    install_location: None,
                    catalog_namespace: "ns".into(),
                    catalog_item_id: "item".into(),
                },
            ],
            warnings: vec!["Incomplete scan".into()],
        };
        assert_eq!(merge_epic_import(&mut library, &imported).unwrap(), 1);
        let [game] = library.games.as_slice() else {
            panic!("expected one Epic entry");
        };
        assert_eq!(game.name, first.display_name);
        assert_eq!(game.installed, Some(true));
        assert_eq!(game.metadata.install_root, first.install_location);
        assert!(matches!(
            &game.target,
            Target::Epic { app_name, catalog_namespace, catalog_item_id }
                if app_name == "Example" && catalog_namespace == "ns" && catalog_item_id == "item"
        ));

        let mut invalid = imported;
        invalid.games[1].app_name.clear();
        assert!(merge_epic_import(&mut library, &invalid).is_err());
        assert_eq!(library.games.len(), 1);
    }

    #[test]
    fn backup_validation_rejects_damage_without_side_effects() {
        let good = serde_json::json!({
            "version": 1,
            "library": {"schema_version": 1, "games": []},
            "workspace": Workspace::default(),
            "settings": metadata::Settings::default(),
        });
        let backup = parse_backup(&serde_json::to_string(&good).unwrap()).unwrap();
        assert_eq!(backup.library.games.len(), 0);
        for text in [
            "broken",
            &serde_json::to_string(&serde_json::json!({
                "version": 2, "library": {"schema_version": 1, "games": []},
                "workspace": Workspace::default(), "settings": metadata::Settings::default(),
            }))
            .unwrap(),
            &serde_json::to_string(&serde_json::json!({
                "version": 1,
                "library": {"schema_version": 1, "games": [{"name": "", "target": {"kind": "steam", "app_id": 1}}]},
                "workspace": Workspace::default(), "settings": metadata::Settings::default(),
            }))
            .unwrap(),
        ] {
            assert!(parse_backup(text).is_err());
        }
    }

    #[test]
    fn cover_paths_reject_undecodable_files() {
        let (_tmp, mut library) = exe_library();
        let handle = library.games[0].handle();
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("cover.png");
        fs::write(&bad, "not an image").unwrap();
        assert!(set_cover_local(&mut library, &handle, bad.to_str().unwrap()).is_err());
        assert!(library.games[0].cover.is_none());
    }

    fn noisy_fixture() -> metadata::UiThumbnail {
        // Gradient plus noise so JPEG/PNG sizes differ like photo art.
        let (w, h) = (96u32, 144u32);
        let mut pixels = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                let v = (x.wrapping_mul(7).wrapping_add(y.wrapping_mul(13))) as u8;
                pixels.extend([v, v.wrapping_add(x as u8), v.wrapping_add(y as u8)]);
            }
        }
        let mut png = Vec::new();
        {
            use image::ImageEncoder;
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(&pixels, w, h, image::ExtendedColorType::Rgb8)
                .unwrap();
        }
        metadata::ui_thumbnail_from_bytes(&png).unwrap()
    }

    #[test]
    fn thumbnails_encode_jpeg_for_covers_and_png_for_logos() {
        let thumb = noisy_fixture();
        let (mime, jpg) = encode_thumbnail(&thumb, "cover").unwrap();
        assert_eq!(mime, "image/jpeg");
        assert!(jpg.starts_with(&[0xFF, 0xD8]), "JPEG magic");
        let (mime, png) = encode_thumbnail(&thumb, "logo").unwrap();
        assert_eq!(mime, "image/png");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "PNG magic");
        assert!(
            jpg.len() < png.len(),
            "photo art travels smaller as JPEG ({} vs {})",
            jpg.len(),
            png.len()
        );
    }

    #[test]
    fn thumbnail_cache_hits_evicts_oldest_and_tracks_file_state() {
        let dir = tempfile::tempdir().unwrap();
        let art = dir.path().join("cover.png");
        fs::write(&art, vec![0u8; 100]).unwrap();
        let key = ThumbKey::for_file("steam:1", "cover", &art).unwrap();
        assert_eq!(key, ThumbKey::for_file("steam:1", "cover", &art).unwrap());
        fs::write(&art, vec![0u8; 200]).unwrap();
        assert_ne!(key, ThumbKey::for_file("steam:1", "cover", &art).unwrap());

        let dto = |n: u32| ThumbnailDto {
            width: n,
            height: n,
            mime: "image/jpeg".into(),
            image_base64: n.to_string(),
        };
        let mut cache = ThumbCache::new(2);
        let k1 = key.clone();
        let mut k2 = key.clone();
        k2.handle = "steam:2".into();
        let mut k3 = key.clone();
        k3.handle = "steam:3".into();
        cache.insert(k1.clone(), dto(1));
        cache.insert(k2.clone(), dto(2));
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get(&k1).unwrap().width, 1);
        cache.insert(k3.clone(), dto(3));
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&k1).is_none(), "oldest evicts first");
        assert_eq!(cache.get(&k2).unwrap().width, 2);
        assert_eq!(cache.get(&k3).unwrap().width, 3);
        cache.insert(k2.clone(), dto(22));
        assert_eq!(cache.len(), 2, "re-insert replaces without growing");
        assert_eq!(cache.get(&k2).unwrap().width, 22);
    }

    #[test]
    fn physical_copies_save_edit_delete_and_survive_backup() {
        let mut library = Library::default();
        let saved = save_editor_game(
            &mut library,
            None,
            Game {
                metadata: Default::default(),
                name: "Chrono Trigger".into(),
                target: Target::Physical {
                    id: "ABC-123".into(),
                    platform: "Super Nintendo".into(),
                    format: "Cartridge".into(),
                },
                favorite: false,
                last_launched: None,
                cover: None,
                installed: None,
                hidden: false,
            },
        )
        .unwrap();
        assert_eq!(saved.handle(), "physical:abc-123");
        assert_eq!(saved.installed, None);
        // Store entries still require imports.
        assert!(
            save_editor_game(
                &mut library,
                None,
                Game {
                    target: Target::Steam { app_id: 10 },
                    ..saved.clone()
                },
            )
            .is_err()
        );

        // Concurrent favorite/metadata edits survive a platform correction,
        // and the catalogue ID never changes.
        let handle = saved.handle();
        library.games[0].favorite = true;
        library.games[0].metadata.description = "Arrived while editing".into();
        let mut edited = saved.clone();
        edited.name = "Chrono Trigger (box wear)".into();
        edited.target = Target::Physical {
            id: "different-id".into(),
            platform: "SNES".into(),
            format: "Boxed".into(),
        };
        let updated = save_editor_game(&mut library, Some(&handle), edited).unwrap();
        assert_eq!(updated.handle(), handle, "catalogue ID is stable");
        assert!(updated.favorite);
        assert_eq!(updated.metadata.description, "Arrived while editing");
        assert!(matches!(&updated.target, Target::Physical { platform, .. } if platform == "SNES"));

        // Switching a physical entry to a store target is rejected.
        let mut hijack = updated.clone();
        hijack.target = Target::Steam { app_id: 10 };
        assert!(save_editor_game(&mut library, Some(&handle), hijack).is_err());

        // Physical copies delete instead of hiding, like executables.
        let outcome = remove_game(&mut library, &handle).unwrap();
        assert!(outcome.removed && !outcome.hidden);
        assert!(library.index_of(&handle).is_none());

        // Backup round-trips physical records with validation.
        let mut library = Library::default();
        add_physical_game(
            &mut library,
            "Chrono Trigger",
            "abc-123",
            "Super Nintendo",
            "Cartridge",
        )
        .unwrap();
        assert!(add_physical_game(&mut library, "Copy", "ABC-123", "SNES", "Loose").is_err());
        assert!(add_physical_game(&mut library, "Bad", "no spaces!", "SNES", "Loose").is_err());
        let backup = BackupFile {
            version: 1,
            library,
            workspace: Workspace::default(),
            settings: metadata::Settings::default(),
        };
        let parsed = parse_backup(&serde_json::to_string(&backup).unwrap()).unwrap();
        assert_eq!(parsed.library.games.len(), 1);
        assert_eq!(parsed.library.games[0].handle(), "physical:abc-123");
        let dir = tempfile::tempdir().unwrap();
        restore_backup_files(dir.path(), &parsed).unwrap();
        assert_eq!(
            Library::load(&dir.path().join("library.json")).unwrap(),
            parsed.library
        );
    }
}

// ---------------------------------------------------------------------------
// Tauri bridge (desktop feature only)
// ---------------------------------------------------------------------------

#[cfg(feature = "desktop")]
pub use bridge::*;
#[cfg(feature = "desktop")]
mod bridge {
    use super::*;
    use crate::{launch::LaunchPlan, store_cache};
    use std::{
        fs,
        path::Path,
        sync::Mutex,
        time::{SystemTime, UNIX_EPOCH},
    };
    use tauri::State;

    fn fail(error: impl std::fmt::Display) -> String {
        format!("{error:#}")
    }

    /// Paths for every on-disk file. The data directory is exactly
    /// `ProjectDirs::from("", "", "TheLauncher")`, unchanged from before.
    #[derive(Clone, Debug)]
    pub struct AppPaths {
        pub data_dir: PathBuf,
        pub library: PathBuf,
        pub workspace: PathBuf,
        pub settings: PathBuf,
        pub artwork: PathBuf,
    }

    impl AppPaths {
        pub fn new(data_dir: PathBuf) -> Self {
            Self {
                library: data_dir.join("library.json"),
                workspace: data_dir.join("workspace.json"),
                settings: data_dir.join("metadata.json"),
                artwork: data_dir.join("artwork"),
                data_dir,
            }
        }
    }

    struct StateInner {
        library: Library,
        workspace: Workspace,
        settings: metadata::Settings,
        startup_warnings: Vec<String>,
    }

    /// Shared Tauri state. Every command clones under a short lock and does
    /// IO/network inside `spawn_blocking`, never while the mutex is held.
    /// Decoded thumbnails live in `thumb_cache` so scrolling back over art
    /// never re-pays the hundreds of milliseconds a decode costs.
    pub struct AppState {
        pub paths: AppPaths,
        inner: Mutex<StateInner>,
        launch_gate: tauri::async_runtime::Mutex<()>,
        write_gate: tauri::async_runtime::Mutex<()>,
        // A download can be on disk before its library reference is committed.
        artwork_gate: tauri::async_runtime::RwLock<()>,
        thumb_cache: Mutex<ThumbCache>,
        xbox_sign_in:
            tauri::async_runtime::Mutex<Option<std::sync::Arc<crate::xbox_account::SignIn>>>,
    }

    /// Load persisted state at startup. A damaged or future `library.json`
    /// is fatal and the file is never overwritten; damaged workspace or
    /// settings files fall back to temporary defaults with a warning, and
    /// their files are left unchanged until an explicit save.
    pub fn load_app_state(data_dir: &Path) -> Result<AppState> {
        let paths = AppPaths::new(data_dir.to_path_buf());
        let mut library = Library::load(&paths.library)
            .with_context(|| format!("Unable to load {}", paths.library.display()))?;
        if let Ok(root) = steam::installation_path()
            && let Some(activity) = steam::local_activity(&root)
        {
            apply_steam_activity(&mut library, &activity);
        }
        // A prior run cannot own a live child handle. Ignore stale PID tokens.
        for game in &mut library.games {
            for session in &mut game.metadata.activity.sessions {
                session.token = None;
            }
        }
        let mut startup_warnings = Vec::new();
        let workspace = match Workspace::load(&paths.workspace) {
            Ok(workspace) => workspace,
            Err(error) => {
                startup_warnings.push(format!(
                    "Workspace unavailable ({error:#}); using a temporary default"
                ));
                Workspace::default()
            }
        };
        let settings = match metadata::Settings::load(&paths.settings) {
            Ok(settings) => settings,
            Err(error) => {
                startup_warnings.push(format!(
                    "Metadata settings unavailable ({error:#}); using temporary defaults"
                ));
                metadata::Settings::default()
            }
        };
        Ok(AppState {
            paths,
            launch_gate: tauri::async_runtime::Mutex::new(()),
            write_gate: tauri::async_runtime::Mutex::new(()),
            artwork_gate: tauri::async_runtime::RwLock::new(()),
            thumb_cache: Mutex::new(ThumbCache::new(256)),
            xbox_sign_in: tauri::async_runtime::Mutex::new(None),
            inner: Mutex::new(StateInner {
                library,
                workspace,
                settings,
                startup_warnings,
            }),
        })
    }

    impl AppState {
        pub fn startup_warnings(&self) -> Vec<String> {
            self.inner
                .lock()
                .map(|inner| inner.startup_warnings.clone())
                .unwrap_or_default()
        }
    }

    fn snapshot(state: &AppState) -> Result<(Library, AppPaths), String> {
        let inner = state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?;
        Ok((inner.library.clone(), state.paths.clone()))
    }

    async fn persist_library_result<T: Send + 'static>(
        state: &AppState,
        edit: impl FnOnce(&mut Library) -> Result<T> + Send + 'static,
    ) -> Result<(Library, T), String> {
        persist_library_with(state, edit, |next| (next.clone(), next)).await
    }

    async fn persist_library_with<T: Send + 'static, R>(
        state: &AppState,
        edit: impl FnOnce(&mut Library) -> Result<T> + Send + 'static,
        split: impl FnOnce(Library) -> (Library, R),
    ) -> Result<(R, T), String> {
        let _write = state.write_gate.lock().await;
        let (snapshot, paths) = snapshot(state)?;
        let (next, result) =
            tauri::async_runtime::spawn_blocking(move || -> Result<(Library, T)> {
                let mut next = snapshot;
                let result = next.change(&paths.library, edit)?;
                Ok((next, result))
            })
            .await
            .map_err(|error| format!("Background task failed: {error}"))?
            .map_err(fail)?;
        let mut inner = state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?;
        let (published, output) = split(next);
        inner.library = published;
        Ok((output, result))
    }

    async fn persist_library(
        state: &AppState,
        edit: impl FnOnce(&mut Library) -> Result<()> + Send + 'static,
    ) -> Result<Library, String> {
        persist_library_result(state, edit)
            .await
            .map(|(library, ())| library)
    }

    fn settled_now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn opt_input(value: Option<String>) -> Option<String> {
        value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    // --- Library queries (memory-only) ---

    #[tauri::command]
    pub fn library_load(state: State<'_, AppState>) -> Result<Vec<Game>, String> {
        state
            .inner
            .lock()
            .map(|inner| inner.library.games.clone())
            .map_err(|_| "Application state is unavailable".to_string())
    }

    #[tauri::command]
    pub fn startup_warnings(state: State<'_, AppState>) -> Vec<String> {
        state
            .inner
            .lock()
            .map(|inner| inner.startup_warnings.clone())
            .unwrap_or_default()
    }

    #[tauri::command]
    pub async fn library_save_game(
        state: State<'_, AppState>,
        game: Game,
        original: Option<String>,
    ) -> Result<Game, String> {
        persist_library_result(&state, move |library| {
            save_editor_game(library, original.as_deref(), game)
        })
        .await
        .map(|(_, game)| game)
    }

    // --- Validated transactional edits ---

    #[tauri::command]
    pub async fn library_set_favorite(
        state: State<'_, AppState>,
        handle: String,
        favorite: bool,
    ) -> Result<Game, String> {
        let lookup = handle.clone();
        let ((), game) = persist_library_with(
            &state,
            move |library| set_favorite(library, &handle, favorite),
            |next| (next, ()),
        )
        .await?;
        // A legacy Xbox package handle can resolve for editing but fail the exact lookup.
        (game.handle() == lookup)
            .then_some(game)
            .context("That game is no longer in the library")
            .map_err(fail)
    }

    #[tauri::command]
    pub async fn library_set_hidden(
        state: State<'_, AppState>,
        handle: String,
        hidden: bool,
    ) -> Result<Game, String> {
        let lookup = handle.clone();
        let next = persist_library(&state, move |library| {
            set_hidden(library, &handle, hidden)?;
            Ok(())
        })
        .await?;
        next.games
            .into_iter()
            .find(|game| game.handle() == lookup)
            .context("That game is no longer in the library")
            .map_err(fail)
    }

    #[tauri::command]
    pub async fn library_remove(
        state: State<'_, AppState>,
        handle: String,
    ) -> Result<RemoveOutcome, String> {
        let _write = state.write_gate.lock().await;
        let (snapshot, paths) = snapshot(&state)?;
        let outcome =
            tauri::async_runtime::spawn_blocking(move || -> Result<(Library, RemoveOutcome)> {
                let mut next = snapshot;
                let outcome = remove_game(&mut next, &handle)?;
                next.save(&paths.library)?;
                Ok((next, outcome))
            })
            .await
            .map_err(|error| format!("Background task failed: {error}"))?
            .map_err(fail)?;
        state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?
            .library = outcome.0.clone();
        Ok(outcome.1)
    }

    // --- Covers and artwork ---

    #[tauri::command]
    pub async fn cover_set_local(
        state: State<'_, AppState>,
        handle: String,
        path: String,
    ) -> Result<Game, String> {
        let lookup = handle.clone();
        let next = persist_library(&state, move |library| {
            set_cover_local(library, &handle, &path)?;
            Ok(())
        })
        .await?;
        next.games
            .into_iter()
            .find(|game| game.handle() == lookup)
            .context("That game is no longer in the library")
            .map_err(fail)
    }

    #[tauri::command]
    pub async fn cover_remove(state: State<'_, AppState>, handle: String) -> Result<Game, String> {
        let lookup = handle.clone();
        let next = persist_library(&state, move |library| {
            clear_cover(library, &handle)?;
            Ok(())
        })
        .await?;
        next.games
            .into_iter()
            .find(|game| game.handle() == lookup)
            .context("That game is no longer in the library")
            .map_err(fail)
    }

    /// Bounded artwork thumbnail for the frontend. Reads only the stored
    /// cover/background/logo path and decodes through the shared limits;
    /// missing art yields `None`. Decoded results are cached per file state, so
    /// scrolling back over art costs one mutex lookup instead of a decode.
    #[tauri::command]
    pub async fn artwork_thumbnail(
        state: State<'_, AppState>,
        handle: String,
        kind: String,
    ) -> Result<Option<ThumbnailDto>, String> {
        let game = {
            let inner = state
                .inner
                .lock()
                .map_err(|_| "Application state is unavailable".to_string())?;
            inner
                .library
                .games
                .iter()
                .find(|game| game.handle() == handle)
                .context("That game is no longer in the library")
                .map_err(fail)?
                .clone()
        };
        let _artwork = state.artwork_gate.read().await;
        let mut path = artwork_path(&game, &kind).map_err(fail)?;
        if kind == "cover"
            && path.is_none()
            && !game.hidden
            && !game.metadata.generated_cover
            && let Some(url) = game.metadata.store_cover
        {
            let settings = settings_load(state.clone())?;
            if settings.automatic && settings.download_cover {
                let cache = state.paths.artwork.clone();
                path = Some(
                    tauri::async_runtime::spawn_blocking(move || {
                        metadata::Provider::new()?.download(
                            &metadata::ImageChoice {
                                label: String::new(),
                                url,
                                source: "Store".into(),
                            },
                            &cache,
                        )
                    })
                    .await
                    .map_err(fail)?
                    .map_err(fail)?,
                );
            }
        }
        let Some(path) = path else { return Ok(None) };
        let key = ThumbKey::for_file(&handle, &kind, &path).map_err(fail)?;
        if let Some(hit) = state
            .thumb_cache
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?
            .get(&key)
        {
            return Ok(Some(hit));
        }
        let fresh = tauri::async_runtime::spawn_blocking(move || -> Result<ThumbnailDto> {
            let thumb = metadata::ui_thumbnail_from_file(&path)?;
            let (mime, bytes) = encode_thumbnail(&thumb, &kind)?;
            use base64::Engine as _;
            Ok(ThumbnailDto {
                width: thumb.width,
                height: thumb.height,
                mime,
                image_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
            })
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        state
            .thumb_cache
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?
            .insert(key, fresh.clone());
        Ok(Some(fresh))
    }

    #[tauri::command]
    pub async fn artwork_preview(
        state: State<'_, AppState>,
        choice: ImageChoiceDto,
    ) -> Result<ThumbnailDto, String> {
        let _artwork = state.artwork_gate.read().await;
        let cache = state.paths.artwork.clone();
        tauri::async_runtime::spawn_blocking(move || -> Result<ThumbnailDto> {
            let client = metadata::Provider::new()?;
            let path = client.download(
                &metadata::ImageChoice {
                    label: choice.label,
                    url: choice.url,
                    source: choice.source,
                },
                &cache,
            )?;
            let thumb = metadata::ui_thumbnail_from_file(&path)?;
            use base64::Engine as _;
            use image::ImageEncoder;
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png).write_image(
                &thumb.rgba,
                thumb.width,
                thumb.height,
                image::ExtendedColorType::Rgba8,
            )?;
            Ok(ThumbnailDto {
                width: thumb.width,
                height: thumb.height,
                mime: "image/png".to_string(),
                image_base64: base64::engine::general_purpose::STANDARD.encode(&png),
            })
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)
    }

    // --- Launch ---

    /// Refresh counters only. Opening a Steam client must not trigger a library import.
    #[tauri::command]
    pub async fn steam_activity_refresh(state: State<'_, AppState>) -> Result<bool, String> {
        let activity = tauri::async_runtime::spawn_blocking(|| {
            steam::installation_path()
                .ok()
                .and_then(|root| steam::local_activity(&root))
        })
        .await
        .map_err(fail)?;
        let Some(activity) = activity else {
            return Ok(false);
        };
        let _write = state.write_gate.lock().await;
        let mut inner = state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?;
        // As on startup, Steam is the source of truth. Update in memory and
        // include the counters in the next normal library save or backup.
        let mut changed = false;
        for game in &mut inner.library.games {
            let previous = (game.metadata.playtime_seconds, game.last_launched);
            apply_steam_game_activity(game, &activity);
            changed |= previous != (game.metadata.playtime_seconds, game.last_launched);
        }
        Ok(changed)
    }

    #[tauri::command]
    pub async fn game_activity(
        state: State<'_, AppState>,
        handle: String,
        progress: crate::activity::Progress,
        minutes: Option<u32>,
    ) -> Result<(), String> {
        persist_library(&state, move |library| {
            let index = library
                .index_of(&handle)
                .context("Game no longer in the library")?;
            crate::activity::update(&mut library.games[index], progress, minutes, settled_now())
        })
        .await
        .map(|_| ())
    }

    #[tauri::command]
    pub async fn game_launch(
        app: tauri::AppHandle,
        state: State<'_, AppState>,
        handle: String,
    ) -> Result<LaunchReport, String> {
        let game = {
            let inner = state
                .inner
                .lock()
                .map_err(|_| "Application state is unavailable".to_string())?;
            inner
                .library
                .index_of(&handle)
                .map(|index| inner.library.games[index].clone())
                .context("That game is no longer in the library")
                .map_err(fail)?
        };
        let _launch = state.launch_gate.lock().await;
        let installation = launch::is_install(&game);
        let (dispatched, child) = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
            let plan = launch::plan(&game)?;
            let label = match &plan {
                LaunchPlan::Executable { path, .. } => path.to_string_lossy().into_owned(),
                LaunchPlan::Battlenet(uri)
                | LaunchPlan::Ubisoft(uri)
                | LaunchPlan::Steam(uri)
                | LaunchPlan::Epic(uri)
                | LaunchPlan::XboxStore(uri) => uri.clone(),
                LaunchPlan::Xbox(moniker) => moniker.clone(),
                LaunchPlan::GamePass(uri) => uri.clone(),
            };
            Ok((label, launch::launch(&game)?))
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        if installation {
            return Ok(LaunchReport {
                launched: false,
                dispatched,
            });
        }
        let now = settled_now();
        let running = child.map(|child| {
            crate::activity::time_process(child, move |session, result| {
                use tauri::{Emitter, Manager};
                let result = tauri::async_runtime::block_on(async {
                    let seconds = result.map_err(fail)?;
                    let state = app.state::<AppState>();
                    let _launch = state.launch_gate.lock().await;
                    persist_library(&state, move |library| {
                        // A rename or path edit can change the handle during play.
                        for game in &mut library.games {
                            if game.metadata.activity.finish(&session, seconds) {
                                break;
                            }
                        }
                        Ok(())
                    })
                    .await
                });
                let _ = app.emit("activity-updated", result.err());
            })
        });
        let launch_token = running.as_ref().map(|(token, _)| token.clone());
        persist_library(&state, move |library| {
            let index = library
                .index_of(&handle)
                .context("That game is no longer in the library")?;
            crate::activity::launched(&mut library.games[index], now, launch_token);
            Ok(())
        })
        .await
        .map_err(|error| format!("Game started, but the activity did not save: {error}"))?;
        if let Some((_, tx)) = running {
            let _ = tx.send(());
        }
        Ok(LaunchReport {
            launched: true,
            dispatched,
        })
    }

    #[cfg(windows)]
    pub fn start_monitor(app: tauri::AppHandle) {
        use std::time::{Duration, Instant};
        use tauri::{Emitter, Manager};
        std::thread::spawn(move || {
            let mut monitor = crate::monitor::Monitor::default();
            let mut last = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let state = app.state::<AppState>();
                let enabled = state
                    .inner
                    .lock()
                    .is_ok_and(|i| i.settings.track_external && !i.library.games.is_empty());
                let _launch = tauri::async_runtime::block_on(state.launch_gate.lock());
                let found = if enabled {
                    let Some(images) = crate::monitor::images() else {
                        continue;
                    };
                    let Ok(inner) = state.inner.lock() else { break };
                    crate::monitor::matches(&inner.library, &images)
                } else {
                    Default::default()
                };
                let mut next = monitor.clone();
                let changes = next.sample(found, settled_now(), last.elapsed().as_secs());
                if !changes.is_empty() {
                    let result =
                        tauri::async_runtime::block_on(persist_library(&state, move |library| {
                            for change in changes {
                                change.apply(library)
                            }
                            Ok(())
                        }));
                    let failed = result.is_err();
                    let _ = app.emit("activity-updated", result.err());
                    if failed {
                        continue;
                    }
                }
                monitor = next;
                last = Instant::now();
            }
        });
    }

    // --- Store imports (blocking scans off the async runtime) ---

    #[tauri::command]
    pub async fn import_installed_store(
        state: State<'_, AppState>,
        store: crate::installed_stores::Store,
    ) -> Result<ImportReport, String> {
        let scan =
            tauri::async_runtime::spawn_blocking(move || crate::installed_stores::discover(store))
                .await
                .map_err(fail)?
                .map_err(fail)?;
        let (library, (added, warnings)) = persist_library_result(&state, move |library| {
            let added = scan.merge(library, store)?;
            Ok((added, scan.warnings))
        })
        .await?;
        Ok(ImportReport {
            added,
            warnings,
            total: library.games.len(),
            ownership_updated_ms: None,
        })
    }

    #[tauri::command]
    pub async fn import_steam(
        state: State<'_, AppState>,
        input: SteamImportInput,
    ) -> Result<ImportReport, String> {
        let options = steam::ImportOptions {
            root: opt_input(input.root).map(PathBuf::from),
            account_id: opt_input(input.account_id),
            api_key: opt_input(input.api_key),
        };
        let imported = tauri::async_runtime::spawn_blocking(|| steam::import(options))
            .await
            .map_err(|error| format!("Background task failed: {error}"))?
            .map_err(fail)?;
        let warnings = imported.warnings.clone();
        let _write = state.write_gate.lock().await;
        let (snapshot, paths) = snapshot(&state)?;
        let (next, added) =
            tauri::async_runtime::spawn_blocking(move || -> Result<(Library, usize)> {
                let mut next = snapshot;
                let added = merge_steam_import(&mut next, &imported)?;
                next.save(&paths.library)?;
                Ok((next, added))
            })
            .await
            .map_err(|error| format!("Background task failed: {error}"))?
            .map_err(fail)?;
        let total = next.games.len();
        state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?
            .library = next;
        Ok(ImportReport {
            ownership_updated_ms: None,
            added,
            warnings,
            total,
        })
    }

    #[tauri::command]
    pub async fn import_epic(
        state: State<'_, AppState>,
        input: EpicImportInput,
    ) -> Result<ImportReport, String> {
        let options = epic::ImportOptions {
            manifest_dir: opt_input(input.manifest_dir).map(PathBuf::from),
        };
        let settings = settings_load(state.clone())?;
        let cache_dir = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("com.epicgames.eglv2"));
        let cache = tauri::async_runtime::spawn_blocking(move || -> Result<store_cache::Cache> {
            if options.manifest_dir.is_none()
                && let Some(root) = cache_dir
                && root.join("cache/prod/account").is_dir()
            {
                return store_cache::epic_cache(&root)
                    .context("Cannot load Epic library. Open Epic and refresh its library");
            }
            Ok(store_cache::Cache::from_epic(epic::import(options)?))
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        let warnings = cache.epic.warnings.clone();
        let (next, added) = persist_library_result(&state, move |library| {
            let added = merge_epic_import(library, &cache.epic)?;
            cache.apply(library, &settings);
            Ok(added)
        })
        .await?;
        Ok(ImportReport {
            ownership_updated_ms: None,
            added,
            warnings,
            total: next.games.len(),
        })
    }

    #[tauri::command]
    pub async fn import_xbox(
        state: State<'_, AppState>,
        input: XboxImportInput,
    ) -> Result<ImportReport, String> {
        let options = xbox::ImportOptions {
            appx_json: opt_input(input.appx_json).map(PathBuf::from),
            raw_appx_json: None,
        };
        let settings = settings_load(state.clone())?;
        let known = snapshot(&state)?
            .0
            .games
            .into_iter()
            .filter_map(|game| match game.target {
                Target::XboxStore { product_id, .. }
                | Target::Xbox {
                    product_id: Some(product_id),
                    ..
                } => Some(product_id.to_ascii_uppercase()),
                _ => None,
            })
            .collect();
        let (imported, mut cache, warnings) =
            tauri::async_runtime::spawn_blocking(move || -> Result<_> {
                let local = options.appx_json.is_none();
                let imported = match xbox::import(options) {
                    Err(e) if local => xbox::ImportResult {
                        warnings: vec![format!("Xbox installation scan failed: {e}")],
                        ..Default::default()
                    },
                    result => result?,
                };
                let mut cache = store_cache::Cache::default();
                let mut warnings = imported.warnings.clone();
                if local && let Some(path) = store_cache::xbox_path() {
                    match store_cache::xbox_cache(&path, known) {
                        Ok(data) => cache = data,
                        Err(e) => warnings.push(format!(
                            "Xbox cache unavailable ({e}). Use Sync Xbox purchases."
                        )),
                    }
                }
                if input.resolve_products
                    && let Err(e) = cache.resolve_products()
                {
                    warnings.push(format!("Some Xbox products could not be verified: {e}"));
                }
                Ok((imported, cache, warnings))
            })
            .await
            .map_err(|error| format!("Background task failed: {error}"))?
            .map_err(fail)?;
        let ownership_updated_ms = cache.ownership_updated_ms;
        let (next, added) = persist_library_result(&state, move |library| {
            let added = merge_xbox_import(library, &imported)?;
            let owned = merge_owned_products(library, std::mem::take(&mut cache.owned), false)?;
            cache.apply(library, &settings);
            Ok(added + owned)
        })
        .await?;
        Ok(ImportReport {
            ownership_updated_ms,
            added,
            warnings,
            total: next.games.len(),
        })
    }

    #[tauri::command]
    pub async fn xbox_owned_begin(state: State<'_, AppState>) -> Result<String, String> {
        let mut current = state.xbox_sign_in.lock().await;
        if current.is_some() {
            return Err("An Xbox sign-in is already in progress".into());
        }
        let sign_in = tauri::async_runtime::spawn_blocking(|| -> Result<_> {
            let sign_in = crate::xbox_account::SignIn::start()?;
            open::that_detached(format!(
                "https://www.microsoft.com/link?otc={}",
                sign_in.user_code()
            ))
            .context("Cannot open Microsoft sign-in")?;
            Ok(sign_in)
        })
        .await
        .map_err(fail)?
        .map_err(fail)?;
        let code = sign_in.user_code().to_owned();
        *current = Some(std::sync::Arc::new(sign_in));
        Ok(code)
    }

    #[tauri::command]
    pub async fn xbox_owned_cancel(state: State<'_, AppState>) -> Result<(), String> {
        if let Some(sign_in) = state.xbox_sign_in.lock().await.take() {
            sign_in.cancel();
        }
        Ok(())
    }

    #[tauri::command]
    pub async fn xbox_owned_finish(
        state: State<'_, AppState>,
        code: String,
        market: String,
        language: String,
    ) -> Result<(usize, usize, String), String> {
        let sign_in = state
            .xbox_sign_in
            .lock()
            .await
            .as_ref()
            .filter(|sign_in| sign_in.user_code() == code)
            .cloned()
            .ok_or_else(|| "Start Xbox sign-in again".to_owned())?;
        let mut candidates: std::collections::HashSet<_> = snapshot(&state)?
            .0
            .games
            .into_iter()
            .filter_map(|game| match game.target {
                Target::XboxStore {
                    product_id,
                    account_owned,
                    ..
                } if account_owned
                    || game.installed == Some(true)
                    || game.metadata.achievements.is_some() =>
                {
                    Some(product_id.to_ascii_uppercase())
                }
                Target::Xbox {
                    product_id: Some(product_id),
                    ..
                } => Some(product_id.to_ascii_uppercase()),
                _ => None,
            })
            .collect();
        let pending = sign_in.clone();
        let imported = tauri::async_runtime::spawn_blocking(move || {
            let market = game_pass::market_from_system(market);
            pending.import(&market, &language, |products| {
                candidates.extend(products.iter().map(|p| p.id.clone()));
                store_cache::catalog_details(candidates)
                    .unwrap_or_default()
                    .activity_titles()
            })
        })
        .await;
        let mut current = state.xbox_sign_in.lock().await;
        if !current
            .as_ref()
            .is_some_and(|current| std::sync::Arc::ptr_eq(current, &sign_in))
        {
            return Err("Xbox sign-in cancelled".into());
        }
        *current = None;
        let (products, history) = imported.map_err(fail)?.map_err(fail)?;
        let count = products.len();
        let settings = settings_load(state.clone())?;
        let mut messages = history.warnings.clone();
        let returned = history.seconds.len();
        let (_, updated) = persist_library_result(&state, move |library| {
            merge_xbox_purchases(library, products)?;
            let ids = library
                .games
                .iter()
                .filter_map(|game| match &game.target {
                    Target::XboxStore { product_id, .. }
                    | Target::Xbox {
                        product_id: Some(product_id),
                        ..
                    } => Some(product_id.to_ascii_uppercase()),
                    _ => None,
                })
                .collect();
            let details = store_cache::catalog_details(ids).unwrap_or_default();
            details.apply(library, &settings);
            Ok(details.apply_history(library, &history))
        })
        .await?;
        if updated == 0 && returned > 0 {
            messages.push(format!(
                "Xbox returned {returned} playtimes but none matched this library"
            ));
        }
        Ok((count, updated, messages.join(". ")))
    }

    #[tauri::command]
    pub async fn import_game_pass(
        state: State<'_, AppState>,
        market: String,
        language: String,
        force: bool,
        market_override: Option<String>,
    ) -> Result<bool, String> {
        let cache_file = state.paths.data_dir.join("game-pass-plan-catalog.txt");
        let known_products: std::collections::HashSet<_> = state
            .inner
            .lock()
            .map_err(fail)?
            .library
            .games
            .iter()
            .filter_map(|game| match &game.target {
                Target::XboxStore { product_id, .. } => Some(product_id.to_ascii_uppercase()),
                _ => None,
            })
            .collect();
        let cache_path = cache_file.clone();
        let fetched = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
            let market = match market_override {
                Some(code) if code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()) => {
                    code
                }
                Some(_) => bail!("Invalid Game Pass market"),
                None => game_pass::market_from_system(market),
            };
            let cache_key = format!("pc+console/{market}/{language}");
            let same_market =
                !force && fs::read_to_string(&cache_path).is_ok_and(|value| value == cache_key);
            if same_market
                && !known_products.is_empty()
                && fs::metadata(&cache_path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age < std::time::Duration::from_secs(24 * 60 * 60))
            {
                return Ok(None);
            }
            let known_products = if same_market {
                known_products
            } else {
                Default::default()
            };
            game_pass::fetch(&market, &language, &known_products)
                .map(|catalog| Some((catalog, cache_key)))
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        let Some((catalog, cache_key)) = fetched else {
            return Ok(false);
        };
        let settings = settings_load(state.clone())?;
        persist_library_result(&state, move |library| {
            let details = store_cache::catalog_details(catalog.ids.clone());
            let added = merge_game_pass(library, catalog)?;
            if let Some(details) = details {
                details.apply(library, &settings);
            }
            Ok(added)
        })
        .await?;
        if let Err(error) =
            tauri::async_runtime::spawn_blocking(move || fs::write(cache_file, cache_key))
                .await
                .map_err(fail)?
        {
            eprintln!("Cannot update Game Pass refresh time: {error}");
        }
        Ok(true)
    }

    #[tauri::command]
    pub async fn open_store_library(store: String) -> Result<(), String> {
        let uri = match store.as_str() {
            "Epic" => "com.epicgames.launcher://store/library",
            "Xbox" => "ms-windows-store://mylibrary",
            _ => return Err("Unknown store library".into()),
        };
        tauri::async_runtime::spawn_blocking(move || open::that_detached(uri))
            .await
            .map_err(fail)?
            .map_err(|error| format!("Cannot open the {store} library: {error}"))
    }

    // --- Metadata ---

    #[tauri::command]
    pub async fn metadata_search(query: String) -> Result<Vec<MetadataMatch>, String> {
        tauri::async_runtime::spawn_blocking(move || -> Result<Vec<MetadataMatch>> {
            let provider = metadata::Provider::new()?;
            Ok(provider
                .search(&query)?
                .into_iter()
                .map(|hit| MetadataMatch {
                    app_id: hit.app_id,
                    name: hit.name,
                })
                .collect())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)
    }

    #[tauri::command]
    pub async fn metadata_image_choices(
        app_id: u32,
        kind: String,
        provider: String,
        api_key: Option<String>,
    ) -> Result<Vec<ImageChoiceDto>, String> {
        let kind = parse_image_kind(&kind).map_err(fail)?;
        let provider = parse_artwork_provider(&provider).map_err(fail)?;
        let key = opt_input(api_key).unwrap_or_default();
        tauri::async_runtime::spawn_blocking(move || -> Result<Vec<ImageChoiceDto>> {
            let client = metadata::Provider::new()?;
            Ok(client
                .images(app_id, kind, provider, &key)?
                .into_iter()
                .map(|choice| ImageChoiceDto {
                    label: choice.label,
                    url: choice.url,
                    source: choice.source,
                })
                .collect())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)
    }

    #[tauri::command]
    pub async fn metadata_fetch(
        state: State<'_, AppState>,
        input: MetadataFetchInput,
    ) -> Result<MetadataFetchResult, String> {
        let _artwork = state.artwork_gate.read().await;
        if input.app_id == Some(0) {
            return Err("Steam app ID must be positive".to_string());
        }
        let (baseline, settings, cache) = {
            let inner = state
                .inner
                .lock()
                .map_err(|_| "Application state is unavailable".to_string())?;
            let game = inner
                .library
                .games
                .iter()
                .find(|game| game.handle() == input.handle)
                .cloned()
                .context("That game is no longer in the library")
                .map_err(fail)?;
            (
                game.clone(),
                settings_for_fetch(&inner.settings, &game, input.covers_only, input.replace),
                state.paths.artwork.clone(),
            )
        };
        // Nothing to request (every enabled field is already filled): report
        // the game unchanged instead of spending a network round-trip.
        if !settings.any_fields() {
            return Ok(MetadataFetchResult {
                game: baseline,
                warnings: Vec::new(),
            });
        }
        if input.covers_only && metadata::app_id(&baseline) != input.app_id {
            return Err("The Steam match changed before the cover download".into());
        }
        let key = opt_input(input.api_key).unwrap_or_default();
        let replace = input.replace && !input.covers_only;
        let name = baseline.name.clone();
        let linked = input.app_id.or_else(|| metadata::app_id(&baseline));
        let store_cover = baseline.metadata.store_cover.clone();
        let (app_id, fetched) = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
            let client = metadata::Provider::new()?;
            let mut settings = settings;
            let mut fetched = metadata::Fetched::default();
            if settings.download_cover
                && linked.is_none()
                && let Some(url) = store_cover
            {
                match client.download(
                    &metadata::ImageChoice {
                        label: String::new(),
                        url,
                        source: "Store".into(),
                    },
                    &cache,
                ) {
                    Ok(path) => {
                        settings.download_cover = false;
                        fetched.cover = Some(path);
                        fetched
                            .metadata
                            .sources
                            .insert("cover".into(), "Store".into());
                    }
                    Err(e) if e.to_string().contains("rate limit") => return Err(e),
                    Err(e) => fetched.warnings.push(format!("Store cover: {e}")),
                }
            }
            if !settings.any_fields() {
                return Ok((None, fetched));
            }
            let id = match linked {
                Some(id) => id,
                None => match client.exact_match(&name) {
                    Ok(Some(id)) => id,
                    Ok(None) => {
                        fetched
                            .warnings
                            .push("No unique Steam match. Use Find metadata to choose one.".into());
                        return Ok((None, fetched));
                    }
                    Err(e) => {
                        fetched.warnings.push(e.to_string());
                        return Ok((None, fetched));
                    }
                },
            };
            let mut steam = client.fetch(id, &settings, &key, &cache)?;
            let matched = !steam.metadata.sources.is_empty();
            if fetched.cover.is_some() {
                steam.cover = fetched.cover;
                steam
                    .metadata
                    .sources
                    .insert("cover".into(), "Store".into());
            }
            steam.warnings.extend(fetched.warnings);
            Ok((matched.then_some(id), steam))
        })
        .await
        .map_err(fail)?
        .map_err(fail)?;
        if fetched.metadata.sources.is_empty() {
            if !input.covers_only && input.app_id.is_some() {
                return Err(format!(
                    "No metadata downloaded. {}",
                    fetched.warnings.join(" ")
                ));
            }
            return Ok(MetadataFetchResult {
                game: baseline,
                warnings: fetched.warnings,
            });
        }
        let warnings = fetched.warnings.clone();
        let (_, game) = persist_library_result(&state, move |library| {
            let index = library
                .index_of(&baseline.handle())
                .context("Game was removed")?;
            if linked.is_none() && library.games[index].name != baseline.name {
                bail!("Title changed during search")
            }
            if let Some(id) = app_id.filter(|_| !input.covers_only) {
                apply_metadata_result(library, &baseline, id, fetched, replace)
            } else {
                let game = &mut library.games[index];
                metadata::apply(game, &baseline, fetched, false);
                Ok(game.clone())
            }
        })
        .await?;
        Ok(MetadataFetchResult { game, warnings })
    }

    #[tauri::command]
    pub async fn metadata_apply_image(
        state: State<'_, AppState>,
        handle: String,
        kind: String,
        choice: ImageChoiceDto,
    ) -> Result<Game, String> {
        let _artwork = state.artwork_gate.read().await;
        let kind = parse_image_kind(&kind).map_err(fail)?;
        let cache = state.paths.artwork.clone();
        let source = choice.source.clone();
        let stored = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf> {
            let client = metadata::Provider::new()?;
            client.download(
                &metadata::ImageChoice {
                    label: choice.label.clone(),
                    url: choice.url.clone(),
                    source: choice.source.clone(),
                },
                &cache,
            )
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        let lookup = handle.clone();
        let next = persist_library(&state, move |library| {
            let Some(game) = library
                .games
                .iter_mut()
                .find(|game| game.handle() == handle)
            else {
                bail!("That game is no longer in the library");
            };
            match kind {
                ImageKind::Cover => {
                    game.metadata.generated_cover = false;
                    game.cover = Some(stored.clone());
                }
                ImageKind::Background => game.metadata.background = Some(stored.clone()),
                ImageKind::Logo => game.metadata.logo = Some(stored.clone()),
            }
            game.metadata
                .sources
                .insert(kind.field().into(), source.clone());
            Ok(())
        })
        .await?;
        next.games
            .into_iter()
            .find(|game| game.handle() == lookup)
            .context("That game is no longer in the library")
            .map_err(fail)
    }

    /// Remove provider cache files under `artwork/` that no entry references.
    /// Pure deletion of unreferenced files; the library is never rewritten.
    #[tauri::command]
    pub async fn artwork_cleanup(
        state: State<'_, AppState>,
    ) -> Result<ArtworkCleanupReport, String> {
        let _artwork = state.artwork_gate.write().await;
        let _write = state.write_gate.lock().await;
        let (library, artwork) = {
            let inner = state
                .inner
                .lock()
                .map_err(|_| "Application state is unavailable".to_string())?;
            (inner.library.clone(), state.paths.artwork.clone())
        };
        tauri::async_runtime::spawn_blocking(move || cleanup_artwork_cache(&library, &artwork))
            .await
            .map_err(|error| format!("Background task failed: {error}"))
    }

    // --- Workspace and settings ---

    #[tauri::command]
    pub fn workspace_load(state: State<'_, AppState>) -> Result<Workspace, String> {
        state
            .inner
            .lock()
            .map(|inner| inner.workspace.clone())
            .map_err(|_| "Application state is unavailable".to_string())
    }

    #[tauri::command]
    pub async fn workspace_save(
        state: State<'_, AppState>,
        workspace: Workspace,
    ) -> Result<Workspace, String> {
        let _write = state.write_gate.lock().await;
        let path = state.paths.workspace.clone();
        let saved = tauri::async_runtime::spawn_blocking(move || -> Result<Workspace> {
            workspace.save(&path)?;
            Ok(workspace)
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?
            .workspace = saved.clone();
        Ok(saved)
    }

    #[tauri::command]
    pub async fn preferences_save(
        state: State<'_, AppState>,
        workspace: Workspace,
        settings: metadata::Settings,
    ) -> Result<(), String> {
        workspace.validate().map_err(fail)?;
        let _write = state.write_gate.lock().await;
        let data = state.paths.data_dir.clone();
        let (workspace, settings) = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
            replace_state_files(
                &data,
                vec![
                    ("workspace.json", serde_json::to_vec_pretty(&workspace)?),
                    ("metadata.json", serde_json::to_vec_pretty(&settings)?),
                ],
            )?;
            Ok((workspace, settings))
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        let mut inner = state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?;
        inner.workspace = workspace;
        inner.settings = settings;
        Ok(())
    }

    #[tauri::command]
    pub fn settings_load(state: State<'_, AppState>) -> Result<metadata::Settings, String> {
        state
            .inner
            .lock()
            .map(|inner| inner.settings.clone())
            .map_err(|_| "Application state is unavailable".to_string())
    }

    #[tauri::command]
    pub async fn settings_save(
        state: State<'_, AppState>,
        settings: metadata::Settings,
    ) -> Result<metadata::Settings, String> {
        let _write = state.write_gate.lock().await;
        let path = state.paths.settings.clone();
        let saved = tauri::async_runtime::spawn_blocking(move || -> Result<metadata::Settings> {
            settings.save(&path)?;
            Ok(settings)
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?
            .settings = saved.clone();
        Ok(saved)
    }

    #[tauri::command]
    pub async fn game_link_open(
        state: State<'_, AppState>,
        handle: String,
        index: usize,
    ) -> Result<(), String> {
        let link = {
            let inner = state
                .inner
                .lock()
                .map_err(|_| "Application state is unavailable".to_string())?;
            let game = inner
                .library
                .games
                .iter()
                .find(|game| game.handle() == handle)
                .context("Game was removed")
                .map_err(fail)?;
            game.metadata
                .links
                .get(index)
                .cloned()
                .context("Link is no longer available")
                .map_err(fail)?
        };
        let url = reqwest::Url::parse(&link).map_err(|_| "Invalid store link".to_string())?;
        if url.scheme() != "https"
            || url.host_str() != Some("store.steampowered.com")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err("Only HTTPS Steam store links can be opened".into());
        }
        tauri::async_runtime::spawn_blocking(move || open::that_detached(url.as_str()))
            .await
            .map_err(|error| format!("Background task failed: {error}"))?
            .map_err(fail)
    }

    // --- Native pickers and data folder ---

    #[tauri::command]
    pub async fn data_folder_open(state: State<'_, AppState>) -> Result<(), String> {
        let dir = state.paths.data_dir.clone();
        tauri::async_runtime::spawn_blocking(move || {
            open::that_detached(&dir).context("Cannot open the library folder")
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)
    }

    #[tauri::command]
    pub async fn pick_executable() -> Result<Option<String>, String> {
        tauri::async_runtime::spawn_blocking(|| {
            #[allow(unused_mut)]
            let mut dialog = rfd::FileDialog::new().set_title("Choose an executable");
            #[cfg(windows)]
            {
                dialog = dialog.add_filter("Programs", &["exe"]);
            }
            dialog
                .pick_file()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))
    }

    #[tauri::command]
    pub async fn pick_image() -> Result<Option<String>, String> {
        tauri::async_runtime::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Choose a cover image")
                .add_filter("Images", &["png", "jpg", "jpeg"])
                .pick_file()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))
    }

    #[tauri::command]
    pub async fn pick_folder() -> Result<Option<String>, String> {
        tauri::async_runtime::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Choose a folder")
                .pick_folder()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))
    }

    #[tauri::command]
    pub async fn pick_file(title: String) -> Result<Option<String>, String> {
        tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title(title)
                .pick_file()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))
    }

    #[tauri::command]
    pub async fn pick_save_file(
        title: String,
        file_name: String,
    ) -> Result<Option<String>, String> {
        tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title(title)
                .set_file_name(file_name)
                .save_file()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))
    }

    // --- Backup and restore ---

    #[tauri::command]
    pub async fn backup_export(
        state: State<'_, AppState>,
        path: String,
    ) -> Result<BackupSummary, String> {
        if blank(&path) {
            return Err("Choose a backup file location".to_string());
        }
        let destination = PathBuf::from(path.trim());
        let actual = destination
            .canonicalize()
            .or_else(|_| {
                destination
                    .parent()
                    .context("Backup path needs a parent")
                    .and_then(|parent| {
                        Ok(parent.canonicalize()?.join(
                            destination
                                .file_name()
                                .context("Backup path needs a file name")?,
                        ))
                    })
                    .map_err(std::io::Error::other)
            })
            .unwrap_or(destination.clone());
        if [
            &state.paths.library,
            &state.paths.workspace,
            &state.paths.settings,
            &state.paths.data_dir.join("library.lock"),
        ]
        .iter()
        .any(|live| live.canonicalize().unwrap_or_else(|_| (*live).clone()) == actual)
        {
            return Err("Choose a backup location outside the live library files".into());
        }
        let snapshot = {
            let inner = state
                .inner
                .lock()
                .map_err(|_| "Application state is unavailable".to_string())?;
            BackupFile {
                version: 1,
                library: inner.library.clone(),
                workspace: inner.workspace.clone(),
                settings: inner.settings.clone(),
            }
        };
        tauri::async_runtime::spawn_blocking(move || -> Result<BackupSummary> {
            let path = PathBuf::from(path.trim());
            let parent = path
                .parent()
                .context("Backup path needs a parent directory")?;
            std::fs::create_dir_all(parent)?;
            let summary = BackupSummary {
                games: snapshot.library.games.len(),
                layouts: snapshot.workspace.layouts.len(),
            };
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            use std::io::Write;
            temp.write_all(&serde_json::to_vec_pretty(&snapshot)?)?;
            temp.as_file().sync_all()?;
            temp.persist(&path)
                .context("Could not write backup; existing file is unchanged")?;
            Ok(summary)
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)
    }

    #[tauri::command]
    pub async fn backup_import(
        state: State<'_, AppState>,
        path: String,
    ) -> Result<BackupSummary, String> {
        if blank(&path) {
            return Err("Choose a backup file to restore".to_string());
        }
        let _write = state.write_gate.lock().await;
        let paths = state.paths.clone();
        let backup = tauri::async_runtime::spawn_blocking(move || -> Result<BackupFile> {
            let text = std::fs::read_to_string(path.trim()).context("Cannot read backup file")?;
            // Validate everything before any live file changes.
            super::parse_backup(&text)
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        let summary = BackupSummary {
            games: backup.library.games.len(),
            layouts: backup.workspace.layouts.len(),
        };
        let backup = tauri::async_runtime::spawn_blocking(move || -> Result<BackupFile> {
            restore_backup_files(&paths.data_dir, &backup)?;
            Ok(backup)
        })
        .await
        .map_err(|error| format!("Background task failed: {error}"))?
        .map_err(fail)?;
        let mut inner = state
            .inner
            .lock()
            .map_err(|_| "Application state is unavailable".to_string())?;
        inner.library = backup.library;
        inner.workspace = backup.workspace;
        inner.settings = backup.settings;
        Ok(summary)
    }
}
