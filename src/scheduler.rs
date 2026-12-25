//! Packet schedulers: strict priority and deficit round-robin (DRR).
//!
//! Both implement [`Scheduler`]: packets arrive via [`Scheduler::enqueue`]
//! tagged with a queue/class id and are removed via [`Scheduler::dequeue`].
//! Schedulers are work-conserving — `dequeue` always returns a packet
//! when any queue is non-empty.

use crate::queue::{DropPolicy, EnqueueResult, PacketQueue};

/// A dequeued packet: which queue it came from and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packet {
    /// Queue/class id the packet was enqueued to.
    pub class: usize,
    /// Packet size in bytes.
    pub size: u64,
}

/// Common scheduler interface.
pub trait Scheduler {
    /// Queue a packet of `size` bytes for `class`.
    /// Returns `false` when the packet was dropped by queue policy.
    fn enqueue(&mut self, class: usize, size: u64) -> bool;
    /// Remove the next packet to transmit, if any queue is non-empty.
    fn dequeue(&mut self) -> Option<Packet>;
    /// Per-class queued byte counts, indexed by class id.
    fn backlog(&self) -> Vec<u64>;
    /// Total dropped packets across all queues.
    fn dropped(&self) -> u64;
}

/// Strict-priority scheduler: always drains the lowest-id non-empty
/// queue first (queue 0 = highest priority). Higher queues starve only
/// while lower ones have traffic.
#[derive(Debug)]
pub struct StrictPriority {
    queues: Vec<PacketQueue>,
}

impl StrictPriority {
    /// Create `n` priority levels (0 = highest), each bounded identically.
    pub fn new(levels: usize, max_bytes: u64, max_packets: usize, policy: DropPolicy) -> Self {
        Self {
            queues: (0..levels)
                .map(|_| PacketQueue::new(max_bytes, max_packets, policy))
                .collect(),
        }
    }
}

impl Scheduler for StrictPriority {
    fn enqueue(&mut self, class: usize, size: u64) -> bool {
        match self.queues.get_mut(class) {
            Some(q) => q.enqueue(size) == EnqueueResult::Queued,
            None => false,
        }
    }

    fn dequeue(&mut self) -> Option<Packet> {
        for (i, q) in self.queues.iter_mut().enumerate() {
            if let Some(size) = q.dequeue() {
                return Some(Packet { class: i, size });
            }
        }
        None
    }

    fn backlog(&self) -> Vec<u64> {
        self.queues.iter().map(PacketQueue::bytes).collect()
    }

    fn dropped(&self) -> u64 {
        self.queues.iter().map(PacketQueue::dropped).sum()
    }
}

/// Deficit round-robin scheduler (drr(8)/qdisc-drr inspired).
///
/// Each class gets a `quantum` byte allowance per round. A class with a
/// deficit smaller than the head packet's size keeps its deficit for the
/// next round instead of transmitting — this is what makes DRR fair for
/// variable-size packets where plain round-robin is not.
#[derive(Debug)]
pub struct DrrScheduler {
    queues: Vec<PacketQueue>,
    quantum: u64,
    deficits: Vec<u64>,
    cursor: usize,
}

impl DrrScheduler {
    /// Create a DRR scheduler over `n` classes.
    pub fn new(
        levels: usize,
        quantum: u64,
        max_bytes: u64,
        max_packets: usize,
        policy: DropPolicy,
    ) -> Self {
        Self {
            queues: (0..levels)
                .map(|_| PacketQueue::new(max_bytes, max_packets, policy))
                .collect(),
            quantum: quantum.max(1),
            deficits: vec![0; levels],
            cursor: 0,
        }
    }

    /// Quantum bytes granted per round per class.
    pub fn quantum(&self) -> u64 {
        self.quantum
    }
}

impl Scheduler for DrrScheduler {
    fn enqueue(&mut self, class: usize, size: u64) -> bool {
        match self.queues.get_mut(class) {
            Some(q) => q.enqueue(size) == EnqueueResult::Queued,
            None => false,
        }
    }

    fn dequeue(&mut self) -> Option<Packet> {
        let n = self.queues.len();
        if n == 0 {
            return None;
        }
        for _ in 0..n {
            let i = self.cursor;
            self.cursor = (self.cursor + 1) % n;
            let q = &mut self.queues[i];
            if q.is_empty() {
                self.deficits[i] = 0;
                continue;
            }
            // Peek head size without removing: use bytes of front packet.
            let head = match q.peek() {
                Some(s) => s,
                None => continue,
            };
            self.deficits[i] = self.deficits[i].saturating_add(self.quantum);
            if head <= self.deficits[i] {
                let size = q.dequeue().unwrap_or(head);
                self.deficits[i] -= size;
                return Some(Packet { class: i, size });
            }
            // Deficit too small: keep it for next round, move on.
        }
        None
    }

    fn backlog(&self) -> Vec<u64> {
        self.queues.iter().map(PacketQueue::bytes).collect()
    }

    fn dropped(&self) -> u64 {
        self.queues.iter().map(PacketQueue::dropped).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_priority_starves_low() {
        let mut s = StrictPriority::new(2, 10000, 100, DropPolicy::TailDrop);
        s.enqueue(0, 100);
        s.enqueue(1, 100);
        // Class 0 always wins while non-empty.
        assert_eq!(
            s.dequeue(),
            Some(Packet {
                class: 0,
                size: 100
            })
        );
        assert_eq!(
            s.dequeue(),
            Some(Packet {
                class: 1,
                size: 100
            })
        );
        assert_eq!(s.dequeue(), None);
    }

    #[test]
    fn strict_priority_fair_when_empty() {
        let mut s = StrictPriority::new(3, 10000, 100, DropPolicy::TailDrop);
        s.enqueue(2, 50);
        assert_eq!(s.dequeue(), Some(Packet { class: 2, size: 50 }));
    }

    #[test]
    fn drr_round_robins_equal_sizes() {
        let mut s = DrrScheduler::new(2, 1500, 10000, 100, DropPolicy::TailDrop);
        for _ in 0..3 {
            s.enqueue(0, 500);
            s.enqueue(1, 500);
        }
        let mut order = Vec::new();
        while let Some(p) = s.dequeue() {
            order.push(p.class);
        }
        // Interleaved: 0,1,0,1,0,1.
        assert_eq!(order, vec![0, 1, 0, 1, 0, 1]);
    }

    #[test]
    fn drr_deficit_carries_for_large_packets() {
        // Quantum 1000; class 0 sends one 1500B packet, class 1 sends 500B.
        let mut s = DrrScheduler::new(2, 1000, 10000, 100, DropPolicy::TailDrop);
        s.enqueue(0, 1500);
        s.enqueue(1, 500);
        // Round 1: class0 deficit 1000 < 1500 → skip; class1 sends 500.
        assert_eq!(
            s.dequeue(),
            Some(Packet {
                class: 1,
                size: 500
            })
        );
        // Round 2: class0 deficit 2000 ≥ 1500 → sends.
        assert_eq!(
            s.dequeue(),
            Some(Packet {
                class: 0,
                size: 1500
            })
        );
        assert_eq!(s.dequeue(), None);
    }

    #[test]
    fn enqueue_unknown_class_dropped() {
        let mut s = StrictPriority::new(1, 100, 10, DropPolicy::TailDrop);
        assert!(!s.enqueue(5, 10));
    }

    #[test]
    fn backlog_and_dropped_accounting() {
        let mut s = DrrScheduler::new(2, 100, 120, 10, DropPolicy::TailDrop);
        s.enqueue(0, 100);
        s.enqueue(0, 100); // exceeds 120-byte queue → dropped
        assert_eq!(s.backlog(), vec![100, 0]);
        assert_eq!(s.dropped(), 1);
    }
}
