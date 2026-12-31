use std::time::Duration;

const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// A fixed frequency in ticks per second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickRate(u32);

impl TickRate {
    /// Accepts 1 through 1,000,000,000 Hz, so each tick spans at least one nanosecond.
    pub const fn new(hz: u32) -> Option<Self> {
        if hz > 0 && hz <= NANOS_PER_SECOND as u32 {
            Some(Self(hz))
        } else {
            None
        }
    }

    /// Returns the number of ticks in one second.
    pub const fn hz(self) -> u32 {
        self.0
    }
}

/// A simulation tick number. Zero denotes the time before the first update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tick(
    /// The number of ticks since the simulation started.
    pub u64,
);

/// Simulation time at a tick boundary. Dropped wall-clock time never advances it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameTime {
    /// The current tick number.
    pub tick: Tick,
    /// Time from tick zero to the current tick.
    pub elapsed: Duration,
    /// Difference between this tick's elapsed time and the previous tick's.
    pub delta: Duration,
}

impl GameTime {
    pub(crate) fn advance(&mut self, rate: TickRate) {
        let tick = self.tick.0.checked_add(1).expect("tick counter exhausted");
        let elapsed = tick.ticks(rate);
        self.delta = elapsed - self.elapsed;
        self.elapsed = elapsed;
        self.tick = Tick(tick);
    }
}

/// Converts integer counts of seconds, milliseconds, and fixed-rate ticks to durations.
pub trait DurationExt {
    /// Converts a count of seconds to a duration.
    fn seconds(self) -> Duration;

    /// Converts a count of milliseconds to a duration.
    fn millis(self) -> Duration;

    /// Returns the earliest nanosecond by which this many ticks have elapsed.
    fn ticks(self, rate: TickRate) -> Duration;
}

impl DurationExt for u64 {
    fn seconds(self) -> Duration {
        Duration::from_secs(self)
    }

    fn millis(self) -> Duration {
        Duration::from_millis(self)
    }

    fn ticks(self, rate: TickRate) -> Duration {
        let hz = u64::from(rate.hz());
        let nanos = ((self % hz) * NANOS_PER_SECOND).div_ceil(hz);
        Duration::new(self / hz, nanos as u32)
    }
}

/// Converts wall-clock frame durations to whole simulation ticks.
///
/// Each frame drops any whole ticks beyond the catch-up limit and keeps its
/// fractional tick for the next frame. Accumulation uses the exact frequency,
/// including rates such as 60 Hz whose period is a fraction of a nanosecond.
#[derive(Clone, Debug)]
pub struct FixedTimestep {
    rate: TickRate,
    max_ticks_per_frame: u32,
    // Nanoseconds multiplied by Hz. One whole tick is NANOS_PER_SECOND units.
    phase: u32,
}

impl FixedTimestep {
    /// Creates an empty accumulator.
    ///
    /// # Panics
    ///
    /// Panics if `max_ticks_per_frame` is zero.
    pub fn new(rate: TickRate, max_ticks_per_frame: u32) -> Self {
        assert!(
            max_ticks_per_frame > 0,
            "max_ticks_per_frame must be positive"
        );
        Self {
            rate,
            max_ticks_per_frame,
            phase: 0,
        }
    }

    /// Returns the configured simulation frequency.
    pub fn rate(&self) -> TickRate {
        self.rate
    }

    /// Feeds one frame of real time and returns the number of ticks to run.
    pub fn advance(&mut self, frame: Duration) -> u32 {
        self.advance_with_drops(frame).0
    }

    /// Counts whole updates skipped by the catch-up limit on this frame.
    /// The returned pair contains the runnable count and the discarded count.
    /// Fractional progress is carried forward just as in [Self::advance].
    pub fn advance_with_drops(&mut self, frame: Duration) -> (u32, u128) {
        let phase = u128::from(self.phase) + frame.as_nanos() * u128::from(self.rate.hz());
        let whole = u128::from(NANOS_PER_SECOND);
        self.phase = (phase % whole) as u32;
        let due = phase / whole;
        let run = due.min(u128::from(self.max_ticks_per_frame));
        (run as u32, due - run)
    }

    /// Fraction of the next tick accumulated, in [0, 1). Use this to blend
    /// between the last two simulation poses when rendering faster than the clock.
    pub fn interpolation_alpha(&self) -> f64 {
        f64::from(self.phase) / NANOS_PER_SECOND as f64
    }

    /// Returns the smallest additional duration that would produce a tick.
    pub fn time_until_tick(&self) -> Duration {
        let remaining = NANOS_PER_SECOND - u64::from(self.phase);
        Duration::from_nanos(remaining.div_ceil(u64::from(self.rate.hz())))
    }
}
