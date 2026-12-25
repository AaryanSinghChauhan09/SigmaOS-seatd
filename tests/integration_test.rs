//! Integration tests for SigmaOS-seatd — full manager lifecycle with
//! FakeRunner: seat → device → session → reap/close → persist.

use sigmaos_seatd_lib::runner::FakeRunner;
use sigmaos_seatd_lib::{DeviceKind, SeatManager, SeatState};

#[test]
fn full_seat_session_lifecycle() {
    // Arrange
    let mut st = SeatState::default();
    let r = FakeRunner::new();
    let mut m = SeatManager::new(&mut st, &r, None);
    // Act — seat + device + session
    m.create_seat("seat0").unwrap();
    m.add_device("seat0", "/dev/dri/card0", DeviceKind::Drm)
        .unwrap();
    let s = m
        .open_session("seat0", "alice", Some(1), &["startx".into()])
        .unwrap();
    // Assert — session tracked, env recorded by fake runner
    assert_eq!(s.seat, "seat0");
    assert_eq!(m.state.active_sessions().len(), 1);
    let spawned = r.spawned.lock().unwrap();
    assert!(spawned[0]
        .1
        .iter()
        .any(|(k, v)| k == "XDG_SEAT" && v == "seat0"));
    // Act — close
    m.close_session(s.id).unwrap();
    // Assert
    assert!(m.state.active_sessions().is_empty());
}

#[test]
fn state_roundtrip_via_disk() {
    // Arrange
    let d = std::env::temp_dir().join(format!("seatd-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("state.json");
    {
        let mut st = SeatState::default();
        let r = FakeRunner::new();
        let mut m = SeatManager::new(&mut st, &r, Some(path.clone()));
        m.create_seat("seat1").unwrap();
        m.add_device("seat1", "/dev/input/event0", DeviceKind::Input)
            .unwrap();
    }
    // Act
    let st2 = SeatManager::load(&path).unwrap();
    // Assert
    assert!(st2.seats["seat1"]
        .devices
        .iter()
        .any(|d| d.path == "/dev/input/event0"));
    let _ = std::fs::remove_dir_all(&d);
}
