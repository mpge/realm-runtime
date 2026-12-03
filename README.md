# Realm Runtime

<h3 align="center">A fixed clock for Rust games that need to run the same simulation in a test and on a server.</h3>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> &nbsp;·&nbsp;
  <a href="src/schedule.rs"><b>Scheduler</b></a> &nbsp;·&nbsp;
  <a href="tests/runtime.rs"><b>Tests</b></a>
</p>

```rust
use realm_runtime::{DurationExt, Tick, TickLoop, TickRate};

fn main() {
    let rate = TickRate::new(20).unwrap();
    let mut clock = TickLoop::new(rate, 4, |_| {});
    clock.step(10);

    assert_eq!(clock.time().tick, Tick(10));
    assert_eq!(clock.time().elapsed, 500.millis());
}
```

## What is Realm Runtime?

A standalone Rust library for running a game simulation at a fixed tick rate. It provides manual and real-time stepping, ordered systems, lifecycle hooks, and seeded randomness for reproducible runs.

<table>
<tr>
<td width="63%" valign="middle">

### Budget a slow frame

Feed elapsed time to `FixedTimestep::advance`. At 20 Hz, with a cap of four ticks, a 275 ms frame runs four ticks, drops one and carries 25 ms into the next frame. [Accumulator implementation](src/time.rs)

</td>
<td width="37%" align="center">

<code>275 ms at 20 Hz</code><br>
<code>4 updates + 25 ms carried</code>

</td>
</tr>
<tr>
<td width="37%" align="center">

<code>PreUpdate → Update</code><br>
<code>PostUpdate → Replicate</code>

</td>
<td width="63%" valign="middle">

### Put input before movement

Register systems on a `Scheduler<C>` and pass your own state as `&mut C`. Tick hooks run first, then each stage runs its systems in registration order. [Stage and plugin API](src/schedule.rs)

</td>
</tr>
<tr>
<td width="63%" valign="middle">

### Replay a run

Keep a `DetRng` with the simulation state. Reusing the seed and the sequence of calls reproduces the draws, including integer ranges and probability checks. [PCG32 implementation](src/rng.rs)

</td>
<td width="37%" align="center">

<code>seed + same draws</code><br>
<code>↓</code><br>
<code>same sequence</code>

</td>
</tr>
</table>

## Features

<table>
<tr>
<td width="33%" valign="top">

**Clock**

- Nonzero `TickRate`
- Tick number, elapsed time and delta

</td>
<td width="33%" valign="top">

**Pacing**

- Fractional tick accumulation
- Bounded catch-up per frame

</td>
<td width="33%" valign="top">

**Drivers**

- Current-thread real-time loop
- Manual steps and shared stop flag

</td>
</tr>
<tr>
<td width="33%" valign="top">

**Schedule**

- Four standard stages
- Named systems and custom stages

</td>
<td width="33%" valign="top">

**Lifecycle**

- Boot, Tick and Shutdown hooks
- Reusable `Plugin<C>` registrations

</td>
<td width="33%" valign="top">

**Simulation tools**

- Seeded PCG32 and `glam` math
- Seconds, milliseconds and tick conversions

</td>
</tr>
</table>

## Built with

<img src="https://img.shields.io/badge/Rust-294B46?style=for-the-badge&amp;logo=rust&amp;logoColor=white" alt="Rust">

The clock and thread driver use the standard library. The `math` module re-exports `glam`.

## Quick start

With Rust 1.99 or newer and Cargo, add the crate to an existing Rust project.

```sh
cargo add --git https://github.com/mpge/realm-runtime realm-runtime
```

Put the example in `src/main.rs` of a binary crate and run `cargo run`. Change the rate to see how much simulation time ten ticks cover.

## Learn more

| Topic | Reference |
| --- | --- |
| Drive a simulation | [Tick loop](src/tick_loop.rs) · [Time arithmetic](src/time.rs) |
| Extend the schedule | [Builder and plugins](src/schedule.rs) · [Clock and ordering tests](tests/runtime.rs) |

## License

[MIT License](LICENSE), copyright © 2026 Matthew Gros.

Realm is an independent project and is not affiliated with or endorsed by Laravel Holdings Inc.
