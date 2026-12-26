//! Simulation core for VSA Simulator. It has no user-interface code, so every
//! part of it can be tested on its own with `cargo test`.

pub mod avr;
pub mod breadboard;
pub mod catalogue;
pub mod esp32;
pub mod esp8266;
pub mod examples;
pub mod hints;
pub mod i2c;
pub mod mcs51;
pub mod pins;
pub mod plc;
pub mod project;
pub mod pyhelp;
pub mod rp2040;
pub mod run;
pub mod servo;
pub mod sim;
pub mod storage;
