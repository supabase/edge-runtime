use std::time::Instant;

/// One per user isolate. Each reading represents the interval until the next.
pub struct MemoryTimeAccumulator {
  last_sample: Instant,
  last_bytes: usize,
  byte_ns: Option<u128>,
}

impl MemoryTimeAccumulator {
  pub fn new(now: Instant, bytes: usize) -> Self {
    Self {
      last_sample: now,
      last_bytes: bytes,
      byte_ns: Some(0),
    }
  }

  fn byte_ns_at(&self, now: Instant) -> Option<u128> {
    let elapsed = now.checked_duration_since(self.last_sample)?;
    let interval = elapsed.as_nanos().checked_mul(self.last_bytes as u128)?;
    self.byte_ns?.checked_add(interval)
  }

  pub fn observe(&mut self, now: Instant, bytes: usize) {
    self.byte_ns = self.byte_ns_at(now);
    self.last_sample = now;
    self.last_bytes = bytes;
  }

  /// Include the last interval and convert once for the JavaScript event.
  pub fn finish(self, now: Instant) -> Option<f64> {
    const JS_MAX_SAFE_INTEGER: u128 = (1 << 53) - 1;
    let byte_ns = self.byte_ns_at(now)?;
    if byte_ns > JS_MAX_SAFE_INTEGER * 1_000_000_000 {
      return None;
    }
    Some(byte_ns as f64 / 1e9)
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;

  #[test]
  fn counts_memory_before_and_after_release() {
    let start = Instant::now();
    let mib = 1 << 20;
    let mut usage = MemoryTimeAccumulator::new(start, 10 * mib);
    usage.observe(start + Duration::from_secs(2), 74 * mib);
    usage.observe(start + Duration::from_secs(5), 10 * mib);

    // 10 × 2 + 74 × 3 + 10 × 1 = 252 MiB-seconds.
    let end = start + Duration::from_secs(6);
    assert_eq!(usage.finish(end), Some((252 * mib) as f64));
  }

  #[test]
  fn same_timestamp_updates_bytes_without_adding_time() {
    let start = Instant::now();
    let mut usage = MemoryTimeAccumulator::new(start, 10);
    usage.observe(start, 2);
    assert_eq!(usage.finish(start + Duration::from_millis(125)), Some(0.25));
  }

  #[test]
  fn omits_invalid_measurements() {
    let start = Instant::now();
    let end = start + Duration::from_secs(1);
    let mut usage = MemoryTimeAccumulator::new(end, 1);
    usage.observe(start, 2);
    assert_eq!(usage.finish(end), None);

    let usage = MemoryTimeAccumulator::new(start, 1 << 30);
    assert_eq!(usage.finish(start + Duration::from_secs(1 << 23)), None);
  }
}
