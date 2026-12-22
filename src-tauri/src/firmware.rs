//! The MicroPython firmware for the ESP8266. It is not shipped with the
//! program, because Espressif's SDK inside it may be used on ESP8266 chips
//! only. The student downloads ESP8266_GENERIC from micropython.org once and
//! chooses the file here; it is kept in the app data folder. The program
//! itself never downloads anything.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use vra_core::storage::write_atomic;

use crate::error::{AppError, AppResult};

const FILE: &str = "esp8266-micropython.bin";
/// ESP8266_GENERIC v1.24.1 from micropython.org, the version the simulator
/// is tested with. Other MicroPython builds are accepted with a warning.
const TESTED_SHA256: &str = "05fb2a29ce4351632972a4c9812bd8055fe7e4dd793f71b1fd86296e90d5c3ab";

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("firmware").join(FILE))
}

fn is_tested(raw: &[u8]) -> bool {
    let hex: String = Sha256::digest(raw)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    hex == TESTED_SHA256
}

/// At start-up: hands the firmware chosen earlier to the simulator.
pub fn load_saved(app: &AppHandle) {
    let Some(raw) = path(app).and_then(|p| std::fs::read(p).ok()) else {
        return;
    };
    if vra_core::esp8266::check_micropython(&raw).is_ok() {
        vra_core::run::set_esp8266_micropython(Some(raw));
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareStatus {
    /// The firmware has been added.
    pub present: bool,
    /// It is the tested version (v1.24.1).
    pub tested: bool,
}

/// Whether the ESP8266 MicroPython firmware has been added.
#[tauri::command]
pub fn esp8266_firmware_status(app: AppHandle) -> FirmwareStatus {
    let present = vra_core::run::has_esp8266_micropython();
    let tested = present
        && path(&app)
            .and_then(|p| std::fs::read(p).ok())
            .is_some_and(|raw| is_tested(&raw));
    FirmwareStatus { present, tested }
}

/// Asks for the downloaded firmware file, checks it and keeps a copy.
/// None if the student cancelled.
#[tauri::command]
pub async fn esp8266_firmware_choose(app: AppHandle) -> AppResult<Option<FirmwareStatus>> {
    let app2 = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        app2.dialog()
            .file()
            .set_title("Choose the ESP8266 MicroPython firmware")
            .add_filter(
                "ESP8266 MicroPython firmware (ESP8266_GENERIC .bin)",
                &["bin"],
            )
            .blocking_pick_file()
            .and_then(|f| f.into_path().ok())
    })
    .await
    .map_err(|e| AppError::Dialog(e.to_string()))?;
    let Some(source) = chosen else {
        return Ok(None);
    };
    let target =
        path(&app).ok_or_else(|| AppError::Project("No folder to keep the firmware in.".into()))?;
    let tested = tauri::async_runtime::spawn_blocking(move || -> Result<bool, String> {
        let meta =
            std::fs::metadata(&source).map_err(|e| format!("Could not read the file: {e}"))?;
        if meta.len() > 2 * 1024 * 1024 {
            return Err("This file is too big to be the ESP8266 MicroPython firmware.".to_string());
        }
        let raw = std::fs::read(&source).map_err(|e| format!("Could not read the file: {e}"))?;
        vra_core::esp8266::check_micropython(&raw)?;
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("Could not keep the firmware: {e}"))?;
        }
        write_atomic(&target, &raw).map_err(|e| format!("Could not keep the firmware: {e}"))?;
        let tested = is_tested(&raw);
        vra_core::run::set_esp8266_micropython(Some(raw));
        Ok(tested)
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))?
    .map_err(AppError::Project)?;
    Ok(Some(FirmwareStatus {
        present: true,
        tested,
    }))
}
