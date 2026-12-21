//! Start on the screen whose dock was clicked (this fork).
//!
//! Windows opens Start on the main screen for its key and for the command
//! the dock sends its taskbar (`winwatch::open_start`) alike; only the
//! Start button of the taskbar on another screen opens it there. So for a
//! click on another screen's dock that button is pressed, through the
//! accessibility interface Explorer gives it (UI Automation). The taskbar
//! is hidden while the dock runs: that its button can still be pressed then
//! is not proven yet (FORK.md, "Not proven yet"). Where the press fails, or
//! Windows has no taskbar on that screen ("Show my taskbar on all displays"
//! is off), Start opens as before, on the main screen.
//!
//! The press goes out from a thread of its own: it is a call into Explorer,
//! which may take its time.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, IUIAutomationTogglePattern, TreeScope_Descendants, UIA_AutomationIdPropertyId,
    UIA_InvokePatternId, UIA_TogglePatternId,
};

use super::{explorer, winwatch};
use crate::layout::RectI;
use crate::log;

/// The name Explorer gives a taskbar's Start button for accessibility.
const START_BUTTON: &str = "StartButton";

/// The taskbar of `trays` (each with its screen) that is on `screen`.
fn tray_on(trays: &[(isize, RectI)], screen: RectI) -> Option<isize> {
    trays.iter().find(|(_, of)| *of == screen).map(|(tray, _)| *tray)
}

/// The screen a window is on (px).
fn screen_of(hwnd: HWND) -> Option<RectI> {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) }.ok().ok()?;
    let RECT { left, top, right, bottom } = mi.rcMonitor;
    Some(RectI { left, top, right, bottom })
}

/// Presses the Start button of the taskbar `tray`; whether it took it.
fn press(tray: isize) -> windows::core::Result<()> {
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let bar = uia.ElementFromHandle(HWND(tray as *mut _))?;
        let named = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(START_BUTTON))?;
        let button = bar.FindFirst(TreeScope_Descendants, &named)?;
        // It is a button that stays down while Start is open; one that is
        // only pressed, should Windows make it that again.
        match button.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            Ok(toggle) => toggle.Toggle(),
            Err(_) => button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke(),
        }
    }
}

/// Opens Start for a click on the dock of `screen` (px): on that screen
/// where Windows has a taskbar of its own there, else as `open_start`.
pub fn open_on(screen: RectI) {
    let others: Vec<(isize, RectI)> = explorer::explorer_second_trays().into_iter().filter_map(|h| Some((h.0 as isize, screen_of(h)?))).collect();
    let Some(tray) = tray_on(&others, screen) else {
        winwatch::open_start();
        return;
    };
    crate::net::spawn("start", move || {
        if let Err(e) = press(tray) {
            log::debug(&format!("taskbar: Start on that screen failed: {e}"));
            winwatch::open_start();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_taskbar_pressed_is_the_one_on_the_clicked_docks_screen() {
        let (main, second) = (RectI { left: 0, top: 0, right: 2560, bottom: 1440 }, RectI { left: 2560, top: 0, right: 4480, bottom: 1080 });
        let trays = [(7, second)];
        assert_eq!(tray_on(&trays, second), Some(7));
        // The main screen's taskbar isn't among them: Start opens as before.
        assert_eq!(tray_on(&trays, main), None);
        // Windows shows its taskbar on the main screen only: none to press.
        assert_eq!(tray_on(&[], second), None);
    }
}
