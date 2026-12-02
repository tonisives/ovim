use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Label of the primary indicator window (declared in tauri.conf.json, shown on the main display)
pub const PRIMARY_INDICATOR_LABEL: &str = "indicator";
/// Label prefix for the extra per-display indicator windows (`indicator-1`, `indicator-2`, ...)
const EXTRA_INDICATOR_PREFIX: &str = "indicator-";

/// All indicator windows: the primary one plus any per-display copies.
pub fn indicator_windows(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows()
        .into_iter()
        .filter(|(label, _)| {
            label == PRIMARY_INDICATOR_LABEL || label.starts_with(EXTRA_INDICATOR_PREFIX)
        })
        .map(|(_, window)| window)
        .collect()
}

/// Make sure there is one indicator window per display when "show on all displays" is on,
/// and only the primary one otherwise. Each window places itself on the display whose index
/// matches its label (see src/indicator/windowPosition.ts). Must run on the main thread.
///
/// When the display layout changes, emits `indicator-displays-changed` so existing windows
/// re-position themselves.
pub fn sync_indicator_windows(app: &AppHandle) {
    use std::sync::Mutex;
    static LAST_LAYOUT: Mutex<String> = Mutex::new(String::new());

    let all_displays = app
        .state::<crate::AppState>()
        .settings
        .lock()
        .map(|s| s.enabled && s.indicator_visible && s.indicator_all_displays)
        .unwrap_or(false);

    let monitors = app.available_monitors().unwrap_or_default();
    let wanted = if all_displays { monitors.len().max(1) } else { 1 };

    // Create missing per-display windows.
    for index in 1..wanted {
        let label = format!("{EXTRA_INDICATOR_PREFIX}{index}");
        if app.get_webview_window(&label).is_some() {
            continue;
        }
        let built = tauri::WebviewWindowBuilder::new(
            app,
            &label,
            tauri::WebviewUrl::App("indicator.html".into()),
        )
        .title("")
        .inner_size(40.0, 40.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build();
        match built {
            Ok(window) => {
                if let Err(e) = setup_indicator_window(&window) {
                    log::error!("Failed to set up indicator window {label}: {e}");
                }
                let _ = set_indicator_ignores_mouse(&window, true);
            }
            Err(e) => log::error!("Failed to create indicator window {label}: {e}"),
        }
    }

    // Close per-display windows for displays that are gone (or when the option is off).
    for (label, window) in app.webview_windows() {
        let index = label
            .strip_prefix(EXTRA_INDICATOR_PREFIX)
            .and_then(|n| n.parse::<usize>().ok());
        if matches!(index, Some(i) if i >= wanted) {
            let _ = window.close();
        }
    }

    // Tell indicators to re-position when the display layout changes.
    let layout: String = monitors
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            format!("{},{},{}x{},{};", p.x, p.y, s.width, s.height, m.scale_factor())
        })
        .collect();
    let mut last = LAST_LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if *last != layout {
        if !last.is_empty() {
            log::info!("Display layout changed; re-positioning indicators");
            let _ = app.emit("indicator-displays-changed", ());
        }
        *last = layout;
    }
}

/// Set up the indicator window with special properties
pub fn setup_indicator_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    #[allow(deprecated)] // cocoa crate is deprecated, but objc2-app-kit migration is future work
    {
        use cocoa::appkit::NSWindowCollectionBehavior;
        use cocoa::base::id;

        let ns_window = window.ns_window().map_err(|e| e.to_string())? as id;

        unsafe {
            use objc::*;
            let _: () = msg_send![ns_window, setLevel: 3i64]; // NSFloatingWindowLevel

            use cocoa::appkit::NSWindow;
            ns_window.setCollectionBehavior_(
                NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces
                    | NSWindowCollectionBehavior::NSWindowCollectionBehaviorStationary,
            );
        }
    }

    #[cfg(not(target_os = "macos"))]
    let _ = window;

    Ok(())
}

/// Set whether the indicator window ignores mouse events
pub fn set_indicator_ignores_mouse(window: &WebviewWindow, ignore: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    #[allow(deprecated)] // cocoa crate is deprecated, but objc2-app-kit migration is future work
    {
        use cocoa::base::id;

        let ns_window = window.ns_window().map_err(|e| e.to_string())? as id;

        unsafe {
            use objc::*;
            let _: () = msg_send![ns_window, setIgnoresMouseEvents: ignore];
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        let _ = ignore;
    }

    Ok(())
}

/// Set up the click overlay window with special properties
pub fn setup_click_overlay_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    #[allow(deprecated)] // cocoa crate is deprecated, but objc2-app-kit migration is future work
    {
        use cocoa::appkit::NSWindowCollectionBehavior;
        use cocoa::base::id;

        let ns_window = window.ns_window().map_err(|e| e.to_string())? as id;

        unsafe {
            use objc::*;

            // Set window level above everything (screen saver level)
            let _: () = msg_send![ns_window, setLevel: 1000i64];

            // Set collection behavior to appear on all spaces
            use cocoa::appkit::NSWindow;
            ns_window.setCollectionBehavior_(
                NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces
                    | NSWindowCollectionBehavior::NSWindowCollectionBehaviorStationary
                    | NSWindowCollectionBehavior::NSWindowCollectionBehaviorFullScreenAuxiliary,
            );

            // Make window ignore mouse events initially (hints will handle clicks)
            let _: () = msg_send![ns_window, setIgnoresMouseEvents: false];
        }
    }

    #[cfg(not(target_os = "macos"))]
    let _ = window;

    Ok(())
}

/// Position the click overlay to cover all screens
/// Returns the window offset (min_x, min_y) in screen coordinates
pub fn position_click_overlay_fullscreen(window: &WebviewWindow) -> Result<(f64, f64), String> {
    #[cfg(target_os = "macos")]
    {
        use objc::{class, msg_send, sel, sel_impl};

        unsafe {
            // Get all screens and calculate bounding box
            let screens: *mut objc::runtime::Object = msg_send![class!(NSScreen), screens];
            if screens.is_null() {
                return Err("Could not get screens".to_string());
            }

            let count: usize = msg_send![screens, count];
            if count == 0 {
                return Err("No screens found".to_string());
            }

            let mut min_x: f64 = f64::MAX;
            let mut min_y: f64 = f64::MAX;
            let mut max_x: f64 = f64::MIN;
            let mut max_y: f64 = f64::MIN;

            // Get main screen height for coordinate conversion
            let main_screen: *mut objc::runtime::Object = msg_send![class!(NSScreen), mainScreen];
            let main_frame: core_graphics::geometry::CGRect = msg_send![main_screen, frame];
            let main_height = main_frame.size.height;

            for i in 0..count {
                let screen: *mut objc::runtime::Object = msg_send![screens, objectAtIndex: i];
                if screen.is_null() {
                    continue;
                }

                let frame: core_graphics::geometry::CGRect = msg_send![screen, frame];

                // Convert from Cocoa coordinates (origin at bottom-left) to screen coordinates
                let screen_x = frame.origin.x;
                let screen_y = main_height - frame.origin.y - frame.size.height;

                min_x = min_x.min(screen_x);
                min_y = min_y.min(screen_y);
                max_x = max_x.max(screen_x + frame.size.width);
                max_y = max_y.max(screen_y + frame.size.height);
            }

            let width = max_x - min_x;
            let height = max_y - min_y;

            log::info!(
                "Positioning click overlay: x={}, y={}, w={}, h={}",
                min_x,
                min_y,
                width,
                height
            );

            // Set window position and size using logical coordinates
            // The accessibility API returns positions in logical points (not physical pixels)
            // so we must use LogicalPosition/LogicalSize to match
            let _ = window.set_position(tauri::Position::Logical(
                tauri::LogicalPosition::new(min_x, min_y),
            ));
            let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                width, height,
            )));

            Ok((min_x, min_y))
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok((0.0, 0.0))
    }
}
