//! Fixed-rate simulation and ordered systems for games.
//!
//! A [`TickLoop`] owns the clock. A [`Scheduler`] updates caller-owned state.
//! Dispatch the same lifecycle events when stepping manually and when running
//! against the wall clock.
//!
//! ```
//! use realm_runtime::{DurationExt, Lifecycle, Scheduler, Stage, Tick, TickLoop, TickRate};
//!
//! let rate = TickRate::new(60).unwrap();
//! let mut distance = 0;
//! let mut schedule = Scheduler::new();
//! schedule.on(Lifecycle::Boot, |distance| *distance = 10);
//! schedule.add_system(Stage::Update, "move", |distance| *distance += 2);
//! schedule.run(Lifecycle::Boot, &mut distance);
//! {
//!     let mut clock = TickLoop::new(rate, 4, |_| schedule.run(Lifecycle::Tick, &mut distance));
//!     clock.step(60);
//!     assert_eq!(clock.time().tick, Tick(60));
//!     assert_eq!(clock.time().elapsed, 1.seconds());
//! }
//! schedule.run(Lifecycle::Shutdown, &mut distance);
//! assert_eq!(distance, 130);
//! ```
//!
//! # Not yet
//!
//! ECS storage, networking, and rendering belong to separate packages in the Realm build plan.

mod rng;
mod schedule;
mod tick_loop;
mod time;

/// Game mathematics from the `glam` crate.
pub use glam as math;
pub use rng::DetRng;
pub use schedule::{Builder, Lifecycle, Plugin, Scheduler, Stage};
pub use tick_loop::TickLoop;
pub use time::{DurationExt, FixedTimestep, GameTime, Tick, TickRate};
