# SigmaOS-seatd

Seat management — seats, sessions, device tagging, VT activation (seatd/logind-inspired)

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-seatd`
- **Depends on:** `SigmaOS-system`
- **Test evidence:** `14 tests green; e2e seat/device/session/activate/reap verified`
- **Next milestone:** udev auto-tagging, logind D-Bus API, DRM master arbitration

## Modules

- `manager`
- `model`
- `runner`

## Overview

Seat management — seats, sessions, device tagging, VT activation (seatd/logind-inspired)

- **Category:** System Services
- **Engine:** seatd
- **Tier:** 1
- **Language:** Rust
- **Provides:** sigmaos-seatd

Part of the [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS)
multi-repository component ecosystem.

## Build & Test

```sh
cargo build
cargo test
```

## Contract

This component declares its interface in `COMPONENT.toml`:

- `provides` — capabilities other components may depend on
- `depends_on` — component names this component requires

## License

GPL-3.0-or-later — see [LICENSE](../LICENSE).

## See Also

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-seatd)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
