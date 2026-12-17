use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;

use arl_model::StickId;
use arl_observable::Observable;
use arl_platform::{FakePlatform, Platform, VolumeEvent, VolumeWatcher};

use super::*;

fn jobs() -> Rc<Jobs> {
    Jobs::new(&Environment::for_tests(Path::new("/nowhere/arl")))
}

fn spec(lane: Lane, priority: Priority) -> JobSpec {
    JobSpec {
        kind: JobKind::Scan,
        subject: JobSubject::Nothing,
        lane,
        priority,
        visible: true,
        can_pause: true,
        can_cancel: true,
    }
}

fn stick(number: u8) -> Lane {
    Lane::Disk(SourceId::Stick(StickId([number; 16])))
}

/// A task made of a closure.
struct Work<F>(F);

impl<F: FnOnce(&TaskContext<u32>) -> u32 + Send + 'static> Task for Work<F> {
    type Update = u32;
    type Done = u32;

    fn run(self: Box<Self>, ctx: &TaskContext<u32>) -> u32 {
        (self.0)(ctx)
    }
}

/// Where a test task's end lands.
type Ended = Rc<RefCell<Option<JobEnd<u32>>>>;

/// Starts a task that ignores its context; its end lands in the returned cell.
fn start(
    jobs: &Jobs,
    spec: JobSpec,
    work: impl FnOnce() -> u32 + Send + 'static,
) -> (Rc<Job>, Ended) {
    let end = Rc::new(RefCell::new(None));
    let job = jobs.start(spec, Work(move |_: &TaskContext<u32>| work()), |_| {}, {
        let end = end.clone();
        move |done| *end.borrow_mut() = Some(done)
    });
    (job, end)
}

/// Pumps until `done` holds; fails after five seconds.
fn pump_until(jobs: &Jobs, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "timed out");
        jobs.wait(Some(Duration::from_millis(10)));
        jobs.pump(Duration::from_secs(1));
    }
}

/// Pumps for a while, to see that nothing more happens.
fn pump_for(jobs: &Jobs, time: Duration) {
    let deadline = Instant::now() + time;
    while Instant::now() < deadline {
        jobs.wait(Some(Duration::from_millis(5)));
        jobs.pump(Duration::from_secs(1));
    }
}

/// Holds tasks until opened.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn wait(&self) {
        let (open, changed) = &*self.0;
        let mut open = open.lock().unwrap();
        while !*open {
            open = changed.wait(open).unwrap();
        }
    }

    fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}

#[test]
fn updates_arrive_in_order_on_the_main_thread() {
    let jobs = jobs();
    let main = thread::current().id();
    let log = Rc::new(RefCell::new(Vec::new()));
    let ended = Rc::new(Cell::new(None));
    let job = jobs.start(
        spec(Lane::Cpu, Priority::Normal),
        Work(|ctx: &TaskContext<u32>| {
            (0..100).for_each(|number| ctx.send(number));
            100
        }),
        {
            let log = log.clone();
            move |update| {
                assert_eq!(thread::current().id(), main);
                log.borrow_mut().push(update);
            }
        },
        {
            let (log, ended) = (log.clone(), ended.clone());
            move |end| {
                assert_eq!(thread::current().id(), main);
                ended.set(Some((matches!(end, JobEnd::Done(100)), log.borrow().len())));
            }
        },
    );
    pump_until(&jobs, || ended.get().is_some());
    assert_eq!(*log.borrow(), (0..100).collect::<Vec<_>>());
    assert_eq!(ended.get(), Some((true, 100)), "done after all updates");
    assert_eq!(job.state(), JobState::Done);
}

#[test]
fn pump_stops_when_its_budget_is_spent() {
    let jobs = jobs();
    let (sent, all_sent) = mpsc::channel();
    let log = Rc::new(RefCell::new(Vec::new()));
    jobs.start(
        spec(Lane::Cpu, Priority::Normal),
        Work(move |ctx: &TaskContext<u32>| {
            (0..10).for_each(|number| ctx.send(number));
            sent.send(()).unwrap();
            0
        }),
        {
            let log = log.clone();
            move |update| {
                thread::sleep(Duration::from_millis(3));
                log.borrow_mut().push(update);
            }
        },
        |_| {},
    );
    all_sent.recv().unwrap();
    assert!(jobs.pump(Duration::from_millis(5)));
    let applied = log.borrow().len();
    assert!((1..10).contains(&applied), "{applied} updates applied");
    // A zero budget still applies one message.
    assert!(jobs.pump(Duration::ZERO));
    assert_eq!(log.borrow().len(), applied + 1);
    pump_until(&jobs, || log.borrow().len() == 10);
    assert_eq!(*log.borrow(), (0..10).collect::<Vec<_>>());
}

#[test]
fn a_paused_job_waits_at_its_checkpoint_and_cancel_ends_it() {
    let jobs = jobs();
    let (step, steps) = mpsc::channel::<()>();
    let log = Rc::new(RefCell::new(Vec::new()));
    let ended = Rc::new(RefCell::new(None));
    let job = jobs.start(
        spec(stick(1), Priority::Normal),
        Work(move |ctx: &TaskContext<u32>| {
            let mut sent = 0;
            while steps.recv().is_ok() && ctx.checkpoint().is_ok() {
                ctx.send(sent);
                sent += 1;
            }
            sent
        }),
        {
            let log = log.clone();
            move |update| log.borrow_mut().push(update)
        },
        {
            let ended = ended.clone();
            move |end| *ended.borrow_mut() = Some(end)
        },
    );
    step.send(()).unwrap();
    pump_until(&jobs, || log.borrow().len() == 1);
    assert_eq!(job.state(), JobState::Running);

    job.pause();
    assert_eq!(job.state(), JobState::Paused);
    step.send(()).unwrap();
    pump_for(&jobs, Duration::from_millis(50));
    assert_eq!(log.borrow().len(), 1, "no step while paused");

    job.resume();
    assert_eq!(job.state(), JobState::Running);
    pump_until(&jobs, || log.borrow().len() == 2);

    job.cancel();
    step.send(()).unwrap();
    pump_until(&jobs, || ended.borrow().is_some());
    assert!(matches!(*ended.borrow(), Some(JobEnd::Cancelled)));
    assert_eq!(job.state(), JobState::Cancelled);
    assert_eq!(*log.borrow(), [0, 1]);
}

#[test]
fn a_job_that_cannot_be_paused_or_cancelled_ignores_both() {
    let jobs = jobs();
    let gate = Gate::default();
    let (job, end) = start(&jobs, JobSpec::internal(Lane::Db), {
        let gate = gate.clone();
        move || {
            gate.wait();
            1
        }
    });
    job.pause();
    job.cancel();
    assert_eq!(job.state(), JobState::Queued);
    gate.open();
    pump_until(&jobs, || end.borrow().is_some());
    assert!(matches!(*end.borrow(), Some(JobEnd::Done(1))));
}

#[test]
fn a_cancelled_queued_job_ends_without_running() {
    let jobs = jobs();
    let gate = Gate::default();
    let ran = Arc::new(AtomicBool::new(false));
    let (first, first_end) = start(&jobs, spec(Lane::Db, Priority::Normal), {
        let gate = gate.clone();
        move || {
            gate.wait();
            1
        }
    });
    let (second, second_end) = start(&jobs, spec(Lane::Db, Priority::Normal), {
        let ran = ran.clone();
        move || {
            ran.store(true, Ordering::SeqCst);
            2
        }
    });
    pump_until(&jobs, || first.state() == JobState::Running);
    second.cancel();
    pump_until(&jobs, || second_end.borrow().is_some());
    assert!(matches!(*second_end.borrow(), Some(JobEnd::Cancelled)));
    assert_eq!(second.state(), JobState::Cancelled);
    gate.open();
    pump_until(&jobs, || first_end.borrow().is_some());
    assert!(matches!(*first_end.borrow(), Some(JobEnd::Done(1))));
    assert!(!ran.load(Ordering::SeqCst));
}

#[test]
fn a_paused_queued_job_leaves_its_lane_to_the_next() {
    let jobs = jobs();
    let gate = Gate::default();
    let order = Arc::new(Mutex::new(Vec::new()));
    let task = |name: &'static str| {
        let order = order.clone();
        move || {
            order.lock().unwrap().push(name);
            0
        }
    };
    let (_, first_end) = start(&jobs, spec(stick(1), Priority::Normal), {
        let (gate, first) = (gate.clone(), task("first"));
        move || {
            gate.wait();
            first()
        }
    });
    let (paused, paused_end) = start(&jobs, spec(stick(1), Priority::Normal), task("paused"));
    let (_, third_end) = start(&jobs, spec(stick(1), Priority::Normal), task("third"));
    paused.pause();
    gate.open();
    pump_until(&jobs, || {
        first_end.borrow().is_some() && third_end.borrow().is_some()
    });
    pump_for(&jobs, Duration::from_millis(30));
    assert!(paused_end.borrow().is_none());
    assert_eq!(paused.state(), JobState::Paused);
    paused.resume();
    assert_eq!(paused.state(), JobState::Queued);
    pump_until(&jobs, || paused_end.borrow().is_some());
    assert_eq!(*order.lock().unwrap(), ["first", "third", "paused"]);
}

#[test]
fn a_lane_runs_its_tasks_by_priority_then_in_order() {
    let jobs = jobs();
    let gate = Gate::default();
    let order = Arc::new(Mutex::new(Vec::new()));
    let (held, gate_end) = start(&jobs, spec(Lane::Db, Priority::Normal), {
        let gate = gate.clone();
        move || {
            gate.wait();
            0
        }
    });
    pump_until(&jobs, || held.state() == JobState::Running);
    let ends: Vec<_> = [
        ("background", Priority::Background),
        ("normal 1", Priority::Normal),
        ("interactive 1", Priority::Interactive),
        ("normal 2", Priority::Normal),
        ("interactive 2", Priority::Interactive),
    ]
    .into_iter()
    .map(|(name, priority)| {
        let order = order.clone();
        start(&jobs, spec(Lane::Db, priority), move || {
            order.lock().unwrap().push(name);
            0
        })
        .1
    })
    .collect();
    gate.open();
    pump_until(&jobs, || {
        gate_end.borrow().is_some() && ends.iter().all(|end| end.borrow().is_some())
    });
    assert_eq!(
        *order.lock().unwrap(),
        [
            "interactive 1",
            "interactive 2",
            "normal 1",
            "normal 2",
            "background"
        ]
    );
}

#[test]
fn a_panicking_task_fails_alone() {
    let jobs = jobs();
    let (broken, broken_end) = start(&jobs, spec(stick(1), Priority::Normal), || {
        panic!("broken task")
    });
    let (next, next_end) = start(&jobs, spec(stick(1), Priority::Normal), || 7);
    pump_until(&jobs, || {
        broken_end.borrow().is_some() && next_end.borrow().is_some()
    });
    assert!(
        matches!(&*broken_end.borrow(), Some(JobEnd::Panicked(message)) if message.contains("broken task"))
    );
    assert!(
        matches!(broken.state(), JobState::Failed(JobFailure::Internal(message)) if message.contains("broken task"))
    );
    assert!(matches!(*next_end.borrow(), Some(JobEnd::Done(7))));
    assert_eq!(next.state(), JobState::Done);
}

#[test]
fn a_failure_of_the_result_fails_the_job() {
    struct Check;
    impl Task for Check {
        type Update = ();
        type Done = Result<(), &'static str>;
        fn run(self: Box<Self>, _ctx: &TaskContext<()>) -> Self::Done {
            Err("read-only")
        }
        fn failure(done: &Self::Done) -> Option<JobFailure> {
            done.is_err().then_some(JobFailure::ReadOnly)
        }
    }
    let jobs = jobs();
    let job = jobs.start(spec(Lane::Cpu, Priority::Normal), Check, |()| {}, |_| {});
    pump_until(&jobs, || job.state().is_ended());
    assert_eq!(job.state(), JobState::Failed(JobFailure::ReadOnly));
}

#[test]
fn lanes_of_two_sticks_run_side_by_side() {
    let jobs = jobs();
    let (signal, signalled) = mpsc::channel();
    let (_, waiting_end) = start(&jobs, spec(stick(1), Priority::Normal), move || {
        u32::from(signalled.recv_timeout(Duration::from_secs(5)).is_ok())
    });
    let (_, signal_end) = start(&jobs, spec(stick(2), Priority::Normal), move || {
        signal.send(()).unwrap();
        1
    });
    pump_until(&jobs, || {
        waiting_end.borrow().is_some() && signal_end.borrow().is_some()
    });
    assert!(matches!(*waiting_end.borrow(), Some(JobEnd::Done(1))));
}

#[test]
fn net_asks_at_most_three_hosts_at_a_time() {
    let jobs = jobs();
    let gate = Gate::default();
    let started: Vec<_> = ["a.org", "b.org", "c.org", "d.org"]
        .into_iter()
        .map(|host| {
            let gate = gate.clone();
            start(
                &jobs,
                spec(Lane::Net(host.into()), Priority::Normal),
                move || {
                    gate.wait();
                    0
                },
            )
        })
        .collect();
    let running = || {
        started
            .iter()
            .filter(|(job, _)| job.state() == JobState::Running)
            .count()
    };
    pump_until(&jobs, || running() == 3);
    pump_for(&jobs, Duration::from_millis(30));
    assert_eq!(running(), 3);
    gate.open();
    pump_until(&jobs, || {
        started.iter().all(|(_, end)| end.borrow().is_some())
    });
}

#[test]
fn a_small_device_has_one_cpu_thread() {
    let platform = Arc::new(FakePlatform::new(Path::new("/nowhere")));
    platform.set_memory_mb(512);
    let jobs = Jobs::new(&Environment {
        platform,
        ..Environment::for_tests(Path::new("/nowhere"))
    });
    let gate = Gate::default();
    let (first, first_end) = start(&jobs, spec(Lane::Cpu, Priority::Normal), {
        let gate = gate.clone();
        move || {
            gate.wait();
            0
        }
    });
    let (second, second_end) = start(&jobs, spec(Lane::Cpu, Priority::Normal), || 0);
    pump_until(&jobs, || first.state() == JobState::Running);
    pump_for(&jobs, Duration::from_millis(30));
    assert_eq!(second.state(), JobState::Queued);
    gate.open();
    pump_until(&jobs, || {
        first_end.borrow().is_some() && second_end.borrow().is_some()
    });
}

#[test]
fn visible_jobs_move_to_the_history_and_the_summary_follows() {
    let jobs = jobs();
    let gate = Gate::default();
    let (job, end) = start(&jobs, spec(stick(1), Priority::Normal), {
        let gate = gate.clone();
        move || {
            gate.wait();
            0
        }
    });
    let (hidden, _) = start(&jobs, JobSpec::internal(Lane::Cpu), || 0);
    let (background, _) = start(&jobs, spec(Lane::Cpu, Priority::Background), || 0);
    assert_eq!(jobs.running().snapshot(), [job.clone(), background.clone()]);
    pump_until(&jobs, || {
        background.state().is_ended() && job.state() == JobState::Running
    });
    assert_eq!(
        jobs.summary().get(),
        JobSummary {
            top: Some(job.clone()),
            count: 1
        }
    );
    assert_eq!(jobs.history().snapshot(), std::slice::from_ref(&background));
    gate.open();
    pump_until(&jobs, || end.borrow().is_some());
    assert!(jobs.running().is_empty());
    assert_eq!(jobs.history().snapshot(), [job, background]);
    assert!(!jobs.history().snapshot().contains(&hidden));
    assert_eq!(
        jobs.summary().get(),
        JobSummary {
            top: None,
            count: 0
        }
    );
}

#[test]
fn the_summary_puts_running_before_queued_and_interactive_before_normal() {
    let jobs = jobs();
    let gate = Gate::default();
    let hold = |priority| {
        let gate = gate.clone();
        start(&jobs, spec(Lane::Db, priority), move || {
            gate.wait();
            0
        })
        .0
    };
    let running = hold(Priority::Background);
    pump_until(&jobs, || running.state() == JobState::Running);
    let queued = hold(Priority::Interactive);
    assert_eq!(jobs.summary().get().top, Some(running.clone()));
    running.pause();
    assert_eq!(jobs.summary().get().top, Some(queued.clone()));
    running.resume();
    gate.open();
    pump_until(&jobs, || jobs.running().is_empty());
}

#[test]
fn progress_is_held_back_but_its_last_value_arrives() {
    let jobs = jobs();
    let events = Rc::new(Cell::new(0));
    let job = jobs.start(
        spec(Lane::Cpu, Priority::Normal),
        Work(|ctx: &TaskContext<u32>| {
            (1..=1000).for_each(|done| ctx.progress(done, Some(1000)));
            0
        }),
        |_| {},
        |_| {},
    );
    let _subscription = job.changed().subscribe({
        let events = events.clone();
        move |change| {
            if *change == JobChange::Progress {
                events.set(events.get() + 1);
            }
        }
    });
    pump_until(&jobs, || job.state().is_ended());
    assert_eq!(
        job.progress(),
        Progress {
            done: 1000,
            total: Some(1000),
            stage: Stage::Working,
        }
    );
    assert!(events.get() < 10, "{} progress events", events.get());
}

#[test]
fn stages_go_with_the_progress_and_a_new_kind_is_not_held_back() {
    let jobs = jobs();
    let stages = Rc::new(RefCell::new(Vec::new()));
    let job = jobs.start(
        spec(Lane::Cpu, Priority::Normal),
        Work(|ctx: &TaskContext<u32>| {
            for done in 1..=100 {
                ctx.set_stage(Stage::Copying { done, total: 100 });
                ctx.progress(u64::from(done), Some(100));
            }
            ctx.set_stage(Stage::WritingLists);
            0
        }),
        |_| {},
        |_| {},
    );
    let _subscription = job.changed().subscribe({
        let (stages, job) = (stages.clone(), Rc::downgrade(&job));
        move |change| {
            if let (JobChange::Progress, Some(job)) = (change, job.upgrade()) {
                stages.borrow_mut().push(job.progress().stage);
            }
        }
    });
    pump_until(&jobs, || job.state().is_ended());
    let stages = stages.borrow();
    assert!(stages.contains(&Stage::Copying {
        done: 1,
        total: 100
    }));
    assert_eq!(stages.last(), Some(&Stage::WritingLists));
    assert_eq!(job.progress().done, 100);
    assert_eq!(job.left(), Some(Duration::ZERO));
}

#[test]
fn waiting_shows_on_the_job() {
    let jobs = jobs();
    let (step, steps) = mpsc::channel::<()>();
    let job = jobs.start(
        spec(Lane::Net("a.org".into()), Priority::Normal),
        Work(move |ctx: &TaskContext<u32>| {
            ctx.waiting(Some(WaitReason::AskingSlowly));
            steps.recv().unwrap();
            ctx.waiting(None);
            steps.recv().unwrap();
            0
        }),
        |_| {},
        |_| {},
    );
    pump_until(&jobs, || {
        job.state() == JobState::Waiting(WaitReason::AskingSlowly)
    });
    step.send(()).unwrap();
    pump_until(&jobs, || job.state() == JobState::Running);
    step.send(()).unwrap();
    pump_until(&jobs, || job.state() == JobState::Done);
}

#[test]
fn the_waker_is_called_and_wait_returns_when_a_result_is_there() {
    let jobs = jobs();
    let woken = Arc::new(AtomicUsize::new(0));
    jobs.set_waker({
        let woken = woken.clone();
        Arc::new(move || {
            woken.fetch_add(1, Ordering::SeqCst);
        })
    });
    let started = Instant::now();
    jobs.wait(Some(Duration::from_millis(20)));
    assert!(started.elapsed() >= Duration::from_millis(20));
    assert!(!jobs.pump(Duration::from_secs(1)));

    let (job, _) = start(&jobs, spec(Lane::Cpu, Priority::Normal), || 0);
    jobs.wait(None);
    // The worker calls the waker after sending, so `wait` may return first.
    let deadline = Instant::now() + Duration::from_secs(60);
    while woken.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the waker was not called");
        thread::yield_now();
    }
    assert!(jobs.pump(Duration::from_secs(1)));
    pump_until(&jobs, || job.state().is_ended());
}

#[test]
fn a_feed_brings_volume_events_to_the_main_thread_in_order() {
    let jobs = jobs();
    let platform = Arc::new(FakePlatform::new(Path::new("/nowhere")));
    let (a, b) = (
        FakePlatform::stick(Path::new("/media/a"), "A"),
        FakePlatform::stick(Path::new("/media/b"), "B"),
    );
    platform.set_volumes(vec![a.clone(), b.clone()]);
    let events = Rc::new(RefCell::new(Vec::new()));
    let feed = jobs.feed({
        let events = events.clone();
        move |event: VolumeEvent| events.borrow_mut().push(event)
    });
    let watcher = VolumeWatcher::start(
        platform.clone() as Arc<dyn Platform>,
        Duration::from_millis(5),
        move |event| feed.send(event),
    );
    pump_until(&jobs, || events.borrow().len() == 2);
    platform.set_volumes(vec![b.clone()]);
    pump_until(&jobs, || events.borrow().len() == 3);
    assert_eq!(
        *events.borrow(),
        [
            VolumeEvent::Added(a),
            VolumeEvent::Added(b),
            VolumeEvent::Removed("/media/a".into())
        ]
    );
    drop(watcher);
    pump_until(&jobs, || jobs.handlers.borrow().is_empty());
}

#[test]
fn work_for_later_runs_in_later_pumps_one_part_each() {
    // A part of long work that goes on later.
    fn part(jobs: &Rc<Jobs>, log: &Rc<RefCell<Vec<u32>>>, number: u32) {
        log.borrow_mut().push(number);
        if number < 3 {
            let (more, log) = (jobs.clone(), log.clone());
            jobs.later(move || part(&more, &log, number + 1));
        }
    }
    let jobs = jobs();
    let log = Rc::new(RefCell::new(Vec::new()));
    let (more, later) = (jobs.clone(), log.clone());
    jobs.later(move || part(&more, &later, 1));
    assert!(log.borrow().is_empty(), "not at once");
    assert!(jobs.pump(Duration::ZERO));
    assert_eq!(*log.borrow(), [1]);
    assert!(jobs.pump(Duration::ZERO));
    assert_eq!(*log.borrow(), [1, 2], "one part per message");
    pump_until(&jobs, || log.borrow().len() == 3);
    assert_eq!(*log.borrow(), [1, 2, 3]);
    assert!(jobs.handlers.borrow().is_empty());
}

#[test]
fn shutdown_cancels_what_it_can_and_lets_the_rest_finish() {
    let jobs = jobs();
    let (written, stopped) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let looping = jobs.start(
        spec(Lane::Cpu, Priority::Normal),
        Work({
            let stopped = stopped.clone();
            move |ctx: &TaskContext<u32>| {
                while ctx.checkpoint().is_ok() {
                    thread::sleep(Duration::from_millis(1));
                }
                stopped.store(true, Ordering::SeqCst);
                0
            }
        }),
        |_| {},
        |_| {},
    );
    let paused = jobs.start(
        JobSpec {
            can_pause: true,
            ..JobSpec::internal(stick(1))
        },
        Work(|_: &TaskContext<u32>| 0),
        |_| {},
        |_| {},
    );
    paused.pause();
    pump_until(&jobs, || looping.state() == JobState::Running);
    start(&jobs, JobSpec::internal(Lane::Db), {
        let written = written.clone();
        move || {
            thread::sleep(Duration::from_millis(30));
            written.store(true, Ordering::SeqCst);
            0
        }
    });
    jobs.shutdown();
    assert!(written.load(Ordering::SeqCst));
    assert!(stopped.load(Ordering::SeqCst));
    assert!(jobs.lanes.wait_idle(Duration::ZERO));
}
