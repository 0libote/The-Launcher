//! Read only the launcher library and product caches, never account credentials.
use crate::{
    epic, game_pass,
    library::{Library, Target},
    metadata::{GameMetadata, Settings},
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Cache {
    pub epic: epic::ImportResult,
    pub owned: Vec<game_pass::Product>,
    pub ownership_updated_ms: Option<u64>,
    unresolved: HashSet<String>,
    details: HashMap<String, GameMetadata>,
    installed_epic: HashSet<String>,
}

impl Cache {
    pub fn from_epic(epic: epic::ImportResult) -> Self {
        Self {
            epic,
            ..Default::default()
        }
    }
    /// Incomplete platform lists occur in the Xbox app, even for PC releases.
    /// Ask only about permanent entitlements with no usable local answer.
    pub fn resolve_products(&mut self) -> Result<()> {
        if self.unresolved.is_empty() {
            return Ok(());
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let market = game_pass::market_from_system("US".into());
        let mut products = game_pass::fetch_owned_products(
            &client,
            std::mem::take(&mut self.unresolved),
            &market,
            "en-US",
            || Ok(()),
        )?;
        let resolved: HashSet<_> = products.iter().map(|p| p.id.as_str()).collect();
        self.owned.retain(|p| !resolved.contains(p.id.as_str()));
        self.owned.append(&mut products);
        Ok(())
    }

    pub fn apply(&self, library: &mut Library, settings: &Settings) {
        for game in &mut library.games {
            let key = match &game.target {
                Target::Epic { app_name, .. } => app_name.to_ascii_lowercase(),
                Target::XboxStore { product_id, .. }
                | Target::Xbox {
                    product_id: Some(product_id),
                    ..
                } => product_id.to_ascii_uppercase(),
                _ => continue,
            };
            if matches!(game.target, Target::Epic { .. }) && self.installed_epic.contains(&key) {
                game.installed = Some(true);
            }
            let Some(data) = self.details.get(&key) else {
                continue;
            };
            let source = if matches!(game.target, Target::Epic { .. }) {
                "Epic Games"
            } else {
                "Xbox"
            };
            let meta = &mut game.metadata;
            if let Some(url) = &data.store_cover {
                meta.store_cover = Some(url.clone());
            }
            if !settings.automatic || !settings.download_text || game.hidden {
                continue;
            }
            macro_rules! fill {
                ($field:ident) => {
                    if meta.$field.is_empty() && !data.$field.is_empty() {
                        meta.$field.clone_from(&data.$field);
                        meta.sources
                            .insert(stringify!($field).into(), source.into());
                    }
                };
            }
            fill!(description);
            fill!(developers);
            fill!(publishers);
            fill!(genres);
            fill!(release_date);
        }
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}
fn one(v: &Value) -> Vec<String> {
    let s = text(v);
    if s.is_empty() { vec![] } else { vec![s.into()] }
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn read(path: &Path) -> Result<String> {
    const MAX: u64 = 64 * 1024 * 1024;
    let mut s = String::new();
    fs::File::open(path)?.take(MAX + 1).read_to_string(&mut s)?;
    ensure!(s.len() as u64 <= MAX, "Epic cache exceeds size limit");
    Ok(s)
}

pub fn epic_cache(root: &Path) -> Result<Cache> {
    let prod = root.join("cache/prod");
    let account = fs::read_dir(prod.join("account"))?
        .filter_map(Result::ok)
        .map(|e| e.path().join("library-cache.json"))
        .filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
        .context("Open the Epic library to update its cache")?;
    let library: Value = serde_json::from_str(&read(&account)?)?;
    let catalog: Value = serde_json::from_str(&read(&prod.join("catalog-cache.json"))?)?;
    let mut installed = HashMap::new();
    let path = root.join("installations.jsonl");
    let mut cache = Cache::default();
    if path.try_exists()? {
        for line in read(&path)?.lines().filter(|l| !l.trim().is_empty()) {
            let row: Value = serde_json::from_str(line)?;
            if row["complete"] == true && row["platform"] == "Windows" {
                let dir = PathBuf::from(text(&row["dir"]));
                if dir.is_absolute() && dir.is_dir() {
                    let app = text(&row["artifactId"]).to_ascii_lowercase();
                    cache.installed_epic.insert(app.clone());
                    if row["parentInstallationId"].is_null() {
                        installed.insert(app, dir);
                    }
                }
            }
        }
    } else {
        cache
            .epic
            .warnings
            .push("Epic installation list unavailable. Kept saved install states.".into());
    }
    let mut seen = HashSet::new();
    let items = library["items"]
        .as_array()
        .context("Unknown Epic library format")?;
    ensure!(catalog["items"].is_object(), "Unknown Epic catalog format");
    let mut missing = 0;
    for row in items {
        if row["owned"] != true || row["recordType"] != "APPLICATION" {
            continue;
        }
        let id = &row["appId"];
        let item_id = text(&id["itemId"]);
        let namespace = text(&id["namespaceId"]);
        let app = text(&id["appName"]);
        let c = &catalog["items"][item_id]["item"];
        if c.is_null() {
            missing += 1;
            continue;
        }
        if app.is_empty()
            || !app
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            || namespace.is_empty()
            || namespace == "ue"
            || c["namespace"] != namespace
            || c["id"] != item_id
            || !c["mainGameItem"].is_null()
            || !list(&c["categories"]).any(|x| x["path"] == "games")
            || !list(&c["releaseInfo"])
                .any(|r| r["appId"] == app && list(&r["platform"]).any(|x| x == "Windows"))
        {
            continue;
        }
        let name = text(&c["title"]);
        let key = app.to_ascii_lowercase();
        if name.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        cache.epic.games.push(epic::EpicGame {
            app_name: app.into(),
            display_name: name.into(),
            install_location: installed.remove(&key),
            catalog_namespace: namespace.into(),
            catalog_item_id: item_id.into(),
        });
        let description = [text(&c["longDescription"]), text(&c["description"])]
            .into_iter()
            .find(|s| s.len() > name.len() && !s.starts_with('<'))
            .unwrap_or_default();
        cache.details.insert(
            key,
            GameMetadata {
                description: description.into(),
                developers: one(&c["developer"]),
                store_cover: list(&c["keyImages"])
                    .find(|x| x["type"] == "DieselGameBoxTall")
                    .and_then(|x| x["url"].as_str())
                    .map(String::from),
                ..Default::default()
            },
        );
    }
    if missing > 0 || cache.epic.games.is_empty() {
        cache
            .epic
            .warnings
            .push("Epic's library cache is incomplete. Open Library in Epic and refresh.".into());
    }
    Ok(cache)
}

pub fn xbox_path() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("Packages/Microsoft.GamingApp_8wekyb3d8bbwe/LocalState/AsyncCache.db");
    path.is_file().then_some(path)
}

pub fn xbox_cache(path: &Path, known: HashSet<String>) -> Result<Cache> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut stmt = db.prepare(
        "SELECT value FROM AsyncCache WHERE scope='entitlement_data'
         AND length(value) <= 16777216 ORDER BY scopeVersion DESC LIMIT 2",
    )?;
    let mut rows = stmt.query([])?;
    let raw: String = rows
        .next()?
        .context("Open the Xbox app to load your library")?
        .get(0)?;
    ensure!(
        rows.next()?.is_none(),
        "Multiple Xbox profiles cached. Use Sync Xbox purchases."
    );
    let entries: Value = serde_json::from_str(&raw)?;
    let mut ids = known;
    let mut owned = HashSet::new();
    for (key, entry) in entries.as_object().context("Unknown Xbox library format")? {
        let e = &entry["data"];
        if game_pass::valid_product_id(key)
            && e["productId"] == key.as_str()
            && e["status"] == "Active"
            && e["isTrial"] == false
            && e["isSatisfiedByPass"] == false
            && e["autoRenew"] == false
            && e["sharingSource"] == "NONE"
            && text(&e["endDateUtc"]).starts_with("9999-")
        {
            owned.insert(key.clone());
            ids.insert(key.clone());
        }
    }
    ensure!(ids.len() <= 15000, "Xbox library exceeds import limit");
    let mut cache = read_summaries(&db, ids, &owned)?;
    cache.ownership_updated_ms = entries
        .as_object()
        .into_iter()
        .flat_map(|rows| rows.values())
        .filter_map(|entry| entry["lastFetchedMS"].as_u64())
        .max();
    Ok(cache)
}

pub fn catalog_details(ids: HashSet<String>) -> Option<Cache> {
    let db = Connection::open_with_flags(
        xbox_path()?,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    read_summaries(&db, ids, &HashSet::new()).ok()
}

fn read_summaries(db: &Connection, ids: HashSet<String>, owned: &HashSet<String>) -> Result<Cache> {
    // Match the full (scope, scopeVersion, key) index on every lookup.
    let version: Option<i64> = db.query_row(
        "SELECT max(scopeVersion) FROM AsyncCache WHERE scope='product_summary'",
        [],
        |row| row.get(0),
    )?;
    let mut query = db.prepare(
        "SELECT value FROM AsyncCache WHERE scope='product_summary' AND scopeVersion=?2 AND key=?1
         AND length(value)<=262144 LIMIT 1",
    )?;
    let mut cache = Cache::default();

    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_unstable();
    for id in ids {
        let mut rows = query.query((&id, version))?;
        let Some(row) = rows.next()? else {
            if owned.contains(&id) {
                cache.unresolved.insert(id);
            }
            continue;
        };
        let Ok(summary) = serde_json::from_str::<Value>(row.get_ref(0)?.as_str()?) else {
            continue;
        };
        let p = &summary["data"];
        if p["StoreId"] != id || p["productKind"] != "GAME" || text(&p["title"]).is_empty() {
            continue;
        }
        let families: Vec<_> = list(&p["alternateIds"])
            .filter(|x| x["idType"] == "PACKAGEFAMILYNAME")
            .map(|x| text(&x["id"]).to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if owned.contains(&id) && !list(&p["availablePlatforms"]).any(|v| v == "PC") {
            cache.unresolved.insert(id.clone());
            if list(&p["availablePlatforms"])
                .any(|v| v == "XboxOne" || v == "XboxSeriesX" || v == "Xbox360")
                && (!families.is_empty() || p["isDownloadable"] == true)
            {
                cache.owned.push(game_pass::Product {
                    console_only: true,
                    id: id.clone(),
                    name: text(&p["title"]).into(),
                    package_families: vec![],
                });
            }
        } else if owned.contains(&id) && (!families.is_empty() || p["isDownloadable"] == true) {
            cache.owned.push(game_pass::Product {
                console_only: false,
                id: id.clone(),
                name: text(&p["title"]).into(),
                package_families: families,
            });
        }
        cache.details.insert(
            id,
            GameMetadata {
                description: text(&p["shortDescription"]).into(),
                developers: one(&p["developer"]),
                publishers: one(&p["publisher"]),
                genres: list(&p["categories"])
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect(),
                release_date: text(&p["releaseDate"])
                    .split('T')
                    .next()
                    .unwrap_or_default()
                    .into(),
                store_cover: list(&p["artwork"])
                    .find(|a| a["purpose"] == "POSTER")
                    .and_then(|a| a["uri"].as_str())
                    .map(String::from),
                ..Default::default()
            },
        );
    }
    Ok(cache)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn epic_joins_owned_windows_games_and_preserves_manual_fields() {
        let root = tempfile::tempdir().unwrap();
        let prod = root.path().join("cache/prod");
        let account = prod.join("account/test");
        fs::create_dir_all(&account).unwrap();
        let mut items = vec![];
        let mut catalog = json!({});
        for app in ["Game", "Other", "Extra", "Mac"] {
            items.push(json!({"owned":app!="Other","recordType":"APPLICATION",
                "appId":{"itemId":app,"namespaceId":"sandbox","appName":app}}));
            catalog[app] = json!({"item":{"id":app,"namespace":"sandbox","title":app,
                "categories":[{"path":"games"}],"releaseInfo":[{"appId":app,"platform":["Windows"]}],
                "developer":"Studio","keyImages":[{"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/poster.jpg"}]}});
        }
        catalog["Extra"]["item"]["mainGameItem"] = json!({"id":"Game"});
        catalog["Mac"]["item"]["releaseInfo"][0]["platform"] = json!(["Mac"]);
        fs::write(
            account.join("library-cache.json"),
            json!({"items":items}).to_string(),
        )
        .unwrap();
        fs::write(
            prod.join("catalog-cache.json"),
            json!({"items":catalog}).to_string(),
        )
        .unwrap();
        fs::write(
            root.path().join("installations.jsonl"),
            format!(
                "{}\n{}",
                json!({"version":1}),
                json!({"dir":root.path(),"artifactId":"GAME","platform":"Windows","complete":true})
            ),
        )
        .unwrap();
        let cache = epic_cache(root.path()).unwrap();
        assert_eq!(cache.epic.games.len(), 1);
        let mut library = Library::default();
        crate::desktop::merge_epic_import(&mut library, &cache.epic).unwrap();
        library.games[0].metadata.developers.push("Edited".into());
        cache.apply(&mut library, &Settings::default());
        assert_eq!(library.games[0].metadata.developers, ["Edited"]);
        assert!(library.games[0].metadata.store_cover.is_some());
        assert_eq!(library.games[0].installed, Some(true));
        assert_eq!(
            crate::desktop::merge_epic_import(&mut library, &cache.epic).unwrap(),
            0
        );
    }

    #[test]
    fn xbox_requires_permanent_unshared_games_and_separates_unresolved_products() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE AsyncCache(scope TEXT, scopeVersion INTEGER, key TEXT,value TEXT)",
        )
        .unwrap();
        let mut entries = json!({});
        for i in 1..=8 {
            let id = format!("9TESTGAME{i:03}");
            entries[&id] = json!({"data":{"productId":id,"status":"Active","endDateUtc":"9999-12-31",
                "autoRenew":false,"isTrial":i==2,"sharingSource":if i==3{"SHARED"}else{"NONE"},"isSatisfiedByPass":i==4}});
            if i == 5 {
                entries[&id]["data"]["status"] = json!("Expired");
            }
            if i == 6 {
                continue;
            }
            let product = json!({"data":{"StoreId":id,"productKind":if i==7{"DURABLE"}else{"GAME"},
                "title":"Example","availablePlatforms":[if i==8{"XboxOne"}else{"PC"}],
                "alternateIds":[{"idType":"PACKAGEFAMILYNAME","id":"Example_PC"}]}});
            db.execute(
                "INSERT INTO AsyncCache VALUES('product_summary',1,?,?)",
                [&id, &product.to_string()],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO AsyncCache VALUES('entitlement_data',1,'account',?)",
            [entries.to_string()],
        )
        .unwrap();
        drop(db);
        let cache = xbox_cache(&path, HashSet::new()).unwrap();
        assert_eq!(cache.owned.len(), 2);
        assert!(cache.owned[1].console_only);
        assert_eq!(cache.owned[0].id, "9TESTGAME001");
        assert_eq!(cache.owned[0].package_families, ["example_pc"]);
        assert_eq!(
            cache.unresolved,
            HashSet::from(["9TESTGAME006".into(), "9TESTGAME008".into()])
        );
    }
}
