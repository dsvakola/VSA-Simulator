//! Builds the code written in the Code tab into the program a board runs.
//! The compilers are inside the app (compressed archives); the first start
//! unpacks them into the app's local data folder. In the Microsoft Store package
//! (feature "store") they are plain files beside the program instead, which
//! Windows signs and checks with the app. Nothing is downloaded.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use vra_build::avr::{self, Family, Lang, Options, Stage, Target};
#[cfg(not(feature = "store"))]
use vra_build::bundle;
use vra_build::mcs51::{self, Chip51, Lang51, Options51};
use vra_build::{BuildError, Severity};
use vra_core::project::Project;
use vra_core::run::{dev_chip, Machine};

use crate::error::{AppError, AppResult};

/// The compilers as compressed archives, for this computer's system.
#[cfg(not(feature = "store"))]
mod archives {
    #[cfg(windows)]
    pub const AVR: &[u8] = include_bytes!("../compilers/avr-windows.tar.xz");
    #[cfg(not(windows))]
    pub const AVR: &[u8] = include_bytes!("../compilers/avr-linux.tar.xz");
    #[cfg(windows)]
    pub const ESP32: &[u8] = include_bytes!("../compilers/esp32-windows.tar.zst");
    #[cfg(not(windows))]
    pub const ESP32: &[u8] = include_bytes!("../compilers/esp32-linux.tar.zst");
    #[cfg(windows)]
    pub const ESP8266: &[u8] = include_bytes!("../compilers/esp8266-windows.tar.zst");
    #[cfg(not(windows))]
    pub const ESP8266: &[u8] = include_bytes!("../compilers/esp8266-linux.tar.zst");
    #[cfg(windows)]
    pub const MCS51: &[u8] = include_bytes!("../compilers/mcs51-windows.tar.zst");
    #[cfg(not(windows))]
    pub const MCS51: &[u8] = include_bytes!("../compilers/mcs51-linux.tar.zst");
}

/// The compilers in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kit {
    Avr,
    Esp32,
    Esp8266,
    /// SDCC, for 8051 C (8051 assembly needs no compiler).
    Mcs51,
}

impl From<Family> for Kit {
    fn from(f: Family) -> Self {
        match f {
            Family::Avr => Kit::Avr,
            Family::Esp32 => Kit::Esp32,
            Family::Esp8266 => Kit::Esp8266,
        }
    }
}

/// One compiler inside the app.
struct Pack {
    kit: Kit,
    /// Its folder in the Store package.
    #[cfg(feature = "store")]
    folder: &'static str,
    #[cfg(not(feature = "store"))]
    archive: &'static [u8],
    /// Start of its folder's name; the archive's size ends it, so a new archive
    /// gets a new folder.
    #[cfg(not(feature = "store"))]
    prefix: &'static str,
    /// Start of the names of its folders in the build cache.
    #[cfg(not(feature = "store"))]
    cache: &'static str,
    /// A board it builds for, used for the start-up build.
    board: &'static str,
}

const PACKS: [Pack; 4] = [
    Pack {
        kit: Kit::Avr,
        #[cfg(feature = "store")]
        folder: "avr",
        #[cfg(not(feature = "store"))]
        archive: archives::AVR,
        #[cfg(not(feature = "store"))]
        prefix: "avr-gcc-14.1.0-",
        #[cfg(not(feature = "store"))]
        cache: "atmega",
        board: "arduino-uno",
    },
    Pack {
        kit: Kit::Esp32,
        #[cfg(feature = "store")]
        folder: "esp32",
        #[cfg(not(feature = "store"))]
        archive: archives::ESP32,
        #[cfg(not(feature = "store"))]
        prefix: "esp32-3.3.9-",
        #[cfg(not(feature = "store"))]
        cache: "esp32-",
        board: "esp32-devkit",
    },
    Pack {
        kit: Kit::Esp8266,
        #[cfg(feature = "store")]
        folder: "esp8266",
        #[cfg(not(feature = "store"))]
        archive: archives::ESP8266,
        #[cfg(not(feature = "store"))]
        prefix: "esp8266-3.1.2-",
        #[cfg(not(feature = "store"))]
        cache: "esp8266-",
        board: "esp8266-nodemcu",
    },
    Pack {
        kit: Kit::Mcs51,
        #[cfg(feature = "store")]
        folder: "mcs51",
        #[cfg(not(feature = "store"))]
        archive: archives::MCS51,
        #[cfg(not(feature = "store"))]
        prefix: "sdcc-4.6.0-",
        #[cfg(not(feature = "store"))]
        cache: "mcs51",
        board: "",
    },
];

fn pack(kit: Kit) -> &'static Pack {
    PACKS.iter().find(|p| p.kit == kit).unwrap_or(&PACKS[0])
}

#[cfg(not(feature = "store"))]
impl Pack {
    fn folder(&self) -> String {
        format!("{}{}", self.prefix, self.archive.len())
    }
}

/// One build at a time; Stop sets the flag.
#[derive(Default)]
pub struct Compiler {
    cancel: Arc<AtomicBool>,
    busy: Mutex<()>,
    /// How far the start-up preparation is (f32 bits, 0 to 1).
    warm: AtomicU32,
    /// A student's build is waiting: the start-up preparation lets it go first.
    waiting: AtomicBool,
}

/// Prepares the compilers on a background thread when the app starts, while the
/// student is still placing parts: unpacks them (first start after an install or
/// update) and builds a small sketch with each once, so that the first Simulate
/// is quick. The AVR compiler, used most, comes first.
pub fn warm_up(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("compiler-warm-up".into())
        .spawn(move || {
            let compiler = app.state::<Compiler>();
            let never = AtomicBool::new(false);
            let set = |s: f32| compiler.warm.store(s.to_bits(), Ordering::Relaxed);
            let n = PACKS.len() as f32;
            for (i, p) in PACKS.iter().enumerate() {
                // Lock per compiler, so a student's build can go between them.
                while compiler.waiting.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _one = compiler.busy.lock().unwrap_or_else(|e| e.into_inner());
                let base = i as f32 / n;
                let mut unpack = |s: f32| set(base + s * 0.8 / n);
                let Ok(dir) = prepare(&app, p.kit, &never, &mut unpack) else {
                    continue; // the first Simulate tries again and reports the problem
                };
                if let (Some(target), Ok(root)) = (Target::for_kind(p.board), root(&app)) {
                    let cache = root.join("cache");
                    let o = Options {
                        bundle: &dir,
                        cache: &cache,
                        target: &target,
                        lang: Lang::Arduino,
                        code: "void setup() { pinMode(2, OUTPUT); }\nvoid loop() { digitalWrite(2, !digitalRead(2)); delay(500); }\n",
                        hz: target.fixed_hz.unwrap_or(16_000_000),
                        cancel: &never,
                    };
                    let _ = avr::build(&o, &|_, s| set(base + (0.8 + 0.2 * s) / n));
                }
            }
            set(1.0);
        });
    if let Err(e) = spawned {
        eprintln!("The compilers could not be prepared in the background: {e}");
    }
}

/// The compiler's folder in the Store package.
#[cfg(feature = "store")]
fn prepare(
    app: &AppHandle,
    kit: Kit,
    _cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> AppResult<PathBuf> {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| vra_build::store::find(exe.parent()?, pack(kit).folder))
        .ok_or_else(|| {
            AppError::Build(
                "The compiler is missing from the app. Please install the app again from the Microsoft Store.".into(),
            )
        })?;
    let cache = root(app)?.join("cache");
    let version = app.package_info().version.to_string();
    vra_build::store::renew_cache(&cache, &version).map_err(|e| {
        AppError::Build(format!(
            "The build folder {} cannot be used: {e}",
            cache.display()
        ))
    })?;
    progress(1.0);
    Ok(dir)
}

/// Unpacks the compiler if needed and returns its folder.
#[cfg(not(feature = "store"))]
fn prepare(
    app: &AppHandle,
    kit: Kit,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> AppResult<PathBuf> {
    let root = root(app)?;
    let p = pack(kit);
    let name = p.folder();
    let first = !root.join(&name).join("VERSION").is_file();
    let dir = bundle::install(p.archive, &root, &name, cancel, progress).map_err(|e| {
        if cancel.load(Ordering::Relaxed) {
            AppError::Build("Stopped.".into())
        } else {
            AppError::Build(format!(
                "The compiler could not be set up in {}: {e}",
                root.display()
            ))
        }
    })?;
    if first {
        remove_old(&root, p, &name);
    }
    Ok(dir)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileRequest {
    project: Project,
    /// The board's part id.
    board: String,
    /// "cpp" (Arduino C++), "avrc" (AVR C), "c51" (8051 C) or "asm51" (8051 assembly).
    lang: String,
    code: String,
}

/// Progress for the status bar.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileEvent {
    /// What is being done, in words.
    text: String,
    /// Share done, 0 to 1.
    share: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeMessage {
    /// "error" or "warning".
    severity: &'static str,
    /// Line and column in the code (from 1); 0 if the message has no place in it.
    line: u32,
    column: u32,
    /// In plain words.
    message: String,
    /// The compiler's own words, if they are different.
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileResult {
    ok: bool,
    /// The program (Intel HEX) when built.
    program: Option<String>,
    flash: u32,
    flash_max: u32,
    ram: u32,
    ram_max: u32,
    /// The clock the program was built for, in Hz.
    hz: u32,
    messages: Vec<CodeMessage>,
    /// One sentence for the status bar.
    summary: String,
}

fn messages(d: Vec<vra_build::Diagnostic>) -> Vec<CodeMessage> {
    d.into_iter()
        .map(|d| CodeMessage {
            severity: if d.severity == Severity::Error {
                "error"
            } else {
                "warning"
            },
            line: d.line,
            column: d.column,
            message: d.message,
            detail: d.detail,
        })
        .collect()
}

/// Adds a note when an ESP program uses Wi-Fi or Bluetooth, which the simulator
/// does not have: the program stops where it starts the radio.
fn radio_note(family: Family, code: &str, mut m: Vec<CodeMessage>) -> Vec<CodeMessage> {
    if family == Family::Avr {
        return m;
    }
    const RADIO: [&str; 6] = [
        "WiFi.h",
        "ESP8266WiFi.h",
        "BluetoothSerial.h",
        "BLEDevice.h",
        "esp_now.h",
        "espnow.h",
    ];
    for (n, line) in code.lines().enumerate() {
        let l = line.trim_start();
        if l.starts_with("#include") && RADIO.iter().any(|h| l.contains(h)) {
            m.push(CodeMessage {
                severity: "warning",
                line: n as u32 + 1,
                column: 1,
                message: "Wi-Fi and Bluetooth are not simulated. The program builds, but it stops where it starts Wi-Fi or Bluetooth. Test that part on a real board.".into(),
                detail: None,
            });
            break;
        }
    }
    m
}

/// The folder of the build cache and, unless they are in the Store package, of the
/// unpacked compilers.
fn root(app: &AppHandle) -> AppResult<PathBuf> {
    local_data(app)
        .map(|d| d.join("compilers"))
        .map_err(|e| AppError::Build(format!("The app's data folder was not found: {e}")))
}

#[cfg(not(all(windows, feature = "store")))]
fn local_data(app: &AppHandle) -> tauri::Result<PathBuf> {
    app.path().app_local_data_dir()
}

/// Windows keeps the data of a Store app in a private folder, which the app sees at
/// the usual place. The compilers are programs of their own and may not see it
/// there, so they get the folder's real path.
#[cfg(all(windows, feature = "store"))]
fn local_data(app: &AppHandle) -> windows::core::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_LocalAppData, SHGetKnownFolderPath, KF_FLAG_RETURN_FILTER_REDIRECTION_TARGET,
    };
    // SAFETY: Windows returns a text that ends with 0 and is ours to free.
    let local = unsafe {
        let text = SHGetKnownFolderPath(
            &FOLDERID_LocalAppData,
            KF_FLAG_RETURN_FILTER_REDIRECTION_TARGET,
            None,
        )?;
        let path = std::ffi::OsString::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.as_ptr().cast()));
        path
    };
    Ok(PathBuf::from(local).join(&app.config().identifier))
}

/// Builds a board's code. Runs on a background thread; progress goes to `on_event`.
#[tauri::command]
pub async fn compile_code(
    app: AppHandle,
    request: CompileRequest,
    on_event: Channel<CompileEvent>,
) -> AppResult<CompileResult> {
    let compiler = app.state::<Compiler>();
    let cancel = compiler.cancel.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let compiler = app2.state::<Compiler>();
        cancel.store(false, Ordering::Relaxed);
        // The start-up preparation may still be running: show it and wait.
        let one = loop {
            compiler.waiting.store(true, Ordering::Relaxed);
            match compiler.busy.try_lock() {
                Ok(g) => break g,
                Err(TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    if cancel.load(Ordering::Relaxed) {
                        compiler.waiting.store(false, Ordering::Relaxed);
                        return Err(AppError::Build("Stopped.".into()));
                    }
                    let share = f32::from_bits(compiler.warm.load(Ordering::Relaxed));
                    let _ = on_event.send(CompileEvent {
                        text: "Getting the compiler ready".into(),
                        share: (share * 0.5).clamp(0.0, 0.5),
                    });
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        };
        let r = compile_blocking(&app2, request, &cancel, &on_event);
        compiler.waiting.store(false, Ordering::Relaxed);
        drop(one);
        r
    })
    .await
    .map_err(|e| AppError::Build(format!("The build stopped: {e}")))?
}

/// Stops the build that is running.
#[tauri::command]
pub fn compile_cancel(compiler: State<'_, Compiler>) {
    compiler.cancel.store(true, Ordering::Relaxed);
}

/// Builds 8051 C with SDCC, or 8051 assembly with the built-in assembler.
fn compile_51(
    app: &AppHandle,
    r: CompileRequest,
    kind: &str,
    lang: Lang51,
    cancel: &AtomicBool,
    on_event: &Channel<CompileEvent>,
) -> AppResult<CompileResult> {
    let chip = Chip51::for_kind(kind).ok_or_else(|| {
        AppError::Build("The code of this board cannot be built in this version yet.".into())
    })?;
    let hz = Machine::clock_hz(&r.project, &r.board)
        .map(|h| h.round() as u32)
        .unwrap_or(11_059_200);
    let send = |text: &str, share: f32| {
        let _ = on_event.send(CompileEvent {
            text: text.into(),
            share: share.clamp(0.0, 1.0),
        });
    };
    let root = root(app)?;
    let dir = if lang == Lang51::C {
        let mut unpack = |s: f32| send("Getting the compiler ready", s * 0.5);
        prepare(app, Kit::Mcs51, cancel, &mut unpack)?
    } else {
        root.clone()
    };
    send(
        if lang == Lang51::C {
            "Compiling your code"
        } else {
            "Assembling your code"
        },
        0.6,
    );
    let work = root.join("cache").join("mcs51");
    let o = Options51 {
        bundle: &dir,
        work: &work,
        chip,
        lang,
        code: &r.code,
        cancel,
    };
    let empty = |ok: bool, msgs: Vec<CodeMessage>, summary: String| CompileResult {
        ok,
        program: None,
        flash: 0,
        flash_max: chip.flash,
        ram: 0,
        ram_max: chip.ram,
        hz,
        messages: msgs,
        summary,
    };
    match mcs51::build(&o) {
        Ok(b) => {
            send("Done", 1.0);
            let pct = |a: u32, m: u32| (a as u64 * 100 / m.max(1) as u64) as u32;
            let ram = if lang == Lang51::C {
                format!(
                    ", RAM {} of {} bytes ({} %)",
                    b.ram,
                    chip.ram,
                    pct(b.ram, chip.ram)
                )
            } else {
                String::new()
            };
            Ok(CompileResult {
                ok: true,
                program: Some(b.hex),
                flash: b.flash,
                flash_max: chip.flash,
                ram: b.ram,
                ram_max: chip.ram,
                hz,
                messages: messages(b.warnings),
                summary: format!(
                    "Built for the {}: flash {} of {} bytes ({} %){ram}.",
                    chip.name,
                    b.flash,
                    chip.flash,
                    pct(b.flash, chip.flash)
                ),
            })
        }
        Err(BuildError::Code(d)) => {
            let summary = BuildError::Code(d.clone()).to_string();
            Ok(empty(false, messages(d), summary))
        }
        Err(BuildError::Cancelled) => Err(AppError::Build("Stopped.".into())),
        Err(BuildError::Tool(t)) => Err(AppError::Build(t)),
    }
}

fn compile_blocking(
    app: &AppHandle,
    r: CompileRequest,
    cancel: &AtomicBool,
    on_event: &Channel<CompileEvent>,
) -> AppResult<CompileResult> {
    let part = r
        .project
        .parts
        .iter()
        .find(|p| p.id == r.board)
        .ok_or_else(|| AppError::Build("That board is no longer in the circuit.".into()))?;
    let kind = dev_chip(&part.kind, part.props.get("chip").map(String::as_str))
        .unwrap_or(&part.kind)
        .to_string();
    if let Some(lang) = match r.lang.as_str() {
        "c51" => Some(Lang51::C),
        "asm51" => Some(Lang51::Asm),
        _ => None,
    } {
        return compile_51(app, r, &kind, lang, cancel, on_event);
    }
    let lang = match r.lang.as_str() {
        "cpp" => Lang::Arduino,
        "avrc" => Lang::AvrC,
        _ => {
            return Err(AppError::Build(
                "This language cannot be built in this version yet.".into(),
            ))
        }
    };
    let target = Target::for_kind(&kind).ok_or_else(|| {
        AppError::Build("The code of this board cannot be built in this version yet.".into())
    })?;
    let hz = target
        .fixed_hz
        .or_else(|| Machine::clock_hz(&r.project, &r.board).map(|h| h.round() as u32))
        .unwrap_or(16_000_000);
    let send = |text: String, share: f32| {
        let _ = on_event.send(CompileEvent {
            text,
            share: share.clamp(0.0, 1.0),
        });
    };
    // Unpack the compiler if the start-up preparation could not.
    let mut unpack = |s: f32| send("Getting the compiler ready".into(), s);
    let dir = prepare(app, target.family.into(), cancel, &mut unpack)?;
    let cache = root(app)?.join("cache");
    let o = Options {
        bundle: &dir,
        cache: &cache,
        target: &target,
        lang,
        code: &r.code,
        hz,
        cancel,
    };
    let progress = |stage: Stage, share: f32| {
        let (text, from, to) = match stage {
            Stage::Core => ("Building the core", 0.0, 0.5),
            Stage::Libraries => ("Building the libraries", 0.5, 0.8),
            Stage::Program => ("Compiling your code", 0.8, 0.95),
            Stage::Linking => ("Linking", 0.95, 1.0),
        };
        let _ = on_event.send(CompileEvent {
            text: text.into(),
            share: from + (to - from) * share,
        });
    };
    let mhz = hz as f64 / 1e6;
    match avr::build(&o, &progress) {
        Ok(b) => {
            let pct = |a: u32, m: u32| {
                if m == 0 {
                    0
                } else {
                    (a as u64 * 100 / m as u64) as u32
                }
            };
            let summary = format!(
                "Built for the {} at {mhz} MHz: flash {} of {} bytes ({} %), RAM {} of {} bytes ({} %).",
                target.name,
                b.flash,
                target.flash,
                pct(b.flash, target.flash),
                b.ram,
                target.ram,
                pct(b.ram, target.ram)
            );
            // ESP programs are kept as base64 of the flash image.
            let program = match &b.image {
                Some(img) => vra_core::esp32::to_base64(img),
                None => b.hex,
            };
            Ok(CompileResult {
                ok: true,
                program: Some(program),
                flash: b.flash,
                flash_max: target.flash,
                ram: b.ram,
                ram_max: target.ram,
                hz,
                messages: radio_note(target.family, &r.code, messages(b.warnings)),
                summary,
            })
        }
        Err(BuildError::Code(d)) => {
            let summary = BuildError::Code(d.clone()).to_string();
            Ok(CompileResult {
                ok: false,
                program: None,
                flash: 0,
                flash_max: target.flash,
                ram: 0,
                ram_max: target.ram,
                hz,
                messages: messages(d),
                summary,
            })
        }
        Err(BuildError::Cancelled) => Err(AppError::Build("Stopped.".into())),
        Err(BuildError::Tool(t)) => Err(AppError::Build(t)),
    }
}

/// Removes a compiler unpacked by an older version of the app, and what was
/// built with it.
#[cfg(not(feature = "store"))]
fn remove_old(root: &std::path::Path, p: &Pack, keep: &str) {
    let clear = |dir: &std::path::Path, f: &dyn Fn(&str) -> bool| {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                if f(&e.file_name().to_string_lossy()) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
    };
    clear(root, &|n| n.starts_with(p.prefix) && n != keep);
    clear(&root.join("cache"), &|n| n.starts_with(p.cache));
}

/// The clock a board's chip runs at as wired, in Hz (None: no clock).
#[tauri::command]
pub fn board_clock(project: Project, board: String) -> Option<f64> {
    let part = project.parts.iter().find(|p| p.id == board)?;
    let kind =
        dev_chip(&part.kind, part.props.get("chip").map(String::as_str)).unwrap_or(&part.kind);
    match Target::for_kind(kind)?.fixed_hz {
        Some(hz) => Some(hz as f64),
        None => Machine::clock_hz(&project, &board),
    }
}
