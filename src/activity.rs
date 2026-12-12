//! Per-copy activity. Imported service totals remain independent of local logs.
use crate::library::Game;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    #[default]
    Unsorted,
    Backlog,
    Playing,
    Paused,
    Completed,
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Detected,
    Direct,
    Store,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub started_at: u64,
    pub seconds: Option<u64>,
    pub origin: Origin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) token: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Activity {
    pub progress: Progress,
    pub launches: u64,
    pub tracked_seconds: u64,
    pub sessions: Vec<Session>,
}

impl Activity {
    pub fn empty(&self) -> bool {
        *self == Self::default()
    }
    pub(crate) fn record(&mut self, session: Session) {
        self.sessions.insert(0, session);
        self.sessions.truncate(30);
    }
    pub fn finish(&mut self, token: &str, seconds: u64) -> bool {
        let Some(session) = self.sessions.iter_mut().find(|s| {
            s.token.as_deref() == Some(token) && s.seconds.is_none() && s.origin == Origin::Direct
        }) else {
            return false;
        };
        session.seconds = Some(seconds);
        session.token = None;
        self.tracked_seconds = self.tracked_seconds.saturating_add(seconds);
        true
    }
}

/// Wait off the runtime. A short process can exit before the launch record
/// commits. The sender acknowledges that write, or disconnects on failure.
pub fn time_process(
    mut child: std::process::Child,
    finish: impl FnOnce(String, std::io::Result<u64>) + Send + 'static,
) -> (String, std::sync::mpsc::Sender<()>) {
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    let start = Instant::now();
    let token = format!(
        "{}-{}",
        child.id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let session = token.clone();
    std::thread::spawn(move || {
        let duration = child.wait().map(|_| start.elapsed().as_secs());
        if rx.recv().is_ok() {
            finish(session, duration);
        }
    });
    (token, tx)
}

pub fn launched(game: &mut Game, now: u64, token: Option<String>) {
    let activity = &mut game.metadata.activity;
    activity.launches = activity.launches.saturating_add(1);
    activity.record(Session {
        started_at: now,
        seconds: None,
        origin: if token.is_some() {
            Origin::Direct
        } else {
            Origin::Store
        },
        token,
    });
    game.last_launched = Some(now);
}

pub fn update(game: &mut Game, progress: Progress, minutes: Option<u32>, now: u64) -> Result<()> {
    let activity = &mut game.metadata.activity;
    if let Some(minutes) = minutes {
        ensure!(
            (1..=1440).contains(&minutes),
            "Enter a session of 1 to 1440 minutes"
        );
        let seconds = u64::from(minutes) * 60;
        activity.tracked_seconds = activity.tracked_seconds.saturating_add(seconds);
        activity.record(Session {
            started_at: now.saturating_sub(seconds),
            seconds: Some(seconds),
            origin: Origin::Manual,
            token: None,
        });
        game.last_launched = Some(now);
    }
    activity.progress = progress;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game() -> Game {
        serde_json::from_str(r#"{"name":"Example","target":{"kind":"steam","app_id":1},"metadata":{"playtime_seconds":1200}}"#).unwrap()
    }
    #[test]
    fn child_exit_waits_for_the_committed_launch_and_finishes_once() {
        use std::time::Duration;
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (token, commit) = time_process(child, move |id, result| {
            tx.send((id, result.unwrap())).unwrap()
        });
        let mut game = game();
        launched(&mut game, 10, Some(token.clone()));
        assert!(rx.try_recv().is_err());
        commit.send(()).unwrap();
        let (id, seconds) = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        assert_eq!(id, token);
        assert!(game.metadata.activity.finish(&id, seconds));
        assert_eq!(game.metadata.activity.sessions[0].seconds, Some(seconds));
    }

    #[test]
    fn time_is_counted_once_and_does_not_overwrite_store_totals() {
        let mut game = game();
        launched(&mut game, 50, Some("a".into()));
        launched(&mut game, 65, None);
        let a = &mut game.metadata.activity;
        assert!(a.finish("a", 100));
        assert!(!a.finish("a", 200));
        assert_eq!(a.launches, 2);
        assert_eq!(a.sessions[0].seconds, None);
        assert_eq!(a.tracked_seconds, 100);
        assert_eq!(game.metadata.playtime_seconds, Some(1200));
        update(&mut game, Progress::Completed, Some(3), 800).unwrap();
        assert_eq!(game.metadata.activity.tracked_seconds, 280);
        assert_eq!(game.metadata.activity.launches, 2);
        assert_eq!(game.metadata.activity.sessions[0].started_at, 620);
        let saved = serde_json::to_vec(&game).unwrap();
        assert_eq!(serde_json::from_slice::<Game>(&saved).unwrap(), game);
    }
    #[test]
    fn history_is_bounded_without_losing_aggregates() {
        let mut game = game();
        for minute in 1..=40 {
            update(&mut game, Progress::Playing, Some(1), minute * 60).unwrap();
        }
        assert_eq!(game.metadata.activity.sessions.len(), 30);
        assert_eq!(game.metadata.activity.tracked_seconds, 2400);
        assert!(update(&mut game, Progress::Completed, Some(0), 100).is_err());
        assert!(update(&mut game, Progress::Completed, Some(1441), 100).is_err());
        assert_eq!(game.metadata.activity.progress, Progress::Playing);
    }
}
