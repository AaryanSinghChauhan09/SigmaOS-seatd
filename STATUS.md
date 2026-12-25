# SigmaOS-seatd — Status

> **Last Inspected:** 2026-12-25 | **Component ID:** `sigmaos-seatd` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Seat management daemon — seats, sessions, device tagging, VT activation (seatd/logind-inspired)
- **Working State:** **Scaffold — seed implementation only**
- **Component Metadata:** Name `SigmaOS-seatd` · Version `0.1.0` · Tier `1`
- **Declared Maturity:** `Scaffold`
- **Test Evidence:** Compiles and passes AAA unit tests
- **Next Milestone:** Hardware and runtime integration
- **Primary Language & Build:** `Rust` (`Cargo.toml`)

## 2. What's next

- Replace the seed implementation with the real seat management daemon.
- Session/seat/device model, VT activation, logind/seatd parity.
