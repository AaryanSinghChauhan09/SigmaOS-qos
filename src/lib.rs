//! SigmaOS-qos — token-bucket policer and packet schedulers.
//!
//! Implements the mechanism half of SigmaOS QoS (inspired by `tc(8)`
//! qdiscs: `tbf`, `prio`, `drr`):
//!
//! - [`bucket::TokenBucket`] — single-rate byte policer with burst credit.
//! - [`queue::PacketQueue`] — bounded FIFO with tail/head drop policies.
//! - [`scheduler::StrictPriority`] — strict-priority multi-queue scheduler.
//! - [`scheduler::DrrScheduler`] — deficit round-robin scheduler.
//!
//! The crate is mechanism-only: it does not touch netlink, tc filters,
//! or NIC queues — callers feed it packets and act on the verdicts.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod bucket;
pub mod queue;
pub mod scheduler;

pub use bucket::{TokenBucket, Verdict};
pub use queue::{DropPolicy, EnqueueResult, PacketQueue};
pub use scheduler::{DrrScheduler, Packet, Scheduler, StrictPriority};
