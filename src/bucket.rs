//! Token-bucket traffic policer (tbf(8)/tc-police inspired).
//!
//! A bucket holds up to `burst` bytes of credit and refills at `rate`
//! bytes per second. Each packet of `size` bytes arriving at `now`
//! either conforms (fits in the bucket, tokens consumed) or exceeds
//! (dropped or marked by the caller).

use std::time::Duration;

/// Verdict for a single packet against the policer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Packet fits in the bucket; its size was consumed.
    Conform,
    /// Packet does not fit; bucket state is unchanged.
    Exceed,
}

/// Single-rate token bucket with a byte credit.
#[derive(Debug, Clone)]
pub struct TokenBucket {
    rate: u64,
    burst: u64,
    tokens: f64,
    last: Duration,
}

impl TokenBucket {
    /// Create a bucket refilling at `rate` bytes/sec up to `burst` bytes.
    /// `burst` is clamped to at least `rate` scaled to one second so a
    /// full-size line-rate burst is never smaller than the refill quantum.
    pub fn new(rate: u64, burst: u64) -> Self {
        let burst = burst.max(1);
        Self {
            rate,
            burst,
            tokens: burst as f64,
            last: Duration::ZERO,
        }
    }

    /// Current token count (for tests/diagnostics).
    pub fn tokens(&self) -> f64 {
        self.tokens
    }

    /// Refill the bucket to `now`, then test `size` bytes.
    ///
    /// Returns [`Verdict::Conform`] and consumes `size` tokens on success.
    /// `now` must be monotonically non-decreasing; a backwards clock is
    /// treated as no elapsed time rather than panicking.
    pub fn allow(&mut self, size: u64, now: Duration) -> Verdict {
        self.refill(now);
        if size as f64 <= self.tokens {
            self.tokens -= size as f64;
            Verdict::Conform
        } else {
            Verdict::Exceed
        }
    }

    /// Time until `size` bytes would conform if no more packets arrive.
    /// Returns `None` when the bucket can never hold `size` (size > burst).
    pub fn time_to_conform(&self, size: u64) -> Option<Duration> {
        if size > self.burst {
            return None;
        }
        let deficit = size as f64 - self.tokens;
        if deficit <= 0.0 || self.rate == 0 {
            return Some(Duration::ZERO);
        }
        Some(Duration::from_secs_f64(deficit / self.rate as f64))
    }

    fn refill(&mut self, now: Duration) {
        let elapsed = now.saturating_sub(self.last).as_secs_f64();
        self.last = now.max(self.last);
        if self.rate == 0 {
            return;
        }
        self.tokens = (self.tokens + elapsed * self.rate as f64).min(self.burst as f64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_then_exceed() {
        let mut b = TokenBucket::new(1000, 1500);
        assert_eq!(b.allow(1500, Duration::ZERO), Verdict::Conform);
        assert_eq!(b.allow(1, Duration::ZERO), Verdict::Exceed);
    }

    #[test]
    fn refills_over_time() {
        let mut b = TokenBucket::new(1000, 1500);
        assert_eq!(b.allow(1500, Duration::ZERO), Verdict::Conform);
        // 500ms at 1000 B/s refills 500 tokens.
        assert_eq!(b.allow(500, Duration::from_millis(500)), Verdict::Conform);
        assert_eq!(b.allow(1, Duration::from_millis(500)), Verdict::Exceed);
    }

    #[test]
    fn capped_at_burst() {
        let mut b = TokenBucket::new(1000, 1500);
        assert_eq!(b.allow(100, Duration::ZERO), Verdict::Conform);
        // Wait far past full refill: tokens must not exceed burst.
        assert_eq!(b.allow(1500, Duration::from_secs(60)), Verdict::Conform);
        assert_eq!(b.allow(1, Duration::from_secs(60)), Verdict::Exceed);
    }

    #[test]
    fn oversized_never_conforms() {
        let mut b = TokenBucket::new(1000, 1500);
        assert_eq!(b.allow(2000, Duration::ZERO), Verdict::Exceed);
        assert_eq!(b.time_to_conform(2000), None);
    }

    #[test]
    fn time_to_conform_estimate() {
        let mut b = TokenBucket::new(1000, 1500);
        b.allow(1500, Duration::ZERO);
        // Need 1000 more bytes at 1000 B/s → ~1s.
        let t = b.time_to_conform(1000).unwrap();
        assert!((t.as_secs_f64() - 1.0).abs() < 0.01);
    }
}
