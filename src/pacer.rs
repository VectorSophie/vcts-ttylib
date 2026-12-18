//! Frame pacing without busy waiting.

use std::time::{Duration, Instant};

/// Sleeps until the next frame deadline.
///
/// Deadlines advance by a fixed interval from the previous deadline, so
/// rendering time is absorbed instead of added. If a frame runs late by more
/// than one interval, the schedule restarts from now (frames are dropped,
/// never burst to catch up).
///
/// Async applications can call [`time_until_next`](Self::time_until_next)
/// and sleep with their runtime's timer, then [`mark_frame`](Self::mark_frame).
#[derive(Clone, Debug)]
pub struct FramePacer {
    interval: Duration,
    next: Instant,
    last: Instant,
    frames: u64,
    dropped: u64,
}

impl FramePacer {
    /// A pacer at `fps` frames per second (`fps` of 0 is treated as 1).
    pub fn new(fps: u32) -> FramePacer {
        Self::with_interval(Duration::from_secs_f64(1.0 / fps.max(1) as f64))
    }

    /// A pacer with an explicit frame interval.
    pub fn with_interval(interval: Duration) -> FramePacer {
        let now = Instant::now();
        FramePacer { interval, next: now + interval, last: now, frames: 0, dropped: 0 }
    }

    /// Current interval.
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Change the interval for the *next* deadline (per-frame durations, as
    /// in frame-by-frame animations).
    pub fn set_interval(&mut self, interval: Duration) {
        self.next = self.next - self.interval + interval;
        self.interval = interval;
    }

    /// Time left until the next deadline (zero if already due).
    pub fn time_until_next(&self) -> Duration {
        self.next.saturating_duration_since(Instant::now())
    }

    /// Block until the next deadline, then advance the schedule. Returns
    /// the time since the previous `wait`/`mark_frame` returned (frame delta).
    pub fn wait(&mut self) -> Duration {
        let now = Instant::now();
        if self.next > now {
            std::thread::sleep(self.next - now);
        }
        self.mark_frame_at(Instant::now())
    }

    /// Advance the schedule without sleeping (the caller slept already).
    pub fn mark_frame(&mut self) -> Duration {
        self.mark_frame_at(Instant::now())
    }

    /// Advance the schedule as if the frame boundary happened at `now`.
    /// Deterministic core of [`wait`](Self::wait) and
    /// [`mark_frame`](Self::mark_frame).
    pub fn mark_frame_at(&mut self, now: Instant) -> Duration {
        let dt = now.saturating_duration_since(self.last);
        self.last = now;
        self.frames += 1;
        self.next += self.interval;
        if self.next + self.interval <= now {
            // More than one interval behind: drop frames, restart schedule.
            let behind = now.saturating_duration_since(self.next).as_nanos() / self.interval.as_nanos().max(1);
            self.dropped += behind as u64 + 1;
            self.next = now + self.interval;
        }
        dt
    }

    /// The next deadline.
    pub fn next_deadline(&self) -> Instant {
        self.next
    }

    /// Frames completed.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Frames skipped because rendering fell behind.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_advances_and_drops() {
        let mut p = FramePacer::with_interval(Duration::from_millis(10));
        let t0 = p.last;
        // On time: deadline moves by exactly one interval.
        p.mark_frame_at(t0 + Duration::from_millis(10));
        assert_eq!(p.next_deadline(), t0 + Duration::from_millis(20));
        // Slightly late (within one interval): schedule kept.
        p.mark_frame_at(t0 + Duration::from_millis(25));
        assert_eq!(p.next_deadline(), t0 + Duration::from_millis(30));
        assert_eq!(p.dropped(), 0);
        // Very late: restart from now.
        let late = t0 + Duration::from_millis(100);
        let dt = p.mark_frame_at(late);
        assert_eq!(dt, Duration::from_millis(75));
        assert_eq!(p.next_deadline(), late + Duration::from_millis(10));
        assert!(p.dropped() > 0);
        assert_eq!(p.frames(), 3);
    }

    #[test]
    fn wait_sleeps_roughly_one_interval() {
        let mut p = FramePacer::with_interval(Duration::from_millis(20));
        let t = Instant::now();
        p.wait();
        p.wait();
        let e = t.elapsed();
        assert!(e >= Duration::from_millis(35), "{e:?}");
        assert!(e < Duration::from_millis(500), "{e:?}");
    }

    #[test]
    fn variable_interval() {
        let mut p = FramePacer::with_interval(Duration::from_millis(10));
        let t0 = p.last;
        p.set_interval(Duration::from_millis(50));
        assert_eq!(p.next_deadline(), t0 + Duration::from_millis(50));
    }
}
