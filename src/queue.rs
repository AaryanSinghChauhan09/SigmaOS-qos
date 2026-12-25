//! Bounded packet queues with tail/head drop policies.
//!
//! Queues hold packets counted in bytes (and packets). When a limit is
//! hit the configured [`DropPolicy`] decides what happens to the
//! incoming or queued packet.

use std::collections::VecDeque;

/// What to do when a queue is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DropPolicy {
    /// Drop the incoming packet (tail drop — the common default).
    #[default]
    TailDrop,
    /// Drop the oldest queued packet to make room (head drop).
    HeadDrop,
}

/// A bounded FIFO of packet sizes (bytes).
#[derive(Debug)]
pub struct PacketQueue {
    packets: VecDeque<u64>,
    bytes: u64,
    max_bytes: u64,
    max_packets: usize,
    policy: DropPolicy,
    dropped: u64,
}

/// Result of an enqueue attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnqueueResult {
    /// Packet was queued.
    Queued,
    /// Packet was dropped by policy.
    Dropped,
}

impl PacketQueue {
    /// Create a queue bounded by `max_bytes` and `max_packets`.
    pub fn new(max_bytes: u64, max_packets: usize, policy: DropPolicy) -> Self {
        Self {
            packets: VecDeque::new(),
            bytes: 0,
            max_bytes,
            max_packets,
            policy,
            dropped: 0,
        }
    }

    /// Try to enqueue a packet of `size` bytes.
    pub fn enqueue(&mut self, size: u64) -> EnqueueResult {
        if size == 0 {
            return EnqueueResult::Dropped;
        }
        // A packet larger than the whole queue can never fit.
        if size > self.max_bytes {
            self.dropped += 1;
            return EnqueueResult::Dropped;
        }
        loop {
            let fits_bytes = self.bytes + size <= self.max_bytes;
            let fits_count = self.packets.len() < self.max_packets;
            if fits_bytes && fits_count {
                break;
            }
            match self.policy {
                DropPolicy::TailDrop => {
                    self.dropped += 1;
                    return EnqueueResult::Dropped;
                }
                DropPolicy::HeadDrop => {
                    if let Some(old) = self.packets.pop_front() {
                        self.bytes -= old;
                        self.dropped += 1;
                    } else {
                        self.dropped += 1;
                        return EnqueueResult::Dropped;
                    }
                }
            }
        }
        self.packets.push_back(size);
        self.bytes += size;
        EnqueueResult::Queued
    }

    /// Size of the oldest queued packet without removing it.
    pub fn peek(&self) -> Option<u64> {
        self.packets.front().copied()
    }

    /// Dequeue the oldest packet, returning its size in bytes.
    pub fn dequeue(&mut self) -> Option<u64> {
        let size = self.packets.pop_front()?;
        self.bytes -= size;
        Some(size)
    }

    /// Current queued bytes.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Current queued packet count.
    pub fn len(&self) -> usize {
        self.packets.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    /// Total packets dropped over the queue's lifetime.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_order() {
        let mut q = PacketQueue::new(1000, 10, DropPolicy::TailDrop);
        q.enqueue(100);
        q.enqueue(200);
        assert_eq!(q.dequeue(), Some(100));
        assert_eq!(q.dequeue(), Some(200));
        assert_eq!(q.dequeue(), None);
    }

    #[test]
    fn tail_drop_on_full() {
        let mut q = PacketQueue::new(150, 10, DropPolicy::TailDrop);
        assert_eq!(q.enqueue(100), EnqueueResult::Queued);
        assert_eq!(q.enqueue(100), EnqueueResult::Dropped);
        assert_eq!(q.dropped(), 1);
        assert_eq!(q.bytes(), 100);
    }

    #[test]
    fn head_drop_evicts_oldest() {
        let mut q = PacketQueue::new(150, 10, DropPolicy::HeadDrop);
        q.enqueue(100);
        assert_eq!(q.enqueue(100), EnqueueResult::Queued);
        assert_eq!(q.dropped(), 1);
        // Oldest evicted: next dequeue is the new packet.
        assert_eq!(q.dequeue(), Some(100));
        assert_eq!(q.len(), 0);
    }

    #[test]
    fn oversized_packet_rejected() {
        let mut q = PacketQueue::new(100, 10, DropPolicy::HeadDrop);
        assert_eq!(q.enqueue(101), EnqueueResult::Dropped);
        assert_eq!(q.enqueue(0), EnqueueResult::Dropped);
    }

    #[test]
    fn packet_count_limit() {
        let mut q = PacketQueue::new(10000, 2, DropPolicy::TailDrop);
        q.enqueue(1);
        q.enqueue(1);
        assert_eq!(q.enqueue(1), EnqueueResult::Dropped);
    }
}
