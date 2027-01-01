# SigmaOS-qos — Status

> **Last Inspected:** 2026-12-25 | **Component ID:** `sigmaos-qos` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Token-bucket policer and strict-priority/DRR schedulers for SigmaOS
- **Working State**: Working — CLI verified end-to-end
- **Declared Maturity**: Beta
- **Test Evidence**: 16 tests green (bucket burst/refill/cap/oversize/time-to-conform, queue FIFO/tail/head drop/count+byte limits, SP starvation/fairness, DRR interleave/deficit-carry/unknown-class/backlog accounting); e2e: `police` verdicts and `schedule` sp+drr dequeue order verified, incl. a real bug fix (same-timestamp events now batch before draining so strict priority actually prioritizes)
- **Next Milestone**: netlink/tc qdisc backend wiring, hierarchical token bucket (HTB) classes, RED/CoDel AQM, per-flow fair queueing (FQ)
- **CI Workflows**: scaffold workflows present; candidate for `cargo test` matrix
- **Git State**: Local commit; GitHub repo creation pending (rate limit)

## 2. What's implemented

`bucket` (TokenBucket: rate/burst byte policer, monotonic refill, `time_to_conform`) · `queue` (bounded PacketQueue, TailDrop/HeadDrop, drop accounting) · `scheduler` (StrictPriority + DrrScheduler with carried deficits, `Scheduler` trait, `Packet`/`backlog`/`dropped` accounting) · CLI `police`/`schedule` subcommands with `--json` and file/stdin event input.

## 3. Architecture

Three small modules (`bucket`/`queue`/`scheduler`) behind one lib; schedulers are generic over `Box<dyn Scheduler>` in the CLI. Pure safe Rust, zero unsafe, no external runtime deps.

## 4. Honest limits & scope split

Mechanism only — no netlink, tc filter, or driver integration yet; `schedule` simulates dequeue order for timestamped event batches (busy-link assumption), it does not model link rate or serialization delay. AQM (RED/CoDel) and HTB are future milestones.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Beta`
- **Next milestone:** netlink/tc backend wiring, HTB classes, RED/CoDel AQM, FQ
- **Test evidence:** 16 tests green; CLI e2e verified for police + sp/drr schedule
- Declared next milestone: netlink/tc backend wiring, HTB classes, RED/CoDel AQM, FQ
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
