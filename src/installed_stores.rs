//! Installed games registered by Windows clients. Never run installer or uninstall strings.
use crate::library::{Game, Library, Target};
use anyhow::{Result, bail};
#[cfg(any(windows, test))]
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Store {
    Gog,
    Ubisoft,
    Ea,
    Battlenet,
}

impl Store {
    fn owns(self, target: &Target) -> bool {
        matches!(
            (self, target),
            (Self::Ea, Target::Ea { .. })
                | (Self::Battlenet, Target::Battlenet { .. })
                | (Self::Gog, Target::Gog { .. })
                | (Self::Ubisoft, Target::Ubisoft { .. })
        )
    }
}

#[derive(Default)]
pub struct Scan {
    games: Vec<Game>,
    pub warnings: Vec<String>,
}

impl Scan {
    #[cfg(any(windows, test))]
    fn push(&mut self, name: String, target: Target) {
        if name.trim().is_empty() {
            self.warnings
                .push("Skipped an installation with no title".into());
            return;
        }
        self.games.push(Game {
            name: name.trim().into(),
            target,
            installed: Some(true),
            favorite: false,
            hidden: false,
            metadata: Default::default(),
            cover: None,
            last_launched: None,
        });
    }

    pub fn merge(&self, library: &mut Library, store: Store) -> Result<usize> {
        // Incomplete scans (e.g. an offline volume) must not invalidate unrelated entries.
        if self.warnings.is_empty() {
            for game in &mut library.games {
                if store.owns(&game.target) {
                    game.installed = Some(false);
                }
            }
        }
        let mut added = 0;
        for game in &self.games {
            if let Some(index) = library.index_of(&game.handle()) {
                let existing = &mut library.games[index];
                existing.installed = Some(true);
                existing
                    .metadata
                    .install_root
                    .clone_from(&game.metadata.install_root);
                existing.target = game.target.clone();
            } else {
                library.add(game.clone())?;
                added += 1;
            }
        }
        Ok(added)
    }
}

#[cfg(any(windows, test))]
fn installed_executable(root: &Path, exe: &Path) -> Result<PathBuf> {
    if !root.is_absolute()
        || !exe
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        bail!("Expected an absolute game folder and a Windows executable");
    }
    let path = root.join(exe);
    if !path.is_file() || !path.canonicalize()?.starts_with(root.canonicalize()?) {
        bail!("Game executable missing or outside its installation folder");
    }
    Ok(path)
}

#[cfg(windows)]
pub fn discover(store: Store) -> Result<Scan> {
    use winreg::{
        RegKey,
        enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
    };
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let branch = match store {
        Store::Ea | Store::Battlenet => return scan_uninstall(store),
        Store::Gog => r"SOFTWARE\GOG.com\Games",
        Store::Ubisoft => r"SOFTWARE\Ubisoft\Launcher\Installs",
    };
    let mut scan = Scan::default();
    let mut found = false;
    let mut seen = std::collections::HashSet::new();
    for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        let flags = KEY_READ | view;
        let root = match machine.open_subkey_with_flags(branch, flags) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        found = true;
        for key in root.enum_keys() {
            let key = key?;
            let Ok(id) = key.parse::<u64>() else { continue };
            if id == 0 || seen.contains(&id) {
                continue;
            }
            let entry = root.open_subkey_with_flags(&key, flags)?;
            let read = |key: &str| {
                entry
                    .get_value::<String, _>(key)
                    .ok()
                    .map(|v| v.trim_matches('"').to_owned())
                    .filter(|v| !v.trim().is_empty())
            };
            let Some(folder) = read(match store {
                Store::Ea | Store::Battlenet => unreachable!(),
                Store::Gog => "path",
                Store::Ubisoft => "InstallDir",
            }) else {
                scan.warnings
                    .push(format!("Missing installation folder for {id}"));
                continue;
            };
            let root = PathBuf::from(folder);
            if !root.is_absolute() || !root.is_dir() {
                scan.warnings
                    .push(format!("Installation folder unavailable for {id}"));
                continue;
            }
            match store {
                Store::Ea | Store::Battlenet => unreachable!(),
                Store::Gog => {
                    let Some(exe) = read("exe") else { continue }; // DLC and extras have no runnable task.
                    let path = match installed_executable(&root, Path::new(&exe)) {
                        Ok(path) => path,
                        Err(e) => {
                            scan.warnings.push(format!("GOG {id}: {e}"));
                            continue;
                        }
                    };
                    let name = read("gameName")
                        .or_else(|| read("name"))
                        .unwrap_or_else(|| format!("GOG {id}"));
                    scan.push(name, Target::Gog { id, path });
                }
                Store::Ubisoft => {
                    let uninstall = format!(
                        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Uplay Install {id}"
                    );
                    let name = machine
                        .open_subkey_with_flags(uninstall, flags)
                        .ok()
                        .and_then(|k| k.get_value::<String, _>("DisplayName").ok())
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| root.file_name().map(|f| f.to_string_lossy().into_owned()))
                        .unwrap_or_else(|| format!("Ubisoft {id}"));
                    scan.push(name, Target::Ubisoft { id });
                    scan.games.last_mut().unwrap().metadata.install_root = Some(root);
                }
            }
            seen.insert(id);
        }
    }
    if !found {
        bail!("No installation registry found. Install a game with this client first.")
    }
    Ok(scan)
}

#[cfg(not(windows))]
pub fn discover(_: Store) -> Result<Scan> {
    bail!("Local store discovery requires Windows")
}

pub fn battle_code(uid: &str) -> Option<&'static str> {
    Some(match uid {
        "wow" => "WoW",
        "d3" => "D3",
        "fen" => "Fen",
        "pro" => "Pro",
        "s2" => "S2",
        "wtcg" => "WTCG",
        "hero" => "Hero",
        "osi" => "OSI",
        "s1" => "S1",
        "w3" => "W3",
        _ => return None,
    })
}

#[cfg(windows)]
const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

pub fn battle_client() -> Result<std::path::PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::*};
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if let Ok(entry) = RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey_with_flags(format!(r"{UNINSTALL}\Battle.net"), KEY_READ | view)
                && let Ok(folder) = entry.get_value::<String, _>("InstallLocation")
                && let Ok(path) = installed_executable(
                    Path::new(folder.trim_matches('"')),
                    Path::new("Battle.net.exe"),
                )
            {
                return Ok(path);
            }
        }
    }
    bail!("Battle.net client not found. Check your installation.")
}

#[cfg(any(windows, test))]
fn registration(
    store: Store,
    key: &str,
    root: &Path,
    icon: &str,
    uninstall: &str,
) -> Result<Option<Target>> {
    let marker = uninstall.to_ascii_lowercase();
    match store {
        Store::Ea if marker.contains(r"\eainstaller\") && marker.contains("uninstall_game") => {
            let icon = icon.trim().trim_end_matches(",0").trim_matches('"');
            let path = installed_executable(root, Path::new(icon))?;
            Ok(Some(Target::Ea {
                id: key.trim_matches(['{', '}']).to_ascii_lowercase(),
                path,
            }))
        }
        Store::Battlenet if marker.contains("blizzard uninstaller.exe") => {
            let Some(uid) = marker
                .split_ascii_whitespace()
                .find_map(|v| v.trim_matches('"').strip_prefix("--uid="))
            else {
                return Ok(None);
            };
            let id = uid.trim_matches('"');
            if id == "battle.net" {
                return Ok(None);
            }
            if battle_code(id).is_none() {
                bail!("Unsupported Battle.net product {id}")
            }
            if !root.is_absolute() || !root.is_dir() || root.parent().is_none() {
                bail!("Missing game directory")
            }
            Ok(Some(Target::Battlenet { id: id.into() }))
        }
        _ => Ok(None),
    }
}

#[cfg(windows)]
fn scan_uninstall(store: Store) -> Result<Scan> {
    use winreg::{RegKey, enums::*};
    let mut scan = Scan::default();
    let mut seen = std::collections::HashSet::new();
    for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        let flags = KEY_READ | view;
        let branch = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(UNINSTALL, flags)?;
        for key in branch.enum_keys() {
            let key = key?;
            let Ok(entry) = branch.open_subkey_with_flags(&key, flags) else {
                scan.warnings
                    .push("An installation entry was inaccessible".into());
                continue;
            };
            let read = |field: &str| entry.get_value::<String, _>(field).unwrap_or_default();
            let root = PathBuf::from(read("InstallLocation").trim_matches('"'));
            let name = read("DisplayName");
            match registration(
                store,
                &key,
                &root,
                &read("DisplayIcon"),
                &read("UninstallString"),
            ) {
                Ok(Some(target)) => {
                    if name.trim().is_empty() {
                        scan.warnings.push(format!("Missing title for {key}"));
                        continue;
                    }
                    if !seen.insert(key.to_ascii_lowercase()) {
                        continue;
                    }
                    scan.push(name, target);
                    if matches!(store, Store::Battlenet) {
                        scan.games.last_mut().unwrap().metadata.install_root = Some(root);
                    }
                }
                Ok(None) => {}
                Err(e) => scan.warnings.push(format!("{name}: {e}")),
            }
        }
    }
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_registrations_use_validated_dispatch_targets() {
        use crate::launch::{LaunchPlan, plan};
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let exe = root.join("example.exe");
        std::fs::write(&exe, b"fixture").unwrap();
        let ea = registration(
            Store::Ea,
            "{ABC}",
            root,
            &format!("\"{}\",0", exe.display()),
            r"C:\EAInstaller\Title\Cleanup.exe uninstall_game",
        )
        .unwrap()
        .unwrap();
        let blizzard =
            r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --uid=pro --lang=enGB"#;
        let battle = registration(Store::Battlenet, "Overwatch", root, "", blizzard)
            .unwrap()
            .unwrap();
        let mut scan = Scan::default();
        scan.push("Example".into(), ea);
        scan.push("Overwatch".into(), battle);
        assert_eq!(scan.games[0].handle(), "ea:abc");
        assert!(
            matches!(plan(&scan.games[0]).unwrap(),LaunchPlan::Executable{path,..} if path==exe)
        );
        assert_eq!(
            plan(&scan.games[1]).unwrap(),
            LaunchPlan::Battlenet("--exec=launch Pro".into())
        );
        assert!(
            registration(
                Store::Battlenet,
                "Client",
                root,
                "",
                &blizzard.replace("uid=pro", "uid=battle.net")
            )
            .unwrap()
            .is_none()
        );
        assert!(
            registration(
                Store::Battlenet,
                "Other",
                root,
                "",
                &blizzard.replace("uid=pro", "uid=unknown")
            )
            .is_err()
        );
    }

    #[test]
    fn store_merge_preserves_edits_and_partial_scans_preserve_install_state() {
        let mut library = Library::default();
        let mut scan = Scan::default();
        scan.push("Example".into(), Target::Ubisoft { id: 926 });
        assert_eq!(scan.merge(&mut library, Store::Ubisoft).unwrap(), 1);
        library.games[0].name = "My copy".into();
        library.games[0].hidden = true;
        assert_eq!(scan.merge(&mut library, Store::Ubisoft).unwrap(), 0);
        assert!(library.games[0].hidden);
        assert_eq!(library.games[0].name, "My copy");
        let mut empty = Scan::default();
        empty.warnings.push("offline".into());
        empty.merge(&mut library, Store::Ubisoft).unwrap();
        assert_eq!(library.games[0].installed, Some(true));
        empty.warnings.clear();
        empty.merge(&mut library, Store::Ubisoft).unwrap();
        assert_eq!(library.games[0].installed, Some(false));
    }

    #[test]
    fn gog_paths_stay_inside_the_game_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Example");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("game.exe"), "fixture").unwrap();
        std::fs::write(dir.path().join("outside.exe"), "fixture").unwrap();
        assert_eq!(
            installed_executable(&root, Path::new("game.exe")).unwrap(),
            root.join("game.exe")
        );
        assert!(installed_executable(&root, Path::new("../outside.exe")).is_err());
        assert!(installed_executable(&root, Path::new("uninstall.bat")).is_err());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "read-only local Windows client check"]
    fn local_discovery() {
        for store in [Store::Gog, Store::Ubisoft, Store::Ea, Store::Battlenet] {
            match discover(store) {
                Ok(scan) => println!(
                    "{store:?}: {} games, {} warnings",
                    scan.games.len(),
                    scan.warnings.len()
                ),
                Err(e) => println!("{store:?}: {e}"),
            }
        }
    }
}
