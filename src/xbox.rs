//! Xbox / Microsoft Store local import: installed games, mirroring
//! how Playnite lists `GetUWPApps` entries.
//!
//! The scan asks PowerShell for each package's manifest (`AppId` and display
//! name per `Application`), because `C:\Program Files\WindowsApps` is ACL
//! protected and Rust cannot read `AppxManifest.xml` directly. Only
//! Store-signed packages registered with GamingServices (or shipping
//! `MicrosoftGame.config`) survive, and only applications with a
//! Start/AppsFolder entry (`AppListEntry="none"` is skipped, like Playnite's
//! `AppListEntry != "none"` filter); frameworks, resource packages and
//! Windows OS components never become games. Friendly titles resolve through
//! `Get-StartApps`.
//!
//! This covers Xbox PC / Game Pass titles installed on this machine (they
//! are Appx packages too). Owned-but-not-installed Game Pass catalog titles
//! need an authenticated Xbox API and stay future work: Playnite's own Xbox
//! auth has repeatedly broken, so this import stays login-free on purpose.
//! Store sidecar packages (DLC, stubs and launch trackers) and opaque GUID-name
//! system entries are skipped; anything else launchable imports with a
//! correct moniker and can be hidden, exactly like Steam hidden entries.

use crate::game_pass::valid_product_id;
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XboxGame {
    /// AppsFolder moniker `<PackageFamilyName>!<AppId>`.
    pub package_id: String,
    pub product_id: Option<String>,
    pub name: String,
    pub install_location: Option<PathBuf>,
}

#[derive(Default)]
pub struct ImportOptions {
    /// Override for tests/dev: a JSON file holding `Get-AppxPackage` output.
    pub appx_json: Option<PathBuf>,
    /// Override for the PowerShell lookup itself (tests).
    pub raw_appx_json: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportResult {
    pub games: Vec<XboxGame>,
    pub warnings: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct AppxPackage {
    #[serde(default, alias = "Name")]
    name: String,
    #[serde(default, alias = "PackageFamilyName")]
    package_family_name: String,
    /// Manifest `Application/@Id` (the `!App` half of the AppsFolder
    /// moniker). Absent in legacy `Select-Object` JSON, which falls back to
    /// the StartApps moniker or reading the local manifest file.
    #[serde(default, alias = "AppId")]
    app_id: String,
    /// Manifest `VisualElements/@DisplayName`, unless it is an unresolvable
    /// `ms-resource:` reference (PowerShell already blanks those). The scan
    /// prefers the `Get-StartApps` friendly title when it has one.
    #[serde(default, alias = "DisplayName")]
    display_name: String,
    #[serde(default, alias = "InstallLocation")]
    install_location: String,
    #[serde(default, alias = "IsFramework")]
    is_framework: bool,
    #[serde(default, alias = "IsResourcePackage")]
    is_resource_package: bool,
    #[serde(default)]
    app_user_model_id: String,
}

/// Import installed Xbox (UWP) games. Windows-only; elsewhere this fails
/// with a clear message instead of pretending to scan.
pub fn import(options: ImportOptions) -> Result<ImportResult> {
    let text = if let Some(raw) = options.raw_appx_json {
        raw
    } else if let Some(path) = options.appx_json {
        std::fs::read_to_string(&path)
            .with_context(|| format!("Cannot read Xbox package list '{}'", path.display()))?
    } else {
        read_appx_packages()?
    };
    Ok(parse_appx(&text))
}

/// Run PowerShell to list installed packages with their manifest-derived
/// launchable applications as JSON. Only Store-signed packages registered
/// with GamingServices (or shipping `MicrosoftGame.config`) survive, and
/// friendly titles resolve through `Get-StartApps`. `powershell` 5.1 ships
/// with Windows; `pwsh` is the fallback. `-ExecutionPolicy Bypass` keeps
/// locked-down machine policies from failing the scan.
///
/// The script travels over stdin (`-Command -`), never the command line:
/// argv quoting mangles embedded quotes, while stdin arrives byte-exact.
#[cfg(windows)]
fn read_appx_packages() -> Result<String> {
    // WinPS 5.1 syntax only (no `?:`, no `??`). Hidden apps
    // (`AppListEntry="none"`) and unreadable manifests never leave
    // PowerShell, where the package APIs work without file access.
    const SCAN: &str = "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new(); $startNames = @{}; Get-StartApps | ForEach-Object { $startNames[$_.AppID] = $_.Name }; $gaming = Get-Item -LiteralPath 'HKLM:\\SOFTWARE\\Microsoft\\GamingServices\\PackageRepository\\Package' -ErrorAction SilentlyContinue; $rows = @(Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage -and $_.SignatureKind -eq 'Store' } | ForEach-Object { $pkg = $_; if ([string]::IsNullOrWhiteSpace($pkg.InstallLocation)) { return }; $registered = $null -ne $gaming -and $gaming.Property -contains $pkg.PackageFullName; $hasConfig = Test-Path -LiteralPath (Join-Path $pkg.InstallLocation 'MicrosoftGame.config') -PathType Leaf -ErrorAction SilentlyContinue; if (-not ($registered -or $hasConfig)) { return }; try { $man = Get-AppxPackageManifest -Package $pkg.PackageFullName } catch { $man = $null }; if ($null -eq $man -or $null -eq $man.Package.Applications) { return }; foreach ($app in @($man.Package.Applications.Application)) { if ($null -eq $app) { continue }; $id = $app.GetAttribute('Id'); if ([string]::IsNullOrWhiteSpace($id)) { continue }; if ($app.OuterXml -match 'AppListEntry=\"none\"') { continue }; $disp = ''; $m = [regex]::Match($app.OuterXml, 'DisplayName=\"([^\"]*)\"'); if ($m.Success) { $disp = $m.Groups[1].Value }; if ($disp -like 'ms-resource*') { $disp = '' }; $appKey = $pkg.PackageFamilyName + '!' + $id; $resolved = $startNames[$appKey]; if (-not [string]::IsNullOrWhiteSpace($resolved)) { $disp = $resolved }; [pscustomobject]@{ Name = $pkg.Name; PackageFamilyName = $pkg.PackageFamilyName; AppId = $id; DisplayName = $disp; InstallLocation = $pkg.InstallLocation; IsFramework = [bool]$pkg.IsFramework; IsResourcePackage = [bool]$pkg.IsResourcePackage; app_user_model_id = $appKey } } }); $rows | ConvertTo-Json -Depth 3 -Compress";
    let mut missing = 0;
    for shell in ["powershell", "pwsh"] {
        match run_scan_script(shell, SCAN) {
            Ok(output) => {
                if !output.status.success() {
                    let detail = decode_ps_output(&output.stderr);
                    let detail = detail.trim().chars().take(300).collect::<String>();
                    if detail.is_empty() {
                        bail!("Xbox package lookup failed; PowerShell reported an error");
                    }
                    bail!("Xbox package lookup failed: {detail}");
                }
                return Ok(decode_ps_output(&output.stdout));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing += 1;
                continue;
            }
            Err(error) => return Err(error).context("Cannot list Xbox packages"),
        }
    }
    if missing > 0 {
        bail!("Cannot list Xbox packages; no PowerShell is available");
    }
    unreachable!("shell list is never empty")
}

/// Feed a script to PowerShell over stdin and collect its output.
#[cfg(windows)]
fn run_scan_script(shell: &str, script: &str) -> std::io::Result<std::process::Output> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    let mut child = std::process::Command::new(shell)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            "-",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .expect("scan script needs piped stdin")
        .write_all(script.as_bytes())?;
    child.wait_with_output()
}

/// PowerShell console output is usually UTF-8 but can arrive as UTF-16LE;
/// never fail the whole import on undecodable bytes.
fn decode_ps_output(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let mut data = bytes;
    if data.starts_with(&[0xFF, 0xFE]) {
        data = &data[2..];
    }
    if data.len().is_multiple_of(2) {
        let mut units = Vec::with_capacity(data.len() / 2);
        let mut i = 0;
        while i + 1 < data.len() {
            units.push(u16::from_le_bytes([data[i], data[i + 1]]));
            i += 2;
        }
        if let Ok(text) = String::from_utf16(&units) {
            return text;
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(not(windows))]
fn read_appx_packages() -> Result<String> {
    bail!("Xbox import needs Windows; UWP packages cannot be listed here")
}

/// Parse package JSON. Handles an array, a single object, or empty output.
/// Rows carry one manifest `Application` each: frameworks, resource
/// packages, OS components and malformed entries are skipped with aggregate
/// warnings instead of failing the import or flooding it per row.
pub fn parse_appx(text: &str) -> ImportResult {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return ImportResult::default();
    }
    let values = match serde_json::from_str::<serde_json::Value>(trimmed) {
        Ok(serde_json::Value::Array(rows)) => rows,
        Ok(row @ serde_json::Value::Object(_)) => vec![row],
        _ => {
            return ImportResult {
                games: Vec::new(),
                warnings: vec![
                    "Xbox package list could not be understood; nothing was imported".into(),
                ],
            };
        }
    };

    let mut warnings = Vec::new();
    let mut by_id: HashMap<String, XboxGame> = HashMap::new();
    let mut skipped_frameworks = 0;
    let mut skipped_system = 0;
    let mut skipped_broken = 0;
    for value in values {
        let Ok(package) = serde_json::from_value::<AppxPackage>(value) else {
            warnings.push("Skipping an invalid Xbox package record".into());
            continue;
        };
        let family = package.package_family_name.trim().to_string();
        if family.is_empty() {
            skipped_broken += 1;
            continue;
        }
        if package.is_framework || package.is_resource_package {
            skipped_frameworks += 1;
            continue;
        }
        let install = if package.install_location.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(package.install_location.trim()))
        };
        if install.as_deref().is_some_and(under_windows_root) {
            skipped_system += 1;
            continue;
        }
        let app_id = if !package.app_id.trim().is_empty() {
            package.app_id.trim().to_string()
        } else {
            let moniker = package.app_user_model_id.trim();
            if moniker.is_empty() {
                // Legacy `Select-Object` JSON without manifest data.
                app_id_for_install(install.as_deref())
            } else if package_family(moniker).eq_ignore_ascii_case(&family) {
                moniker
                    .split_once('!')
                    .map_or_else(|| "App".into(), |(_, id)| id.to_string())
            } else {
                warnings.push("Skipping an Xbox package with a mismatched application ID".into());
                continue;
            }
        };
        let name = if package.display_name.trim().is_empty() {
            if package.name.trim().is_empty() {
                family.clone()
            } else {
                package.name.trim().to_string()
            }
        } else {
            package.display_name.trim().to_string()
        };
        let package_id = format!("{family}!{app_id}");
        if by_id.contains_key(&package_id.to_lowercase()) {
            continue;
        };
        by_id
            .entry(package_id.to_ascii_lowercase())
            .or_insert(XboxGame {
                package_id,
                product_id: install.as_deref().and_then(store_id_for_install),
                name,
                install_location: install,
            });
    }
    if skipped_frameworks > 0 {
        warnings.push(format!(
            "Skipped {skipped_frameworks} framework/resource packages (support libraries, not games)"
        ));
    }
    if skipped_system > 0 {
        warnings.push(format!(
            "Skipped {skipped_system} Windows components (Settings and other OS entries, not games)"
        ));
    }
    if skipped_broken > 0 {
        warnings.push(format!(
            "Skipped {skipped_broken} packages without a family name"
        ));
    }
    let mut games: Vec<XboxGame> = by_id.into_values().collect();
    games.sort_by(|a, b| a.name.cmp(&b.name).then(a.package_id.cmp(&b.package_id)));
    ImportResult { games, warnings }
}

/// True when `dir` lives under the Windows directory, where Store games
/// never install (they use `WindowsApps`/`XboxGames`). OS components
/// (Settings, widget hosts, ...) are skipped on that basis.
fn under_windows_root(dir: &Path) -> bool {
    let root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("windir"))
        .unwrap_or_else(|_| "C:\\Windows".to_string());
    let normal = |p: &str| p.replace('/', "\\").to_ascii_lowercase();
    let dir = normal(&dir.to_string_lossy());
    let mut root = normal(&root);
    while root.ends_with('\\') {
        root.pop();
    }
    dir == root || dir.starts_with(&format!("{root}\\"))
}

pub fn package_family(moniker: &str) -> &str {
    moniker.split_once('!').map_or("", |(family, _)| family)
}

fn store_id_for_install(directory: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(directory.join("MicrosoftGame.config"))
        .ok()?
        .take(64 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    let id = text
        .split_once("<StoreId>")?
        .1
        .split_once("</StoreId>")?
        .0
        .trim();
    valid_product_id(id).then(|| id.to_ascii_uppercase())
}

pub(crate) fn is_junk_package_id(package_id: &str) -> bool {
    let family = package_id.split('!').next().unwrap_or(package_id);
    is_junk_package_name(family.rsplit_once('_').map_or(family, |(name, _)| name))
}

fn is_junk_package_name(name: &str) -> bool {
    let normalized = name.trim().to_ascii_lowercase();
    // shortcut: Appx has no game category; add known game prefixes or use account title matching.
    ["dlc", "tracker", "gamestub", "starterpack"]
        .iter()
        .any(|part| normalized.contains(part))
        || (normalized.len() == 36
            && normalized
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() || ch == '-'))
        || is_non_game_package_name(&normalized)
}

fn is_non_game_package_name(name: &str) -> bool {
    const MICROSOFT_GAMES: &[&str] = &[
        "microsoft.fortebasegame",
        "microsoft.minecraft",
        "microsoft.ageofempires",
        "microsoft.flightsimulator",
        "microsoft.stateofdecay",
        "microsoft.halo",
        "microsoft.gears",
        "microsoft.seaofthieves",
    ];
    const NON_GAME_APPS: &[&str] = &[
        "19453.net.rufus",
        "40174mourinaruto.nanazip",
        "64885blueedge.onecalendar",
        "advancedmicrodevicesinc-rsxcm",
        "appleinc.applemusicwin",
        "4df9e0f8.netflix",
        "canva.affinity",
        "pythonsoftwarefoundation.python",
        "signalrgb",
        "notepadplusplus",
        "openai.codex",
        "raycast.raycast",
        "microsoftteams",
        "msteams",
        "windbg",
    ];
    let microsoft_package = [
        "microsoft.",
        "microsoftwindows.",
        "microsoftcorporationii.",
        "windows.",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix));
    (microsoft_package
        && !MICROSOFT_GAMES
            .iter()
            .any(|prefix| name.starts_with(prefix)))
        || NON_GAME_APPS.iter().any(|prefix| name.starts_with(prefix))
}

/// Best-effort Application Id from `AppxManifest.xml`. Most games use `App`;
/// when the manifest is missing or unreadable we keep that default and let
/// the user hide the entry if it does not launch.
fn app_id_for_install(install: Option<&Path>) -> String {
    let Some(dir) = install else {
        return "App".into();
    };
    let manifest = dir.join("AppxManifest.xml");
    let text = match std::fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(_) => return "App".into(),
    };
    // Minimal scan for `<Application ... Id="...">` without an XML dependency.
    // Skips the plural `<Applications>` container element.
    let mut search = text.as_str();
    while let Some(start) = search.find("<Application") {
        let from_start = &search[start..];
        if from_start.starts_with("<Applications") {
            search = &from_start["<Applications".len().min(from_start.len())..];
            continue;
        }
        let end = from_start.find('>').unwrap_or(from_start.len());
        let tag = &from_start[..end];
        if let Some(id) = application_id(tag) {
            return id;
        }
        search = &from_start["<Application".len().min(from_start.len())..];
    }
    "App".into()
}

fn application_id(tag: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(pos) = rest.find("Id") {
        rest = &rest[pos + 2..];
        let rest_trim = rest.trim_start_matches([' ', '\t', '\n', '\r', '=']);
        let quote = rest_trim.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let after = &rest_trim[1..];
        if let Some(end) = after.find(quote) {
            let id = after[..end].trim().to_string();
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_array_single_object_and_empty() {
        let parsed = parse_appx(
            r#"[{"Name":"Halo Infinite","PackageFamilyName":"MS.Halo_abc","InstallLocation":"C:\\Games\\Halo"}]"#,
        );
        assert_eq!(parsed.games.len(), 1);
        assert_eq!(parsed.games[0].package_id, "MS.Halo_abc!App");

        let single = parse_appx(
            r#"{"Name":"Grounded","PackageFamilyName":"MS.Grounded_xyz","InstallLocation":""}"#,
        );
        assert_eq!(single.games.len(), 1);
        assert_eq!(single.games[0].install_location, None);

        assert!(parse_appx("").games.is_empty());
        assert!(parse_appx("null").games.is_empty());
        let bad = parse_appx("{ not json");
        assert!(bad.games.is_empty());
        assert!(!bad.warnings.is_empty());
    }

    #[test]
    fn manifest_rows_use_app_id_and_display_name() {
        let parsed = parse_appx(
            r#"[{"Name":"MSTeams","PackageFamilyName":"MSTeams_8wekyb3d8bbwe","AppId":"MSTeams","DisplayName":"Microsoft Teams","InstallLocation":"C:\\Program Files\\WindowsApps\\MSTeams_x64__8wekyb3d8bbwe","IsFramework":false,"IsResourcePackage":false}]"#,
        );
        assert_eq!(parsed.games.len(), 1);
        assert_eq!(parsed.games[0].package_id, "MSTeams_8wekyb3d8bbwe!MSTeams");
        assert_eq!(parsed.games[0].name, "Microsoft Teams");
        assert!(parsed.warnings.is_empty());
    }

    #[test]
    fn blank_display_name_falls_back_to_package_name() {
        let parsed = parse_appx(
            r#"[{"Name":"Microsoft.MicrosoftStickyNotes","PackageFamilyName":"Microsoft.MicrosoftStickyNotes_8wekyb3d8bbwe","AppId":"App","DisplayName":"","InstallLocation":"C:\\Program Files\\WindowsApps\\Sticky","IsFramework":false,"IsResourcePackage":false}]"#,
        );
        assert_eq!(parsed.games.len(), 1);
        assert_eq!(parsed.games[0].name, "Microsoft.MicrosoftStickyNotes");
    }

    #[test]
    fn filters_frameworks_resources_and_windows_components() {
        let parsed = parse_appx(
            r#"[
                {"Name":"Game","PackageFamilyName":"Game_abc","AppId":"Game","DisplayName":"Game","InstallLocation":"C:\\XboxGames\\Game","IsFramework":false,"IsResourcePackage":false},
                {"Name":"VCLibs","PackageFamilyName":"VCLibs_abc","AppId":"App","DisplayName":"","InstallLocation":"","IsFramework":true,"IsResourcePackage":false},
                {"Name":"LangPack","PackageFamilyName":"LangPack_abc","AppId":"App","DisplayName":"","InstallLocation":"","IsFramework":false,"IsResourcePackage":true},
                {"Name":"windows.immersivecontrolpanel","PackageFamilyName":"windows.immersivecontrolpanel_cw5n1h2txyewy","AppId":"microsoft.windows.immersivecontrolpanel","DisplayName":"","InstallLocation":"C:\\Windows\\ImmersiveControlPanel","IsFramework":false,"IsResourcePackage":false}
            ]"#,
        );
        assert_eq!(parsed.games.len(), 1);
        assert_eq!(parsed.games[0].package_id, "Game_abc!Game");
        assert_eq!(parsed.warnings.len(), 2, "one aggregate per skip class");
        assert!(parsed.warnings.iter().any(|w| w.contains("framework")));
        assert!(
            parsed
                .warnings
                .iter()
                .any(|w| w.contains("Windows components"))
        );
    }

    #[test]
    fn dedupes_case_insensitively_and_sorts() {
        let parsed = parse_appx(
            r#"[{"Name":"Zulu","PackageFamilyName":"FAM_Z","InstallLocation":""},
                {"Name":"Alpha","PackageFamilyName":"fam_a","InstallLocation":""},
                {"Name":"Alpha Copy","PackageFamilyName":"FAM_A","InstallLocation":""}]"#,
        );
        assert_eq!(parsed.games.len(), 2);
        assert_eq!(parsed.games[0].name, "Alpha");
    }

    #[test]
    fn reads_valid_store_id_from_the_installed_game_config() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("MicrosoftGame.config");
        let input = serde_json::json!({
            "Name": "Title",
            "PackageFamilyName": "Family_PC",
            "InstallLocation": dir.path(),
            "app_user_model_id": "Family_PC!Game",
        })
        .to_string();
        std::fs::write(&config, "<Game><StoreId> 9p8lr42ptrgj </StoreId></Game>").unwrap();
        assert_eq!(
            parse_appx(&input).games[0].product_id.as_deref(),
            Some("9P8LR42PTRGJ")
        );
        std::fs::write(&config, "<Game><StoreId>bad/id</StoreId></Game>").unwrap();
        assert_eq!(parse_appx(&input).games[0].product_id, None);
    }

    #[test]
    fn reads_app_id_from_manifest_or_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("AppxManifest.xml"),
            r#"<Package><Applications><Application Id="Game" /></Applications></Package>"#,
        )
        .unwrap();
        assert_eq!(app_id_for_install(Some(dir.path())), "Game");
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(app_id_for_install(Some(empty.path())), "App");
        assert_eq!(app_id_for_install(None), "App");
        assert!(application_id(r#"Application Id="Main""#).is_some());
    }

    #[test]
    fn monikers_require_family_and_app() {
        assert!(crate::launch::xbox_shell_moniker("Fam!App").is_ok());
        assert!(crate::launch::xbox_shell_moniker("Fam").is_err());
        assert!(crate::launch::xbox_shell_moniker("  ").is_err());
    }

    #[test]
    fn windows_root_matching_ignores_case_separators_and_trailing_slash() {
        for dir in [
            "C:\\Windows",
            "C:\\Windows\\",
            "C:\\Windows\\SystemApps\\Foo",
            "c:/windows/immersivecontrolpanel",
        ] {
            assert!(under_windows_root(Path::new(dir)), "{dir}");
        }
        for dir in ["C:\\WindowsApps\\Game", "C:\\XboxGames\\Game", "C:\\Games"] {
            assert!(!under_windows_root(Path::new(dir)), "{dir}");
        }
    }

    #[test]
    fn decodes_utf16_powershell_output() {
        let json = r#"[{"Name":"G","PackageFamilyName":"F","AppId":"A","InstallLocation":""}]"#;
        let mut bytes = vec![0xFF, 0xFE];
        for unit in json.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert!(decode_ps_output(&bytes).contains("PackageFamilyName"));
        assert!(decode_ps_output(json.as_bytes()).contains("PackageFamilyName"));
        // Truncated output never panics; it degrades to a lossy string.
        assert!(!decode_ps_output(&[0xFF, 0xFE, 0x41]).is_empty());
    }
    #[test]
    fn missing_family_name_warns() {
        let parsed =
            parse_appx(r#"[{"Name":"No Fam","PackageFamilyName":"","InstallLocation":""}]"#);
        assert!(parsed.games.is_empty());
        assert!(!parsed.warnings.is_empty());
    }
}
