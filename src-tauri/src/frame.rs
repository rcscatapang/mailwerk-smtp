//! Remembers where the main window was, for when it is created again.

#[cfg(not(windows))]
use tauri::{LogicalPosition, LogicalSize};
use tauri::{WebviewWindow, Window};
#[cfg(windows)]
use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{
        GetWindowPlacement, SetWindowPlacement, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED,
        WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
    },
};

#[derive(Debug, Default, Clone, Copy)]
pub struct Frame {
    /// The place that the window returns to from maximized or full screen.
    normal: Option<Rect>,
    maximized: bool,
}

/// macOS has no call for the normal place of a maximized window, so this is the
/// last one seen, in points.
#[cfg(not(windows))]
#[derive(Debug, Clone, Copy)]
struct Rect {
    position: LogicalPosition<f64>,
    size: LogicalSize<f64>,
}

#[cfg(windows)]
type Rect = RECT;

impl Frame {
    /// Call this each time the window moves, changes size, or closes.
    #[cfg(not(windows))]
    pub fn update(&mut self, window: &Window) -> tauri::Result<()> {
        if window.is_fullscreen()? {
            self.maximized = false;
            return Ok(());
        }
        self.maximized = window.is_maximized()?;
        if self.maximized {
            return Ok(());
        }
        let scale = window.scale_factor()?;
        self.normal = Some(Rect {
            position: window.outer_position()?.to_logical(scale),
            size: window.inner_size()?.to_logical(scale),
        });
        Ok(())
    }

    /// Call this each time the window moves, changes size, or closes.
    #[cfg(windows)]
    pub fn update(&mut self, window: &Window) -> tauri::Result<()> {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // SAFETY: `length` is set, and `placement` outlives the call.
        unsafe { GetWindowPlacement(window.hwnd()?, &mut placement) }
            .map_err(std::io::Error::from)?;
        self.maximized = match placement.showCmd {
            command if command == SW_SHOWMAXIMIZED.0 as u32 => true,
            command if command == SW_SHOWMINIMIZED.0 as u32 => {
                placement.flags.contains(WPF_RESTORETOMAXIMIZED)
            }
            _ => false,
        };
        self.normal = Some(placement.rcNormalPosition);
        Ok(())
    }

    /// Does nothing for a frame that was never updated.
    pub fn restore(self, window: &WebviewWindow) -> tauri::Result<()> {
        if let Some(normal) = self.normal {
            place(window, normal)?;
        }
        if self.maximized {
            window.maximize()?;
        }
        Ok(())
    }
}

/// Keeps the default position if no display shows the old one now.
#[cfg(not(windows))]
fn place(window: &WebviewWindow, rect: Rect) -> tauri::Result<()> {
    let mut is_visible = false;
    for monitor in window.available_monitors()? {
        let scale = monitor.scale_factor();
        let display = Rect {
            position: monitor.position().to_logical(scale),
            size: monitor.size().to_logical(scale),
        };
        is_visible |= overlaps(rect, display);
    }
    if is_visible {
        window.set_position(rect.position)?;
    }
    window.set_size(rect.size)
}

#[cfg(not(windows))]
fn overlaps(a: Rect, b: Rect) -> bool {
    a.position.x < b.position.x + b.size.width
        && b.position.x < a.position.x + a.size.width
        && a.position.y < b.position.y + b.size.height
        && b.position.y < a.position.y + a.size.height
}

/// Windows moves a place that no display shows now onto one that exists.
#[cfg(windows)]
fn place(window: &WebviewWindow, rect: Rect) -> tauri::Result<()> {
    let placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: SW_HIDE.0 as u32,
        rcNormalPosition: rect,
        ..Default::default()
    };
    // The first call can move the window to a display with another scale, which
    // changes its size. The second call sets the size again.
    for _ in 0..2 {
        // SAFETY: `length` is set, and `placement` outlives the call.
        unsafe { SetWindowPlacement(window.hwnd()?, &placement) }.map_err(std::io::Error::from)?;
    }
    Ok(())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64) -> Rect {
        Rect {
            position: LogicalPosition::new(x, y),
            size: LogicalSize::new(1000.0, 500.0),
        }
    }

    #[test]
    fn a_window_partly_off_a_display_still_overlaps_it() {
        let display = rect(0.0, 0.0);
        for (x, y) in [(-999.0, 0.0), (999.0, 0.0), (0.0, -499.0), (0.0, 499.0)] {
            assert!(overlaps(rect(x, y), display), "{x}, {y}");
        }
        for (x, y) in [(-1000.0, 0.0), (1000.0, 0.0), (0.0, -500.0), (0.0, 500.0)] {
            assert!(!overlaps(rect(x, y), display), "{x}, {y}");
        }
    }
}
