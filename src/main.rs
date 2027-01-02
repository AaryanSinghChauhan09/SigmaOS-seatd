#![forbid(unsafe_code)]

//! sigmaos-seatd — seat/session management CLI.
//!
//! Commands: seats | sessions | create-seat | remove-seat | add-device |
//! remove-device | open | close | activate | reap | status

use sigmaos_seatd_lib::runner::{self, Runner, SysRunner};
use sigmaos_seatd_lib::{DeviceKind, SeatManager, SeatState};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn usage() -> &'static str {
    "sigmaos-seatd — seat management\n\
     \n\
     USAGE:\n  \
     \x20 sigmaos-seatd seats [--json]\n  \
     \x20 sigmaos-seatd sessions [--seat S] [--json]\n  \
     \x20 sigmaos-seatd create-seat <name>\n  \
     \x20 sigmaos-seatd remove-seat <name>\n  \
     \x20 sigmaos-seatd add-device <seat> <path> <drm|input|video|other>\n  \
     \x20 sigmaos-seatd remove-device <seat> <path>\n  \
     \x20 sigmaos-seatd open <seat> --user U [--vt N] -- <cmd...>\n  \
     \x20 sigmaos-seatd close <session-id>\n  \
     \x20 sigmaos-seatd activate <vt>\n  \
     \x20 sigmaos-seatd reap [--json]\n  \
     \x20 sigmaos-seatd status [--json]\n\
     \n\
     Options: --state-dir DIR (default: $XDG_RUNTIME_DIR/sigmaos-seatd or /tmp/sigmaos-seatd)\n"
}

fn state_dir() -> PathBuf {
    if let Ok(d) = std::env::var("SIGMAOS_SEATD_STATE") {
        return PathBuf::from(d);
    }
    std::env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
        .join("sigmaos-seatd")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        eprint!("{}", usage());
        return ExitCode::from(if args.is_empty() { 2 } else { 0 });
    }
    // global flags
    let mut state_dir = state_dir();
    let mut rest = Vec::new();
    let mut i = 0;
    let mut json = false;
    while i < args.len() {
        match args[i].as_str() {
            "--state-dir" => {
                i += 1;
                if i < args.len() {
                    state_dir = PathBuf::from(&args[i]);
                }
            }
            "--json" => json = true,
            s => rest.push(s.to_string()),
        }
        i += 1;
    }
    let cmd = rest.first().map(String::as_str).unwrap_or("");
    let positional: Vec<String> = rest[1..].to_vec();

    let path = runner::state_path(&state_dir);
    let mut state = match SeatManager::load(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error loading state: {e}");
            return ExitCode::FAILURE;
        }
    };
    let sys = SysRunner;
    let result = match cmd {
        "seats" => with_mgr(&mut state, &sys, &path, |m| cmd_seats(m, json)),
        "sessions" => with_mgr(&mut state, &sys, &path, |m| {
            cmd_sessions(m, &positional, json)
        }),
        "create-seat" => with_mgr(&mut state, &sys, &path, |m| {
            need(&positional, 1, "create-seat <name>")?;
            m.create_seat(&positional[0]).map_err(|e| e.to_string())?;
            println!("created seat {}", positional[0]);
            Ok(())
        }),
        "remove-seat" => with_mgr(&mut state, &sys, &path, |m| {
            need(&positional, 1, "remove-seat <name>")?;
            m.remove_seat(&positional[0]).map_err(|e| e.to_string())?;
            println!("removed seat {}", positional[0]);
            Ok(())
        }),
        "add-device" => with_mgr(&mut state, &sys, &path, |m| {
            need(&positional, 3, "add-device <seat> <path> <kind>")?;
            let kind = DeviceKind::parse(&positional[2])
                .ok_or_else(|| format!("bad kind ({} )", DeviceKind::names().join(", ")))?;
            m.add_device(&positional[0], &positional[1], kind)
                .map_err(|e| e.to_string())?;
            println!("added {} ({:?}) to {}", positional[1], kind, positional[0]);
            Ok(())
        }),
        "remove-device" => with_mgr(&mut state, &sys, &path, |m| {
            need(&positional, 2, "remove-device <seat> <path>")?;
            m.remove_device(&positional[0], &positional[1])
                .map_err(|e| e.to_string())?;
            println!("removed {} from {}", positional[1], positional[0]);
            Ok(())
        }),
        "open" => cmd_open(&mut state, &sys, &path, &positional, json),
        "close" => with_mgr(&mut state, &sys, &path, |m| {
            need(&positional, 1, "close <id>")?;
            let id: u64 = positional[0]
                .parse()
                .map_err(|_| "bad session id".to_string())?;
            m.close_session(id).map_err(|e| e.to_string())?;
            println!("closed session {id}");
            Ok(())
        }),
        "activate" => with_mgr(&mut state, &sys, &path, |m| {
            need(&positional, 1, "activate <vt>")?;
            let vt: u32 = positional[0].parse().map_err(|_| "bad vt".to_string())?;
            m.activate_vt(vt).map_err(|e| e.to_string())?;
            println!("activated vt {vt}");
            Ok(())
        }),
        "reap" => with_mgr(&mut state, &sys, &path, |m| {
            let reaped = m.reap();
            if json {
                println!("{}", serde_json::json!({"reaped": reaped}));
            } else {
                println!("reaped {} session(s)", reaped.len());
                for id in reaped {
                    println!("  closed {id}");
                }
            }
            Ok(())
        }),
        "status" => with_mgr(&mut state, &sys, &path, |m| cmd_status(m, json)),
        _ => {
            eprintln!("unknown command: {cmd}");
            eprint!("{}", usage());
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn need(args: &[String], n: usize, usage: &str) -> Result<(), String> {
    if args.len() < n {
        Err(format!("missing args — usage: sigmaos-seatd {usage}"))
    } else {
        Ok(())
    }
}

fn with_mgr(
    state: &mut SeatState,
    runner: &dyn Runner,
    path: &Path,
    f: impl FnOnce(&mut SeatManager) -> Result<(), String>,
) -> Result<(), String> {
    let mut m = SeatManager::new(state, runner, Some(path.to_path_buf()));
    f(&mut m)
}

fn cmd_seats(m: &SeatManager, json: bool) -> Result<(), String> {
    if json {
        let v: Vec<_> = m
            .seat_summary()
            .iter()
            .map(|(n, d, s)| serde_json::json!({"name": n, "devices": d, "sessions": s}))
            .collect();
        println!("{}", serde_json::json!({"seats": v}));
    } else {
        for (name, devices, sessions) in m.seat_summary() {
            println!("{name:<12} devices={devices:<3} sessions={sessions}");
        }
        if m.state.seats.is_empty() {
            println!("(no seats)");
        }
    }
    Ok(())
}

fn cmd_sessions(m: &SeatManager, args: &[String], json: bool) -> Result<(), String> {
    let seat_filter = args
        .windows(2)
        .find(|w| w[0] == "--seat")
        .map(|w| w[1].clone());
    let mut sessions: Vec<_> = if let Some(seat) = seat_filter {
        m.state.sessions_on(&seat)
    } else {
        m.state.active_sessions()
    };
    sessions.sort_by_key(|s| s.id);
    if json {
        let v: Vec<_> = sessions
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id, "seat": s.seat, "vt": s.vt, "user": s.user,
                    "pid": s.leader_pid, "command": s.command,
                })
            })
            .collect();
        println!("{}", serde_json::json!({"sessions": v}));
    } else {
        for s in &sessions {
            println!(
                "#{:<4} {:<10} vt={:<4} user={:<10} pid={:<7} {}",
                s.id,
                s.seat,
                s.vt.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                s.user,
                s.leader_pid,
                s.command
            );
        }
        if sessions.is_empty() {
            println!("(no active sessions)");
        }
    }
    Ok(())
}

fn cmd_open(
    state: &mut SeatState,
    runner: &dyn Runner,
    path: &Path,
    args: &[String],
    json: bool,
) -> Result<(), String> {
    // open <seat> --user U [--vt N] -- cmd...
    if args.len() < 2 {
        return Err("usage: open <seat> --user U [--vt N] -- <cmd...>".into());
    }
    let seat = args[0].clone();
    let user = args
        .windows(2)
        .find(|w| w[0] == "--user")
        .map(|w| w[1].clone())
        .ok_or("--user required")?;
    let vt = args
        .windows(2)
        .find(|w| w[0] == "--vt")
        .and_then(|w| w[1].parse().ok());
    let cmd_start = args.iter().position(|a| a == "--").map(|i| i + 1);
    let argv: Vec<String> = match cmd_start {
        Some(i) if i < args.len() => args[i..].to_vec(),
        _ => args[2..]
            .iter()
            .filter(|a| !a.starts_with("--"))
            .cloned()
            .collect(),
    };
    let mut m = SeatManager::new(state, runner, Some(path.to_path_buf()));
    let s = m
        .open_session(&seat, &user, vt, &argv)
        .map_err(|e| e.to_string())?;
    if json {
        println!(
            "{}",
            serde_json::json!({"id": s.id, "seat": s.seat, "vt": s.vt, "pid": s.leader_pid})
        );
    } else {
        println!(
            "opened session #{} on {} (pid {})",
            s.id, s.seat, s.leader_pid
        );
    }
    Ok(())
}

fn cmd_status(m: &SeatManager, json: bool) -> Result<(), String> {
    let seats = m.seat_summary();
    let sessions = m.state.active_sessions();
    if json {
        println!(
            "{}",
            serde_json::json!({
                "seats": seats.iter().map(|(n,d,s)| serde_json::json!({"name":n,"devices":d,"sessions":s})).collect::<Vec<_>>(),
                "active_sessions": sessions.len(),
            })
        );
    } else {
        println!("seats: {}", seats.len());
        for (n, d, s) in &seats {
            println!("  {n}: {d} devices, {s} sessions");
        }
        println!("active sessions: {}", sessions.len());
    }
    Ok(())
}
