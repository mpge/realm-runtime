//! Exercises the public runtime API from a game application's perspective.

use std::cell::OnceCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use realm_runtime::{
    Builder, DetRng, DurationExt, FixedTimestep, GameTime, Lifecycle, Plugin, Scheduler, Stage,
    Tick, TickLoop, TickRate, math,
};

fn rate(hz: u32) -> TickRate {
    TickRate::new(hz).unwrap()
}

#[test]
fn tick_rate_and_conversions_cover_nanosecond_boundaries() {
    assert_eq!(TickRate::new(0), None);
    assert_eq!(TickRate::new(1_000_000_001), None);
    assert_eq!(rate(60).hz(), 60);
    assert_eq!(30.seconds(), Duration::from_secs(30));
    assert_eq!(500.millis(), Duration::from_millis(500));
    assert_eq!(0.ticks(rate(60)), Duration::ZERO);
    assert_eq!(1.ticks(rate(60)), Duration::from_nanos(16_666_667));
    assert_eq!(60.ticks(rate(60)), 1.seconds());
    assert_eq!(u64::MAX.ticks(rate(1)), Duration::from_secs(u64::MAX));
    assert_eq!(1.ticks(rate(1_000_000_000)), Duration::from_nanos(1));
}

#[test]
fn fractional_frames_agree_with_a_whole_second() {
    let mut frames = FixedTimestep::new(rate(60), 60);
    let whole_second = frames.clone().advance(1.seconds());
    assert_eq!(whole_second, 60);
    let from_frames: u32 = (0..1_000).map(|_| frames.advance(1.millis())).sum();
    assert_eq!(from_frames, whole_second);
    let until_tick = frames.time_until_tick();
    assert_eq!(until_tick, 1.ticks(rate(60)));
    assert_eq!(frames.advance(until_tick - Duration::from_nanos(1)), 0);
    assert_eq!(frames.time_until_tick(), Duration::from_nanos(1));
    assert_eq!(frames.advance(Duration::from_nanos(1)), 1);
}

#[test]
fn catch_up_discards_excess_whole_ticks_and_keeps_fractional_time() {
    let mut frames = FixedTimestep::new(rate(10), 3);
    assert_eq!(frames.advance(4_050.millis()), 3);
    assert_eq!(frames.advance(Duration::ZERO), 0);
    assert_eq!(frames.time_until_tick(), 50.millis());
    assert_eq!(frames.advance(50.millis()), 1);
    assert_eq!(frames.time_until_tick(), 100.millis());
}

#[test]
fn largest_frame_is_capped_before_narrowing_the_tick_count() {
    let mut frames = FixedTimestep::new(rate(1_000_000_000), u32::MAX);
    assert_eq!(frames.advance(Duration::MAX), u32::MAX);
    assert_eq!(frames.advance(Duration::ZERO), 0);
    assert_eq!(frames.time_until_tick(), Duration::from_nanos(1));
}

#[test]
#[should_panic(expected = "max_ticks_per_frame must be positive")]
fn zero_catch_up_limit_is_rejected() {
    FixedTimestep::new(rate(1), 0);
}

#[test]
fn manual_steps_share_one_clock_across_batches() {
    let rate = rate(60);
    let mut previous = GameTime::default();
    let mut clock = TickLoop::new(rate, 1, |time| {
        assert_eq!(time.tick, Tick(previous.tick.0 + 1));
        assert_eq!(time.elapsed, time.tick.0.ticks(rate));
        assert_eq!(time.delta, time.elapsed - previous.elapsed);
        previous = time;
    });
    assert_eq!(clock.time(), GameTime::default());
    assert_eq!(clock.step(0), 0);
    assert_eq!(clock.step(1), 1);
    assert_eq!(clock.step(59), 59);
    assert_eq!(clock.time().elapsed, 1.seconds());
    assert_eq!(clock.time().tick, Tick(60));
}

#[test]
fn stop_inside_a_batch_takes_effect_before_the_next_tick() {
    let flag = OnceCell::<Arc<AtomicBool>>::new();
    let mut clock = TickLoop::new(rate(10), 1, |time| {
        if time.tick == Tick(2) {
            flag.get().unwrap().store(true, Ordering::Relaxed);
        }
    });
    flag.set(clock.stop_handle()).unwrap();
    assert_eq!(clock.step(10), 2);
    clock.run();
    assert_eq!(clock.step(1), 0);
    assert_eq!(clock.time().tick, Tick(2));
    flag.get().unwrap().store(false, Ordering::Relaxed);
    assert_eq!(clock.step(1), 1);
    assert_eq!(clock.time().tick, Tick(3));
}

#[test]
fn real_time_loop_runs_on_caller_and_observes_an_external_stop() {
    let caller = thread::current().id();
    let (first_tick, received) = mpsc::channel();
    let mut clock = TickLoop::new(rate(200), 4, move |time| {
        assert_eq!(thread::current().id(), caller);
        if time.tick == Tick(1) {
            first_tick.send(time).unwrap();
        }
    });
    let stop = clock.stop_handle();
    let stopper = thread::spawn(move || {
        let result = received.recv_timeout(5.seconds());
        stop.store(true, Ordering::Relaxed);
        result.unwrap()
    });
    clock.run();
    let first = stopper.join().unwrap();
    assert_eq!(first.elapsed, 5.millis());
    assert!(clock.time().tick >= first.tick);
    assert_eq!(clock.step(1), 0);
}

#[test]
fn systems_follow_stage_order_then_registration_order() {
    let mut schedule: Scheduler<Vec<u32>> = Scheduler::new();
    let custom = Stage::Custom("physics".into());
    assert!(schedule.insert_stage_before(custom.clone(), &Stage::PostUpdate));
    assert!(!schedule.insert_stage_before(custom.clone(), &Stage::Update));
    assert!(!schedule.insert_stage_before(
        Stage::Custom("late".into()),
        &Stage::Custom("missing".into())
    ));
    for (stage, name, value) in [
        (Stage::Replicate, "publish", 6),
        (Stage::Update, "input", 2),
        (Stage::PostUpdate, "collisions", 5),
        (Stage::PreUpdate, "prepare", 1),
        (Stage::Update, "move", 3),
        (Stage::Custom("metrics".into()), "record", 7),
        (custom, "integrate", 4),
    ] {
        schedule.add_system(stage, name, move |trace| trace.push(value));
    }
    assert_eq!(
        schedule.system_names(&Stage::Update).collect::<Vec<_>>(),
        ["input", "move"]
    );
    let mut trace = Vec::new();
    schedule.run(Lifecycle::Tick, &mut trace);
    assert_eq!(trace, [1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn plugins_and_lifecycle_hooks_share_context_across_ticks() {
    struct Counter;

    impl Plugin<Vec<i32>> for Counter {
        fn build(&self, builder: &mut Builder<Vec<i32>>) {
            let schedule = builder.scheduler();
            schedule.on(Lifecycle::Boot, |trace| trace.push(-1));
            schedule.on(Lifecycle::Tick, |trace| trace.push(0));
            let mut count = 0;
            schedule.add_system(Stage::Update, "count", move |trace| {
                count += 1;
                trace.push(count);
            });
            schedule.on(Lifecycle::Shutdown, |trace| trace.push(-3));
        }
    }

    let mut builder = Builder::new();
    builder.add_plugin(Counter);
    builder
        .scheduler()
        .on(Lifecycle::Boot, |trace| trace.push(-2));
    let mut schedule = builder.build();
    let mut trace = Vec::new();
    schedule.run(Lifecycle::Boot, &mut trace);
    TickLoop::new(rate(60), 4, |_| schedule.run(Lifecycle::Tick, &mut trace)).step(2);
    schedule.run(Lifecycle::Shutdown, &mut trace);
    assert_eq!(trace, [-1, -2, 0, 1, 0, 2, -3]);
}

#[test]
fn seeded_stream_matches_known_pcg32_outputs() {
    let mut rng = DetRng::new(42);
    let stream = std::array::from_fn(|_| rng.next_u32());
    assert_eq!(
        stream,
        [
            3_270_867_926,
            1_795_671_209,
            1_924_641_435,
            1_143_034_755,
            4_121_910_957,
            1_757_328_946
        ]
    );
}

#[test]
fn mixed_random_operations_replay_from_the_seed() {
    fn replay(seed: u64) -> Vec<(u32, bool)> {
        let mut rng = DetRng::new(seed);
        (0..64)
            .map(|_| (rng.range(11..2_800_000_000), rng.chance(0.25)))
            .collect()
    }
    let stream = replay(0);
    assert_eq!(stream, replay(0));
    assert_ne!(stream, replay(1));
    assert!(
        stream
            .iter()
            .all(|(value, _)| (11..2_800_000_000).contains(value))
    );
    assert!(stream.iter().any(|(_, success)| *success));
    assert!(stream.iter().any(|(_, success)| !*success));
}

#[test]
fn random_endpoints_and_singleton_ranges_are_exact() {
    let mut rng = DetRng::new(u64::MAX);
    assert_eq!(rng.range(u32::MAX - 1..u32::MAX), u32::MAX - 1);
    assert!(!rng.chance(0.0));
    assert!(rng.chance(1.0));
}

#[test]
#[should_panic(expected = "range must be nonempty")]
fn empty_random_range_is_rejected() {
    DetRng::new(0).range(8..8);
}

#[test]
#[should_panic(expected = "probability must be in [0, 1]")]
fn invalid_probability_is_rejected() {
    DetRng::new(0).chance(f64::NAN);
}

#[test]
fn math_is_available_through_the_runtime() {
    assert_eq!(math::Vec2::X.perp(), math::Vec2::Y);
}

#[test]
fn interpolation_keeps_only_the_fraction_after_catch_up() {
    let mut clock = FixedTimestep::new(rate(60), 2);
    assert_eq!(clock.interpolation_alpha(), 0.0);
    assert_eq!(clock.advance(125.millis()), 2);
    assert_eq!(clock.interpolation_alpha(), 0.5);
    assert_eq!(clock.advance(25.millis()), 2);
    assert_eq!(clock.interpolation_alpha(), 0.0);
    clock.advance(Duration::from_nanos(16_666_666));
    assert!(clock.interpolation_alpha() < 1.0);
    assert!(clock.interpolation_alpha() > 0.999_999);
}

#[test]
fn host_frames_respect_pauses_and_share_the_manual_clock() {
    let mut ticks = Vec::new();
    {
        let mut clock = TickLoop::new(rate(10), 2, |time| ticks.push(time.tick));
        assert_eq!(clock.advance_frame(50.millis()), 0);
        let flag = clock.stop_handle();
        flag.store(true, Ordering::Relaxed);
        assert_eq!(clock.advance_frame(350.millis()), 0);
        assert_eq!(clock.interpolation_alpha(), 0.5);
        flag.store(false, Ordering::Relaxed);
        assert_eq!(clock.advance_frame(50.millis()), 1);
        assert_eq!(clock.step(1), 1);
        assert_eq!(clock.advance_frame(350.millis()), 2);
        assert_eq!(clock.interpolation_alpha(), 0.5);
    }
    assert_eq!(ticks, [Tick(1), Tick(2), Tick(3), Tick(4)]);
}

#[test]
fn weighted_loot_draws_can_reach_beyond_u32_and_replay_exactly() {
    let mut first = DetRng::new(42);
    let mut replay = first.clone();
    let mut high = false;
    for _ in 0..100 {
        let value = first.range_u64(7..u64::MAX);
        assert!((7..u64::MAX).contains(&value));
        assert_eq!(value, replay.range_u64(7..u64::MAX));
        high |= value > u64::from(u32::MAX);
    }
    assert!(high);
    assert_eq!(first.range_u64(u64::MAX - 1..u64::MAX), u64::MAX - 1);
}

#[test]
#[should_panic(expected = "range must be nonempty")]
fn empty_loot_draw_is_rejected() {
    DetRng::new(1).range_u64(0..0);
}

#[test]
fn shuffling_replays_every_card_once() {
    let mut rng = DetRng::new(23);
    let mut other = rng.clone();
    rng.shuffle::<u8>(&mut []);
    rng.shuffle(&mut [1]);
    let mut cards = [1, 2, 3, 4, 5, 6, 7];
    let original = cards;
    let mut replay = cards;
    rng.shuffle(&mut cards);
    other.shuffle(&mut replay);
    assert_eq!(cards, replay);
    assert_ne!(cards, original);
    cards.sort_unstable();
    assert_eq!(cards, original);
}

#[test]
fn unloading_systems_preserves_other_stages_and_execution_order() {
    let mut schedule = Scheduler::<Vec<u8>>::new();
    for (name, value) in [("one", 1), ("temp", 2), ("three", 3), ("temp", 4)] {
        schedule.add_system(Stage::Update, name, move |log| log.push(value));
    }
    schedule.add_system(Stage::PostUpdate, "temp", |log| log.push(5));
    assert_eq!(schedule.remove_systems(&Stage::Update, "temp"), 2);
    assert_eq!(schedule.remove_systems(&Stage::Update, "temp"), 0);
    assert_eq!(
        schedule.remove_systems(&Stage::Custom("absent".into()), "temp"),
        0
    );
    let mut log = Vec::new();
    schedule.run(Lifecycle::Tick, &mut log);
    assert_eq!(log, [1, 3, 5]);
}

#[test]
fn paused_world_skips_simulation_but_keeps_input_and_replication() {
    #[derive(Default)]
    struct Scene {
        paused: bool,
        steps: usize,
        sent: usize,
    }
    let mut schedule = Scheduler::<Scene>::new();
    schedule.add_system(Stage::PreUpdate, "toggle", |s| s.paused = !s.paused);
    schedule.add_system_if(Stage::Update, "physics", |s| !s.paused, |s| s.steps += 1);
    schedule.add_system(Stage::Replicate, "send", |s| s.sent += 1);
    let mut scene = Scene::default();
    schedule.run(Lifecycle::Tick, &mut scene);
    assert_eq!((scene.steps, scene.sent), (0, 1));
    schedule.run(Lifecycle::Tick, &mut scene);
    assert_eq!((scene.steps, scene.sent), (1, 2));
}

#[test]
fn dropped_update_metrics_account_for_pauses_and_extreme_frame_times() {
    let mut clock = FixedTimestep::new(rate(10), 2);
    assert_eq!(clock.advance_with_drops(450.millis()), (2, 2));
    assert_eq!(clock.advance_with_drops(50.millis()), (1, 0));
    let mut fast = FixedTimestep::new(rate(1_000_000_000), 1);
    assert_eq!(
        fast.advance_with_drops(Duration::MAX),
        (1, Duration::MAX.as_nanos() - 1)
    );
}
