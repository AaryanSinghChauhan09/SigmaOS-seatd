//! SeatManager — seat/session lifecycle over a Runner + persisted state.

use crate::model::{Device, DeviceKind, SeatState, Session, SessionState};
use crate::runner::{Runner, RunnerError};
use std::path::{Path, PathBuf};

/// Errors from manager operations.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ManagerError {
    /// Seat not found.
    #[error("seat not found: {0}")]
    SeatNotFound(String),
    /// Session not found.
    #[error("session not found: {0}")]
    SessionNotFound(u64),
    /// Invalid argument.
    #[error("invalid: {0}")]
    Invalid(String),
    /// Runner failure.
    #[error("runner: {0}")]
    Runner(#[from] RunnerError),
    /// State IO failure.
    #[error("state io: {0}")]
    Io(String),
}

/// The seat manager.
pub struct SeatManager<'a> {
    /// Mutable state.
    pub state: &'a mut SeatState,
    /// Runner for spawn/exec/liveness.
    pub runner: &'a dyn Runner,
    /// State file path (for persistence; None = memory only).
    pub state_path: Option<PathBuf>,
}

impl<'a> SeatManager<'a> {
    /// New manager.
    pub fn new(
        state: &'a mut SeatState,
        runner: &'a dyn Runner,
        state_path: Option<PathBuf>,
    ) -> Self {
        Self {
            state,
            runner,
            state_path,
        }
    }

    /// Persist state atomically (tmp+rename) when a path is configured.
    pub fn save(&self) -> Result<(), ManagerError> {
        let Some(path) = &self.state_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ManagerError::Io(e.to_string()))?;
        }
        let text = serde_json::to_string_pretty(&self.state)
            .map_err(|e| ManagerError::Io(e.to_string()))?;
        let tmp = path.with_extension("tmp-seatd");
        std::fs::write(&tmp, text).map_err(|e| ManagerError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| ManagerError::Io(e.to_string()))?;
        Ok(())
    }

    /// Load state from disk (or default).
    pub fn load(path: &Path) -> Result<SeatState, ManagerError> {
        if path.exists() {
            let text =
                std::fs::read_to_string(path).map_err(|e| ManagerError::Io(e.to_string()))?;
            serde_json::from_str(&text).map_err(|e| ManagerError::Io(e.to_string()))
        } else {
            Ok(SeatState::default())
        }
    }

    /// Create a seat (idempotent).
    pub fn create_seat(&mut self, name: &str) -> Result<(), ManagerError> {
        if name.is_empty() {
            return Err(ManagerError::Invalid("empty seat name".into()));
        }
        self.state.seat_mut(name);
        self.save()
    }

    /// Remove an empty seat.
    pub fn remove_seat(&mut self, name: &str) -> Result<(), ManagerError> {
        let seat = self
            .state
            .seats
            .get(name)
            .ok_or_else(|| ManagerError::SeatNotFound(name.into()))?;
        if !seat.sessions.is_empty() {
            return Err(ManagerError::Invalid(format!(
                "seat {name} still has {} session(s)",
                seat.sessions.len()
            )));
        }
        self.state.seats.remove(name);
        self.save()
    }

    /// Tag a device to a seat.
    pub fn add_device(
        &mut self,
        seat: &str,
        path: &str,
        kind: DeviceKind,
    ) -> Result<(), ManagerError> {
        if !self.state.seats.contains_key(seat) {
            return Err(ManagerError::SeatNotFound(seat.into()));
        }
        self.state.seat_mut(seat).devices.insert(Device {
            path: path.to_string(),
            kind,
        });
        self.save()
    }

    /// Untag a device.
    pub fn remove_device(&mut self, seat: &str, path: &str) -> Result<(), ManagerError> {
        let s = self
            .state
            .seats
            .get_mut(seat)
            .ok_or_else(|| ManagerError::SeatNotFound(seat.into()))?;
        let before = s.devices.len();
        s.devices.retain(|d| d.path != path);
        if s.devices.len() == before {
            return Err(ManagerError::Invalid(format!(
                "device {path} not on seat {seat}"
            )));
        }
        self.save()
    }

    /// Open a session on a seat: allocate id, spawn leader, track.
    /// `argv` is the session command; env gets XDG_SEAT/XDG_VTNR/SEATD_VTNR.
    pub fn open_session(
        &mut self,
        seat: &str,
        user: &str,
        vt: Option<u32>,
        argv: &[String],
    ) -> Result<Session, ManagerError> {
        if !self.state.seats.contains_key(seat) {
            return Err(ManagerError::SeatNotFound(seat.into()));
        }
        if argv.is_empty() {
            return Err(ManagerError::Invalid("empty command".into()));
        }
        let mut env = vec![
            ("XDG_SEAT".to_string(), seat.to_string()),
            ("USER".to_string(), user.to_string()),
        ];
        if let Some(v) = vt {
            env.push(("XDG_VTNR".to_string(), v.to_string()));
            env.push(("SEATD_VTNR".to_string(), v.to_string()));
        }
        // FakeRunner records without executing; SysRunner spawns for real.
        let spawned = self.runner.spawn(argv, &env)?;
        let id = self.state.next_session_id;
        self.state.next_session_id += 1;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let session = Session {
            id,
            seat: seat.to_string(),
            vt,
            user: user.to_string(),
            leader_pid: spawned.pid,
            state: SessionState::Active,
            command: argv.join(" "),
            created: now,
        };
        self.state.sessions.insert(id, session.clone());
        self.state.seat_mut(seat).sessions.push(id);
        self.save()?;
        Ok(session)
    }

    /// Close a session: kill leader if alive, mark closed, detach from seat.
    pub fn close_session(&mut self, id: u64) -> Result<(), ManagerError> {
        let session = self
            .state
            .sessions
            .get_mut(&id)
            .ok_or(ManagerError::SessionNotFound(id))?;
        if session.state == SessionState::Closed {
            return Ok(());
        }
        session.state = SessionState::Closing;
        // best-effort terminate via SIGTERM-equivalent: kill through /proc is
        // not possible without libc; we mark closing and let reaper finish.
        // For real runners we attempt `kill <pid>` via exec.
        if self.runner.real() && session.leader_pid > 0 && self.runner.pid_alive(session.leader_pid)
        {
            let _ = self
                .runner
                .exec(&["kill".to_string(), session.leader_pid.to_string()]);
        }
        session.state = SessionState::Closed;
        if let Some(seat) = self.state.seats.get_mut(&session.seat) {
            seat.sessions.retain(|s| *s != id);
        }
        self.save()
    }

    /// Activate a VT on a seat (runs `chvt <n>` — needs privileges; the
    /// runner reports failure honestly when unavailable).
    pub fn activate_vt(&self, vt: u32) -> Result<(), ManagerError> {
        if vt == 0 {
            return Err(ManagerError::Invalid("vt 0 is not activatable".into()));
        }
        if !self.runner.real() {
            return Ok(()); // fake runner: record-only
        }
        self.runner
            .exec(&["chvt".to_string(), vt.to_string()])
            .map_err(ManagerError::Runner)?;
        Ok(())
    }

    /// Reap dead sessions: mark Closed when leader PID no longer alive.
    /// Returns ids reaped.
    pub fn reap(&mut self) -> Vec<u64> {
        let mut reaped = Vec::new();
        let ids: Vec<u64> = self.state.sessions.keys().copied().collect();
        for id in ids {
            let dead = {
                let s = &self.state.sessions[&id];
                s.state == SessionState::Active
                    && s.leader_pid > 0
                    && !self.runner.pid_alive(s.leader_pid)
            };
            if dead {
                let s = self.state.sessions.get_mut(&id).unwrap();
                s.state = SessionState::Closed;
                if let Some(seat) = self.state.seats.get_mut(&s.seat) {
                    seat.sessions.retain(|x| *x != id);
                }
                reaped.push(id);
            }
        }
        if !reaped.is_empty() {
            let _ = self.save();
        }
        reaped
    }

    /// All seats summary for display.
    pub fn seat_summary(&self) -> Vec<(String, usize, usize)> {
        self.state
            .seats
            .values()
            .map(|s| (s.name.clone(), s.devices.len(), s.sessions.len()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SeatState;
    use crate::runner::FakeRunner;

    fn mgr<'a>(st: &'a mut SeatState, r: &'a FakeRunner) -> SeatManager<'a> {
        SeatManager::new(st, r, None)
    }

    #[test]
    fn create_and_remove_seat() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = mgr(&mut st, &r);
        // Act
        m.create_seat("seat0").unwrap();
        // Assert
        assert!(m.state.seats.contains_key("seat0"));
        m.remove_seat("seat0").unwrap();
        assert!(!m.state.seats.contains_key("seat0"));
    }

    #[test]
    fn remove_seat_with_sessions_fails() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = mgr(&mut st, &r);
        m.create_seat("seat0").unwrap();
        m.open_session("seat0", "u", Some(1), &["sh".into()])
            .unwrap();
        // Act + Assert
        assert!(m.remove_seat("seat0").is_err());
    }

    #[test]
    fn add_and_remove_device() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = mgr(&mut st, &r);
        m.create_seat("seat0").unwrap();
        // Act
        m.add_device("seat0", "/dev/dri/card0", DeviceKind::Drm)
            .unwrap();
        // Assert
        assert!(m.state.seats["seat0"].has_drm_master());
        m.remove_device("seat0", "/dev/dri/card0").unwrap();
        assert!(!m.state.seats["seat0"].has_drm_master());
    }

    #[test]
    fn open_session_spawns_with_seat_env() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = mgr(&mut st, &r);
        m.create_seat("seat0").unwrap();
        // Act — fake runner: no real spawn but session tracked
        let s = m
            .open_session("seat0", "alice", Some(3), &["startx".into()])
            .unwrap();
        // Assert
        assert_eq!(s.seat, "seat0");
        assert_eq!(s.vt, Some(3));
        assert_eq!(s.user, "alice");
        assert!(m.state.sessions.contains_key(&s.id));
        assert!(m.state.seats["seat0"].sessions.contains(&s.id));
    }

    #[test]
    fn close_session_marks_closed_and_detaches() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = mgr(&mut st, &r);
        m.create_seat("seat0").unwrap();
        let s = m.open_session("seat0", "u", None, &["sh".into()]).unwrap();
        // Act
        m.close_session(s.id).unwrap();
        // Assert
        assert_eq!(m.state.sessions[&s.id].state, SessionState::Closed);
        assert!(m.state.seats["seat0"].sessions.is_empty());
    }

    #[test]
    fn reap_dead_sessions() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        st.seats
            .insert("seat0".into(), crate::model::Seat::new("seat0"));
        // simulate a session whose leader pid is already dead
        let id = st.next_session_id;
        st.next_session_id += 1;
        st.sessions.insert(
            id,
            Session {
                id,
                seat: "seat0".into(),
                vt: None,
                user: "u".into(),
                leader_pid: 999999, // not in fake alive set → dead
                state: SessionState::Active,
                command: "x".into(),
                created: 0,
            },
        );
        st.seat_mut("seat0").sessions.push(id);
        // Act
        let mut m = mgr(&mut st, &r);
        let reaped = m.reap();
        // Assert — FakeRunner.pid_alive checks its own set; 999999 absent → reaped
        assert_eq!(reaped, vec![id]);
    }

    #[test]
    fn open_session_unknown_seat_fails() {
        // Arrange
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = mgr(&mut st, &r);
        // Act + Assert
        assert!(matches!(
            m.open_session("nope", "u", None, &["sh".into()]),
            Err(ManagerError::SeatNotFound(_))
        ));
    }

    #[test]
    fn state_persists_roundtrip() {
        // Arrange
        let d = std::env::temp_dir().join(format!("seatd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("state.json");
        let mut st = SeatState::default();
        {
            let r = FakeRunner::new();
            let mut m = SeatManager::new(&mut st, &r, Some(path.clone()));
            m.create_seat("seat0").unwrap();
        }
        // Act — reload
        let st2 = SeatManager::load(&path).unwrap();
        // Assert
        assert!(st2.seats.contains_key("seat0"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
