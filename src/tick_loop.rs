use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::{FixedTimestep, GameTime, TickRate};

/// Runs a fixed-rate simulation callback on the calling thread.
///
/// Manual and real-time runs share the tick counter. The callback receives the
/// end time of each simulated tick, starting at tick one.
pub struct TickLoop<F> {
    timestep: FixedTimestep,
    time: GameTime,
    stopped: Arc<AtomicBool>,
    on_tick: F,
}

impl<F: FnMut(GameTime)> TickLoop<F> {
    /// Creates a stopped-clock simulation, ready for [`step`](Self::step) or [`run`](Self::run).
    ///
    /// # Panics
    ///
    /// Panics if `max_ticks_per_frame` is zero.
    pub fn new(rate: TickRate, max_ticks_per_frame: u32, on_tick: F) -> Self {
        Self {
            timestep: FixedTimestep::new(rate, max_ticks_per_frame),
            time: GameTime::default(),
            stopped: Arc::new(AtomicBool::new(false)),
            on_tick,
        }
    }

    /// Returns a shared flag. Store `true` to stop either mode between callbacks.
    ///
    /// If set before a run, no callbacks are invoked. Clear it before resuming.
    pub fn stop_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stopped)
    }

    /// Returns the most recent simulation time, or zero before the first tick.
    pub fn time(&self) -> GameTime {
        self.time
    }

    /// Runs up to `count` ticks without sleeping and returns how many ran.
    ///
    /// Manual stepping bypasses the per-frame catch-up limit.
    ///
    /// # Panics
    ///
    /// Panics if the simulation exceeds [`u64::MAX`] ticks.
    pub fn step(&mut self, count: u64) -> u64 {
        for completed in 0..count {
            if self.stopped.load(Ordering::Relaxed) {
                return completed;
            }
            self.time.advance(self.timestep.rate());
            (self.on_tick)(self.time);
        }
        count
    }

    /// Feed elapsed time from a host event loop, returning the callbacks run.
    /// Applies the same catch-up limit as [Self::run]. Paused frames do not
    /// accumulate time. Stopping during a frame discards any remaining whole ticks.
    ///
    /// # Panics
    ///
    /// Panics if the simulation exceeds [`u64::MAX`] ticks.
    pub fn advance_frame(&mut self, elapsed: Duration) -> u32 {
        if self.stopped.load(Ordering::Relaxed) {
            return 0;
        }
        let due = self.timestep.advance(elapsed);
        self.step(u64::from(due)) as u32
    }

    /// Fraction of a tick retained after the last host frame for render blending.
    pub fn interpolation_alpha(&self) -> f64 {
        self.timestep.interpolation_alpha()
    }

    /// Drives the simulation from a monotonic clock until the stop flag is set.
    ///
    /// Time spent inside callbacks counts toward the next frame. Time between
    /// calls to this method is excluded.
    ///
    /// # Panics
    ///
    /// Panics if the simulation exceeds [`u64::MAX`] ticks.
    pub fn run(&mut self) {
        let mut previous = Instant::now();
        while !self.stopped.load(Ordering::Relaxed) {
            let now = Instant::now();
            let due = self.advance_frame(now.duration_since(previous));
            previous = now;
            if due == 0 {
                // Poll the external flag even when the next tick is a second away.
                thread::sleep(
                    self.timestep
                        .time_until_tick()
                        .min(Duration::from_millis(10)),
                );
            }
        }
    }
}
