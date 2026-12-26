//! Builds Arduino C++ and AVR C programs: with avr-gcc for the AVR boards and
//! chips, and with Espressif's Xtensa compilers and Arduino cores for the ESP32
//! and ESP8266.

use crate::diag::{self, Diagnostic, Severity};
use crate::espimage;
use crate::sketch;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// The language of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// Arduino C++ (setup() and loop()), with the board's Arduino core.
    Arduino,
    /// Plain C with avr-libc (main()), no Arduino core.
    AvrC,
}

/// What is being done, for the progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Building the Arduino core (once for each chip and clock).
    Core,
    /// Building the libraries the program uses (once each).
    Libraries,
    /// Building the program.
    Program,
    /// Linking and making the program file.
    Linking,
}

/// The kind of chip, which decides the compiler and the program file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Avr,
    Esp32,
    Esp8266,
}

/// The chip and core a board is built for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub family: Family,
    /// The name in library.properties "architectures".
    arch: &'static str,
    pub name: &'static str,
    pub mcu: &'static str,
    board: &'static str,
    core: &'static str,
    variant: &'static str,
    platform_libs: &'static str,
    cpp_std: &'static str,
    mcudude: bool,
    /// Flash and RAM the program may use, in bytes.
    pub flash: u32,
    pub ram: u32,
    /// The clock of an Arduino board, which cannot be changed.
    pub fixed_hz: Option<u32>,
}

const ARDUINO_CORE: &str = "arduino/cores/arduino";
const MCUDUDE_CORE: &str = "mcudude/cores/MCUdude_corefiles";

impl Target {
    /// The target for a board kind (or the chip on a development board).
    pub fn for_kind(kind: &str) -> Option<Target> {
        let arduino = |name, mcu, board, variant, flash, ram| Target {
            family: Family::Avr,
            arch: "avr",
            name,
            mcu,
            board,
            core: ARDUINO_CORE,
            variant,
            platform_libs: "arduino/libraries",
            cpp_std: "gnu++11",
            mcudude: false,
            flash,
            ram,
            fixed_hz: Some(16_000_000),
        };
        let mcudude = |name, mcu, board, dir, variant, flash, ram| Target {
            family: Family::Avr,
            arch: "avr",
            name,
            mcu,
            board,
            core: MCUDUDE_CORE,
            variant,
            platform_libs: dir,
            cpp_std: "gnu++17",
            mcudude: true,
            flash,
            ram,
            fixed_hz: None,
        };
        Some(match kind {
            "arduino-uno" | "arduino-uno-smd" => arduino(
                "Arduino Uno",
                "atmega328p",
                "AVR_UNO",
                "arduino/variants/standard",
                32_256,
                2048,
            ),
            "arduino-nano" => arduino(
                "Arduino Nano",
                "atmega328p",
                "AVR_NANO",
                "arduino/variants/eightanaloginputs",
                30_720,
                2048,
            ),
            "arduino-mega" => arduino(
                "Arduino Mega 2560",
                "atmega2560",
                "AVR_MEGA2560",
                "arduino/variants/mega",
                253_952,
                8192,
            ),
            "atmega8" => mcudude(
                "ATmega8",
                "atmega8",
                "AVR_ATmega8",
                "minicore/libraries",
                "minicore/variants/standard",
                8192,
                1024,
            ),
            "atmega16" => mcudude(
                "ATmega16",
                "atmega16",
                "AVR_ATmega16",
                "mightycore/libraries",
                "mightycore/variants/standard",
                16_384,
                1024,
            ),
            "atmega32" => mcudude(
                "ATmega32",
                "atmega32",
                "AVR_ATmega32",
                "mightycore/libraries",
                "mightycore/variants/standard",
                32_768,
                2048,
            ),
            "atmega128" => mcudude(
                "ATmega128",
                "atmega128",
                "AVR_ATmega128",
                "megacore/libraries",
                "megacore/variants/64-pin-avr",
                131_072,
                4096,
            ),
            "esp32-devkit" => Target {
                family: Family::Esp32,
                arch: "esp32",
                name: "ESP32 DevKit",
                mcu: "esp32",
                board: "ESP32_DEV",
                core: "core/cores/esp32",
                variant: "core/variants/esp32",
                platform_libs: "core/libraries",
                cpp_std: "",
                mcudude: false,
                // The "Default 4MB with spiffs" partition scheme of the Arduino IDE.
                flash: 1_310_720,
                ram: 327_680,
                fixed_hz: Some(240_000_000),
            },
            "esp8266-nodemcu" => Target {
                family: Family::Esp8266,
                arch: "esp8266",
                name: "ESP8266 NodeMCU",
                mcu: "esp8266",
                board: "ESP8266_NODEMCU_ESP12E",
                core: "core/cores/esp8266",
                variant: "core/variants/nodemcu",
                platform_libs: "core/libraries",
                cpp_std: "gnu++17",
                mcudude: false,
                // "4MB (FS:2MB OTA:~1019KB)" of the Arduino IDE.
                flash: 1_044_464,
                ram: 81_920,
                fixed_hz: Some(80_000_000),
            },
            _ => return None,
        })
    }

    /// The name of the compiler bundle this target is built with.
    pub fn bundle_name(&self) -> &'static str {
        match self.family {
            Family::Avr => "avr",
            Family::Esp32 => "esp32",
            Family::Esp8266 => "esp8266",
        }
    }
}

/// What to build.
pub struct Options<'a> {
    /// The unpacked compiler bundle.
    pub bundle: &'a Path,
    /// A folder for built cores and libraries, kept between builds.
    pub cache: &'a Path,
    pub target: &'a Target,
    pub lang: Lang,
    pub code: &'a str,
    /// The chip's clock in Hz (F_CPU).
    pub hz: u32,
    pub cancel: &'a AtomicBool,
}

/// A built program.
#[derive(Debug, Clone)]
pub struct Build {
    /// The program in Intel HEX (AVR; empty for the ESP chips).
    pub hex: String,
    /// The program image (ESP32 and ESP8266).
    pub image: Option<Vec<u8>>,
    /// Flash and RAM used, in bytes.
    pub flash: u32,
    pub ram: u32,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug)]
pub enum BuildError {
    /// Mistakes in the program.
    Code(Vec<Diagnostic>),
    /// The compiler could not be run, or failed on its own files.
    Tool(String),
    /// Stopped by the user.
    Cancelled,
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::Code(d) => {
                let first = d
                    .iter()
                    .find(|d| d.severity == Severity::Error)
                    .or(d.first());
                match first {
                    Some(d) if d.line > 0 => write!(f, "Line {}: {}", d.line, d.message),
                    Some(d) => write!(f, "{}", d.message),
                    None => write!(f, "The program has mistakes."),
                }
            }
            BuildError::Tool(s) => write!(f, "{s}"),
            BuildError::Cancelled => write!(f, "Stopped."),
        }
    }
}

/// The file name the program has in messages.
pub fn file_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Arduino => "sketch.ino",
        Lang::AvrC => "main.c",
    }
}

/// Builds the program. `progress` gets the stage and the share of it done (0 to 1).
pub fn build(o: &Options, progress: &(dyn Fn(Stage, f32) + Sync)) -> Result<Build, BuildError> {
    let tools = Tools::new(o.bundle, o.target.family);
    if o.lang == Lang::AvrC && o.target.family != Family::Avr {
        return Err(BuildError::Tool(
            "Plain C is only for the AVR chips.".into(),
        ));
    }
    if !tools.gcc.is_file() {
        return Err(BuildError::Tool(format!(
            "The compiler is missing: {}",
            tools.gcc.display()
        )));
    }
    let key = cache_key(o);
    let dir = o.cache.join(&key);
    let work = dir.join(match o.lang {
        Lang::Arduino => "sketch",
        Lang::AvrC => "c",
    });
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(io_err)?;
    let elf = work.join("program.elf");
    let file = file_name(o.lang);
    let mut warnings = Vec::new();
    match o.lang {
        Lang::AvrC => {
            progress(Stage::Program, 0.0);
            let src = work.join(file);
            fs::write(&src, o.code).map_err(io_err)?;
            let mut args = common(o);
            warn_beginners(&mut args);
            args.extend(
                [
                    "-g",
                    "-Os",
                    "-std=gnu11",
                    "-ffunction-sections",
                    "-fdata-sections",
                    "-Wl,--gc-sections",
                ]
                .map(OsString::from),
            );
            args.push(src.into());
            args.push("-o".into());
            args.push(elf.clone().into());
            args.push("-lm".into());
            let (ok, out) = run(&tools.gcc, &args, &work, o.cancel)?;
            let d = diag::parse(&out, file, o.code, &[]);
            if !ok {
                return Err(code_error(d, &out));
            }
            warnings = d;
            diag::add_layout_mistakes(&mut warnings, o.code);
            progress(Stage::Program, 1.0);
        }
        Lang::Arduino => {
            let pre = o.bundle.join("prebuilt").join(&key);
            let core = build_core(o, &tools, &dir, &pre, progress)?;
            let libs = find_libraries(o, sketch::includes(o.code));
            let lib_objs = build_libraries(o, &tools, &dir, &pre, &libs, progress)?;
            progress(Stage::Program, 0.0);
            let src = work.join("sketch.ino.cpp");
            fs::write(&src, sketch::to_cpp(o.code, file)).map_err(io_err)?;
            let obj = work.join("sketch.ino.cpp.o");
            let mut args = cpp_flags(o, true);
            warn_beginners(&mut args);
            args.extend(includes(o, &libs));
            args.push(src.into());
            args.push("-o".into());
            args.push(obj.clone().into());
            let (ok, out) = run(&tools.gxx, &args, &work, o.cancel)?;
            let names = library_names(o);
            let d = diag::parse(&out, file, o.code, &names);
            if !ok {
                return Err(code_error(d, &out));
            }
            warnings.extend(d);
            diag::add_layout_mistakes(&mut warnings, o.code);
            progress(Stage::Linking, 0.0);
            let args = link_args(o, &elf, obj, lib_objs, core);
            let linker = match o.target.family {
                Family::Avr => &tools.gcc,
                _ => &tools.gxx,
            };
            let (ok, out) = run(linker, &args, &work, o.cancel)?;
            if !ok && std::env::var_os("VSA_BUILD_DEBUG").is_some() {
                eprintln!("link failed: {args:?}\n{out}");
            }
            if !ok {
                return Err(code_error(diag::parse(&out, file, o.code, &names), &out));
            }
        }
    }
    progress(Stage::Linking, 0.5);
    if o.target.family != Family::Avr {
        return esp_finish(o, &elf, warnings, progress);
    }
    let hex_path = work.join("program.hex");
    let args: Vec<OsString> = vec![
        "-O".into(),
        "ihex".into(),
        "-R".into(),
        ".eeprom".into(),
        elf.clone().into(),
        hex_path.clone().into(),
    ];
    let (ok, out) = run(&tools.objcopy, &args, &work, o.cancel)?;
    if !ok {
        return Err(BuildError::Tool(out));
    }
    let hex = fs::read_to_string(&hex_path).map_err(io_err)?;
    let (flash, ram) = sizes(&elf).unwrap_or((hex_bytes(&hex), 0));
    progress(Stage::Linking, 1.0);
    let t = o.target;
    if flash > t.flash {
        return Err(BuildError::Code(vec![Diagnostic::error(format!(
                "The program is too big: it needs {flash} bytes of flash memory and the {} has {} bytes.",
                t.name, t.flash
            ))]));
    }
    if ram > t.ram {
        return Err(BuildError::Code(vec![Diagnostic::error(format!(
            "The program's variables need {ram} bytes of RAM and the {} has {} bytes.",
            t.name, t.ram
        ))]));
    }
    Ok(Build {
        hex,
        image: None,
        flash,
        ram,
        warnings,
    })
}

/// The linker's arguments for an Arduino program.
fn link_args(
    o: &Options,
    elf: &Path,
    obj: PathBuf,
    lib_objs: Vec<PathBuf>,
    core: PathBuf,
) -> Vec<OsString> {
    let mut args = common(o);
    match o.target.family {
        Family::Avr => {
            args.extend(
                [
                    "-Os",
                    "-g",
                    "-flto",
                    "-fuse-linker-plugin",
                    "-Wl,--gc-sections",
                ]
                .map(OsString::from),
            );
            if o.target.mcudude {
                args.push("-Wl,--section-start=.FAR_MEM1=0x10000".into());
            }
            args.push("-o".into());
            args.push(elf.into());
            args.push(obj.into());
            args.extend(lib_objs.into_iter().map(OsString::from));
            args.push(core.into());
            args.push("-lm".into());
        }
        Family::Esp32 => {
            let sdk = o.bundle.join("sdk");
            let l = |d: &str| {
                let mut s = OsString::from("-L");
                s.push(sdk.join(d));
                s
            };
            let at = |f: &str| {
                let mut s = OsString::from("@");
                s.push(sdk.join("flags").join(f));
                s
            };
            args.extend([l("lib"), l("ld"), l("dio_qspi")]);
            args.extend(
                [
                    "-Wl,--wrap=esp_panic_handler",
                    "-Wl,--wrap=esp_bt_mem_release",
                    "-Wl,--wrap=esp_bt_controller_mem_release",
                ]
                .map(OsString::from),
            );
            args.push(at("ld_flags"));
            args.push(at("ld_scripts"));
            args.push("-Wl,--start-group".into());
            args.push(obj.into());
            args.extend(lib_objs.into_iter().map(OsString::from));
            args.push(core.into());
            args.push(at("ld_libs"));
            args.push("-Wl,--end-group".into());
            args.push("-Wl,-EL".into());
            args.push("-o".into());
            args.push(elf.into());
        }
        Family::Esp8266 => {
            let core_dir = o.bundle.join("core");
            let sdk = core_dir.join("tools").join("sdk");
            let mut l = |p: PathBuf| {
                let mut s = OsString::from("-L");
                s.push(p);
                args.push(s);
            };
            l(sdk.join("lib"));
            l(sdk.join("lib").join(ESP8266_SDK));
            l(core_dir.join("ld"));
            l(sdk.join("libc").join("xtensa-lx106-elf").join("lib"));
            args.extend(
                [
                    "-fno-exceptions",
                    "-g",
                    "-Os",
                    "-nostdlib",
                    "-Wl,--no-check-sections",
                    "-u",
                    "app_entry",
                    "-u",
                    "_printf_float",
                    "-u",
                    "_scanf_float",
                    "-Wl,-static",
                    "-Tlocal.eagle.flash.ld",
                    "-Wl,--gc-sections",
                    "-Wl,-wrap,system_restart_local",
                    "-Wl,-wrap,spi_flash_read",
                    "-o",
                ]
                .map(OsString::from),
            );
            args.push(elf.into());
            args.push("-Wl,--start-group".into());
            args.push(obj.into());
            args.extend(lib_objs.into_iter().map(OsString::from));
            args.push(core.into());
            args.extend(
                [
                    "-lhal",
                    "-lphy",
                    "-lpp",
                    "-lnet80211",
                    "-llwip2-536-feat",
                    "-lwpa",
                    "-lcrypto",
                    "-lmain",
                    "-lwps",
                    "-lbearssl",
                    "-lespnow",
                    "-lsmartconfig",
                    "-lairkiss",
                    "-lwpa2",
                    "-lstdc++",
                    "-lm",
                    "-lc",
                    "-lgcc",
                    "-Wl,--end-group",
                ]
                .map(OsString::from),
            );
        }
    }
    args
}

/// The NONOS SDK the ESP8266 core uses by default.
const ESP8266_SDK: &str = "NONOSDK22x_190703";

/// Makes the ESP program image from the linked ELF file.
fn esp_finish(
    o: &Options,
    elf: &Path,
    warnings: Vec<Diagnostic>,
    progress: &(dyn Fn(Stage, f32) + Sync),
) -> Result<Build, BuildError> {
    let bytes = fs::read(elf).map_err(io_err)?;
    let (image, ram) = match o.target.family {
        Family::Esp32 => (
            espimage::esp32_image(&bytes, &espimage::ESP32_DEV),
            espimage::esp32_ram(&bytes),
        ),
        _ => {
            let eboot = fs::read(
                o.bundle
                    .join("core")
                    .join("bootloaders")
                    .join("eboot")
                    .join("eboot.elf"),
            )
            .map_err(io_err)?;
            (
                espimage::esp8266_image(&eboot, &bytes, &espimage::ESP8266_NODEMCU),
                espimage::esp8266_ram(&bytes),
            )
        }
    };
    let image = image.map_err(BuildError::Tool)?;
    progress(Stage::Linking, 1.0);
    let flash = image.len() as u32;
    let t = o.target;
    if flash > t.flash {
        return Err(BuildError::Code(vec![Diagnostic::error(format!(
                "The program is too big: it needs {flash} bytes of flash memory and the {} has {} bytes for programs.",
                t.name, t.flash
            ))]));
    }
    Ok(Build {
        hex: String::new(),
        image: Some(image),
        flash,
        ram,
        warnings,
    })
}

struct Tools {
    gcc: PathBuf,
    gxx: PathBuf,
    ar: PathBuf,
    objcopy: PathBuf,
}

impl Tools {
    fn new(bundle: &Path, family: Family) -> Tools {
        let bin = bundle.join("tools").join("bin");
        let pre = match family {
            Family::Avr => "avr-",
            Family::Esp32 => "xtensa-esp32-elf-",
            Family::Esp8266 => "xtensa-lx106-elf-",
        };
        let exe = |n: &str| bin.join(format!("{pre}{n}{}", std::env::consts::EXE_SUFFIX));
        Tools {
            gcc: exe("gcc"),
            gxx: exe("g++"),
            ar: exe("gcc-ar"),
            objcopy: exe("objcopy"),
        }
    }
}

pub(crate) fn io_err(e: std::io::Error) -> BuildError {
    BuildError::Tool(format!("Could not write the build files: {e}"))
}

fn code_error(d: Vec<Diagnostic>, out: &str) -> BuildError {
    if d.iter().any(|d| d.severity == Severity::Error) {
        BuildError::Code(d)
    } else {
        let text = out
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(8)
            .collect::<Vec<_>>()
            .join("\n");
        BuildError::Code(vec![Diagnostic::error(if text.is_empty() {
            "The program could not be built.".into()
        } else {
            text
        })])
    }
}

/// FNV-1a, for folder names.
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn cache_key(o: &Options) -> String {
    let version = fs::read_to_string(o.bundle.join("VERSION")).unwrap_or_default();
    let t = o.target;
    format!(
        "{}-{}",
        t.mcu,
        &fnv(&format!(
            "v4|{}|{}|{}|{}|{}",
            version.trim(),
            t.board,
            t.variant,
            t.core,
            o.hz
        ))[..10]
    )
}

fn common(o: &Options) -> Vec<OsString> {
    match o.target.family {
        Family::Avr => vec![
            format!("-mmcu={}", o.target.mcu).into(),
            format!("-DF_CPU={}L", o.hz).into(),
            "-fdiagnostics-plain-output".into(),
            "-w".into(),
        ],
        Family::Esp32 => vec!["-fdiagnostics-plain-output".into(), "-w".into()],
        // GCC 10 has no -fdiagnostics-plain-output.
        Family::Esp8266 => vec![
            "-fno-diagnostics-show-caret".into(),
            "-fdiagnostics-color=never".into(),
            "-w".into(),
        ],
    }
}

fn defines(o: &Options) -> Vec<OsString> {
    match o.target.family {
        Family::Avr => vec![
            "-DARDUINO=10819".into(),
            format!("-DARDUINO_{}", o.target.board).into(),
            "-DARDUINO_ARCH_AVR".into(),
        ],
        Family::Esp32 => {
            let sdk = o.bundle.join("sdk");
            let mut v: Vec<OsString> = [
                "-DF_CPU=240000000L",
                "-DARDUINO=10819",
                "-DARDUINO_ESP32_DEV",
                "-DARDUINO_ARCH_ESP32",
                "-DARDUINO_BOARD=\"ESP32_DEV\"",
                "-DARDUINO_VARIANT=\"esp32\"",
                "-DARDUINO_PARTITION_default",
                "-DARDUINO_HOST_OS=\"windows\"",
                "-DARDUINO_FQBN=\"esp32:esp32:esp32\"",
                "-DESP32=ESP32",
                "-DCORE_DEBUG_LEVEL=0",
                "-DARDUINO_USB_CDC_ON_BOOT=0",
            ]
            .map(OsString::from)
            .to_vec();
            let mut at = OsString::from("@");
            at.push(sdk.join("flags").join("defines"));
            v.push(at);
            v.push("-iprefix".into());
            let mut prefix = sdk.join("include").into_os_string();
            prefix.push(std::path::MAIN_SEPARATOR_STR);
            v.push(prefix);
            let mut at = OsString::from("@");
            at.push(sdk.join("flags").join("includes"));
            v.push(at);
            v.push(inc(&sdk.join("dio_qspi").join("include")));
            v
        }
        Family::Esp8266 => {
            let sdk = o.bundle.join("core").join("tools").join("sdk");
            let mut v: Vec<OsString> = [
                "-D__ets__",
                "-DICACHE_FLASH",
                "-U__STRICT_ANSI__",
                "-D_GNU_SOURCE",
                "-DESP8266",
                "-DNONOSDK22x_190703=1",
                "-DF_CPU=80000000L",
                "-DLWIP_OPEN_SRC",
                "-DTCP_MSS=536",
                "-DLWIP_FEATURES=1",
                "-DLWIP_IPV6=0",
                "-DARDUINO=10819",
                "-DARDUINO_ESP8266_NODEMCU_ESP12E",
                "-DARDUINO_ARCH_ESP8266",
                "-DARDUINO_BOARD=\"ESP8266_NODEMCU_ESP12E\"",
                "-DARDUINO_BOARD_ID=\"nodemcuv2\"",
                "-DLED_BUILTIN=2",
                "-DFLASHMODE_DIO",
                "-DMMU_IRAM_SIZE=0x8000",
                "-DMMU_ICACHE_SIZE=0x8000",
            ]
            .map(OsString::from)
            .to_vec();
            v.push(inc(&sdk.join("include")));
            v.push(inc(&sdk.join("lwip2").join("include")));
            v.push(inc(&sdk
                .join("libc")
                .join("xtensa-lx106-elf")
                .join("include")));
            v
        }
    }
}

/// Flags for the Arduino core and libraries. They are built without LTO, as plain
/// object files that do not depend on the computer that built them, so ready-built
/// copies can come with the app.
fn c_flags(o: &Options) -> Vec<OsString> {
    let mut a = common(o);
    match o.target.family {
        Family::Avr => {}
        Family::Esp32 => {
            a.push("-c".into());
            a.push(sdk_flags(o, "c_flags"));
            a.extend(["-Os", "-Werror=return-type"].map(OsString::from));
            a.extend(defines(o));
            return a;
        }
        Family::Esp8266 => {
            a.extend(
                [
                    "-c",
                    "-std=gnu17",
                    "-Os",
                    "-g",
                    "-free",
                    "-fipa-pta",
                    "-Werror=return-type",
                    "-Wpointer-arith",
                    "-Wno-implicit-function-declaration",
                    "-Wl,-EL",
                    "-fno-inline-functions",
                    "-nostdlib",
                    "-mlongcalls",
                    "-mtext-section-literals",
                    "-falign-functions=4",
                    "-ffunction-sections",
                    "-fdata-sections",
                    "-fno-exceptions",
                ]
                .map(OsString::from),
            );
            a.extend(defines(o));
            return a;
        }
    }
    a.extend(defines(o));
    a.extend(
        [
            "-c",
            "-Os",
            "-std=gnu11",
            "-ffunction-sections",
            "-fdata-sections",
        ]
        .map(OsString::from),
    );
    a
}

/// Turns on the warnings that help beginners, for the student's own code.
fn warn_beginners(args: &mut Vec<OsString>) {
    args.retain(|a| a != "-w");
    args.extend(
        [
            // The ESP32 libraries ask for many more.
            "-Wno-all",
            "-Wno-extra",
            "-Wno-deprecated-declarations",
            "-Wparentheses",
            "-Wempty-body",
            "-Wunused-value",
            "-Wuninitialized",
            "-Wsequence-point",
        ]
        .map(OsString::from),
    );
}

/// C++ flags; `lto` for the program itself (the core and libraries are built without).
fn cpp_flags(o: &Options, lto: bool) -> Vec<OsString> {
    let mut a = common(o);
    match o.target.family {
        Family::Avr => {}
        Family::Esp32 => {
            a.push("-c".into());
            a.push(sdk_flags(o, "cpp_flags"));
            a.extend(["-Os", "-Werror=return-type"].map(OsString::from));
            a.extend(defines(o));
            return a;
        }
        Family::Esp8266 => {
            a.extend(
                [
                    "-c",
                    "-Os",
                    "-g",
                    "-free",
                    "-fipa-pta",
                    "-Werror=return-type",
                    "-mlongcalls",
                    "-mtext-section-literals",
                    "-fno-rtti",
                    "-falign-functions=4",
                    "-std=gnu++17",
                    "-ffunction-sections",
                    "-fdata-sections",
                    "-fno-exceptions",
                ]
                .map(OsString::from),
            );
            a.extend(defines(o));
            return a;
        }
    }
    a.extend(defines(o));
    a.push("-c".into());
    a.push("-Os".into());
    if lto {
        a.push("-g".into());
        a.push("-flto".into());
    }
    a.push(format!("-std={}", o.target.cpp_std).into());
    a.extend(
        [
            "-fpermissive",
            "-fno-exceptions",
            "-ffunction-sections",
            "-fdata-sections",
            "-fno-threadsafe-statics",
            "-Wno-error=narrowing",
        ]
        .map(OsString::from),
    );
    a
}

fn s_flags(o: &Options) -> Vec<OsString> {
    let mut a = common(o);
    match o.target.family {
        Family::Avr => {}
        Family::Esp32 => {
            a.extend(["-c", "-x", "assembler-with-cpp"].map(OsString::from));
            a.push(sdk_flags(o, "S_flags"));
            a.push("-Os".into());
            a.extend(defines(o));
            return a;
        }
        Family::Esp8266 => {
            a.extend(["-c", "-g", "-x", "assembler-with-cpp", "-mlongcalls"].map(OsString::from));
            a.push(inc(&o.bundle.join("tools").join("include")));
            a.extend(defines(o));
            return a;
        }
    }
    a.extend(defines(o));
    a.extend(["-c", "-x", "assembler-with-cpp"].map(OsString::from));
    a
}

/// `@<sdk>/flags/<name>`: a file of compiler flags from the ESP32 Arduino libraries.
fn sdk_flags(o: &Options, name: &str) -> OsString {
    let mut s = OsString::from("@");
    s.push(o.bundle.join("sdk").join("flags").join(name));
    s
}

fn core_includes(o: &Options) -> Vec<OsString> {
    vec![
        inc(&o.bundle.join(o.target.core)),
        inc(&o.bundle.join(o.target.variant)),
    ]
}

fn inc(p: &Path) -> OsString {
    let mut s = OsString::from("-I");
    s.push(p);
    s
}

fn includes(o: &Options, libs: &[Library]) -> Vec<OsString> {
    let mut v = core_includes(o);
    for l in libs {
        v.push(inc(&l.include));
        if l.utility.is_dir() {
            v.push(inc(&l.utility));
        }
    }
    v
}

/// Runs a tool; returns whether it succeeded and what it printed.
pub(crate) fn run(
    exe: &Path,
    args: &[OsString],
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<(bool, String), BuildError> {
    run_env(exe, args, dir, &[], cancel)
}

/// Runs a tool with extra environment variables; see `run`.
pub(crate) fn run_env(
    exe: &Path,
    args: &[OsString],
    dir: &Path,
    env: &[(&str, OsString)],
    cancel: &AtomicBool,
) -> Result<(bool, String), BuildError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(BuildError::Cancelled);
    }
    let mut cmd = Command::new(exe);
    cmd.args(args).current_dir(dir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| BuildError::Tool(format!("Could not start {}: {e}", exe.display())))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(BuildError::Cancelled);
    }
    let mut text = String::from_utf8_lossy(&out.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stdout));
    Ok((out.status.success(), text))
}

/// Source files under `dir` (recursively if `deep`).
fn sources(dir: &Path, deep: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if deep && !matches!(name, "examples" | "extras" | "test" | "tests") {
                sources(&p, true, out);
            }
        } else if matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("c" | "cpp" | "S")
        ) {
            out.push(p);
        }
    }
}

/// Compiles `files` into `out_dir` in parallel; returns the object files.
fn compile_all(
    o: &Options,
    tools: &Tools,
    files: &[PathBuf],
    incs: &[OsString],
    out_dir: &Path,
    base: &Path,
    on_done: &(dyn Fn(usize) + Sync),
) -> Result<Vec<PathBuf>, BuildError> {
    fs::create_dir_all(out_dir).map_err(io_err)?;
    let jobs: Vec<(PathBuf, PathBuf)> = files
        .iter()
        .map(|f| {
            let rel = f
                .strip_prefix(base)
                .unwrap_or(f)
                .to_string_lossy()
                .replace(['/', '\\'], "_");
            (f.clone(), out_dir.join(format!("{rel}.o")))
        })
        .collect();
    let next = Mutex::new(0usize);
    let failed: Mutex<Option<BuildError>> = Mutex::new(None);
    let done = Mutex::new(0usize);
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = {
                    let mut n = next.lock().unwrap_or_else(|e| e.into_inner());
                    let i = *n;
                    *n += 1;
                    i
                };
                let Some((src, obj)) = jobs.get(i) else { break };
                if failed.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                    break;
                }
                let (exe, mut args) = match src.extension().and_then(|e| e.to_str()) {
                    Some("c") => (&tools.gcc, c_flags(o)),
                    Some("S") => (&tools.gcc, s_flags(o)),
                    _ => (&tools.gxx, cpp_flags(o, false)),
                };
                args.extend(incs.iter().cloned());
                args.push(src.into());
                args.push("-o".into());
                args.push(obj.into());
                let r = run(exe, &args, out_dir, o.cancel);
                match r {
                    Ok((true, _)) => {
                        let mut d = done.lock().unwrap_or_else(|e| e.into_inner());
                        *d += 1;
                        on_done(*d);
                    }
                    Ok((false, out)) => {
                        let name = src.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                        let msg = out
                            .lines()
                            .filter(|l| l.contains("error"))
                            .take(6)
                            .collect::<Vec<_>>()
                            .join("\n");
                        *failed.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(BuildError::Code(vec![Diagnostic::error(format!(
                                "{name} could not be built:\n{msg}"
                            ))]));
                        break;
                    }
                    Err(e) => {
                        *failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                        break;
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    Ok(jobs.into_iter().map(|(_, o)| o).collect())
}

/// Builds the Arduino core into core.a (kept in the cache). A ready-built core that
/// comes with the app (`pre`) is used when there is one.
fn build_core(
    o: &Options,
    tools: &Tools,
    dir: &Path,
    pre: &Path,
    progress: &(dyn Fn(Stage, f32) + Sync),
) -> Result<PathBuf, BuildError> {
    let ready = pre.join("core").join("core.a");
    if ready.is_file() {
        return Ok(ready);
    }
    let archive = dir.join("core").join("core.a");
    if archive.is_file() {
        return Ok(archive);
    }
    progress(Stage::Core, 0.0);
    let core = o.bundle.join(o.target.core);
    let mut files = Vec::new();
    sources(&core, true, &mut files);
    let objs_dir = dir.join("core").join("obj");
    let _ = fs::remove_dir_all(&objs_dir);
    let n = files.len().max(1);
    let mut incs = core_includes(o);
    if o.target.family == Family::Esp32 {
        incs.push("-DARDUINO_CORE_BUILD".into());
    }
    let objs = compile_all(o, tools, &files, &incs, &objs_dir, &core, &|d| {
        progress(Stage::Core, d as f32 / n as f32)
    })?;
    let tmp = dir.join("core").join("core.a.tmp");
    let _ = fs::remove_file(&tmp);
    let mut args: Vec<OsString> = vec!["rcs".into(), tmp.clone().into()];
    args.extend(objs.into_iter().map(OsString::from));
    let (ok, out) = run(&tools.ar, &args, dir, o.cancel)?;
    if !ok {
        return Err(BuildError::Tool(out));
    }
    fs::rename(&tmp, &archive).map_err(io_err)?;
    Ok(archive)
}

/// A library the program uses.
#[derive(Debug, Clone)]
struct Library {
    name: String,
    root: PathBuf,
    include: PathBuf,
    utility: PathBuf,
    deep: bool,
}

impl Library {
    fn at(root: &Path) -> Library {
        let src = root.join("src");
        let deep = src.is_dir();
        Library {
            name: root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string(),
            root: root.to_path_buf(),
            include: if deep { src } else { root.to_path_buf() },
            utility: root.join("utility"),
            deep,
        }
    }

    fn sources(&self) -> Vec<PathBuf> {
        let mut v = Vec::new();
        sources(&self.include, self.deep, &mut v);
        if !self.deep {
            sources(&self.utility, true, &mut v);
        }
        v
    }

    fn headers_and_sources(&self) -> Vec<PathBuf> {
        let mut v = Vec::new();
        fn walk(d: &Path, v: &mut Vec<PathBuf>) {
            let Ok(rd) = fs::read_dir(d) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, v);
                } else if matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("c" | "cpp" | "h" | "hpp" | "S")
                ) {
                    v.push(p);
                }
            }
        }
        walk(&self.root, &mut v);
        v
    }
}

fn library_dirs(o: &Options) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for base in [
        o.bundle.join(o.target.platform_libs),
        o.bundle.join("libraries"),
    ] {
        let Ok(rd) = fs::read_dir(&base) else {
            continue;
        };
        let mut d: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && for_arch(p, o.target.arch))
            .collect();
        d.sort();
        v.extend(d);
    }
    v
}

/// Whether a library works on `arch`, from its library.properties.
fn for_arch(dir: &Path, arch: &str) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("library.properties")) else {
        return true;
    };
    for line in text.lines() {
        if let Some(v) = line.trim().strip_prefix("architectures=") {
            return v.split(',').any(|a| {
                let a = a.trim();
                a == "*" || a.eq_ignore_ascii_case(arch)
            });
        }
    }
    true
}

/// Names of the libraries that come with the simulator, for messages.
pub fn library_names_for(bundle: &Path, target: &Target) -> Vec<String> {
    let mut names = BTreeSet::new();
    for base in [bundle.join(target.platform_libs), bundle.join("libraries")] {
        if let Ok(rd) = fs::read_dir(&base) {
            for e in rd.flatten() {
                if e.path().is_dir() && for_arch(&e.path(), target.arch) {
                    names.insert(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
    }
    names.into_iter().collect()
}

fn library_names(o: &Options) -> Vec<String> {
    library_names_for(o.bundle, o.target)
}

/// The libraries needed for `includes`, and the libraries those need.
fn find_libraries(o: &Options, includes: Vec<String>) -> Vec<Library> {
    let dirs = library_dirs(o);
    let core = o.bundle.join(o.target.core);
    let variant = o.bundle.join(o.target.variant);
    let mut found: Vec<Library> = Vec::new();
    let mut todo = includes;
    let mut seen = BTreeSet::new();
    while let Some(h) = todo.pop() {
        if !seen.insert(h.clone()) || core.join(&h).is_file() || variant.join(&h).is_file() {
            continue;
        }
        if found.iter().any(|l| l.include.join(&h).is_file()) {
            continue;
        }
        // Prefer the library named like the header (Servo.h -> Servo).
        let stem = Path::new(&h)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let mut candidates: Vec<Library> = dirs
            .iter()
            .map(|d| Library::at(d))
            .filter(|l| l.include.join(&h).is_file())
            .collect();
        candidates.sort_by_key(|l| l.name != stem);
        let Some(lib) = candidates.into_iter().next() else {
            continue;
        };
        for f in lib.headers_and_sources() {
            if let Ok(text) = fs::read_to_string(&f) {
                todo.extend(sketch::includes(&text));
            }
        }
        found.push(lib);
    }
    found
}

/// Builds each library once (kept in the cache); returns all their object files.
fn build_libraries(
    o: &Options,
    tools: &Tools,
    dir: &Path,
    pre: &Path,
    libs: &[Library],
    progress: &(dyn Fn(Stage, f32) + Sync),
) -> Result<Vec<PathBuf>, BuildError> {
    let mut objs = Vec::new();
    let incs = includes(o, libs);
    let todo: Vec<&Library> = libs
        .iter()
        .filter(|l| {
            !dir.join("lib").join(&l.name).join(".done").is_file()
                && !pre.join("lib").join(&l.name).join(".done").is_file()
        })
        .collect();
    let total: usize = todo.iter().map(|l| l.sources().len()).sum::<usize>().max(1);
    let mut before = 0usize;
    for l in libs {
        let ready = pre.join("lib").join(&l.name);
        let out = if ready.join(".done").is_file() {
            ready
        } else {
            dir.join("lib").join(&l.name)
        };
        let files = l.sources();
        if out.join(".done").is_file() {
            let mut list = Vec::new();
            if let Ok(rd) = fs::read_dir(&out) {
                list = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("o"))
                    .collect();
            }
            list.sort();
            objs.extend(list);
            continue;
        }
        progress(Stage::Libraries, before as f32 / total as f32);
        let _ = fs::remove_dir_all(&out);
        let start = before;
        let o2 = compile_all(o, tools, &files, &incs, &out, &l.include, &|d| {
            progress(Stage::Libraries, (start + d) as f32 / total as f32)
        })?;
        before += files.len();
        fs::write(out.join(".done"), "").map_err(io_err)?;
        objs.extend(o2);
    }
    Ok(objs)
}

/// Flash and RAM used, from the ELF file's section headers.
fn sizes(elf: &Path) -> Option<(u32, u32)> {
    let b = fs::read(elf).ok()?;
    if b.get(..4)? != b"\x7fELF" || b[4] != 1 {
        return None;
    }
    let u16_at =
        |o: usize| -> Option<u32> { Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?]) as u32) };
    let u32_at =
        |o: usize| -> Option<u32> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?)) };
    let shoff = u32_at(0x20)? as usize;
    let shentsize = u16_at(0x2e)? as usize;
    let shnum = u16_at(0x30)? as usize;
    let shstrndx = u16_at(0x32)? as usize;
    let strtab = u32_at(shoff + shstrndx * shentsize + 0x10)? as usize;
    let (mut text, mut data, mut bss) = (0u32, 0u32, 0u32);
    for i in 0..shnum {
        let h = shoff + i * shentsize;
        let name_off = strtab + u32_at(h)? as usize;
        let end = b[name_off..].iter().position(|&c| c == 0)? + name_off;
        let name = std::str::from_utf8(&b[name_off..end]).ok()?;
        let size = u32_at(h + 0x14)?;
        match name {
            ".text" => text += size,
            ".data" => data += size,
            ".bss" | ".noinit" => bss += size,
            _ => {}
        }
    }
    Some((text + data, data + bss))
}

/// Bytes of program in an Intel HEX file.
fn hex_bytes(hex: &str) -> u32 {
    hex.lines()
        .filter(|l| l.len() > 9 && &l[7..9] == "00")
        .filter_map(|l| u32::from_str_radix(&l[1..3], 16).ok())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        assert_eq!(
            Target::for_kind("arduino-uno").map(|t| t.mcu),
            Some("atmega328p")
        );
        assert_eq!(Target::for_kind("atmega32").map(|t| t.flash), Some(32_768));
        assert_eq!(
            Target::for_kind("esp32-devkit").map(|t| t.family),
            Some(Family::Esp32)
        );
        assert!(Target::for_kind("at89c51").is_none());
    }

    #[test]
    fn counts_hex_bytes() {
        assert_eq!(
            hex_bytes(":100000000C9466000C945B030C9482030C94FE0227\n:00000001FF\n"),
            16
        );
    }
}
