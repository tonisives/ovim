//! Type definitions for browser scripting

use super::super::accessibility::ElementFrame;
use crate::browser::BrowserType;

#[derive(Debug, Clone)]
pub enum BrowserTarget {
    AppleScript(BrowserType),
    Adapter(super::adapter::AdapterTarget),
}

/// Cursor position (0-based line and column)
#[derive(Debug, Clone, Copy, Default)]
pub struct CursorPosition {
    pub line: usize,
    pub column: usize,
}

/// Result of getting text and cursor in one call
#[derive(Debug, Clone)]
pub struct TextAndCursor {
    pub text: String,
    pub cursor: Option<CursorPosition>,
    pub found: bool,
}

/// Viewport-relative frame from browser JavaScript
pub struct ViewportFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub viewport_height: Option<f64>,
}

/// Convert ViewportFrame to ElementFrame using window bounds
pub fn viewport_to_element_frame(
    frame: ViewportFrame,
    window_x: f64,
    window_y: f64,
    window_height: f64,
) -> ElementFrame {
    let chrome_height = window_height - frame.viewport_height.unwrap_or(window_height);
    log::info!(
        "Chrome height: {} (window_h={}, viewport_h={})",
        chrome_height,
        window_height,
        frame.viewport_height.unwrap_or(0.0)
    );

    ElementFrame {
        x: window_x + frame.x,
        y: window_y + chrome_height + frame.y,
        width: frame.width,
        height: frame.height,
    }
}
