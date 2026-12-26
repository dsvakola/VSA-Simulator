//! Save and open commands. The file windows are shown from Rust, so the page
//! itself never gets file system access.

use crate::error::{AppError, AppResult};
use crate::recent;
use serde::Serialize;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use vra_core::project::Project;
use vra_core::storage;

const EXT: &str = "vsasim";
/// Projects saved by the first versions, still opened.
const OLD_EXT: &str = "vrasim";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProject {
    pub path: String,
    pub name: String,
    pub project: Project,
}

fn display_name(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Project".to_string())
}

/// Saves the project. With no path (a new project, or "Save as"), asks the
/// student where to save it. Returns the saved file's path and name, or None
/// if the student cancelled.
#[tauri::command]
pub async fn save_project(
    app: AppHandle,
    project: Project,
    path: Option<String>,
) -> AppResult<Option<(String, String)>> {
    let target: Option<PathBuf> = match path {
        Some(p) => Some(PathBuf::from(p)),
        None => {
            let app2 = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                app2.dialog()
                    .file()
                    .set_title("Save project")
                    .add_filter("VSA Simulator project", &[EXT])
                    .set_file_name(format!("My circuit.{EXT}"))
                    .blocking_save_file()
                    .and_then(|f| f.into_path().ok())
            })
            .await
            .map_err(|e| AppError::Dialog(e.to_string()))?
        }
    };
    let Some(mut target) = target else {
        return Ok(None);
    };
    if target.extension().is_none() {
        target.set_extension(EXT);
    }
    let t2 = target.clone();
    tauri::async_runtime::spawn_blocking(move || storage::save_project(&t2, &project))
        .await
        .map_err(|e| AppError::Project(e.to_string()))?
        .map_err(AppError::Project)?;
    recent::add(&app, &target);
    Ok(Some((
        target.to_string_lossy().into_owned(),
        display_name(&target),
    )))
}

/// Asks the student for a project file and opens it. None if cancelled.
#[tauri::command]
pub async fn open_project(app: AppHandle) -> AppResult<Option<OpenedProject>> {
    let app2 = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        app2.dialog()
            .file()
            .set_title("Open project")
            .add_filter("VSA Simulator project", &[EXT, OLD_EXT])
            .blocking_pick_file()
            .and_then(|f| f.into_path().ok())
    })
    .await
    .map_err(|e| AppError::Dialog(e.to_string()))?;
    let Some(path) = chosen else {
        return Ok(None);
    };
    read_project(&app, path).await.map(Some)
}

async fn read_project(app: &AppHandle, path: PathBuf) -> AppResult<OpenedProject> {
    let p2 = path.clone();
    let project = tauri::async_runtime::spawn_blocking(move || storage::open_project(&p2))
        .await
        .map_err(|e| AppError::Project(e.to_string()))?
        .map_err(AppError::Project)?;
    recent::add(app, &path);
    Ok(OpenedProject {
        name: display_name(&path),
        path: path.to_string_lossy().into_owned(),
        project,
    })
}

/// The project file Windows passed when the student double-clicked a
/// .vsasim file (or chose "Open with"). Given once, at start-up; None when
/// the program was started without one.
#[tauri::command]
pub async fn startup_project(app: AppHandle) -> AppResult<Option<OpenedProject>> {
    static TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if TAKEN.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(None);
    }
    let path = std::env::args_os().skip(1).map(PathBuf::from).find(|p| {
        p.is_file()
            && p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(EXT) || e.eq_ignore_ascii_case(OLD_EXT))
    });
    match path {
        Some(p) => read_project(&app, p).await.map(Some),
        None => Ok(None),
    }
}

/// Opens a project from File > Recent. Only paths already in that list are
/// accepted. A file that has gone is taken off the list.
#[tauri::command]
pub async fn open_recent(app: AppHandle, path: String) -> AppResult<OpenedProject> {
    if !recent::contains(&app, &path) {
        return Err(AppError::Project(
            "This project is not in the recent list.".into(),
        ));
    }
    if !std::path::Path::new(&path).is_file() {
        recent::remove(&app, &path);
        return Err(AppError::Project(format!(
            "{path} was moved or deleted, so it has been taken off the recent list."
        )));
    }
    read_project(&app, PathBuf::from(path)).await
}

/// Saves an exported picture of the circuit. The window sends the PNG or
/// JPEG bytes as the raw request body, with the format in the `format`
/// header. Asks where to save; returns the saved path, or None if cancelled.
#[tauri::command]
pub async fn export_image(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> AppResult<Option<String>> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::Project("The picture did not arrive.".into()));
    };
    let bytes = bytes.clone();
    let jpg = request
        .headers()
        .get("format")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|f| f == "jpg");
    let name = request
        .headers()
        .get("name")
        .and_then(|v| v.to_str().ok())
        .map(|n| {
            n.chars()
                .filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c))
                .take(60)
                .collect::<String>()
        })
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Circuit".to_string());
    // Check the bytes really are the picture they claim to be.
    let ok = if jpg {
        bytes.starts_with(&[0xFF, 0xD8, 0xFF])
    } else {
        bytes.starts_with(&[0x89, b'P', b'N', b'G'])
    };
    if !ok || bytes.len() > 200_000_000 {
        return Err(AppError::Project(
            "The picture could not be made. Please try a lower resolution.".into(),
        ));
    }
    let (ext, label) = if jpg {
        ("jpg", "JPEG picture")
    } else {
        ("png", "PNG picture")
    };
    let app2 = app.clone();
    let file_name = format!("{name}.{ext}");
    let target = tauri::async_runtime::spawn_blocking(move || {
        app2.dialog()
            .file()
            .set_title("Export picture")
            .add_filter(label, &[ext])
            .set_file_name(file_name)
            .blocking_save_file()
            .and_then(|f| f.into_path().ok())
    })
    .await
    .map_err(|e| AppError::Dialog(e.to_string()))?;
    let Some(mut target) = target else {
        return Ok(None);
    };
    if target.extension().is_none() {
        target.set_extension(ext);
    }
    let t2 = target.clone();
    tauri::async_runtime::spawn_blocking(move || vra_core::storage::write_atomic(&t2, &bytes))
        .await
        .map_err(|e| AppError::Project(e.to_string()))?
        .map_err(|e| AppError::Project(format!("Could not save the picture: {e}")))?;
    Ok(Some(target.to_string_lossy().into_owned()))
}
