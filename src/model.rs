//! Seat/session/device model — seatd-inspired seat management.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Kind of a seat device (simplified udev seat tags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DeviceKind {
    /// DRM render node (master).
    #[serde(rename = "drm")]
    Drm,
    /// Input device (pointer/keyboard/touch).
    #[serde(rename = "input")]
    Input,
    /// Video/VT device.
    #[serde(rename = "video")]
    Video,
    /// Unknown/other tagged device.
    #[serde(rename = "other")]
    Other,
}

impl DeviceKind {
    /// Parse from CLI string.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "drm" => Some(Self::Drm),
            "input" => Some(Self::Input),
            "video" => Some(Self::Video),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    /// All kinds.
    pub fn names() -> &'static [&'static str] {
        &["drm", "input", "video", "other"]
    }
}

/// A device tagged to a seat.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Device {
    /// Device path (e.g. /dev/dri/card0).
    pub path: String,
    /// Device kind.
    pub kind: DeviceKind,
}

/// Session lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    /// Running on the seat.
    Active,
    /// Closing (leader exiting).
    Closing,
    /// Fully closed.
    Closed,
}

/// A login session bound to a seat + VT.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Unique session id (monotonic).
    pub id: u64,
    /// Seat name this session runs on.
    pub seat: String,
    /// VT number, if any.
    pub vt: Option<u32>,
    /// User name.
    pub user: String,
    /// Session leader PID (0 = not spawned / unknown).
    pub leader_pid: u32,
    /// Lifecycle state.
    pub state: SessionState,
    /// Command line (argv joined).
    pub command: String,
    /// Unix timestamp (seconds) of creation.
    pub created: u64,
}

/// A seat: named collection of devices + sessions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Seat {
    /// Seat name (e.g. "seat0").
    pub name: String,
    /// Tagged devices.
    pub devices: BTreeSet<Device>,
    /// Sessions on this seat (ids).
    pub sessions: Vec<u64>,
}

impl Seat {
    /// New empty seat.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            devices: BTreeSet::new(),
            sessions: Vec::new(),
        }
    }

    /// Whether the seat has the DRM master device.
    pub fn has_drm_master(&self) -> bool {
        self.devices.iter().any(|d| d.kind == DeviceKind::Drm)
    }

    /// Number of active sessions.
    pub fn active_sessions(&self) -> usize {
        self.sessions.len()
    }
}

/// Whole seat-manager state (persisted).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeatState {
    /// All seats by name.
    pub seats: std::collections::BTreeMap<String, Seat>,
    /// All sessions by id.
    pub sessions: std::collections::BTreeMap<u64, Session>,
    /// Next session id.
    pub next_session_id: u64,
}

impl SeatState {
    /// Get or create a seat.
    pub fn seat_mut(&mut self, name: &str) -> &mut Seat {
        self.seats
            .entry(name.to_string())
            .or_insert_with(|| Seat::new(name))
    }

    /// All active sessions across seats.
    pub fn active_sessions(&self) -> Vec<&Session> {
        self.sessions
            .values()
            .filter(|s| s.state == SessionState::Active)
            .collect()
    }

    /// Find session by id.
    pub fn session(&self, id: u64) -> Option<&Session> {
        self.sessions.get(&id)
    }

    /// Sessions on a seat.
    pub fn sessions_on(&self, seat: &str) -> Vec<&Session> {
        self.sessions
            .values()
            .filter(|s| s.seat == seat && s.state == SessionState::Active)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_device_and_session_tracking() {
        // Arrange
        let mut st = SeatState::default();
        // Act
        let seat = st.seat_mut("seat0");
        seat.devices.insert(Device {
            path: "/dev/dri/card0".into(),
            kind: DeviceKind::Drm,
        });
        st.next_session_id = 1;
        st.sessions.insert(
            1,
            Session {
                id: 1,
                seat: "seat0".into(),
                vt: Some(1),
                user: "u".into(),
                leader_pid: 0,
                state: SessionState::Active,
                command: "sh".into(),
                created: 0,
            },
        );
        st.seat_mut("seat0").sessions.push(1);
        // Assert
        assert!(st.seat_mut("seat0").has_drm_master());
        assert_eq!(st.active_sessions().len(), 1);
        assert_eq!(st.sessions_on("seat0").len(), 1);
    }
}
