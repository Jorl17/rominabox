//! A document open event starts a separate editor for a running game.
//! Never navigate away from a project already open in the main window.
use super::{with_library, Library};
use rominabox_engine::{enhancements::Setting, game_library::EditorSession};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

struct Editor {
    session: EditorSession,
    _activity: std::fs::File,
    answered: bool,
}

#[derive(Default)]
pub struct Editors {
    windows: Mutex<BTreeMap<String, Editor>>,
    started: std::sync::atomic::AtomicBool,
}

#[tauri::command]
pub fn editor_document(window: WebviewWindow) -> Result<EditorSession, String> {
    window
        .state::<Editors>()
        .windows
        .lock()
        .unwrap()
        .get(window.label())
        .map(|editor| editor.session.clone())
        .ok_or_else(|| "This game settings request has expired.".into())
}

#[tauri::command]
pub async fn editor_reply(
    window: WebviewWindow,
    choices: Option<BTreeMap<Setting, String>>,
) -> Result<(), String> {
    let session = editor_document(window.clone())?;
    with_library(move |library| {
        library.reply_to_editor(
            &session.game.game.identity,
            &session.token,
            &session.settings.revision,
            choices,
        )
    })
    .await?;
    if let Some(editor) = window
        .state::<Editors>()
        .windows
        .lock()
        .unwrap()
        .get_mut(window.label())
    {
        editor.answered = true;
    }
    window.destroy().map_err(|e| e.to_string())
}

fn open(app: &tauri::AppHandle, path: PathBuf) -> Result<(), String> {
    let session = Library::here()?.editor_session(&path)?;
    let label = format!("editor-{}", session.token);
    if let Some(window) = app.get_webview_window(&label) {
        return window.set_focus().map_err(|e| e.to_string());
    }
    let title = format!("{} — Game settings", session.game.game.title);
    let editors = app.state::<Editors>();
    let activity = session.hold_window()?;
    editors.windows.lock().unwrap().insert(
        label.clone(),
        Editor {
            session,
            _activity: activity,
            answered: false,
        },
    );
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(title)
        .visible(false)
        .inner_size(900., 720.)
        .min_inner_size(720., 560.)
        .center()
        .build()
        .map_err(|error| {
            editors.windows.lock().unwrap().remove(&label);
            error.to_string()
        })?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            let previous = handle
                .state::<Editors>()
                .windows
                .lock()
                .unwrap()
                .remove(&label);
            if let Some(editor) = previous.filter(|editor| !editor.answered) {
                let session = &editor.session;
                if let Ok(library) = Library::here() {
                    let _ = library.reply_to_editor(
                        &session.game.game.identity,
                        &session.token,
                        &session.settings.revision,
                        None,
                    );
                }
            }
        }
    });
    if let Err(message) = present(&window) {
        let _ = window.destroy();
        return Err(message);
    }
    Ok(())
}

fn present(window: &WebviewWindow) -> Result<(), String> {
    let _ = super::fit_to_screen(window);
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWindow;
        // This runs on the app event loop while the webview owns the window.
        let native = unsafe {
            &*window
                .ns_window()
                .map_err(|e| e.to_string())?
                .cast::<NSWindow>()
        };
        native.setCollectionBehavior(editor_spaces(native.collectionBehavior()));
    }
    // Raise just the editor over a fullscreen game, without pinning it
    // above unrelated applications after focus moves elsewhere.
    window.set_always_on_top(true).map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    let raised = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Focused(focused) = event {
            let _ = raised.set_always_on_top(*focused);
        }
    });
    window.set_focus().map_err(|e| e.to_string())
}

#[cfg(any(windows, test))]
fn windows_request(mut arguments: impl Iterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    let flag = arguments.next()?;
    let path = PathBuf::from(arguments.next()?);
    (flag == "--edit-game" && path.is_absolute() && arguments.next().is_none()).then_some(path)
}

#[cfg(windows)]
pub fn launch_request() -> Option<PathBuf> {
    windows_request(std::env::args_os().skip(1))
}

#[cfg(test)]
#[test]
fn an_editor_launch_is_distinct_from_the_builder_and_its_installer() {
    let path = std::env::temp_dir().join("game data/João/edit.ribsettings");
    let edit = std::ffi::OsString::from("--edit-game");
    let file = path.clone().into_os_string();
    assert_eq!(
        windows_request([edit.clone(), file.clone()].into_iter()),
        Some(path)
    );
    assert!(windows_request([edit.clone(), file.clone(), "other".into()].into_iter()).is_none());
    assert!(windows_request(["--add-to-path".into(), file].into_iter()).is_none());
    assert!(windows_request([edit, "other".into()].into_iter()).is_none());
    assert!(windows_request(std::iter::empty()).is_none());
}

pub fn event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    match event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Opened { urls, .. } => {
            for path in urls
                .into_iter()
                .filter_map(|u| u.to_file_path().ok())
                .filter(|p| p.extension().is_some_and(|ext| ext == "ribsettings"))
            {
                if let Err(message) = open(app, path) {
                    eprintln!("Could not open game settings: {message}");
                }
            }
        }
        #[cfg(windows)]
        tauri::RunEvent::Ready => {
            if let Some(path) = launch_request() {
                // WebView2 needs the event loop free while it creates a window.
                let handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(message) = open(&handle, path) {
                        eprintln!("Could not open game settings: {message}");
                        handle.exit(1);
                    }
                });
            }
        }
        // On a cold Mac launch the open-document event can follow Ready.
        // Settle the initial window once the first event batch is complete.
        tauri::RunEvent::MainEventsCleared
            if !app
                .state::<Editors>()
                .started
                .swap(true, std::sync::atomic::Ordering::Relaxed) =>
        {
            if let Some(main) = app.get_webview_window("main") {
                if app.state::<Editors>().windows.lock().unwrap().is_empty() {
                    let _ = main.show();
                } else {
                    let _ = main.destroy();
                }
            }
        }
        _ => (),
    }
}

#[cfg(target_os = "macos")]
use objc2_app_kit::NSWindowCollectionBehavior as Mode;

#[cfg(target_os = "macos")]
fn editor_spaces(mut mode: Mode) -> Mode {
    mode.remove(Mode::FullScreenPrimary | Mode::FullScreenNone | Mode::MoveToActiveSpace);
    mode | Mode::CanJoinAllSpaces | Mode::FullScreenAuxiliary
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn the_editor_can_join_the_games_fullscreen_space() {
    for previous in [Mode::FullScreenNone, Mode::FullScreenPrimary, Mode::empty()] {
        let mode = editor_spaces(previous | Mode::MoveToActiveSpace | Mode::Managed);
        assert!(mode.contains(Mode::CanJoinAllSpaces | Mode::FullScreenAuxiliary | Mode::Managed));
        assert!(!mode
            .intersects(Mode::FullScreenNone | Mode::FullScreenPrimary | Mode::MoveToActiveSpace));
    }
}
