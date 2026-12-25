//! Process/command runner abstraction — SysRunner executes for real,
//! FakeRunner records for tests.
//!
//! Session leaders are spawned through `setsid(1)` when available so they
//! own a new session/VT context; liveness is probed via `/proc`.

use std::path::PathBuf;

/// Output of a completed command.
#[derive(Debug, Clone)]
pub struct ProcOutput {
    /// Exit status code.
    pub code: Option<i32>,
    /// stdout text.
    pub stdout: String,
    /// stderr text.
    pub stderr: String,
}

/// A spawned session leader handle.
#[derive(Debug, Clone)]
pub struct Spawned {
    /// PID of the leader.
    pub pid: u32,
}

/// Runner abstraction over process execution.
pub trait Runner {
    /// Whether the runner executes real processes.
    fn real(&self) -> bool;
    /// Spawn a session leader: argv + env pairs.
    fn spawn(&self, argv: &[String], env: &[(String, String)]) -> Result<Spawned, RunnerError>;
    /// Run a short command to completion (chvt etc.).
    fn exec(&self, argv: &[String]) -> Result<ProcOutput, RunnerError>;
    /// Whether a PID is still alive (zombie counts as dead).
    fn pid_alive(&self, pid: u32) -> bool;
}

/// Errors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RunnerError {
    /// Spawn failed.
    #[error("spawn failed: {0}")]
    Spawn(String),
    /// Exec failed to start.
    #[error("exec failed: {0}")]
    Exec(String),
    /// Command exited non-zero.
    #[error("command failed ({cmd}): {stderr}")]
    Failed {
        /// command line.
        cmd: String,
        /// stderr text.
        stderr: String,
    },
}

/// Real system runner.
#[derive(Debug, Default)]
pub struct SysRunner;

impl SysRunner {
    /// Whether `setsid` is on PATH (used to give sessions their own sid).
    pub fn setsid_available(&self) -> bool {
        std::process::Command::new("setsid")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

impl Runner for SysRunner {
    fn real(&self) -> bool {
        true
    }
    fn spawn(&self, argv: &[String], env: &[(String, String)]) -> Result<Spawned, RunnerError> {
        let (prog, args) = argv
            .split_first()
            .ok_or_else(|| RunnerError::Spawn("empty argv".into()))?;
        // Prefer `setsid --wait`? No — plain setsid execs the program in a
        // new session and fork+execs when it's already a process-group
        // leader. We spawn `setsid prog args...` directly.
        let (cmd_prog, cmd_args): (String, Vec<String>) = if self.setsid_available() {
            let mut v = vec!["setsid".to_string()];
            v.extend(argv.iter().cloned());
            (v.remove(0), v)
        } else {
            (prog.clone(), args.to_vec())
        };
        let mut cmd = std::process::Command::new(cmd_prog);
        cmd.args(cmd_args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        // detach stdio so the session isn't tied to our terminal
        cmd.stdin(std::process::Stdio::null());
        let child = cmd.spawn().map_err(|e| RunnerError::Spawn(e.to_string()))?;
        // setsid forks: child's pid is the setsid parent, not the session
        // leader. We return the spawned pid; callers treat it as the
        // tracked process handle (documented approximation — a dedicated
        // cgroup/leader-pid channel is future work).
        Ok(Spawned { pid: child.id() })
    }
    fn exec(&self, argv: &[String]) -> Result<ProcOutput, RunnerError> {
        let (prog, args) = argv
            .split_first()
            .ok_or_else(|| RunnerError::Exec("empty argv".into()))?;
        let out = std::process::Command::new(prog)
            .args(args)
            .output()
            .map_err(|e| RunnerError::Exec(e.to_string()))?;
        if !out.status.success() {
            return Err(RunnerError::Failed {
                cmd: argv.join(" "),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }
        Ok(ProcOutput {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }
    fn pid_alive(&self, pid: u32) -> bool {
        pid_alive_proc(pid)
    }
}

/// /proc-based liveness: exists and state != Z (zombie).
fn pid_alive_proc(pid: u32) -> bool {
    let stat = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(s) => s,
        Err(_) => return false,
    };
    // field 3 is state char after last ')'
    if let Some(rp) = stat.rfind(')') {
        let rest = stat[rp + 1..].trim_start();
        let state = rest.chars().next().unwrap_or('?');
        return state != 'Z' && state != 'X';
    }
    true
}

/// Recorded spawn: (argv, env pairs).
pub type RecordedSpawn = (Vec<String>, Vec<(String, String)>);

/// In-memory runner for tests — records argv/env, fake PIDs.
#[derive(Debug, Default)]
pub struct FakeRunner {
    /// Recorded spawns.
    pub spawned: std::sync::Mutex<Vec<RecordedSpawn>>,
    /// Recorded execs.
    pub execed: std::sync::Mutex<Vec<Vec<String>>>,
    /// Pids considered alive.
    pub alive: std::sync::Mutex<std::collections::BTreeSet<u32>>,
    /// Next pid.
    pub next_pid: std::sync::Mutex<u32>,
}

impl FakeRunner {
    /// New fake runner.
    pub fn new() -> Self {
        Self::default()
    }
    /// Kill a fake pid (simulate exit).
    pub fn kill(&self, pid: u32) {
        self.alive.lock().unwrap().remove(&pid);
    }
}

impl Runner for FakeRunner {
    fn real(&self) -> bool {
        false
    }
    fn spawn(&self, argv: &[String], env: &[(String, String)]) -> Result<Spawned, RunnerError> {
        self.spawned
            .lock()
            .unwrap()
            .push((argv.to_vec(), env.to_vec()));
        let mut np = self.next_pid.lock().unwrap();
        *np += 1;
        let pid = *np;
        drop(np);
        self.alive.lock().unwrap().insert(pid);
        Ok(Spawned { pid })
    }
    fn exec(&self, argv: &[String]) -> Result<ProcOutput, RunnerError> {
        self.execed.lock().unwrap().push(argv.to_vec());
        Ok(ProcOutput {
            code: Some(0),
            stdout: String::new(),
            stderr: String::new(),
        })
    }
    fn pid_alive(&self, pid: u32) -> bool {
        self.alive.lock().unwrap().contains(&pid)
    }
}

/// State file path inside a state dir.
pub fn state_path(dir: &std::path::Path) -> PathBuf {
    dir.join("state.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_runner_records_spawn_and_kill() {
        // Arrange
        let r = FakeRunner::new();
        // Act
        let s = r
            .spawn(
                &["sh".into(), "-c".into(), "true".into()],
                &[("XDG_SEAT".into(), "seat0".into())],
            )
            .unwrap();
        // Assert
        assert!(s.pid > 0);
        assert!(r.pid_alive(s.pid));
        r.kill(s.pid);
        assert!(!r.pid_alive(s.pid));
        let spawned = r.spawned.lock().unwrap();
        assert_eq!(spawned[0].1[0].1, "seat0");
    }

    #[test]
    fn fake_runner_exec_records() {
        // Arrange
        let r = FakeRunner::new();
        // Act
        let o = r.exec(&["chvt".into(), "2".into()]).unwrap();
        // Assert
        assert_eq!(o.code, Some(0));
        assert_eq!(
            r.execed.lock().unwrap()[0],
            vec!["chvt".to_string(), "2".to_string()]
        );
    }

    #[test]
    fn pid_alive_proc_unknown_pid() {
        // Arrange + Act + Assert — pid 0 never exists as a session
        assert!(!pid_alive_proc(0));
    }
}
