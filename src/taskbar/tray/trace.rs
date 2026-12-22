//! A log of what the tray is told (this fork), for icons that don't show:
//! `[taskbar] tray_log = true` writes it to `data\tray-log.txt`. It is off
//! unless asked for, and names programs and numbers only: no tips, which may
//! hold a message or a person's name.

use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::parse::{NIF_ICON, NIF_MESSAGE, NIF_STATE, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION, TrayId, TrayMsg};
use crate::config::data_dir;

static ON: AtomicBool = AtomicBool::new(false);
/// It writes no further than this.
const MOST_BYTES: u64 = 512 * 1024;

pub fn set(on: bool) {
    if ON.swap(on, Ordering::Relaxed) != on && on {
        line("--- started");
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn line(text: &str) {
    if !on() {
        return;
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("tray-log.txt"));
    if let Ok(mut f) = file
        && f.metadata().is_ok_and(|m| m.len() < MOST_BYTES)
    {
        let _ = writeln!(f, "{} {text}", chrono::Local::now().format("%H:%M:%S%.3f"));
    }
}

/// What was last said of each icon.
static LAST: Mutex<Vec<(TrayId, String)>> = Mutex::new(Vec::new());

/// A line about icon `id`, unless it says the same as the one before: some
/// apps change theirs every second.
pub fn icon(id: TrayId, text: &str) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match last.iter_mut().find(|(i, _)| *i == id) {
        Some((_, was)) if was == text => return,
        Some((_, was)) => *was = text.into(),
        None => last.push((id, text.into())),
    }
    line(text);
}

/// An icon's identity, as Windows' settings write a GUID.
pub fn id_text(id: TrayId) -> String {
    match id {
        TrayId::Window(hwnd, uid) => format!("window {hwnd:#x} uid {uid}"),
        TrayId::Guid(g) => {
            let (a, b, c, d) = (g as u32, (g >> 32) as u16, (g >> 48) as u16, ((g >> 64) as u64).swap_bytes());
            format!("{{{a:08X}-{b:04X}-{c:04X}-{:04X}-{:012X}}}", d >> 48, d & 0xFFFF_FFFF_FFFF)
        }
    }
}

/// One message of an app, and the answers ours and Windows' taskbar gave.
pub fn message(m: &TrayMsg, exe: &str, ours: bool, taken: bool, theirs: isize) -> String {
    let op = match m.op {
        NIM_ADD => "add",
        NIM_MODIFY => "change",
        NIM_DELETE => "delete",
        NIM_SETFOCUS => "focus",
        NIM_SETVERSION => "version",
        _ => "other",
    };
    let has = |f: u32| m.flags & f != 0;
    let state = if has(NIF_STATE) { format!("state {:#x} of {:#x}", m.state, m.state_mask) } else { "no state".into() };
    let program = exe.rsplit(['\\', '/']).next().unwrap_or_default();
    format!(
        "{op} {program} {} window {:#x} flags {:#x} picture {} clicks {} {state} | ours {ours} taken {taken} theirs {theirs}",
        id_text(m.id()),
        m.hwnd,
        m.flags,
        has(NIF_ICON) && m.icon != 0,
        has(NIF_MESSAGE)
    )
}

#[cfg(test)]
mod tests {
    use super::super::settings::guid_from_text;
    use super::*;

    #[test]
    fn a_line_names_the_program_and_its_icon_and_never_the_tip() {
        let text = "{489E4494-0A9D-49B5-B9A0-C53C469D4AA3}";
        let guid = guid_from_text(text);
        assert_eq!(id_text(TrayId::Guid(guid.unwrap())), text);
        let m = TrayMsg { op: NIM_MODIFY, flags: NIF_STATE | 0x24, hwnd: 0x1F, state: 0, state_mask: 1, tip: "Call from Ann".into(), guid, ..TrayMsg::default() };
        let said = message(&m, r"C:\WindowsApps\Outlook\olk.exe", false, false, 1);
        assert!(said.starts_with("change olk.exe {489E4494") && said.ends_with("state 0x0 of 0x1 | ours false taken false theirs 1"), "{said}");
        assert!(!said.contains("Ann") && !said.contains("WindowsApps"));
    }
}
