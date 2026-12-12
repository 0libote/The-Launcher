use crate::library::{Game, Target, validate_game};
use anyhow::{Context, Result, bail};
use std::{
    path::PathBuf,
    process::{Child, Command},
};

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchPlan {
    Executable {
        path: PathBuf,
        arguments: Vec<String>,
        directory: PathBuf,
    },
    Steam(String),
    Battlenet(String),
    Ubisoft(String),
    Epic(String),
    Xbox(String),
    XboxStore(String),
    GamePass(String),
}

/// Steam URI for an app: the install flow when the library records the
/// entry as not installed, otherwise the play flow.
pub fn steam_uri(app_id: u32, installed: Option<bool>) -> Result<String> {
    if app_id == 0 {
        bail!("Steam app ID must be positive");
    }
    if installed == Some(false) {
        Ok(format!("steam://install/{app_id}"))
    } else {
        Ok(format!("steam://rungameid/{app_id}"))
    }
}

/// Epic launch URI. Playnite uses
/// `com.epicgames.launcher://apps/<namespace>:<item>:<app>?action=launch&silent=true`.
/// Older manifests may lack the catalog fields; fall back to the app-only
/// form so those entries still dispatch to the client.
pub fn epic_uri(namespace: &str, item_id: &str, app_name: &str) -> Result<String> {
    if app_name.trim().is_empty() {
        bail!("Epic app name must not be empty");
    }
    let app = app_name.trim();
    if !namespace.trim().is_empty() && !item_id.trim().is_empty() {
        Ok(format!(
            "com.epicgames.launcher://apps/{}:{}:{}?action=launch&silent=true",
            namespace.trim(),
            item_id.trim(),
            app
        ))
    } else {
        Ok(format!(
            "com.epicgames.launcher://apps/{app}?action=launch&silent=true"
        ))
    }
}

/// Xbox launch moniker for `shell:AppsFolder`. Playnite launches UWP entries
/// through the AppsFolder moniker `<PackageFamilyName>!<AppId>`.
pub fn xbox_shell_moniker(package_id: &str) -> Result<String> {
    let package = package_id.trim();
    if package.is_empty() || !package.contains('!') {
        bail!("Xbox package ID must look like FamilyName!App");
    }
    Ok(format!("shell:AppsFolder\\{package}"))
}

pub fn is_install(game: &Game) -> bool {
    if matches!(game.target, Target::GamePass { .. }) {
        return true;
    }
    if let Target::XboxStore { package_id, .. } = &game.target {
        return game.installed != Some(true) || package_id.is_none();
    }
    game.installed == Some(false)
        && !matches!(
            game.target,
            Target::Executable { .. } | Target::Physical { .. }
        )
}

pub fn plan(game: &Game) -> Result<LaunchPlan> {
    validate_game(game)?;
    match &game.target {
        Target::Ea { .. }
        | Target::Battlenet { .. }
        | Target::Gog { .. }
        | Target::Ubisoft { .. }
            if game.installed != Some(true) =>
        {
            bail!("Reinstall this game in its store and refresh the library")
        }
        Target::Ubisoft { id } => Ok(LaunchPlan::Ubisoft(format!("uplay://launch/{id}/0"))),
        Target::Battlenet { id } => Ok(LaunchPlan::Battlenet(format!(
            "--exec=launch {}",
            crate::installed_stores::battle_code(id).context("Unsupported Battle.net game")?
        ))),
        Target::Ea { path, .. } | Target::Gog { path, .. } => {
            if !path.is_file() {
                bail!("Game is missing. Refresh its installation.")
            }
            Ok(LaunchPlan::Executable {
                path: path.clone(),
                arguments: vec![],
                directory: path.parent().context("No game install folder")?.to_owned(),
            })
        }
        Target::Steam { app_id } => Ok(LaunchPlan::Steam(steam_uri(*app_id, game.installed)?)),
        Target::Epic {
            app_name,
            catalog_namespace,
            catalog_item_id,
        } => {
            if is_install(game) {
                let mut uri = reqwest::Url::parse("com.epicgames.launcher://apps/")?;
                let mut path = uri
                    .path_segments_mut()
                    .map_err(|_| anyhow::anyhow!("Invalid Epic install URL"))?;
                path.pop_if_empty().push(app_name);
                drop(path);
                uri.set_query(Some("action=install"));
                return Ok(LaunchPlan::Epic(uri.into()));
            }
            Ok(LaunchPlan::Epic(epic_uri(
                catalog_namespace,
                catalog_item_id,
                app_name,
            )?))
        }
        Target::Xbox {
            package_id,
            product_id,
        } => {
            if is_install(game) {
                if let Some(product_id) = product_id {
                    return Ok(LaunchPlan::XboxStore(format!(
                        "ms-windows-store://pdp/?ProductId={product_id}"
                    )));
                }
                let family = crate::xbox::package_family(package_id);
                if family.is_empty() {
                    bail!("Xbox package ID must look like FamilyName!App");
                }
                let mut uri = reqwest::Url::parse("ms-windows-store://pdp/")?;
                uri.query_pairs_mut().append_pair("PFN", family);
                return Ok(LaunchPlan::XboxStore(uri.into()));
            }
            Ok(LaunchPlan::Xbox(xbox_shell_moniker(package_id)?))
        }
        Target::XboxStore {
            console_only: true, ..
        } => bail!("This Xbox console game cannot be installed on Windows"),
        Target::XboxStore {
            product_id,
            package_id,
            ..
        } => {
            if let Some(package_id) = package_id.as_ref().filter(|_| game.installed == Some(true)) {
                return Ok(LaunchPlan::Xbox(xbox_shell_moniker(package_id)?));
            }
            Ok(LaunchPlan::XboxStore(format!(
                "msxbox://game/?productId={product_id}"
            )))
        }
        Target::GamePass { product_id } => Ok(LaunchPlan::GamePass(format!(
            "msxbox://game/?productId={product_id}"
        ))),
        Target::Executable {
            path,
            arguments,
            working_directory,
        } => {
            if !path.is_file() {
                bail!("Executable is missing: {}", path.display());
            }
            if cfg!(windows)
                && !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                bail!("Choose a Windows .exe file");
            }
            let directory = working_directory
                .clone()
                .unwrap_or_else(|| path.parent().unwrap().to_owned());
            if !directory.is_absolute() || !directory.is_dir() {
                bail!("Working directory must be an existing absolute folder");
            }
            Ok(LaunchPlan::Executable {
                path: path.clone(),
                arguments: arguments.clone(),
                directory,
            })
        }
        Target::Physical { .. } => {
            bail!("Physical copies cannot be launched; find the cartridge or disc on your shelf");
        }
    }
}
pub fn launch(game: &Game) -> Result<Option<Child>> {
    match plan(game)? {
        LaunchPlan::Battlenet(arg) => {
            let mut child = Command::new(crate::installed_stores::battle_client()?)
                .arg(arg)
                .spawn()
                .context("Could not start Battle.net")?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(None)
        }
        LaunchPlan::Ubisoft(uri) => {
            open::that_detached(&uri).context("Could not open Ubisoft Connect")?;
            Ok(None)
        }
        LaunchPlan::Steam(uri) => {
            open_steam_uri(&uri)?;
            Ok(None)
        }
        LaunchPlan::Epic(uri) => {
            open::that_detached(&uri)
                .context("Cannot open Epic Games Launcher; install it and its protocol handler")?;
            Ok(None)
        }
        LaunchPlan::XboxStore(uri) => {
            open::that_detached(&uri)
                .context("Cannot open the game's page in Xbox or Microsoft Store")?;
            Ok(None)
        }
        LaunchPlan::Xbox(moniker) => {
            open_xbox_moniker(&moniker)?;
            Ok(None)
        }
        LaunchPlan::GamePass(uri) => {
            open::that_detached(&uri)
                .context("Cannot open the Xbox app; install it from Microsoft Store")?;
            Ok(None)
        }
        LaunchPlan::Executable {
            path,
            arguments,
            directory,
        } => {
            // Pass each argument directly. Game names and paths never become shell commands.
            Ok(Some(
                Command::new(path)
                    .args(arguments)
                    .current_dir(directory)
                    .spawn()
                    .context("Could not start the game")?,
            ))
        }
    }
}

/// Open a Steam URI through the detected client on Windows (`steam.exe`
/// `-silent` plus the URI as separate arguments, no shell), otherwise
/// through the platform protocol handler.
#[cfg(windows)]
fn open_steam_uri(uri: &str) -> Result<()> {
    let executable = crate::steam::installation_path()
        .context("Cannot launch: Steam installation not found")?
        .join("steam.exe");
    if !executable.is_file() {
        bail!("Cannot launch: steam.exe not found; reinstall Steam");
    }
    Command::new(executable)
        .arg("-silent")
        .arg(uri)
        .spawn()
        .context("Cannot start Steam")?;
    Ok(())
}

#[cfg(not(windows))]
fn open_steam_uri(uri: &str) -> Result<()> {
    open::that_detached(uri)
        .context("Cannot open Steam; install Steam and its protocol handler")?;
    Ok(())
}

/// Open an Xbox AppsFolder moniker. On Windows this goes through
/// `explorer.exe shell:AppsFolder\...` without a shell; elsewhere the
/// platform handler is tried so plans stay testable off Windows.
#[cfg(windows)]
fn open_xbox_moniker(moniker: &str) -> Result<()> {
    Command::new("explorer.exe")
        .arg(moniker)
        .spawn()
        .context("Cannot start the Xbox game; Windows could not open its package")?;
    Ok(())
}

#[cfg(not(windows))]
fn open_xbox_moniker(moniker: &str) -> Result<()> {
    open::that_detached(moniker)
        .context("Xbox games need Windows; cannot open the package here")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Built through JSON so these fixtures keep working when the model
    // gains defaulted fields.
    fn steam_game(app_id: u32) -> Game {
        serde_json::from_value(json!({
            "name": "Steam game",
            "target": { "kind": "steam", "app_id": app_id },
        }))
        .expect("fixture Steam game")
    }

    #[test]
    fn steam_uri_uses_install_flow_only_when_known_uninstalled() {
        assert_eq!(steam_uri(42, None).unwrap(), "steam://rungameid/42");
        assert_eq!(steam_uri(42, Some(true)).unwrap(), "steam://rungameid/42");
        assert_eq!(steam_uri(42, Some(false)).unwrap(), "steam://install/42");
        assert!(steam_uri(0, None).is_err());
        assert!(steam_uri(0, Some(false)).is_err());
    }

    #[test]
    fn steam_plan_defaults_to_play_flow() {
        // These tests never execute Steam: only `plan` runs.
        assert_eq!(
            plan(&steam_game(42)).unwrap(),
            LaunchPlan::Steam("steam://rungameid/42".into())
        );
        assert!(plan(&steam_game(0)).is_err());
    }

    #[test]
    fn steam_plan_uses_install_flow_for_uninstalled_entries() {
        let game: Game = serde_json::from_value(json!({
            "name": "Steam game",
            "target": { "kind": "steam", "app_id": 42 },
            "installed": false,
        }))
        .expect("fixture uninstalled Steam game");
        assert_eq!(
            plan(&game).unwrap(),
            LaunchPlan::Steam("steam://install/42".into())
        );
    }

    #[test]
    fn epic_and_xbox_plans_use_protocol_handlers() {
        let epic: Game = serde_json::from_value(json!({
            "name": "Epic game",
            "target": { "kind": "epic", "app_name": "Fortnite", "catalog_namespace": "fn", "catalog_item_id": "abc" },
        }))
        .expect("fixture Epic game");
        assert_eq!(
            plan(&epic).unwrap(),
            LaunchPlan::Epic(
                "com.epicgames.launcher://apps/fn:abc:Fortnite?action=launch&silent=true".into()
            )
        );
        let legacy_epic: Game = serde_json::from_value(json!({
            "name": "Legacy Epic",
            "target": { "kind": "epic", "app_name": "SideLoaded" },
        }))
        .expect("fixture legacy Epic game");
        assert!(matches!(plan(&legacy_epic).unwrap(), LaunchPlan::Epic(_)));

        let xbox: Game = serde_json::from_value(json!({
            "name": "Xbox game",
            "target": { "kind": "xbox", "package_id": "Fam!App" },
        }))
        .expect("fixture Xbox game");
        assert_eq!(
            plan(&xbox).unwrap(),
            LaunchPlan::Xbox("shell:AppsFolder\\Fam!App".into())
        );
        let bad_xbox: Game = serde_json::from_value(json!({
            "name": "Bad Xbox",
            "target": { "kind": "xbox", "package_id": "Fam" },
        }))
        .expect("fixture bad Xbox game");
        assert!(plan(&bad_xbox).is_err());
    }

    #[test]
    fn uninstalled_store_games_open_their_install_pages() {
        let epic: Game = serde_json::from_value(json!({
            "name": "Epic game",
            "target": {"kind": "epic", "app_name": "EpicGame"},
            "installed": false,
        }))
        .unwrap();
        assert!(is_install(&epic));
        assert_eq!(
            plan(&epic).unwrap(),
            LaunchPlan::Epic("com.epicgames.launcher://apps/EpicGame?action=install".into())
        );

        let xbox: Game = serde_json::from_value(json!({
            "name": "Xbox game",
            "target": {"kind": "xbox", "package_id": "Fam!Game"},
            "installed": false,
        }))
        .unwrap();
        assert!(is_install(&xbox));
        assert_eq!(
            plan(&xbox).unwrap(),
            LaunchPlan::XboxStore("ms-windows-store://pdp/?PFN=Fam".into())
        );

        let xbox_with_product: Game = serde_json::from_value(json!({
            "name": "Xbox game",
            "target": {"kind": "xbox", "package_id": "Fam!Game", "product_id": "9P8LR42PTRGJ"},
            "installed": false,
        }))
        .unwrap();
        assert_eq!(
            plan(&xbox_with_product).unwrap(),
            LaunchPlan::XboxStore("ms-windows-store://pdp/?ProductId=9P8LR42PTRGJ".into())
        );

        let mut game_pass: Game = serde_json::from_value(json!({
            "name": "Game Pass game",
            "target": {"kind": "xbox_store", "product_id": "9P8LR42PTRGJ", "package_id": "Fam!Game", "package_families": ["fam"], "game_pass": true},
            "installed": false,
        })).unwrap();
        assert!(is_install(&game_pass));
        assert_eq!(
            plan(&game_pass).unwrap(),
            LaunchPlan::XboxStore("msxbox://game/?productId=9P8LR42PTRGJ".into())
        );
        game_pass.installed = Some(true);
        assert!(!is_install(&game_pass));
        assert_eq!(
            plan(&game_pass).unwrap(),
            LaunchPlan::Xbox("shell:AppsFolder\\Fam!Game".into())
        );
    }

    #[test]
    fn installed_store_routes_and_catalog_pages_are_distinct() {
        let mut game: Game = serde_json::from_value(
            json!({"name":"Example","target":{"kind":"ubisoft","id":926},"installed":true}),
        )
        .unwrap();
        assert_eq!(
            plan(&game).unwrap(),
            LaunchPlan::Ubisoft("uplay://launch/926/0".into())
        );
        game.installed = Some(false);
        assert!(plan(&game).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Example.exe");
        std::fs::write(&path, "fixture").unwrap();
        game.target = Target::Gog {
            id: 42,
            path: path.clone(),
        };
        assert!(plan(&game).is_err());
        game.installed = Some(true);
        assert_eq!(
            plan(&game).unwrap(),
            LaunchPlan::Executable {
                path,
                arguments: vec![],
                directory: dir.path().to_owned()
            }
        );
        game.target = Target::GamePass {
            product_id: "9P8LR42PTRGJ".into(),
        };
        game.installed = None;
        assert!(is_install(&game));
    }

    #[test]
    fn arguments_are_preserved_without_shell_parsing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a game.exe");
        std::fs::write(&path, "fixture").unwrap();
        let args = vec![
            "a b".to_string(),
            "$(touch nope)".to_string(),
            "\"quoted\"".to_string(),
        ];
        let game: Game = serde_json::from_value(json!({
            "name": "Game",
            "target": {
                "kind": "executable",
                "path": path.to_string_lossy(),
                "arguments": args,
                "working_directory": null,
            },
        }))
        .expect("fixture executable game");
        assert_eq!(
            plan(&game).unwrap(),
            LaunchPlan::Executable {
                path,
                arguments: args,
                directory: dir.path().into()
            }
        );
    }

    #[test]
    fn physical_copies_never_plan_or_install() {
        let game: Game = serde_json::from_value(json!({
            "name": "Physical game",
            "target": {
                "kind": "physical",
                "id": "abc-123",
                "platform": "Super Nintendo",
                "format": "Cartridge",
            },
        }))
        .expect("fixture physical game");
        assert!(!game.launchable());
        assert!(
            !is_install(&game),
            "installed=false never means install flow"
        );
        let installed: Game = serde_json::from_value(json!({
            "name": "Physical game",
            "target": {
                "kind": "physical",
                "id": "abc-123",
                "platform": "Super Nintendo",
                "format": "Cartridge",
            },
            "installed": false,
        }))
        .unwrap();
        assert!(!is_install(&installed));
        let error = plan(&game).unwrap_err().to_string();
        assert!(
            error.contains("Physical copies cannot be launched"),
            "{error}"
        );
        assert!(launch(&game).is_err());
    }
}
