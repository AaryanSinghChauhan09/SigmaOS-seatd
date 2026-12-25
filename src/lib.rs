//! SigmaOS-seatd — seat management: seats, sessions, device tagging, VT activation.
//!
//! Inspired by seatd(1)/logind seat semantics. Mechanism layer: state
//! machine + runner abstraction; real VT switching delegates to `chvt`,
//! session spawn to `setsid`.
#![forbid(unsafe_code)]

pub mod manager;
pub mod model;
pub mod runner;

pub use manager::{ManagerError, SeatManager};
pub use model::{Device, DeviceKind, Seat, SeatState, Session, SessionState};
pub use runner::{FakeRunner, ProcOutput, Runner, RunnerError, Spawned, SysRunner};
