/// A phase of a simulation tick, shared by systems that run in registration order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Prepare input and other state for the update.
    PreUpdate,
    /// Advance the simulation.
    Update,
    /// Process the results of the update.
    PostUpdate,
    /// Publish the completed tick's state.
    Replicate,
    /// A stage named by the application or a plugin.
    Custom(String),
}

/// A boundary at which the application can dispatch registered hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// Initialize a simulation before its first tick.
    Boot,
    /// Begin a simulation tick, then run its staged systems.
    Tick,
    /// Finalize a simulation after its last tick.
    Shutdown,
}

type Callback<C> = Box<dyn FnMut(&mut C)>;

struct System<C> {
    name: String,
    run: Callback<C>,
}

/// Runs named systems in stage order and lifecycle hooks in registration order.
pub struct Scheduler<C> {
    stages: Vec<(Stage, Vec<System<C>>)>,
    hooks: Vec<(Lifecycle, Callback<C>)>,
}

impl<C> Default for Scheduler<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> Scheduler<C> {
    /// Creates an empty schedule ordered by PreUpdate, Update, PostUpdate, and Replicate.
    pub fn new() -> Self {
        Self {
            stages: [
                Stage::PreUpdate,
                Stage::Update,
                Stage::PostUpdate,
                Stage::Replicate,
            ]
            .map(|stage| (stage, Vec::new()))
            .into(),
            hooks: Vec::new(),
        }
    }

    /// Places a new stage immediately before an existing stage.
    ///
    /// Returns false if the new stage already exists or the anchor is absent.
    pub fn insert_stage_before(&mut self, stage: Stage, before: &Stage) -> bool {
        if self.stages.iter().any(|(existing, _)| *existing == stage) {
            return false;
        }
        let Some(index) = self
            .stages
            .iter()
            .position(|(existing, _)| existing == before)
        else {
            return false;
        };
        self.stages.insert(index, (stage, Vec::new()));
        true
    }

    /// Appends a named system to a stage. A previously unseen stage is appended to the schedule.
    pub fn add_system(
        &mut self,
        stage: Stage,
        name: impl Into<String>,
        run: impl FnMut(&mut C) + 'static,
    ) {
        let system = System {
            name: name.into(),
            run: Box::new(run),
        };
        if let Some((_, systems)) = self
            .stages
            .iter_mut()
            .find(|(existing, _)| *existing == stage)
        {
            systems.push(system);
        } else {
            self.stages.push((stage, vec![system]));
        }
    }

    /// Removes every system registered with this name in the specified stage.
    /// Returns the number removed. Remaining systems keep their relative order.
    pub fn remove_systems(&mut self, stage: &Stage, name: &str) -> usize {
        let Some((_, systems)) = self.stages.iter_mut().find(|(key, _)| key == stage) else {
            return 0;
        };
        let before = systems.len();
        systems.retain(|system| system.name != name);
        before - systems.len()
    }

    /// Runs a system only when its read-only condition passes. Evaluates
    /// the condition in stage order, after all preceding systems have run.
    pub fn add_system_if(
        &mut self,
        stage: Stage,
        name: impl Into<String>,
        mut condition: impl FnMut(&C) -> bool + 'static,
        mut run: impl FnMut(&mut C) + 'static,
    ) {
        self.add_system(stage, name, move |context| {
            if condition(context) {
                run(context);
            }
        });
    }

    /// Iterates the registered system names in execution order within a stage.
    pub fn system_names(&self, stage: &Stage) -> impl Iterator<Item = &str> {
        self.stages
            .iter()
            .find(|(existing, _)| existing == stage)
            .into_iter()
            .flat_map(|(_, systems)| systems.iter().map(|system| system.name.as_str()))
    }

    /// Registers a hook on a lifecycle event. Tick hooks run before the first stage.
    pub fn on(&mut self, event: Lifecycle, hook: impl FnMut(&mut C) + 'static) {
        self.hooks.push((event, Box::new(hook)));
    }

    /// Dispatches an event to its hooks and, for [`Lifecycle::Tick`], runs each stage.
    ///
    /// The caller controls the simulation lifetime. Dispatch Boot once before
    /// driving ticks and Shutdown once after the driver returns.
    pub fn run(&mut self, event: Lifecycle, context: &mut C) {
        for (subscribed, hook) in &mut self.hooks {
            if *subscribed == event {
                hook(context);
            }
        }
        if event == Lifecycle::Tick {
            for (_, systems) in &mut self.stages {
                for system in systems {
                    (system.run)(context);
                }
            }
        }
    }
}

/// Installs a group of systems and hooks for an application's context type.
pub trait Plugin<C> {
    /// Registers the plugin's systems, stages, hooks, or dependent plugins.
    fn build(&self, builder: &mut Builder<C>);
}

/// Assembles a scheduler from application code and plugins.
pub struct Builder<C> {
    scheduler: Scheduler<C>,
}

impl<C> Default for Builder<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> Builder<C> {
    /// Creates a builder with the standard stages.
    pub fn new() -> Self {
        Self {
            scheduler: Scheduler::new(),
        }
    }

    /// Opens the schedule for registration.
    pub fn scheduler(&mut self) -> &mut Scheduler<C> {
        &mut self.scheduler
    }

    /// Installs a plugin immediately, preserving registration order across plugins.
    pub fn add_plugin(&mut self, plugin: impl Plugin<C>) {
        plugin.build(self);
    }

    /// Finishes registration and returns the assembled scheduler.
    pub fn build(self) -> Scheduler<C> {
        self.scheduler
    }
}
