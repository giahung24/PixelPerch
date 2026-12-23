//! Icons Windows' taskbar already holds that their apps never sent us.
//!
//! When our bar starts it asks running apps to add their icons again, but
//! Windows keeps that request from apps running as administrator, a few apps
//! ignore it, and at sign-in others answer while Windows' taskbar is in front
//! of ours. Explorer still has their icons, and Windows' settings keep each
//! one's picture and tip, so we take them from there. Where their clicks go
//! isn't kept anywhere: `ask_again` has their apps say it.

use std::collections::HashMap;
use std::sync::Arc;

use windows::Win32::Foundation::{E_INVALIDARG, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, FindWindowExW, GetShellWindow, GetWindowThreadProcessId, HICON, HWND_MESSAGE, IMAGE_ICON, LR_DEFAULTCOLOR, LR_DEFAULTSIZE, LoadImageW,
    PostMessageW, RegisterWindowMessageW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA, WM_APP, WM_MOUSEMOVE, WM_USER,
};

use super::click::VERSION_3;
use super::host::{DATA_ICON_RECT, Icon, OwnedIcon, QUERY_SIZE};
use super::parse::{TrayId, icon_query};
use super::settings::{IconSetting, read_look};
use super::{trace, wide_handle};
use crate::events::WM_APP_TRAY;
use crate::log;
use crate::taskbar::tasks::went_away;
use crate::taskbar::winwatch;
use crate::taskmgr::sys;
use windows::core::{Result, w};

/// How long Explorer gets to answer each question.
const ASK_MS: u32 = 500;
/// The icon format CreateIconFromResourceEx reads (also for PNG data).
const ICON_FORMAT: u32 = 0x0003_0000;
/// The largest saved picture worth reading (px; Windows keeps up to 256).
const MAX_PICTURE: u32 = 512;
/// How far apart a grey's channels may be.
const GREY_SPREAD: u8 = 4;

/// A window and the file name of its program.
#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub hwnd: u32,
    pub pid: u32,
    pub image: String,
}

/// The windows that may own the icon of `s`: those of its program.
pub fn candidates<'a>(s: &IconSetting, windows: &'a [Owner]) -> Vec<&'a Owner> {
    let file = file_of(s);
    if file.is_empty() {
        return Vec::new();
    }
    windows.iter().filter(|w| w.image.eq_ignore_ascii_case(file)).collect()
}

fn file_of(s: &IconSetting) -> &str {
    s.exe.rsplit(['\\', '/']).next().unwrap_or_default()
}

/// Where apps choose that message from: just after WM_USER or WM_APP. Trying
/// every number up to 0xC000 sent an administrator's app some 48,000, which
/// security software may take for an attack.
const CLICK_MESSAGES: [std::ops::Range<u32>; 2] = [WM_USER..0xC00, WM_APP..0x8400];

/// The message an icon's app takes its clicks as, given which messages
/// Windows lets through to it: the icon's own is the only one opened.
pub fn click_message(lets_in: &mut dyn FnMut(u32) -> bool) -> Option<u32> {
    let mut open = CLICK_MESSAGES.into_iter().flatten().filter(|&m| lets_in(m));
    let first = open.next()?;
    open.next().is_none().then_some(first)
}

/// Every icon Explorer holds that isn't among `known`; `seen` are the windows
/// that have had a button on the dock. Runs on a thread of
/// its own (it waits for Explorer, and sets up COM for the pictures).
pub fn missing_icons(settings: &[IconSetting], explorer: HWND, known: &[TrayId], seen: &[u32]) -> Vec<Icon> {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let icons = find_missing(settings, explorer, known, seen);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    icons
}

fn find_missing(settings: &[IconSetting], explorer: HWND, known: &[TrayId], seen: &[u32]) -> Vec<Icon> {
    let windows = all_windows();
    let mut out: Vec<Icon> = Vec::new();
    for s in settings {
        if let Some(id) = s.guid.map(TrayId::Guid) {
            if !file_of(s).eq_ignore_ascii_case("explorer.exe")
                && !known.contains(&id)
                && !out.iter().any(|i| i.id == id)
                && let Some(w) = stands_for(&candidates(s, &windows), seen, is_away)
                && still_holds(explorer, id) == Some(true)
            {
                trace::line(&format!("took {} from Windows' taskbar: its window {:#x} is away", w.image, w.hwnd));
                out.push(held_icon(s, &w, id, s.uid.unwrap_or(0)));
            }
            continue;
        }
        let Some(uid) = s.uid else { continue };
        for w in candidates(s, &windows) {
            let id = TrayId::Window(w.hwnd, uid);
            if known.contains(&id) || out.iter().any(|i| i.id == id) || still_holds(explorer, id) != Some(true) {
                continue;
            }
            out.push(held_icon(s, w, id, uid));
        }
    }
    out
}

/// Whether this is an app's main window that left the taskbar (the new
/// Outlook's while it is minimised to the tray). An icon Explorer knows by
/// its GUID alone is taken from there only then: Explorer says neither whose
/// it is nor whether it is left over, and one taken on its word alone stayed
/// on the dock after Outlook had quit.
fn is_away(hwnd: u32) -> bool {
    let h = HWND(wide_handle(hwnd) as *mut _);
    winwatch::is_main(h) && went_away(&winwatch::facts(h), winwatch::is_minimised(h.0 as isize))
}

/// Which of a program's windows its icon stands for: one that had a button on
/// the dock and is away. Only a program that never had one here (it was in
/// the tray before the dock started) is judged by its other windows, as an
/// app may keep hidden helpers that look like a main window.
fn stands_for(windows: &[&Owner], seen: &[u32], away: impl Fn(u32) -> bool) -> Option<Owner> {
    let known = windows.iter().any(|w| seen.contains(&w.hwnd));
    windows.iter().find(|w| (!known || seen.contains(&w.hwnd)) && away(w.hwnd)).map(|w| (*w).clone())
}

/// Whether an icon taken for its window that was away has no more reason to
/// be here: the window is back on the taskbar.
pub fn came_back(id: TrayId, hwnd: u32) -> bool {
    let h = HWND(wide_handle(hwnd) as *mut _);
    matches!(id, TrayId::Guid(_)) && winwatch::is_main(h) && !went_away(&winwatch::facts(h), winwatch::is_minimised(h.0 as isize))
}

/// For the log: the main windows of the programs with an icon known by GUID,
/// and what decides whether they are away. No titles.
pub fn main_windows(settings: &[IconSetting]) -> Vec<String> {
    let windows = all_windows();
    let theirs = |s: &&IconSetting| s.guid.is_some() && !file_of(s).eq_ignore_ascii_case("explorer.exe");
    let mut out: Vec<String> = Vec::new();
    for w in settings.iter().filter(theirs).flat_map(|s| candidates(s, &windows)) {
        let h = HWND(wide_handle(w.hwnd) as *mut _);
        if winwatch::is_main(h) {
            let f = winwatch::facts(h);
            let line = format!("{} main window {:#x} {} visible {} cloaked {} left off {}", w.image, w.hwnd, f.class, f.visible, f.cloaked, f.deleted);
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    out
}

/// The windows of running apps with an icon Explorer knows by its GUID alone
/// (the new Outlook) that isn't among `known`: they are asked to add it
/// again, and then say all of it.
pub fn unheard(settings: &[IconSetting], explorer: HWND, known: &[TrayId]) -> Vec<u32> {
    let windows = all_windows();
    // Explorer's own come and go by themselves.
    let theirs = |s: &&IconSetting| !file_of(s).eq_ignore_ascii_case("explorer.exe");
    let missing = |s: &&IconSetting| s.guid.map(TrayId::Guid).is_some_and(|id| !known.contains(&id) && still_holds(explorer, id) == Some(true));
    settings.iter().filter(theirs).filter(missing).flat_map(|s| candidates(s, &windows)).map(|w| w.hwnd).collect()
}

/// The running programs that Windows knows an icon of by GUID, which isn't
/// among `known`: a window of each process, and its program. Whether they
/// want an icon now is theirs to say when asked.
pub fn quiet(settings: &[IconSetting], known: &[TrayId]) -> Vec<Owner> {
    let windows = all_windows();
    let quiet = |s: &&IconSetting| !file_of(s).eq_ignore_ascii_case("explorer.exe") && s.guid.map(TrayId::Guid).is_some_and(|id| !known.contains(&id));
    let mut out: Vec<Owner> = Vec::new();
    for w in settings.iter().filter(quiet).flat_map(|s| candidates(s, &windows)) {
        if !out.iter().any(|o| o.pid == w.pid) {
            out.push(w.clone());
        }
    }
    out
}

/// When a running program without its icon is asked for it, in looks (one
/// every 5 s) since it was first seen: once it has had time to start, and
/// once more. The new Outlook adds its icon when asked, but not by itself
/// after it was closed and opened again.
const ASK_AT: [u32; 2] = [2, 12];

/// Counts one look at the processes `now`, and gives those due to be asked.
/// One that ended is forgotten; one that got its icon isn't in `now`, and
/// starts afresh should it lose it.
pub fn due(looks: &mut HashMap<u32, u32>, now: &[u32]) -> Vec<u32> {
    looks.retain(|pid, _| now.contains(pid));
    now.iter().copied().filter(|pid| ASK_AT.contains(looks.entry(*pid).and_modify(|n| *n += 1).or_insert(1))).collect()
}

/// Asks the apps of these windows to add their icons again, as Windows does
/// after Explorer restarts. The window that listens is often another one of
/// the same app, so all its windows are asked.
pub fn ask_again(hwnds: &[u32]) {
    let pid_of = |h: HWND| {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    // Explorer is what would have restarted: it isn't asked.
    let shell = pid_of(unsafe { GetShellWindow() });
    let pids: Vec<u32> = hwnds.iter().map(|&h| pid_of(HWND(wide_handle(h) as *mut _))).filter(|&p| p != 0 && p != shell).collect();
    if pids.is_empty() {
        return;
    }
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let mut after = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, None, None) } {
        if pids.contains(&pid_of(h)) {
            // Refused by most administrator apps.
            let _ = unsafe { PostMessageW(Some(h), created, WPARAM(0), LPARAM(0)) };
        }
        after = Some(h);
    }
}

fn held_icon(s: &IconSetting, w: &Owner, id: TrayId, uid: u32) -> Icon {
    let (tip, png) = read_look(&s.key);
    let hwnd = HWND(wide_handle(w.hwnd) as *mut _);
    let ours = w.pid == std::process::id();
    // Any message reaches an ordinary app, so only an admin app's can be told.
    let callback = if ours {
        Some(WM_APP_TRAY)
    } else if matches!(id, TrayId::Window(..)) && sys::needs_admin(w.pid) {
        // A pointer passing over the icon: what Windows itself sends.
        click_message(&mut |m| unsafe { PostMessageW(Some(hwnd), m, WPARAM(uid as usize), LPARAM(WM_MOUSEMOVE as isize)) }.is_ok())
    } else {
        None
    };
    Icon {
        id,
        hwnd: w.hwnd,
        uid,
        callback: callback.unwrap_or(0),
        // Windows keeps the picture it last showed, and its own bar is hidden:
        // after an update ours would still be the old one, so it comes from
        // our program instead.
        icon: if ours { own_icon() } else { png.and_then(|b| icon_from_png(&b)) },
        tip,
        hidden: false,
        // Not kept either: with this one the app gets every message it may be
        // waiting for.
        version: VERSION_3,
        exe: s.exe.clone(),
    }
}

/// Our own program's icon (resource 1, as the tray icon is added with), at
/// the size `LoadIconW` gives it.
fn own_icon() -> Option<Arc<OwnedIcon>> {
    let inst = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None) }.ok()?;
    // Without LR_SHARED the icon is ours to destroy.
    let h = unsafe { LoadImageW(Some(inst.into()), windows::core::PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTCOLOR | LR_DEFAULTSIZE) }.ok()?;
    Some(Arc::new(OwnedIcon::new(HICON(h.0))))
}

fn icon_from_png(png: &[u8]) -> Option<Arc<OwnedIcon>> {
    let (w, h, px) = decode(png).map_err(|e| log::debug(&format!("tray: saved picture failed: {e}"))).ok()?;
    let data = icon_resource(w, h, &without_backing(w as usize, h as usize, px));
    let icon = unsafe { CreateIconFromResourceEx(&data, true, ICON_FORMAT, w as i32, h as i32, LR_DEFAULTCOLOR) }.ok()?;
    Some(Arc::new(OwnedIcon::new(icon)))
}

/// A PNG as (width, height, BGRA).
fn decode(png: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h)?;
        if w.max(h) > MAX_PICTURE {
            return Err(E_INVALIDARG.into());
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok((w, h, px))
    }
}

/// BGRA pixels in the form an icon is stored in a program: a bitmap header
/// (twice the height), the rows bottom-up, and an empty mask.
fn icon_resource(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let header: [u32; 10] = [40, w, h * 2, 1 | (32 << 16), 0, 0, 0, 0, 0, 0];
    let mask = (w.div_ceil(32) * 4 * h) as usize;
    let mut out: Vec<u8> = header.iter().flat_map(|v| v.to_le_bytes()).collect();
    px.chunks_exact((w * 4) as usize).rev().for_each(|row| out.extend_from_slice(row));
    out.resize(out.len() + mask, 0);
    out
}

/// `px` (BGRA) without the plain grey backing Windows bakes into some saved
/// pictures: what differs from the backing stays, as strongly as it does.
/// Anything else comes back as it is.
fn without_backing(w: usize, h: usize, px: Vec<u8>) -> Vec<u8> {
    let at = |x: usize, y: usize| px.get((y * w + x) * 4..(y * w + x) * 4 + 4);
    if w == 0 || h == 0 || px.len() != w * h * 4 {
        return px;
    }
    let Some(&[b, g, r, a]) = at(0, 0) else { return px };
    let corners = [at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)];
    let grey = b.max(g).max(r) - b.min(g).min(r) <= GREY_SPREAD;
    if a != 255 || !grey || corners.iter().any(|c| *c != at(0, 0)) {
        return px;
    }
    let back = [b, g, r].map(|v| v as f32);
    px.chunks_exact(4).flat_map(|p| lifted(p, back)).collect()
}

/// One pixel lifted off `back`: the least alpha that still gives its colour.
fn lifted(p: &[u8], back: [f32; 3]) -> [u8; 4] {
    let part = |i: usize| {
        let d = p[i] as f32 - back[i];
        d.abs() / (if d > 0.0 { 255.0 - back[i] } else { back[i] }).max(1.0)
    };
    let alpha = part(0).max(part(1)).max(part(2)).min(1.0);
    if alpha == 0.0 {
        return [0; 4];
    }
    let c = |i: usize| (back[i] + (p[i] as f32 - back[i]) / alpha).round().clamp(0.0, 255.0) as u8;
    [c(0), c(1), c(2), (alpha * 255.0).round() as u8]
}

/// Whether Explorer has the icon `id`; None when it didn't answer.
pub fn still_holds(explorer: HWND, id: TrayId) -> Option<bool> {
    let q = icon_query(QUERY_SIZE, id);
    let hwnd = if let TrayId::Window(h, _) = id { h } else { 0 };
    let cds = COPYDATASTRUCT { dwData: DATA_ICON_RECT, cbData: q.len() as u32, lpData: q.as_ptr() as *mut _ };
    let mut answer = 0usize;
    let (wp, lp) = (WPARAM(wide_handle(hwnd) as usize), LPARAM(&cds as *const COPYDATASTRUCT as isize));
    let sent = unsafe { SendMessageTimeoutW(explorer, WM_COPYDATA, wp, lp, SMTO_ABORTIFHUNG, ASK_MS, Some(&mut answer)) };
    (sent.0 != 0).then_some(answer != 0)
}

/// Every top-level and message-only window, with its program's file name
/// (admin apps' paths can't be read, their names can).
fn all_windows() -> Vec<Owner> {
    let names: std::collections::HashMap<u32, String> =
        sys::ProcReader::default().read().into_iter().map(|p| (p.id.pid, p.image)).collect();
    let mut out = Vec::new();
    for parent in [None, Some(HWND_MESSAGE)] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(parent, after, None, None) } {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if let Some(image) = names.get(&pid) {
                out.push(Owner { hwnd: h.0 as isize as u32, pid, image: image.clone() });
            }
            after = Some(h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(hwnd: u32, image: &str) -> Owner {
        Owner { hwnd, pid: 1, image: image.into() }
    }

    fn setting(uid: Option<u32>, exe: &str) -> IconSetting {
        IconSetting { key: String::new(), guid: None, uid, exe: exe.into(), promoted: false }
    }

    #[test]
    fn a_program_without_its_icon_is_asked_twice_and_again_when_it_starts_anew() {
        let mut looks = HashMap::new();
        let asked: Vec<u32> = (1..=100).filter(|_| !due(&mut looks, &[7]).is_empty()).collect();
        assert_eq!(asked, ASK_AT);
        // Closed, and opened as another process beside a new one.
        assert!(due(&mut looks, &[]).is_empty() && looks.is_empty());
        assert!(due(&mut looks, &[8]).is_empty());
        assert_eq!(due(&mut looks, &[8, 9]), [8]);
        assert_eq!(due(&mut looks, &[8, 9]), [9]);
    }

    #[test]
    fn an_icon_stands_for_the_window_that_left_the_dock_not_for_a_helper() {
        let (helper, open, tray) = (owner(1, "olk.exe"), owner(2, "olk.exe"), owner(3, "olk.exe"));
        let all = [&helper, &open, &tray];
        let away = |h: u32| h != 2;
        assert_eq!(stands_for(&all, &[2, 3], away).map(|w| w.hwnd), Some(3));
        // Its only window is open: the helper is no reason for an icon.
        assert_eq!(stands_for(&[&helper, &open], &[2], away), None);
        // In the tray since before the dock started.
        assert_eq!(stands_for(&[&tray], &[], away).map(|w| w.hwnd), Some(3));
    }

    #[test]
    fn an_icon_belongs_to_a_window_of_its_program() {
        let wins = [owner(1, "Fan.EXE"), owner(2, "otherfan.exe"), owner(3, "fan.exe"), owner(4, "")];
        let hwnds = |s: &IconSetting| candidates(s, &wins).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!(hwnds(&setting(Some(1), r"C:\Tools\fan.exe")), vec![1, 3]);
        // One known by GUID only: any window of its program leads to it.
        assert_eq!(hwnds(&setting(None, r"C:\Tools\fan.exe")), vec![1, 3]);
        assert!(hwnds(&setting(Some(1), "")).is_empty());
    }

    #[test]
    fn a_picture_is_stored_bottom_up_with_a_mask() {
        let r = icon_resource(1, 2, &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!((r.len(), r[0], r[4], r[8], r[12], r[14]), (40 + 8 + 8, 40, 1, 4, 1, 32));
        assert_eq!(r[40..48], [5, 6, 7, 8, 1, 2, 3, 4]);
    }

    #[test]
    fn a_saved_pictures_grey_backing_is_removed() {
        let grey = [30u8, 30, 29, 255];
        let mut px = grey.repeat(9);
        px[16..20].copy_from_slice(&[0, 255, 0, 255]);
        let out = without_backing(3, 3, px);
        assert_eq!(out[0..4], [0, 0, 0, 0]);
        assert_eq!(out[16..20], [0, 255, 0, 255]);
        // Clear corners, or a coloured tile: the picture is its own.
        let mut clear = grey.repeat(9);
        clear[3] = 0;
        assert_eq!(without_backing(3, 3, clear.clone()), clear);
        let tile = [200u8, 80, 20, 255].repeat(9);
        assert_eq!(without_backing(3, 3, tile.clone()), tile);
    }

    #[test]
    fn the_one_message_let_in_is_the_icons() {
        assert_eq!(click_message(&mut |m| m == 0xB00), Some(0xB00));
        assert_eq!(click_message(&mut |m| m == 0x8065), Some(0x8065));
        let mut tried = 0;
        assert_eq!(click_message(&mut |_| { tried += 1; false }), None);
        assert!(tried < 4000);
        // An app that takes anything: none can be told apart, and it isn't
        // flooded with guesses.
        let mut sent = 0;
        assert_eq!(click_message(&mut |_| { sent += 1; true }), None);
        assert_eq!(sent, 2);
    }

    /// Live check (run with --ignored): with the tray just started, what
    /// Explorer holds and we don't is found. Counts only.
    #[test]
    #[ignore]
    fn live_held_icons_are_found() {
        let explorer = crate::taskbar::explorer::explorer_main_tray().expect("taskbar");
        let icons = missing_icons(&super::super::settings::read_settings(), explorer, &[], &[]);
        let n = |f: &dyn Fn(&Icon) -> bool| icons.iter().filter(|i| f(i)).count();
        println!("held {}, with picture {}, with tip {}, clickable {}", icons.len(), n(&|i| i.icon.is_some()), n(&|i| !i.tip.is_empty()), n(&|i| i.callback != 0));
        assert!(!icons.is_empty());
        assert!(icons.iter().all(|i| i.icon.is_some()));
    }

    /// Live check (run with --ignored): how many of Explorer's own icons
    /// (Bluetooth's among them) it holds now. Counts only.
    #[test]
    #[ignore]
    fn live_explorers_own_icons_held() {
        let explorer = crate::taskbar::explorer::explorer_main_tray().expect("taskbar");
        let settings = super::super::settings::read_settings();
        let own: Vec<_> = settings.iter().filter(|s| s.exe.to_ascii_lowercase().ends_with("\\explorer.exe") && s.uid.is_some()).collect();
        let windows = all_windows();
        let held: usize = own.iter().map(|s| candidates(s, &windows).iter().filter(|w| s.uid.is_some_and(|u| still_holds(explorer, TrayId::Window(w.hwnd, u)) == Some(true))).count()).sum();
        println!("Explorer's own icons: known {}, held now {}", own.len(), held);
    }
}
