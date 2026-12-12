//! Local-only Windows activity sampling. No command lines or process history.
use crate::{
    activity::{Origin, Session},
    library::{Library, Target},
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        ProcessStatus::K32EnumProcesses,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
};

pub fn images() -> Option<Vec<(u32, PathBuf)>> {
    use std::os::windows::ffi::OsStringExt;
    let mut ids = vec![0u32; 1024];
    loop {
        let mut used = 0;
        let bytes = std::mem::size_of_val(ids.as_slice()) as u32;
        // SAFETY: the buffer holds exactly bytes writable bytes and used is an out parameter.
        if unsafe { K32EnumProcesses(ids.as_mut_ptr(), bytes, &mut used) } == 0 {
            return None;
        }
        if used < bytes {
            ids.truncate(used as usize / 4);
            break;
        }
        ids.resize(ids.len() * 2, 0);
    }
    let mut buf = vec![0u16; 32768];
    Some(
        ids.into_iter()
            .filter_map(|pid| {
                // SAFETY: requests query access only. Close each successful handle even on query failure.
                unsafe {
                    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if handle.is_null() {
                        return None;
                    }
                    let mut len = buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
                    CloseHandle(handle);
                    (ok != 0).then(|| {
                        (
                            pid,
                            PathBuf::from(std::ffi::OsString::from_wide(&buf[..len as usize])),
                        )
                    })
                }
            })
            .collect(),
    )
}

fn normalize(path: &Path) -> PathBuf {
    PathBuf::from(
        path.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase(),
    )
}

pub fn matches(library: &Library, images: &[(u32, PathBuf)]) -> HashSet<String> {
    let mut index = HashMap::new();
    let mut direct = HashSet::new();
    for game in &library.games {
        if game.installed == Some(false) || !game.launchable() {
            continue;
        }
        let path = match &game.target {
            Target::Executable { path, .. }
            | Target::Ea { path, .. }
            | Target::Gog { path, .. } => path,
            _ => {
                let Some(root) = &game.metadata.install_root else {
                    continue;
                };
                root
            }
        };
        if !path.is_absolute() || path.parent().is_none() {
            continue;
        }
        index
            .entry(normalize(path))
            .and_modify(|entry| *entry = None)
            .or_insert(Some(game));
        for s in &game.metadata.activity.sessions {
            if s.origin == Origin::Direct
                && let Some((pid, _)) = s.token.as_deref().and_then(|t| t.split_once('-'))
                && let Ok(pid) = pid.parse::<u32>()
            {
                direct.insert(pid);
            }
        }
    }
    let mut found = HashSet::new();
    for (pid, path) in images {
        if direct.contains(pid) {
            continue;
        }
        let path = normalize(path);
        let Some(Some(game)) = path.ancestors().find_map(|p| index.get(p)) else {
            continue;
        };
        if !matches!(
            game.target,
            Target::Executable { .. } | Target::Ea { .. } | Target::Gog { .. }
        ) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if [
                "unins",
                "setup",
                "installer",
                "crash",
                "reporter",
                "launcher",
                "updater",
                "helper",
                "redist",
                "anticheat",
                "overlay",
                "webview",
                "service",
            ]
            .iter()
            .any(|s| name.contains(s))
            {
                continue;
            }
        }
        found.insert(game.handle());
    }
    found
}

#[derive(Clone)]
struct Running {
    start: u64,
    elapsed: u64,
    saved: Option<u64>,
}
#[derive(Clone, Default)]
pub struct Monitor {
    active: HashMap<String, Running>,
}
pub struct Change {
    handle: String,
    run: Running,
}
impl Monitor {
    pub fn sample(&mut self, found: HashSet<String>, now: u64, delta: u64) -> Vec<Change> {
        let mut changes = Vec::new();
        for handle in &found {
            self.active.entry(handle.clone()).or_insert(Running {
                start: now,
                elapsed: 0,
                saved: None,
            });
        }
        self.active.retain(|handle, run| {
            let active = found.contains(handle);
            if run.saved.is_some() {
                run.elapsed += delta.min(10);
            }
            if run.saved.is_none_or(|s| run.elapsed - s >= 60) || !active {
                changes.push(Change {
                    handle: handle.clone(),
                    run: run.clone(),
                });
                run.saved = Some(run.elapsed);
            }
            active
        });
        changes
    }
}
impl Change {
    pub fn apply(self, library: &mut Library) {
        let Some(index) = library.index_of(&self.handle) else {
            return;
        };
        let game = &mut library.games[index];
        let activity = &mut game.metadata.activity;
        if self.run.saved.is_none() {
            // Associate a recent store dispatch with its actual game, once.
            if let Some(request) = activity
                .sessions
                .iter_mut()
                .find(|s| s.origin == Origin::Store && self.run.start.abs_diff(s.started_at) <= 120)
            {
                request.origin = Origin::Detected;
                request.started_at = self.run.start;
                request.seconds = Some(0);
            } else {
                activity.launches = activity.launches.saturating_add(1);
                activity.record(Session {
                    started_at: self.run.start,
                    seconds: Some(0),
                    origin: Origin::Detected,
                    token: None,
                });
            }
            game.last_launched = Some(self.run.start);
        } else if let Some(session) = activity
            .sessions
            .iter_mut()
            .find(|s| s.origin == Origin::Detected && s.started_at == self.run.start)
        {
            let old = session.seconds.unwrap_or_default();
            activity.tracked_seconds = activity
                .tracked_seconds
                .saturating_add(self.run.elapsed.saturating_sub(old));
            session.seconds = Some(self.run.elapsed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn library() -> Library {
        let mut library = Library::default();
        let mut game: crate::library::Game = serde_json::from_str(
            r#"{"name":"Example","target":{"kind":"steam","app_id":42},"installed":true}"#,
        )
        .unwrap();
        game.metadata.install_root = Some(r"C:\Games\Title".into());
        library.add(game).unwrap();
        library
    }
    #[test]
    fn windows_detects_own_image_and_skips_timed_child() {
        let mut lib = library();
        let path = std::env::current_exe().unwrap();
        lib.games[0].target = Target::Executable {
            path,
            arguments: vec![],
            working_directory: None,
        };
        let pid = std::process::id();
        let processes = images()
            .unwrap()
            .into_iter()
            .filter(|p| p.0 == pid)
            .collect::<Vec<_>>();
        assert_eq!(matches(&lib, &processes).len(), 1);
        crate::activity::launched(&mut lib.games[0], 100, Some(format!("{pid}-session")));
        assert!(matches(&lib, &processes).is_empty());
    }
    #[test]
    fn paths_are_scoped_and_ambiguous_roots_are_skipped() {
        let mut lib = library();
        let mut processes = vec![
            (1, r"C:\games\Title2\Game.exe".into()),
            (2, r"C:\games\Title\CrashReporter.exe".into()),
        ];
        assert!(matches(&lib, &processes).is_empty());
        processes.push((3, r"C:\games\title\Bin\Game.exe".into()));
        processes.push((4, r"C:\games\title\Bin\Game.exe".into()));
        assert_eq!(
            matches(&lib, &processes),
            HashSet::from(["steam:42".into()])
        );
        let mut other = lib.games[0].clone();
        other.target = Target::Steam { app_id: 45 };
        lib.add(other).unwrap();
        assert!(matches(&lib, &processes).is_empty());
    }
    #[test]
    fn external_play_and_store_dispatch_checkpoint_once_and_stop() {
        for dispatched in [false, true] {
            let mut lib = library();
            if dispatched {
                crate::activity::launched(&mut lib.games[0], 90, None);
            }
            let mut monitor = Monitor::default();
            for tick in 0..=14 {
                let found = if tick < 13 {
                    HashSet::from(["steam:42".into()])
                } else {
                    HashSet::new()
                };
                for change in monitor.sample(found, 100 + tick * 5, 5) {
                    change.apply(&mut lib);
                }
                if tick == 12 {
                    assert_eq!(lib.games[0].metadata.activity.tracked_seconds, 60);
                }
            }
            let a = &lib.games[0].metadata.activity;
            assert_eq!(a.launches, 1);
            assert_eq!(a.tracked_seconds, 65);
            assert_eq!(a.sessions.len(), 1);
            assert_eq!(a.sessions[0].seconds, Some(65));
            assert_eq!(a.sessions[0].origin, Origin::Detected);
        }
    }
}
