# SigmaOS-seatd — Status

> **Last Inspected:** 2026-12-25 | **Component ID:** `sigmaos-seatd` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Seat management daemon — seats, sessions, device tagging, VT activation (seatd/logind-inspired)
- **Working State:** **Implemented — seat/session engine + CLI complete**
- **Component Metadata:** Name `SigmaOS-seatd` · Version `0.1.0` · Tier `1`
- **Declared Maturity:** `Beta`
- **Test Evidence:** 14 tests green; e2e seat/device/session/activate/reap verified
- **Next Milestone:** udev auto-tagging, logind D-Bus API, DRM master arbitration
- **Primary Language & Build:** `Rust` (`Cargo.toml`)

## 2. What's next

- udev auto-tagging of input devices to seats.
- logind-compatible D-Bus API surface.
- DRM master arbitration between sessions.
