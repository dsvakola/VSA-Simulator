//! Builds the programs written in the code editor into programs the simulator runs.
//!
//! Arduino C++ and AVR C are built with the bundled avr-gcc, the Arduino AVR core
//! (Uno, Nano, Mega) and the MiniCore, MightyCore and MegaCore cores (ATmega8, 16,
//! 32 and 128), together with the libraries that come with the simulator. 8051 C
//! is built with the bundled SDCC, and 8051 assembly with a built-in assembler.

pub mod asm51;
pub mod avr;
pub mod bundle;
pub mod diag;
mod diag51;
pub mod espimage;
pub mod mcs51;
mod plain;
pub mod sketch;
pub mod store;

pub use avr::{build, Build, BuildError, Options, Stage, Target};
pub use diag::{Diagnostic, Severity};
