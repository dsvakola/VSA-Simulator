//! Runs board programs on a background thread in real time and streams the
//! circuit state and Serial output to the window through a channel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tauri::ipc::Channel;
use tauri::State;
use vra_core::project::Project;
use vra_core::pyhelp::Mistake;
use vra_core::run::{Machine, RunOutput};
use vra_core::sim::SimInput;

use crate::error::{AppError, AppResult};

/// Program time run per loop.
const SLICE_MS: f64 = 10.0;
/// Send to the window at most this often.
const SEND_EVERY: Duration = Duration::from_millis(33);
/// Send the program time this often while nothing else happens.
const CLOCK_EVERY: Duration = Duration::from_millis(100);

struct Running {
    machine: Arc<Mutex<Machine>>,
    stop: Arc<AtomicBool>,
    /// Set while the window is minimised or hidden: the program waits.
    paused: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Running {
    fn halt(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Default)]
pub struct Runner(Mutex<Option<Running>>);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A panic elsewhere must not stop the simulator for good.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts running the programs on the boards. Replaces any earlier run.
#[tauri::command]
pub fn run_start(
    runner: State<'_, Runner>,
    project: Project,
    input: SimInput,
    on_event: Channel<RunOutput>,
) -> AppResult<()> {
    let mut slot = lock(&runner.0);
    if let Some(mut old) = slot.take() {
        old.halt();
    }
    let machine = Arc::new(Mutex::new(
        Machine::new(project, input).map_err(AppError::Project)?,
    ));
    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let (m, s, p) = (machine.clone(), stop.clone(), paused.clone());
    let thread = std::thread::Builder::new()
        .name("board-program".into())
        .spawn(move || run_loop(&m, &s, &p, &on_event))
        .map_err(|e| AppError::Project(format!("Could not start the program: {e}")))?;
    *slot = Some(Running {
        machine,
        stop,
        paused,
        thread: Some(thread),
    });
    Ok(())
}

fn run_loop(
    machine: &Mutex<Machine>,
    stop: &AtomicBool,
    paused: &AtomicBool,
    channel: &Channel<RunOutput>,
) {
    let mut start = Instant::now();
    let mut prog_ms = 0.0f64;
    let mut pending = RunOutput::default();
    let mut last_send = Instant::now() - SEND_EVERY;
    while !stop.load(Ordering::Relaxed) {
        if paused.load(Ordering::Relaxed) {
            // Nobody is watching: use no CPU, and carry on from the same
            // program time when the window comes back.
            std::thread::sleep(Duration::from_millis(100));
            start = Instant::now();
            prog_ms = 0.0;
            continue;
        }
        let out = lock(machine).step(SLICE_MS);
        prog_ms += SLICE_MS;
        if out.result.is_some() {
            pending.result = out.result;
        }
        for (board, text) in out.serial {
            pending.serial.entry(board).or_default().push_str(&text);
        }
        pending.faults = out.faults;
        pending.mistakes.extend(out.mistakes);
        pending.ms = out.ms;
        let has_news = pending.result.is_some()
            || !pending.serial.is_empty()
            || !pending.faults.is_empty()
            || !pending.mistakes.is_empty();
        // Without news, the window still gets the program time now and then.
        let due = if has_news { SEND_EVERY } else { CLOCK_EVERY };
        if last_send.elapsed() >= due {
            if channel.send(std::mem::take(&mut pending)).is_err() {
                break; // the window has gone
            }
            last_send = Instant::now();
        }
        // Keep program time in step with the clock on the wall.
        let target = Duration::from_secs_f64(prog_ms / 1000.0);
        let elapsed = start.elapsed();
        if elapsed < target {
            std::thread::sleep(target - elapsed);
        } else if elapsed - target > Duration::from_millis(250) {
            // Too slow to keep up: do not try to catch up in a burst.
            start = Instant::now();
            prog_ms = 0.0;
        }
    }
}

fn with_machine(
    runner: &Runner,
    f: impl FnOnce(&mut Machine) -> Result<(), String>,
) -> AppResult<()> {
    let slot = lock(&runner.0);
    match slot.as_ref() {
        Some(r) => f(&mut lock(&r.machine)).map_err(AppError::Project),
        None => Ok(()),
    }
}

/// The circuit was edited while running.
#[tauri::command]
pub fn run_update(runner: State<'_, Runner>, project: Project) -> AppResult<()> {
    with_machine(&runner, |m| m.set_project(project))
}

/// Buttons held down and parts burnt.
#[tauri::command]
pub fn run_input(
    runner: State<'_, Runner>,
    pressed: Vec<String>,
    burnt: Vec<String>,
) -> AppResult<()> {
    with_machine(&runner, |m| {
        m.set_input(pressed, burnt);
        Ok(())
    })
}

/// Text typed in the Serial Monitor.
#[tauri::command]
pub fn run_serial(runner: State<'_, Runner>, board: String, text: String) -> AppResult<()> {
    with_machine(&runner, |m| {
        m.send_serial(&board, &text);
        Ok(())
    })
}

/// Looks for mistakes in the way a MicroPython program is written, without
/// running it (the Check button). `kind` is the board's kind.
#[tauri::command(async)]
pub fn check_python(kind: String, code: String) -> AppResult<Option<Mistake>> {
    vra_core::run::check_python(&code, &kind).map_err(AppError::Project)
}

/// The window was minimised or hidden (true), or shown again (false).
#[tauri::command]
pub fn run_pause(runner: State<'_, Runner>, paused: bool) {
    if let Some(r) = lock(&runner.0).as_ref() {
        r.paused.store(paused, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn run_stop(runner: State<'_, Runner>) {
    if let Some(mut r) = lock(&runner.0).take() {
        r.halt();
    }
}
