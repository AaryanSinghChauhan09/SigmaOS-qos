# SigmaOS-qos

Token-bucket policer and strict-priority/DRR schedulers for SigmaOS

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-qos`
- **Depends on:** none declared
- **Test evidence:** `16 tests green; CLI e2e verified for police + sp/drr schedule`
- **Next milestone:** netlink/tc backend wiring, HTB classes, RED/CoDel AQM, FQ

## Modules

- `bucket`
- `queue`
- `scheduler`

## Overview

Token-bucket traffic policer and packet schedulers for SigmaOS —
the mechanism half of `tc(8)`-style QoS (inspired by `tbf`, `prio`,
and `drr` qdiscs).

- **Category:** System Services
- **Engine:** qos
- **Language:** Rust
- **License:** GPL-3.0-or-later
- **Provides:** `sigmaos-qos`

## Features

- `TokenBucket` — single-rate byte policer: rate + burst credit,
  `allow()` verdicts, `time_to_conform()` estimation, monotonic-clock
  safe refill capped at burst
- `PacketQueue` — bounded FIFO counted in bytes and packets, with
  `TailDrop`/`HeadDrop` policies and lifetime drop accounting
- `StrictPriority` — strict-priority scheduler (class 0 = highest,
  work-conserving)
- `DrrScheduler` — deficit round-robin: per-class quantum with
  carried-over deficits so variable-size packets stay fair
- CLI `sigmaos_qos`: `police` (timestamped conform/exceed verdicts)
  and `schedule` (`sp`/`drr` dequeue-order simulation), both with
  `--json`

## Scope note

This is mechanism only — it does not program netlink, tc filters, or
NIC rings. Callers feed it packets and act on verdicts; wiring it into
a real qdisc backend is a later milestone.

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Usage

```sh
# Token-bucket policer over timestamped events (<time_ms> <size>)
printf '0 1500\n500 800\n' | sigmaos_qos police --rate=1000000 --burst=1500

# DRR scheduler simulation (<time_ms> <class> <size>)
printf '0 0 500\n0 1 500\n' | sigmaos_qos schedule \
    --algo=drr --classes=2 --quantum=1500 --queue-bytes=10000 --queue-packets=100

# Strict priority: class 0 always drains first
printf '0 1 500\n0 0 500\n' | sigmaos_qos schedule --algo=sp \
    --classes=2 --quantum=1500 --queue-bytes=10000 --queue-packets=100
```

## License

GPL-3.0-or-later — see [LICENSE](../LICENSE).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-qos)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
