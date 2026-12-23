//! The app buttons: what a click does, the glass menus (right click on an
//! app or the dock, and "more"), the windows flyout, and where a minimised
//! window animates to.

use std::collections::HashMap;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SHELLHOOKINFO, SetTimer, WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER,
};

use super::bar::{BarHit, ICON, TaskCell};
use super::calpop::CalPop;
use super::flyout::{self, Flyout, FlyoutKind, MenuOf, MenuRowKind, RowHit};
use super::geometry;
use super::jumplist::{self, JumpAction};
use super::lens::GROWTH;
use super::musicbar::MusicPop;
use super::pieces::Grid;
use super::pins::{self, PinTarget};
use super::quickbar::QuickPop;
use super::tasks::{self, Group, PinKeys, TaskClick, TaskWindow, click_action, matches_pin};
use super::tray::host::Icon;
use super::weatherbar::WeatherPop;
use super::{Host, LANG_MS, TIMER_FADE, TIMER_LANG, TIMER_TRAY_MENU, WM_MOUSELEAVE, badges, icons, lang, point, relaunch, winwatch};
use crate::config::{BarApps, BarHide, Rgba};
use crate::events::AppEvent;
use crate::layout::{RectF, RectI};
use crate::log;
use crate::settings::edit::{save_key, toml_array};
use crate::ui::painter::{Align, TextStyle};
use crate::window::tray::TrayCommand;
use crate::i18n::{tr, trf};

/// The least size of the icon drawn grown under the pointer (px).
const LARGE_PX: i32 = 48;
/// The windows flyout lists at most this many.
const MAX_ROWS: usize = 12;
/// Segoe Fluent Icons' close glyph.
const GLYPH_CLOSE: char = '\u{E8BB}';
/// "End task": a stop sign.
const GLYPH_END: char = '\u{E71A}';
const CLOSE_SIZE: f32 = 10.0;
const ROW_TEXT: f32 = 13.0;
const HEADER_TEXT: f32 = 11.5;
const SEP_ALPHA: u8 = 0x22;
const ROW_INDENT: f32 = 12.0;
/// A menu line's leading icon or glyph (DIP), and the gap after it.
const MENU_ICON: f32 = 16.0;
const MENU_GLYPH: f32 = 14.0;
const MENU_GAP: f32 = 10.0;
/// Segoe Fluent Icons for the menus.
const GLYPH_PIN: char = '\u{E718}';
const GLYPH_UNPIN: char = '\u{E77A}';
const GLYPH_SETTINGS: char = '\u{E713}';
const GLYPH_OPEN: char = '\u{E8A7}';
const GLYPH_TASKBAR: char = '\u{E75B}';
const GLYPH_PAUSE: char = '\u{E769}';
const GLYPH_PLAY: char = '\u{E768}';
const GLYPH_REFRESH: char = '\u{E72C}';
/// The pulse the island's own Task Manager tab wears too.
const GLYPH_TASK_MANAGER: char = '\u{E9D9}';

/// A line of an app's right-click menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskLine {
    Pin,
    Unpin,
    CloseOne,
    CloseAll,
    /// Ends the app's programs, as Windows' taskbar can.
    EndTask,
}

impl TaskLine {
    fn label(self) -> &'static str {
        match self {
            TaskLine::Pin => k!("Pin to taskbar"),
            TaskLine::Unpin => k!("Unpin from taskbar"),
            TaskLine::CloseOne => k!("Close window"),
            TaskLine::CloseAll => k!("Close all windows"),
            TaskLine::EndTask => k!("End task"),
        }
    }

    fn glyph(self) -> char {
        match self {
            TaskLine::Pin => GLYPH_PIN,
            TaskLine::Unpin => GLYPH_UNPIN,
            TaskLine::CloseOne | TaskLine::CloseAll => GLYPH_CLOSE,
            TaskLine::EndTask => GLYPH_END,
        }
    }
}

/// An app's menu: pin or unpin, and close what is open; with `end_task`
/// (Windows' own switch for it), end it too.
fn task_lines(pinned: bool, windows: usize, end_task: bool) -> Vec<TaskLine> {
    let pin = if pinned { TaskLine::Unpin } else { TaskLine::Pin };
    let mut v = match windows {
        0 => vec![pin],
        1 => vec![pin, TaskLine::CloseOne],
        _ => vec![pin, TaskLine::CloseAll],
    };
    if windows > 0 && end_task {
        v.push(TaskLine::EndTask);
    }
    v
}

/// A line of the dock's own right-click menu: PixelPerch's commands (also on
/// the tray icon's menu, which can be hidden), with the dock's own between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DockLine {
    /// Install the update that is ready.
    Update,
    /// Windows' Task Manager, as on Windows' own taskbar menu.
    TaskManager,
    Settings,
    /// Pause the notch, or show it again while paused.
    Pause(bool),
    /// Turn the dock's auto-hide on or off.
    Autohide(bool),
    WindowsTaskbar,
    Restart,
    Quit,
}

impl DockLine {
    fn label(self) -> &'static str {
        match self {
            DockLine::Update => k!("Install update"),
            DockLine::TaskManager => k!("Task Manager"),
            DockLine::Settings => k!("Settings"),
            DockLine::Pause(paused) => if paused { k!("Show notch") } else { k!("Pause notch") },
            DockLine::Autohide(on) => if on { k!("Turn auto-hide on") } else { k!("Turn auto-hide off") },
            DockLine::WindowsTaskbar => k!("Show Windows' taskbar"),
            DockLine::Restart => k!("Restart"),
            DockLine::Quit => k!("Quit"),
        }
    }

    fn glyph(self) -> Option<char> {
        match self {
            DockLine::Update => None,
            DockLine::TaskManager => Some(GLYPH_TASK_MANAGER),
            DockLine::Settings => Some(GLYPH_SETTINGS),
            DockLine::Pause(paused) => Some(if paused { GLYPH_PLAY } else { GLYPH_PAUSE }),
            DockLine::Autohide(on) => Some(if on { GLYPH_UNPIN } else { GLYPH_PIN }),
            DockLine::WindowsTaskbar => Some(GLYPH_TASKBAR),
            DockLine::Restart => Some(GLYPH_REFRESH),
            DockLine::Quit => Some(GLYPH_CLOSE),
        }
    }

    fn cmd(self) -> MenuCmd {
        match self {
            DockLine::Update => MenuCmd::Run(TrayCommand::Update),
            DockLine::TaskManager => MenuCmd::TaskManager,
            DockLine::Settings => MenuCmd::Run(TrayCommand::OpenSettings),
            DockLine::Pause(_) => MenuCmd::Run(TrayCommand::TogglePause),
            DockLine::Autohide(on) => MenuCmd::SetAutohide(on),
            DockLine::WindowsTaskbar => MenuCmd::Run(TrayCommand::ShowWindowsTaskbar),
            DockLine::Restart => MenuCmd::Run(TrayCommand::Restart),
            DockLine::Quit => MenuCmd::Run(TrayCommand::Quit),
        }
    }
}

/// The dock menu's lines, top to bottom: a ready update first, Task Manager,
/// then Settings and Pause, auto-hide, Windows' taskbar back while ours replaces
/// it, and Restart and Quit last.
fn dock_lines(paused: Option<bool>, hides: bool, windows_taskbar: bool, update: bool) -> Vec<DockLine> {
    let mut v = Vec::new();
    if update {
        v.push(DockLine::Update);
    }
    v.push(DockLine::TaskManager);
    v.push(DockLine::Settings);
    // Without a notch (this fork, `[island] enabled = false`) there is
    // nothing to pause or show.
    v.extend(paused.map(DockLine::Pause));
    v.push(DockLine::Autohide(!hides));
    if windows_taskbar {
        v.push(DockLine::WindowsTaskbar);
    }
    v.push(DockLine::Restart);
    v.push(DockLine::Quit);
    v
}

/// Whether "End task" is on in Windows (Settings, System, Advanced or For
/// developers). Newer Windows keeps it a key deeper than older.
fn windows_offers_end_task() -> bool {
    use crate::controls::registry::read_number;
    use windows::core::w;
    let name = w!("TaskbarEndTask");
    let now = read_number(w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings"), name);
    now.or_else(|| read_number(w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"), name)) == Some(1)
}

/// The programs to end, each once, from the app's windows' (process id,
/// program path). Never PixelPerch (`own`), and never Explorer: that would
/// take the desktop and taskbar down; its windows are closed instead.
fn to_end(running: &[(u32, &str)], own: u32) -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    for &(pid, exe) in running {
        let explorer = exe.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
        if pid != 0 && pid != own && !explorer && !v.contains(&pid) {
            v.push(pid);
        }
    }
    v
}

/// Ends a program the person asked to end. Fails quietly for ones running
/// as administrator.
fn end_program(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    unsafe {
        match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(h) => {
                if let Err(e) = TerminateProcess(h, 1) {
                    log::debug(&format!("taskbar: end task failed: {e}"));
                }
                let _ = CloseHandle(h);
            }
            Err(e) => log::debug(&format!("taskbar: end task not allowed: {e}")),
        }
    }
}

/// Where to look for an app's icon, best first: its pin, its app id, its
/// program. For our own windows the program comes first: its embedded icon
/// is always current, unlike the package's logo.
fn icon_order(pin: Option<String>, entry: Option<String>, exe: &str, own_exe: &str, window: Option<String>, custom: Option<String>) -> Vec<String> {
    let ours = !exe.is_empty() && exe.eq_ignore_ascii_case(own_exe);
    let mut v: Vec<String> = Vec::with_capacity(5);
    if ours {
        v.push(exe.to_string());
    }
    // A program with no icon inside: its window's own comes first (#49).
    v.extend(window.filter(|_| !ours));
    v.extend(pin);
    // An icon the app set on its window: after the pin, as Windows' taskbar
    // keeps a pinned app's icon (#63).
    v.extend(custom.filter(|_| !ours));
    v.extend(entry);
    if !ours {
        v.push(exe.to_string());
    }
    v
}

/// Whether an app's button shows its window's own icon: when its program
/// has none inside (#49), or when the app set another one on its window
/// (picked in its settings, or a web app's, #63). An app that names itself
/// with an app id (a packaged app, a browser) keeps the icon Windows shows
/// for that id, as Windows' taskbar does.
fn uses_window_icon(program_has_icon: bool, named: bool, custom: bool) -> bool {
    !program_has_icon || (custom && !named)
}

/// What opens a running window's app: a packaged app or a browser's web app
/// (#54) by its id, else its program.
fn window_launch(w: &TaskWindow) -> Option<String> {
    match w.aumid.as_deref() {
        Some(id) if id.contains('!') || tasks::is_web_app(id) => Some(pins::entry_for_window(w)),
        _ if !w.exe.is_empty() => Some(w.exe.clone()),
        _ => Some(pins::entry_for_window(w)).filter(|e| !e.is_empty()),
    }
}

/// What a menu line does. Apps are named by group key: the list may change
/// while the menu is up.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum MenuCmd {
    TogglePin(String),
    CloseAll(String),
    EndTask(String),
    Launch(String),
    Jump(JumpAction),
    Open(String),
    Run(TrayCommand),
    SetAutohide(bool),
    /// Start this program (one already running then shows itself).
    Start(String),
    /// Windows' Task Manager.
    TaskManager,
    /// Show this window, which its app hid in the tray.
    Show(isize),
    /// Type with this keyboard layout.
    Language(isize),
}

pub(super) struct MenuItem {
    kind: MenuRowKind,
    label: String,
    glyph: Option<char>,
    icon: Option<ID2D1Bitmap1>,
    /// The app in front, in the "more" list.
    bold: bool,
    cmd: Option<MenuCmd>,
    /// What the "x" at the line's end does, shown while the pointer is on
    /// the line (this fork: an app in the "more" list closes from there).
    close: Option<MenuCmd>,
}

impl MenuItem {
    fn item(label: String, glyph: Option<char>, icon: Option<ID2D1Bitmap1>, bold: bool, cmd: MenuCmd) -> Self {
        Self { kind: MenuRowKind::Item, label, glyph, icon, bold, cmd: Some(cmd), close: None }
    }

    fn header(label: String) -> Self {
        Self { kind: MenuRowKind::Header, label, glyph: None, icon: None, bold: false, cmd: None, close: None }
    }

    fn separator() -> Self {
        Self { kind: MenuRowKind::Separator, label: String::new(), glyph: None, icon: None, bold: false, cmd: None, close: None }
    }

    /// With an "x" at its end that does `cmd`.
    fn closing(mut self, cmd: Option<MenuCmd>) -> Self {
        self.close = cmd;
        self
    }
}

fn section_title(raw: &str) -> String {
    match raw {
        "Tasks" => tr("Tasks").to_string(),
        "Pinned" => tr("Pinned").to_string(),
        "Recent" => tr("Recent").to_string(),
        "Frequent" => tr("Frequent").to_string(),
        other => other.to_string(),
    }
}

pub(super) fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// An open flyout and what it shows.
pub(super) struct OpenFlyout {
    pub flyout: Flyout,
    /// The bar it hangs from, and its anchor (screen px).
    pub bar: usize,
    pub anchor: RectI,
    /// A windows flyout's windows, one per row.
    pub rows: Vec<isize>,
    /// A menu's lines.
    pub items: Vec<MenuItem>,
    pub menu_width: f32,
    pub hover: Option<RowHit>,
    /// Leave tracking is on.
    pub tracking: bool,
    /// The "^" flyout's icons, one per cell.
    pub tray: Vec<Icon>,
    /// How those cells are laid out.
    pub grid: Grid,
    /// The calendar popup's day and month (this fork, see `calpop`).
    pub cal: Option<CalPop>,
    /// The quick-settings popup's switches (this fork, see `quickbar`).
    pub quick: Option<QuickPop>,
    /// The music popup's track (this fork, see `musicbar`).
    pub music: Option<MusicPop>,
    /// The weather popup's report (this fork, see `weatherbar`).
    pub weather: Option<WeatherPop>,
}

impl OpenFlyout {
    /// The "^" flyout with `tray`'s icons.
    pub fn tray(flyout: Flyout, bar: usize, anchor: RectI, tray: Vec<Icon>, grid: Grid) -> OpenFlyout {
        OpenFlyout { flyout, bar, anchor, rows: Vec::new(), items: Vec::new(), menu_width: flyout::MENU_W, hover: None, tracking: false, tray, grid, cal: None, quick: None, music: None, weather: None }
    }

    /// The calendar popup showing `cal`.
    pub fn calendar(flyout: Flyout, bar: usize, anchor: RectI, cal: CalPop) -> OpenFlyout {
        OpenFlyout { cal: Some(cal), ..OpenFlyout::tray(flyout, bar, anchor, Vec::new(), Grid::SQUARE) }
    }

    /// The quick-settings popup showing `quick`.
    pub fn quick(flyout: Flyout, bar: usize, anchor: RectI, quick: QuickPop) -> OpenFlyout {
        OpenFlyout { quick: Some(quick), ..OpenFlyout::tray(flyout, bar, anchor, Vec::new(), Grid::SQUARE) }
    }

    /// The music popup showing `music`.
    pub fn music(flyout: Flyout, bar: usize, anchor: RectI, music: MusicPop) -> OpenFlyout {
        OpenFlyout { music: Some(music), ..OpenFlyout::tray(flyout, bar, anchor, Vec::new(), Grid::SQUARE) }
    }

    /// The weather popup showing `weather`.
    pub fn weather(flyout: Flyout, bar: usize, anchor: RectI, weather: WeatherPop) -> OpenFlyout {
        OpenFlyout { weather: Some(weather), ..OpenFlyout::tray(flyout, bar, anchor, Vec::new(), Grid::SQUARE) }
    }

    fn is_menu(&self) -> bool {
        matches!(self.flyout.kind, FlyoutKind::Menu(_))
    }

    /// The "^" flyout's cells: as many to a row as it was made wide for.
    pub(super) fn tray_cells(&self) -> Vec<RectF> {
        self.grid.cells(self.tray.len(), self.grid.cols(self.flyout.size.0))
    }

    pub(super) fn is_overflow(&self) -> bool {
        self.flyout.kind == FlyoutKind::TrayOverflow
    }

    /// What is under a point (DIP), and the part a hover lights up.
    fn hit(&self, x: f32, y: f32) -> Option<(RowHit, RectF)> {
        if self.is_overflow() {
            let cells = self.tray_cells();
            let i = flyout::menu_hit(&cells, x, y)?;
            return Some((RowHit::Open(i), cells[i]));
        }
        if self.is_menu() {
            let kinds: Vec<MenuRowKind> = self.items.iter().map(|it| it.kind).collect();
            let (rows, _) = flyout::menu_layout(&kinds, self.menu_width);
            let i = flyout::menu_hit_kinds(&rows, &kinds, x, y)?;
            return flyout::menu_line_hit(&rows, i, self.items[i].close.is_some(), x);
        }
        let rows = flyout::row_rects(self.rows.len(), flyout::LIST_W);
        let h = flyout::row_hit(&rows, x, y)?;
        Some((h, flyout::hit_rect(&rows, h)?))
    }
}

impl Host {
    /// One button per app, for a bar at `scale`.
    pub(super) fn task_cells(&mut self, i: usize) -> Vec<TaskCell> {
        let scale = self.bars[i].monitor.scale;
        // Icons set larger are fetched that large, and so is the picture
        // they grow into under the pointer (this fork).
        let k = self.bars[i].icons();
        let px = icons::dock_icon_px(ICON, k, scale);
        let large_px = LARGE_PX.max(icons::native_icon_px(ICON * 2.0, scale)).max((ICON * k * (1.0 + GROWTH) * scale).ceil() as i32);
        let active = self.tasks.active();
        let groups = self.bar_groups(i);
        let mut out = Vec::with_capacity(groups.len());
        for g in &groups {
            let sources = self.icon_sources(g);
            let icon = self.icons.get(&self.dev, &g.key, &sources, px);
            let large = if self.cfg.zoom { self.icons.get_zoom(&self.dev, &g.key, &sources, px, large_px) } else { None };
            out.push(TaskCell {
                icon,
                large,
                badge: if self.cfg.badges { badges::mark(self.badges.count(&self.app_ids(g)), g.flashing) } else { None },
                running: !g.windows.is_empty(),
                active: active.is_some_and(|a| g.windows.contains(&a)),
                flashing: g.flashing,
            });
        }
        out
    }

    /// Whether each dock shows only its own screen's windows.
    pub(super) fn apart(&self) -> bool {
        self.cfg.apps == BarApps::Screen && self.docks() > 1
    }

    /// The apps dock `i` shows, in order (a button's number is its index).
    pub(super) fn bar_groups(&self, i: usize) -> Vec<Group> {
        if !self.apart() {
            return self.tasks.groups().to_vec();
        }
        let id = &self.bars[i].monitor.id;
        // The pins are the main screen's; another screen's dock shows only
        // what is open on it.
        let main = self.main_bar().is_none_or(|m| self.bars[m].monitor.id == *id);
        // A window not placed yet shows everywhere rather than nowhere.
        tasks::on_screen(self.tasks.groups(), main, |w| self.screens.get(&w).is_none_or(|s| s == id))
    }

    /// The ids (lower case) an app's notifications can carry.
    pub(super) fn app_ids(&self, g: &Group) -> Vec<String> {
        let pin = self.pin_entry(g).and_then(|e| match pins::pin_target(&e) {
            PinTarget::App(id) => Some(id),
            PinTarget::Path(_) => None,
        });
        let windows = g.windows.iter().filter_map(|h| self.tasks.window(*h)?.aumid.clone());
        windows.chain(pin).chain([g.key.clone()]).map(|s| s.to_lowercase()).collect()
    }

    /// The app in front has shown what it had to say.
    pub(super) fn saw_active(&mut self) {
        let g = self.tasks.active().and_then(|a| self.tasks.group_of(a)).map(|k| self.tasks.groups()[k].clone());
        if let Some(g) = g {
            let ids = self.app_ids(&g);
            self.badges.saw(&ids);
        }
    }

    /// Win and a digit: app `n`, on the main dock.
    pub(super) fn on_number(&mut self, n: usize, new_window: bool) {
        let Some(i) = self.main_bar() else { return };
        let Some(g) = self.bar_groups(i).get(n).cloned() else { return };
        self.close_peek();
        match tasks::number_action(&g, self.tasks.active()) {
            _ if new_window => self.launch_group(&g),
            TaskClick::Launch | TaskClick::Choose => self.launch_group(&g),
            TaskClick::Activate(h) => winwatch::activate(h),
            TaskClick::Minimize(h) => winwatch::minimize(h),
        }
    }

    fn pin_entry(&self, g: &Group) -> Option<String> {
        let slot = g.pin?;
        self.cfg.pinned.as_ref()?.get(slot).cloned()
    }

    pub(super) fn first_window(&self, g: &Group) -> Option<&TaskWindow> {
        g.windows.first().and_then(|h| self.tasks.window(*h))
    }

    /// Where an app's icon can come from, best first.
    fn icon_sources(&self, g: &Group) -> Vec<String> {
        let own = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        match self.first_window(g) {
            Some(w) => {
                let has_icon = icons::has_icon(&w.exe);
                let named = w.aumid.as_deref().is_some_and(|id| !tasks::is_web_app(id));
                let custom = if has_icon && !named { icons::custom_window_icon(w.hwnd, &w.exe) } else { None };
                let window = (!has_icon).then(|| icons::window_source(w.hwnd));
                let custom = custom.filter(|_| uses_window_icon(has_icon, named, true)).map(|icon| icons::custom_source(w.hwnd, icon));
                let mut v = icon_order(self.pin_entry(g), Some(pins::entry_for_window(w)), &w.exe, &own, window, custom);
                // A packaged web app Windows has no icon for: its window's,
                // before the browser's (this fork).
                if tasks::is_packaged_web_app(w)
                    && let Some(icon) = icons::custom_window_icon(w.hwnd, &w.exe)
                {
                    v.insert(v.len().saturating_sub(1), icons::custom_source(w.hwnd, icon));
                }
                // As on Windows: the icon the window asks for (a browser
                // profile's, with its picture), unless it's under a pin. A
                // web app's from a program is only its browser's.
                let browsers = |icon: &str| tasks::is_web_window(w) && icon.to_lowercase().ends_with(".exe");
                if let Some(icon) = self.own_relaunch(g).and_then(relaunch::icon).filter(|i| !browsers(i)) {
                    v.insert(0, icon);
                }
                v
            }
            None => self.pin_entry(g).into_iter().collect(),
        }
    }

    /// The window whose own icon, name and command the button takes, as on
    /// Windows' taskbar: an unpinned app's first window, when it names its
    /// own app id (they come with one).
    fn own_relaunch(&self, g: &Group) -> Option<isize> {
        let w = self.first_window(g).filter(|_| g.pin.is_none())?;
        w.aumid.as_ref().filter(|a| !a.is_empty()).map(|_| w.hwnd)
    }

    /// What opens the app (and what pinning it saves): its pin, else its
    /// packaged app id, else its program.
    pub(super) fn launch_entry(&self, g: &Group) -> Option<String> {
        if let Some(e) = self.pin_entry(g) {
            return Some(e);
        }
        window_launch(self.first_window(g)?)
    }

    /// The app's name as Start shows it, else its window's title, else its
    /// program's.
    fn group_name(&self, g: &Group) -> String {
        if let Some(name) = self.own_relaunch(g).and_then(|h| relaunch::of_window(h)?.1) {
            return name;
        }
        let shell = self
            .pin_entry(g)
            .into_iter()
            .chain(self.first_window(g).map(pins::entry_for_window))
            .filter(|e| matches!(pins::pin_target(e), PinTarget::App(_)) || e.to_lowercase().ends_with(".lnk"))
            .find_map(|e| icons::shell_name(&e));
        shell
            .or_else(|| self.first_window(g).map(|w| w.title.clone()).filter(|t| !t.is_empty()))
            .or_else(|| self.pin_entry(g).and_then(|e| icons::shell_name(&e)))
            .or_else(|| self.first_window(g).and_then(|w| std::path::Path::new(&w.exe).file_stem().map(|s| s.to_string_lossy().into_owned())))
            .unwrap_or_else(|| g.key.clone())
    }

    /// The application's own display name for the menu's launch row (never a
    /// document or channel window title).
    fn app_menu_name(&self, g: &Group) -> String {
        if let Some(name) = self.own_relaunch(g).and_then(|h| relaunch::of_window(h)?.1) {
            return name;
        }
        let shell = self
            .pin_entry(g)
            .into_iter()
            .chain(self.first_window(g).map(pins::entry_for_window))
            .filter(|e| matches!(pins::pin_target(e), PinTarget::App(_)) || e.to_lowercase().ends_with(".lnk"))
            .find_map(|e| icons::shell_name(&e));
        let exe = self
            .first_window(g)
            .map(|w| w.exe.clone())
            .filter(|e| !e.is_empty())
            .or_else(|| self.pin_entry(g).and_then(|e| pins::keys_for(&e).exe));
        shell
            .or_else(|| exe.as_deref().and_then(crate::taskmgr::sys::file_description))
            .or_else(|| exe.as_deref().and_then(|p| std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned())))
            .unwrap_or_else(|| self.group_name(g))
    }

    /// A left click on app `g` (anchor: its button on screen, for the
    /// windows flyout).
    pub(super) fn click_task(&mut self, i: usize, g: usize, anchor: Option<RectI>) {
        let Some(group) = self.bar_groups(i).get(g).cloned() else { return };
        match click_action(&group, self.tasks.active(), winwatch::is_minimised) {
            TaskClick::Launch => self.launch_group(&group),
            TaskClick::Activate(h) => winwatch::activate(h),
            TaskClick::Minimize(h) => winwatch::minimize(h),
            TaskClick::Choose => {
                // More windows than fit as previews are listed instead.
                if let Some(a) = anchor
                    && !(g < self.bars[i].shown_tasks() && self.show_peek(i, g))
                {
                    self.toggle_windows_flyout(i, &group.key, a);
                }
            }
        }
    }

    /// Opens the app (a new window when it's running), or opens Settings
    /// when the button belongs to PixelPerch itself (#223).
    pub(super) fn launch_group(&self, g: &Group) {
        let (own_exe, own_aumid) = own_identity();
        let pin_keys = self.pin_entry(g).map(|e| pins::keys_for(&e));
        if is_own_group(pin_keys.as_ref(), self.first_window(g), own_exe, own_aumid.as_deref()) {
            self.tx.send(AppEvent::Run(TrayCommand::OpenSettings));
            return;
        }
        // A window that says how it's reopened (a browser: in its profile).
        if let Some((l, _)) = self.own_relaunch(g).and_then(relaunch::of_window)
            && relaunch::open(&l)
        {
            return;
        }
        let Some(e) = self.launch_entry(g) else { return };
        if !pins::launch(&e)
            && let Some(w) = self.first_window(g)
            && !w.exe.is_empty()
            && w.exe != e
        {
            pins::launch(&w.exe);
        }
    }

    /// Right click on app `g`: Jump List (if any), launch new window, pin or
    /// unpin, and close its windows.
    pub(super) fn task_menu(&mut self, i: usize, g: usize) {
        let Some(group) = self.bar_groups(i).get(g).cloned() else { return };
        let key = group.key.clone();
        let jl = jumplist::load_for_group(self.first_window(&group), self.pin_entry(&group).as_deref());
        // The icons have their own time: a slow list doesn't take it.
        let deadline = std::time::Instant::now() + jumplist::LOAD_BUDGET;
        let anchor = self.bars[i].part_on_screen(BarHit::Task(g));
        let base_lines = task_lines(group.pin.is_some(), group.windows.len(), windows_offers_end_task());
        let fixed_items = 1 + base_lines.len();
        let section_meta: Vec<(usize, bool, bool)> = jl
            .sections
            .iter()
            .map(|s| (s.items.len(), s.title == "Tasks", !s.title.is_empty()))
            .collect();
        let keep = if let Some(a) = anchor {
            let max_h = flyout::menu_max_height(a, self.bars[i].monitor.rect, self.bars[i].monitor.scale, self.bars[i].side);
            flyout::fit_jump_sections(&section_meta, fixed_items, max_h)
        } else {
            section_meta.iter().map(|s| s.0).collect()
        };
        let fitted: Vec<_> = jl
            .sections
            .into_iter()
            .zip(keep)
            .filter_map(|(mut s, k)| {
                if k == 0 {
                    return None;
                }
                s.items.truncate(k);
                Some(s)
            })
            .collect();
        let has_jump = !fitted.is_empty();
        let icon_px = icons::native_icon_px(MENU_ICON, self.bars[i].monitor.scale);
        let app_icon = self.icons.get(&self.dev, &group.key, &self.icon_sources(&group), icon_px);

        let mut items = Vec::new();
        for (idx, section) in fitted.into_iter().enumerate() {
            if idx > 0 {
                items.push(MenuItem::separator());
            }
            if !section.title.is_empty() {
                items.push(MenuItem::header(section_title(&section.title)));
            }
            for item in section.items {
                let icon = if std::time::Instant::now() < deadline {
                    jumplist::load_item_icon(&self.dev, &item, icon_px).or_else(|| app_icon.clone())
                } else {
                    app_icon.clone()
                };
                items.push(MenuItem::item(item.label, None, icon, false, MenuCmd::Jump(item.action)));
            }
        }
        if has_jump {
            items.push(MenuItem::separator());
        }
        items.push(MenuItem::item(self.app_menu_name(&group), None, app_icon, false, MenuCmd::Launch(key.clone())));
        for l in base_lines {
            let cmd = match l {
                TaskLine::Pin | TaskLine::Unpin => MenuCmd::TogglePin(key.clone()),
                TaskLine::CloseOne | TaskLine::CloseAll => MenuCmd::CloseAll(key.clone()),
                TaskLine::EndTask => MenuCmd::EndTask(key.clone()),
            };
            items.push(MenuItem::item(tr(l.label()).to_string(), Some(l.glyph()), None, false, cmd));
        }

        let width = if has_jump { flyout::MENU_TASK_W } else { flyout::MENU_W };
        self.toggle_menu(i, MenuOf::Task(key), items, anchor, width);
    }

    /// The apps that didn't fit, with their icons; picking one acts like a
    /// click on it.
    pub(super) fn more_menu(&mut self, i: usize) {
        let items = self.more_items(i);
        if items.is_empty() {
            return;
        }
        let anchor = self.bars[i].part_on_screen(BarHit::More);
        self.toggle_menu(i, MenuOf::More, items, anchor, flyout::MENU_W);
    }

    /// The lines of the "more" list. An app with a window has an "x" at
    /// its line's end that closes its windows (this fork).
    fn more_items(&mut self, i: usize) -> Vec<MenuItem> {
        let shown = self.bars[i].shown_tasks();
        let hidden: Vec<Group> = self.bar_groups(i).into_iter().skip(shown).collect();
        let px = icons::native_icon_px(MENU_ICON, self.bars[i].monitor.scale);
        let active = self.tasks.active();
        let mut items = Vec::with_capacity(hidden.len());
        for g in &hidden {
            let sources = self.icon_sources(g);
            let icon = self.icons.get(&self.dev, &g.key, &sources, px);
            let close = (!g.windows.is_empty()).then(|| MenuCmd::CloseAll(g.key.clone()));
            items.push(
                MenuItem::item(self.group_name(g), None, icon, active.is_some_and(|a| g.windows.contains(&a)), MenuCmd::Open(g.key.clone()))
                    .closing(close),
            );
        }
        items
    }

    /// Keeps the open "more" list in step with the apps that don't fit:
    /// one closed from it leaves the list, which stays up for the next.
    fn refresh_more(&mut self, i: usize) {
        let items = if i < self.bars.len() { self.more_items(i) } else { Vec::new() };
        let anchor = self.bars.get(i).and_then(|b| b.part_on_screen(BarHit::More));
        let (Some(anchor), false) = (anchor, items.is_empty()) else {
            self.close_flyout();
            return;
        };
        let Some(f) = self.flyout.as_mut() else { return };
        if f.items.len() == items.len() && f.anchor == anchor {
            f.items = items;
            self.redraw_menu();
        } else {
            // Another height: a new list in its place.
            self.show_menu(i, FlyoutKind::Menu(MenuOf::More), items, anchor, flyout::MENU_W);
        }
    }

    /// Draws the open menu again when its lines can show an "x": that one
    /// is on the line under the pointer only.
    fn redraw_menu(&self) {
        if let Some(f) = self.flyout.as_ref().filter(|f| f.is_menu() && f.items.iter().any(|it| it.close.is_some())) {
            self.draw_menu(f);
        }
    }

    /// The keyboard languages, the one in use in bold; picking one switches.
    pub(super) fn lang_menu(&mut self, i: usize) {
        // The menu takes the focus: the switch goes to the app in front now.
        let front = winwatch::foreground().filter(|h| !self.is_ours(*h)).or(self.front);
        self.lang_target = front.unwrap_or_default();
        let items = lang::rows(&lang::installed(), lang::current_hkl())
            .into_iter()
            .map(|(hkl, label, bold)| MenuItem::item(label, None, None, bold, MenuCmd::Language(hkl)))
            .collect();
        let anchor = self.bars[i].part_on_screen(BarHit::Lang);
        self.toggle_menu(i, MenuOf::Lang, items, anchor, flyout::MENU_W);
    }

    /// Right click on the dock itself, at (`x`, `y`) in bar `i` (client px).
    /// PixelPerch's own commands are here as well as on the tray icon, so the
    /// icon can be hidden without losing Settings, Pause, Restart and Quit.
    pub(super) fn dock_menu(&mut self, i: usize, x: i32, y: i32) {
        let hides = self.cfg.hiding() != BarHide::Off;
        let update = matches!(crate::update::status(), crate::update::Status::Ready(_));
        let items = dock_lines(super::notch_paused(), hides, super::enabled(), update)
            .into_iter()
            .map(|l| MenuItem::item(tr(l.label()).into(), l.glyph(), None, l == DockLine::Update, l.cmd()))
            .collect();
        let b = &self.bars[i];
        let anchor = geometry::pointer_anchor(b.frame(), b.rect.left + x, b.rect.top + y, b.side.is_vertical());
        self.toggle_menu(i, MenuOf::Dock, items, Some(anchor), flyout::MENU_W);
    }

    /// Right click on a tray icon whose app can't be reached for its own menu.
    pub(super) fn silent_menu(&mut self, i: usize, icon: &Icon, anchor: Option<RectI>) {
        let cmd = super::traybar::away_window(icon).map_or_else(|| MenuCmd::Start(super::traybar::opens_with(icon)), MenuCmd::Show);
        let open = MenuItem::item(tr("Open").into(), Some(GLYPH_OPEN), None, false, cmd);
        self.toggle_menu(i, MenuOf::Tray(icon.id), vec![open], anchor, flyout::MENU_W);
    }

    /// Opens a glass menu beside `anchor`, or closes it when it's already
    /// open (or only just closed).
    fn toggle_menu(&mut self, i: usize, of: MenuOf, items: Vec<MenuItem>, anchor: Option<RectI>, width: f32) {
        let Some(anchor) = anchor else { return };
        let kind = FlyoutKind::Menu(of);
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        self.show_menu(i, kind, items, anchor, width);
    }

    /// Puts a glass menu up beside `anchor`, in place of any flyout showing.
    fn show_menu(&mut self, i: usize, kind: FlyoutKind, items: Vec<MenuItem>, anchor: RectI, width: f32) {
        let kinds: Vec<MenuRowKind> = items.iter().map(|it| it.kind).collect();
        let (_, size) = flyout::menu_layout(&kinds, width);
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.side, size) {
            Ok(f) => {
                let open = OpenFlyout { flyout: f, bar: i, anchor, rows: Vec::new(), items, menu_width: width, hover: None, tracking: false, tray: Vec::new(), grid: Grid::SQUARE, cal: None, quick: None, music: None, weather: None };
                self.draw_menu(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar menu failed: {e}")),
        }
    }

    fn draw_menu(&self, f: &OpenFlyout) {
        let kinds: Vec<MenuRowKind> = f.items.iter().map(|it| it.kind).collect();
        let (rows, _) = flyout::menu_layout(&kinds, f.menu_width);
        let theme = &self.theme;
        let res = f.flyout.draw(&self.dev, &self.text, theme, |p| {
            for (k, (r, it)) in rows.iter().zip(&f.items).enumerate() {
                match it.kind {
                    MenuRowKind::Header => {
                        let st = TextStyle { size: HEADER_TEXT, weight: 600, color: theme.subtext, align: Align::Left, ..TextStyle::default() };
                        p.text(&it.label, RectF { x: r.x + ROW_INDENT, y: r.y + 3.0, w: r.w - 2.0 * ROW_INDENT, h: r.h - 3.0 }, &st);
                    }
                    MenuRowKind::Separator => {
                        let line = RectF { x: r.x + ROW_INDENT, y: r.y + (r.h - 1.0) / 2.0, w: r.w - 2.0 * ROW_INDENT, h: 1.0 };
                        p.round_rect(line, 0.0, Rgba(theme.text.0, theme.text.1, theme.text.2, SEP_ALPHA));
                    }
                    MenuRowKind::Item => {
                        let lead = RectF { x: r.x + ROW_INDENT, y: r.y + (r.h - MENU_ICON) / 2.0, w: MENU_ICON, h: MENU_ICON };
                        if let Some(bmp) = &it.icon {
                            p.crisp_image(bmp, lead);
                        } else if let Some(g) = it.glyph {
                            p.icon(g, lead, MENU_GLYPH, theme.text);
                        }
                        let st = TextStyle { size: ROW_TEXT, weight: if it.bold { 600 } else { 400 }, color: theme.text, align: Align::Left, ..TextStyle::default() };
                        let tx = lead.x + MENU_ICON + MENU_GAP;
                        // A line that can close keeps the room of its "x",
                        // which shows while the pointer is on the line.
                        let end = if it.close.is_some() { flyout::CLOSE_W } else { ROW_INDENT };
                        p.text(&it.label, RectF { x: tx, w: r.x + r.w - tx - end, ..*r }, &st);
                        if it.close.is_some() && f.hover.is_some_and(|h| h.row() == k) {
                            let close = RectF { x: r.x + r.w - flyout::CLOSE_W, w: flyout::CLOSE_W, ..*r };
                            p.icon(GLYPH_CLOSE, close, CLOSE_SIZE, theme.subtext);
                        }
                    }
                }
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar menu draw failed: {e}"));
        }
    }

    /// Saves one of the dock's settings; the change arrives with the config.
    pub(super) fn save(&self, key: &str, value: &str) {
        if let Err(e) = save_key("taskbar", key, value) {
            log::debug(&format!("taskbar: {e}"));
        }
    }

    /// Does what a menu line says.
    fn run_menu(&mut self, i: usize, cmd: MenuCmd) {
        let groups = self.bar_groups(i);
        let find = |key: &str| groups.iter().position(|g| g.key == key);
        match cmd {
            MenuCmd::TogglePin(key) => {
                if let Some(g) = find(&key) {
                    self.toggle_pin(&groups[g]);
                }
            }
            MenuCmd::CloseAll(key) => {
                if let Some(g) = find(&key) {
                    groups[g].windows.iter().for_each(|w| winwatch::close(*w));
                }
            }
            MenuCmd::EndTask(key) => {
                if let Some(g) = find(&key) {
                    self.end_task(&groups[g]);
                    self.sweep_tray_soon(self.bars[i].hwnd);
                }
            }
            MenuCmd::Launch(key) => {
                if let Some(g) = find(&key) {
                    self.launch_group(&groups[g]);
                }
            }
            MenuCmd::Jump(action) => {
                jumplist::launch_item(&action);
            }
            MenuCmd::Open(key) => {
                if let Some(g) = find(&key) {
                    let anchor = self.bars[i].part_on_screen(BarHit::More);
                    self.click_task(i, g, anchor);
                }
            }
            MenuCmd::Run(c) => self.tx.send(AppEvent::Run(c)),
            MenuCmd::Start(exe) => crate::controls::system::open(&exe),
            MenuCmd::TaskManager => crate::taskmgr::endtask::open_task_manager(),
            MenuCmd::Show(h) => winwatch::show_again(h),
            MenuCmd::SetAutohide(on) => self.save("autohide", if on { "true" } else { "false" }),
            MenuCmd::Language(hkl) => {
                lang::switch_to(self.lang_target, hkl);
                // The app takes it a moment later; the label follows then.
                unsafe {
                    SetTimer(Some(self.bars[i].hwnd), TIMER_LANG, LANG_MS, None);
                }
            }
        }
    }

    /// Ends the app's programs; Explorer's windows are only closed.
    fn end_task(&self, g: &Group) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Threading::GetCurrentProcessId;
        use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        let running: Vec<(u32, &str, isize)> = g
            .windows
            .iter()
            .map(|&h| {
                let mut pid = 0u32;
                unsafe {
                    GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid));
                }
                (pid, self.tasks.window(h).map_or("", |w| w.exe.as_str()), h)
            })
            .collect();
        let pids: Vec<(u32, &str)> = running.iter().map(|&(p, e, _)| (p, e)).collect();
        let ending = to_end(&pids, unsafe { GetCurrentProcessId() });
        for &(pid, _, h) in &running {
            if !ending.contains(&pid) {
                winwatch::close(h);
            }
        }
        ending.into_iter().for_each(end_program);
    }

    fn toggle_pin(&mut self, g: &Group) {
        let list = self.cfg.pinned.clone().unwrap_or_default();
        let unpinned = g.pin.and_then(|slot| list.get(slot).cloned());
        let new = match g.pin {
            Some(slot) => pins::pinned_without(&list, slot),
            None => match self.launch_entry(g) {
                Some(e) => pins::pinned_with(&list, &e),
                None => return,
            },
        };
        self.set_pinned(new);
        // Off Windows' own taskbar too, or Start still offers to unpin it (#38).
        if let Some(entry) = unpinned {
            let done = pins::unpin_from_windows(&entry);
            log::debug(&format!("taskbar: unpinned in Windows too: {done}"));
        }
    }

    /// Saves the pins and shows them at once (the config reload that
    /// follows then changes nothing).
    pub(super) fn set_pinned(&mut self, list: Vec<String>) {
        if let Err(e) = save_key("taskbar", "pinned", &toml_array(&list)) {
            log::debug(&format!("taskbar: {e}"));
            return;
        }
        self.cfg.pinned = Some(list);
        self.load_pins();
        self.redraw_all();
    }

    fn group_windows(&self, key: &str) -> Vec<isize> {
        self.tasks.groups().iter().find(|g| g.key == key).map(|g| g.windows.iter().take(MAX_ROWS).copied().collect()).unwrap_or_default()
    }

    /// A click on an app with several windows: opens its list, or closes it
    /// when it's already open (or only just closed).
    fn toggle_windows_flyout(&mut self, i: usize, key: &str, anchor: RectI) {
        let kind = FlyoutKind::Windows(key.to_string());
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if flyout::should_reopen(last, &kind, now_ms()) {
            self.show_windows_flyout(i, key, anchor);
        }
    }

    /// Opens (or replaces) the windows list of app `key`.
    fn show_windows_flyout(&mut self, i: usize, key: &str, anchor: RectI) {
        let rows = self.group_windows(key);
        if rows.is_empty() {
            self.close_flyout();
            return;
        }
        let size = (flyout::LIST_W, flyout::list_height(rows.len()));
        let kind = FlyoutKind::Windows(key.to_string());
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.side, size) {
            Ok(f) => {
                let open = OpenFlyout { flyout: f, bar: i, anchor, rows, items: Vec::new(), menu_width: flyout::MENU_W, hover: None, tracking: false, tray: Vec::new(), grid: Grid::SQUARE, cal: None, quick: None, music: None, weather: None };
                self.draw_windows_flyout(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar flyout failed: {e}")),
        }
    }

    fn draw_windows_flyout(&self, f: &OpenFlyout) {
        let rows = flyout::row_rects(f.rows.len(), flyout::LIST_W);
        let active = self.tasks.active();
        let items: Vec<(String, bool)> =
            f.rows.iter().map(|h| (self.tasks.window(*h).map(|w| w.title.clone()).unwrap_or_default(), Some(*h) == active)).collect();
        let theme = &self.theme;
        let res = f.flyout.draw(&self.dev, &self.text, theme, |p| {
            for (r, (title, front)) in rows.iter().zip(&items) {
                let st = TextStyle {
                    size: ROW_TEXT,
                    weight: if *front { 600 } else { 400 },
                    color: theme.text,
                    align: Align::Left,
                    ..TextStyle::default()
                };
                let text = RectF { x: r.x + ROW_INDENT, w: r.w - ROW_INDENT - flyout::CLOSE_W, ..*r };
                p.text(if title.is_empty() { tr("Untitled window") } else { title }, text, &st);
                let close = RectF { x: r.x + r.w - flyout::CLOSE_W, w: flyout::CLOSE_W, ..*r };
                p.icon(GLYPH_CLOSE, close, CLOSE_SIZE, theme.subtext);
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar flyout draw failed: {e}"));
        }
    }

    /// The tip of app button `g`: its window's title, or how many it has.
    pub(super) fn task_tip(&self, i: usize, g: usize) -> String {
        let Some(group) = self.bar_groups(i).get(g).cloned() else { return String::new() };
        let name = self.group_name(&group);
        match group.windows.as_slice() {
            [] => name,
            [one] => self.tasks.window(*one).map(|w| w.title.clone()).filter(|t| !t.is_empty()).unwrap_or(name),
            many => trf("{} — {} windows", &[&name, &many.len()]),
        }
    }

    /// Keeps an open windows list in step with the app's windows.
    pub(super) fn refresh_flyout(&mut self) {
        let Some(f) = &self.flyout else { return };
        if f.flyout.kind == FlyoutKind::Menu(MenuOf::More) {
            let i = f.bar;
            self.refresh_more(i);
            return;
        }
        let FlyoutKind::Windows(key) = &f.flyout.kind else { return };
        let rows = self.group_windows(key);
        if rows == f.rows {
            self.draw_windows_flyout(f);
        } else if rows.len() < 2 {
            // Nothing left to choose between.
            self.close_flyout();
        } else {
            let (i, anchor, key) = (f.bar, f.anchor, key.clone());
            self.show_windows_flyout(i, &key, anchor);
        }
    }

    /// Puts `open` up in place of any flyout showing (which fades away).
    pub(super) fn replace_flyout(&mut self, open: OpenFlyout) {
        if let Some(old) = self.flyout.replace(open) {
            self.fade(old.flyout);
        }
    }

    /// Closes the flyout, remembering it so a click on its button right
    /// after doesn't reopen it.
    pub(super) fn close_flyout(&mut self) {
        if let Some(f) = self.flyout.take() {
            let was_tray = f.is_overflow();
            let bar = f.bar;
            self.last_close = Some((f.flyout.kind.clone(), bar, now_ms()));
            self.fade(f.flyout);
            // The "^" points back into the screen.
            if was_tray && bar < self.bars.len() {
                self.redraw(bar);
            }
        }
    }

    /// Lets a closed flyout shrink and fade before its window goes.
    pub(super) fn fade(&mut self, f: Flyout) {
        f.fade_out();
        self.fading.push(f);
        if let Some(b) = self.bars.first() {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_FADE, flyout::FADE_MS, None);
            }
        }
    }

    /// The fade is over: the closed flyouts' windows go.
    /// Not during a drag: with the window that had the focus goes the
    /// pointer that is held, and the timer comes again.
    pub(super) fn drop_faded(&mut self) {
        if self.is_dragging() {
            return;
        }
        self.fading.clear();
        if let Some(b) = self.bars.first() {
            unsafe {
                let _ = KillTimer(Some(b.hwnd), TIMER_FADE);
            }
        }
    }

    /// Messages for the open flyout's window.
    pub(super) fn on_flyout(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        // The calendar popup has presses and a wheel of its own.
        if self.flyout.as_ref().is_some_and(|f| f.cal.is_some()) {
            return self.on_cal(msg, wp, lp);
        }
        // And the quick settings, the music and the weather.
        if self.flyout.as_ref().is_some_and(|f| f.quick.is_some()) {
            return self.on_quick(msg, wp, lp);
        }
        if self.flyout.as_ref().is_some_and(|f| f.music.is_some()) {
            return self.on_music(msg, wp, lp);
        }
        if self.flyout.as_ref().is_some_and(|f| f.weather.is_some()) {
            return self.on_weather_pop(msg, wp, lp);
        }
        let overflow = self.flyout.as_ref().is_some_and(OpenFlyout::is_overflow);
        let icon_at = |f: &OpenFlyout| {
            let (px, py) = point(lp);
            let (x, y) = f.flyout.to_dip(px, py);
            match f.hit(x, y) {
                Some((RowHit::Open(k), _)) => Some(k),
                _ => None,
            }
        };
        match msg {
            WM_LBUTTONDOWN if overflow => {
                let icon = self.flyout.as_ref().and_then(icon_at);
                self.flyout_press(icon, point(lp));
            }
            WM_MOUSEMOVE if overflow && wp.0 & MK_LBUTTON.0 as usize != 0 && self.flyout_press.is_some() => {
                let f = self.flyout.as_ref()?;
                let (hwnd, over) = (f.flyout.hwnd, icon_at(f));
                self.flyout_drag(hwnd, point(lp), over);
            }
            // The end of a drag isn't a click.
            WM_LBUTTONUP if overflow && self.flyout_release(true) => {}
            WM_CAPTURECHANGED if overflow => {
                self.flyout_release(false);
            }
            WM_MOUSEMOVE => {
                // The button came up where nobody told us.
                self.flyout_release(false);
                let f = self.flyout.as_mut()?;
                let (px, py) = point(lp);
                let (x, y) = f.flyout.to_dip(px, py);
                let found = f.hit(x, y);
                let hit = found.map(|(h, _)| h);
                if !f.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: f.flyout.hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    f.tracking = true;
                }
                if hit != f.hover {
                    let other_row = hit.map(RowHit::row) != f.hover.map(RowHit::row);
                    f.hover = hit;
                    f.flyout.show_hover(found.map(|(_, r)| r), &self.theme);
                    if other_row {
                        self.redraw_menu();
                    }
                }
            }
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                    self.redraw_menu();
                }
            }
            WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP if self.flyout.as_ref().is_some_and(OpenFlyout::is_overflow) => {
                self.overflow_click(msg, lp);
            }
            WM_LBUTTONUP => {
                let f = self.flyout.as_ref()?;
                let (px, py) = point(lp);
                let (x, y) = f.flyout.to_dip(px, py);
                let hit = f.hit(x, y).map(|(h, _)| h);
                if f.is_menu() {
                    let bar = f.bar;
                    match hit {
                        Some(RowHit::Open(k)) => {
                            if let Some(cmd) = f.items.get(k).and_then(|it| it.cmd.clone()) {
                                self.close_flyout();
                                self.run_menu(bar, cmd);
                            }
                        }
                        // The "x" at a line's end: the menu stays up for
                        // the next one (see `refresh_more`).
                        Some(RowHit::Close(k)) => {
                            if let Some(cmd) = f.items.get(k).and_then(|it| it.close.clone()) {
                                self.run_menu(bar, cmd);
                            }
                        }
                        None => {}
                    }
                    return Some(LRESULT(0));
                }
                match hit {
                    Some(RowHit::Open(r)) => {
                        // Activate first, while the flyout still holds the focus.
                        winwatch::activate(f.rows[r]);
                        self.close_flyout();
                    }
                    Some(RowHit::Close(r)) => winwatch::close(f.rows[r]),
                    None => {}
                }
            }
            WM_CLOSE => self.on_flyout_left(),
            WM_TIMER if wp.0 == TIMER_TRAY_MENU => self.on_tray_menu_timer(),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// `HSHELL_GETMINRECT`: a window is minimising; it animates into its
    /// app's button (or into "more"), on its own screen's dock if that has
    /// one for it.
    pub(super) fn min_rect(&self, lp: isize) -> LRESULT {
        let buttons = self.buttons_on_screen();
        answer_min_rect(lp, |hwnd| buttons.get(&hwnd).copied())
    }

    /// Where every window's button is on screen: on the dock of the screen
    /// the window is on, else on the first dock that has one for it.
    fn buttons_on_screen(&self) -> HashMap<isize, RectI> {
        let mut out = HashMap::new();
        for (i, bar) in self.bars.iter().enumerate().filter(|(_, b)| !b.piece.is_side()) {
            for (g, group) in self.bar_groups(i).iter().enumerate() {
                let part = if g < bar.shown_tasks() { BarHit::Task(g) } else { BarHit::More };
                let Some(r) = bar.part_on_screen(part) else { continue };
                for &w in &group.windows {
                    let home = self.screens.get(&w) == Some(&bar.monitor.id);
                    if home || !out.contains_key(&w) {
                        out.insert(w, r);
                    }
                }
            }
        }
        out
    }

    /// Keeps where the buttons are for `min_rect_noted`.
    pub(super) fn note_buttons(&self) {
        let now = self.buttons_on_screen();
        super::MIN_RECTS.with_borrow_mut(|m| *m = now);
    }

    /// Whether `h` is one of our own windows (their activation isn't a
    /// window change for the dock).
    pub(super) fn is_ours(&self, h: isize) -> bool {
        self.bars.iter().any(|b| b.hwnd.0 as isize == h)
            || self.peek.as_ref().is_some_and(|p| p.hwnd.0 as isize == h)
            || self.flyout.as_ref().is_some_and(|f| f.flyout.hwnd.0 as isize == h)
            || self.fading.iter().any(|f| f.hwnd.0 as isize == h)
    }
}

/// Answers `HSHELL_GETMINRECT` with the rectangle `find` has for the
/// window that is minimising; without one Windows is told nothing.
fn answer_min_rect(lp: isize, find: impl FnOnce(isize) -> Option<RectI>) -> LRESULT {
    let info = lp as *mut SHELLHOOKINFO;
    if info.is_null() {
        return LRESULT(0);
    }
    // SAFETY: for HSHELL_GETMINRECT, lParam is a SHELLHOOKINFO Windows
    // keeps alive for this call.
    let hwnd = unsafe { (*info).hwnd.0 as isize };
    let Some(r) = find(hwnd) else { return LRESULT(0) };
    // SAFETY: as above; the four numbers fit in the RECT they start.
    unsafe {
        (&raw mut (*info).rc).cast::<[i16; 4]>().write_unaligned(min_rect_words(r));
    }
    LRESULT(1)
}

/// A rectangle as Windows reads it from an answer to `HSHELL_GETMINRECT`:
/// left, top, right and bottom as four 16-bit numbers at the start of the
/// RECT, whatever the header says. Written as a RECT, a button at
/// (900, 1030) was read as the line from 900 to 1030 along the screen's top
/// edge: the window flew up there, or only faded when that line was empty.
fn min_rect_words(r: RectI) -> [i16; 4] {
    let word = |v: i32| v.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    [word(r.left), word(r.top), word(r.right), word(r.bottom)]
}

/// `HSHELL_GETMINRECT` while the host is busy: from where the buttons were
/// when the docks were last drawn (`Host::note_buttons`).
pub(super) fn min_rect_noted(lp: isize) -> LRESULT {
    answer_min_rect(lp, |hwnd| super::MIN_RECTS.with_borrow(|m| m.get(&hwnd).copied()))
}

fn own_identity() -> &'static (String, Option<String>) {
    static OWN: std::sync::OnceLock<(String, Option<String>)> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        (exe, winwatch::own_aumid())
    })
}

/// Whether a dock button's pin or open window belongs to this PixelPerch copy.
fn is_own_group(pin: Option<&PinKeys>, window: Option<&TaskWindow>, own_exe: &str, own_aumid: Option<&str>) -> bool {
    let own_win = TaskWindow { hwnd: 0, title: String::new(), aumid: own_aumid.map(str::to_string), exe: own_exe.to_string() };
    if pin.is_some_and(|p| matches_pin(&own_win, p)) {
        return true;
    }
    let own_pin = PinKeys { aumid: own_aumid.map(str::to_string), exe: (!own_exe.is_empty()).then(|| own_exe.to_string()) };
    window.is_some_and(|w| matches_pin(w, &own_pin))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_web_app_opens_as_itself_and_not_its_browser() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let win = |aumid: Option<&str>| TaskWindow { hwnd: 1, title: String::new(), aumid: aumid.map(String::from), exe: chrome.into() };
        assert_eq!(window_launch(&win(Some("Chrome._crx_abcdefghijklmnop"))), Some(r"shell:AppsFolder\Chrome._crx_abcdefghijklmnop".to_string()));
        assert_eq!(window_launch(&win(Some("Chrome"))), Some(chrome.to_string()));
        assert_eq!(window_launch(&win(None)), Some(chrome.to_string()));
    }

    use super::*;

    #[test]
    fn a_minimising_window_is_told_its_button_in_16_bit_numbers() {
        use windows::Win32::Foundation::{HWND, RECT};
        let button = RectI { left: 900, top: 1030, right: 948, bottom: 1078 };
        let mut info = SHELLHOOKINFO { hwnd: HWND(7 as *mut _), rc: RECT { left: -1, top: -1, right: -1, bottom: -1 } };
        let lp = &raw mut info as isize;
        assert_eq!(answer_min_rect(lp, |hwnd| (hwnd == 7).then_some(button)), LRESULT(1));
        // SAFETY: a RECT is 16 bytes of plain numbers.
        let read: [i16; 4] = unsafe { (&raw const info.rc).cast::<[i16; 4]>().read_unaligned() };
        assert_eq!(read, [900, 1030, 948, 1078]);

        // A window without a button: no answer, nothing written.
        let mut other = SHELLHOOKINFO { hwnd: HWND(8 as *mut _), rc: RECT { left: 1, top: 2, right: 3, bottom: 4 } };
        assert_eq!(answer_min_rect(&raw mut other as isize, |_| None), LRESULT(0));
        assert_eq!(other.rc, RECT { left: 1, top: 2, right: 3, bottom: 4 });

        // A screen left of or above the main one, and numbers out of reach.
        assert_eq!(min_rect_words(RectI { left: -1920, top: -40, right: -1872, bottom: 8 }), [-1920, -40, -1872, 8]);
        assert_eq!(min_rect_words(RectI { left: -40000, top: 0, right: 40000, bottom: 1 }), [i16::MIN, 0, i16::MAX, 1]);
    }

    #[test]
    fn our_own_windows_take_the_icon_from_our_program() {
        let own = r"E:\app\pixelperch.exe";
        let pkg = r"shell:AppsFolder\PixelPerch!App".to_string();
        // Someone else's app: pin, then its app id, then its program.
        assert_eq!(
            icon_order(Some("pin".into()), Some(pkg.clone()), r"C:\x.exe", own, None, None),
            ["pin".to_string(), pkg.clone(), r"C:\x.exe".to_string()]
        );
        // Ours (any letter case): the program first.
        assert_eq!(icon_order(None, Some(pkg), r"e:\APP\PixelPerch.exe", own, None, None)[0], r"e:\APP\PixelPerch.exe");
    }

    #[test]
    fn a_window_icon_is_used_when_the_program_has_none_or_the_app_picked_its_own() {
        // (program has an icon, app names itself with an id, window's icon differs)
        assert!(uses_window_icon(false, false, false), "Avalonia apps (#49)");
        assert!(uses_window_icon(true, false, true), "a custom or web app icon (#63)");
        assert!(!uses_window_icon(true, false, false), "the program's own is sharper");
        assert!(!uses_window_icon(true, true, true), "packaged apps and browsers keep their id's icon");
    }

    #[test]
    fn a_custom_window_icon_comes_after_the_pin_and_before_the_program() {
        // As Windows' taskbar: a pinned app keeps its pin's icon (#63).
        let own = r"E:\app\pixelperch.exe";
        let v = icon_order(Some("pin".into()), Some("entry".into()), r"C:\files.exe", own, None, Some("window:7:9".into()));
        assert_eq!(v, ["pin", "window:7:9", "entry", r"C:\files.exe"]);
        let v = icon_order(None, Some("entry".into()), r"C:\files.exe", own, None, Some("window:7:9".into()));
        assert_eq!(v[0], "window:7:9");
    }

    #[test]
    fn an_app_whose_program_has_no_icon_shows_its_windows_own() {
        // Avalonia apps set their icon on the window only (#49).
        let own = r"E:\app\pixelperch.exe";
        let v = icon_order(Some("pin".into()), Some("entry".into()), r"C:\game.exe", own, Some("window:7".into()), None);
        assert_eq!(v, ["window:7", "pin", "entry", r"C:\game.exe"]);
    }

    #[test]
    fn an_apps_menu_offers_pinning_and_closing_what_is_open() {
        assert_eq!(task_lines(false, 0, false), [TaskLine::Pin]);
        assert_eq!(task_lines(true, 1, false), [TaskLine::Unpin, TaskLine::CloseOne]);
        assert_eq!(task_lines(false, 3, false), [TaskLine::Pin, TaskLine::CloseAll]);
        assert_eq!((TaskLine::Unpin.label(), TaskLine::CloseAll.label()), ("Unpin from taskbar", "Close all windows"));
    }

    #[test]
    fn end_task_is_offered_only_when_windows_offers_it_and_something_runs() {
        assert_eq!(task_lines(false, 1, true), [TaskLine::Pin, TaskLine::CloseOne, TaskLine::EndTask]);
        assert_eq!(task_lines(true, 0, true), [TaskLine::Unpin], "nothing running to end");
        assert_eq!(TaskLine::EndTask.label(), "End task");
    }

    #[test]
    fn the_dock_menu_opens_windows_task_manager_like_windows_taskbar_does() {
        let lines = dock_lines(Some(false), true, true, false);
        assert_eq!(lines[0], DockLine::TaskManager);
        assert_eq!(DockLine::TaskManager.label(), "Task Manager");
        assert!(matches!(DockLine::TaskManager.cmd(), MenuCmd::TaskManager));
        // A ready update still comes first.
        assert_eq!(dock_lines(Some(false), true, true, true)[..2], [DockLine::Update, DockLine::TaskManager]);
    }

    #[test]
    fn the_dock_menu_keeps_pixelperchs_commands_for_a_hidden_tray_icon() {
        // No update ready, notch showing, auto-hide on, our bar replacing Windows'.
        assert_eq!(
            dock_lines(Some(false), true, true, false),
            [
                DockLine::TaskManager,
                DockLine::Settings,
                DockLine::Pause(false),
                DockLine::Autohide(false),
                DockLine::WindowsTaskbar,
                DockLine::Restart,
                DockLine::Quit
            ]
        );
        // A ready update goes first; a paused notch offers to show again.
        // Without a notch, nothing is said of one (this fork).
        assert_eq!(dock_lines(None, true, true, false), [DockLine::TaskManager, DockLine::Settings, DockLine::Autohide(false), DockLine::WindowsTaskbar, DockLine::Restart, DockLine::Quit]);
        let lines = dock_lines(Some(true), false, false, true);
        assert_eq!(lines[0], DockLine::Update);
        assert!(lines.contains(&DockLine::Pause(true)));
        assert!(lines.contains(&DockLine::Autohide(true)));
        // Windows' taskbar is offered only while ours replaces it.
        assert!(!lines.contains(&DockLine::WindowsTaskbar));
        assert_eq!((DockLine::Pause(true).label(), DockLine::Pause(false).label()), ("Show notch", "Pause notch"));
        // Settings, Restart and Quit are always there, Restart and Quit last.
        assert_eq!(lines[lines.len() - 2..], [DockLine::Restart, DockLine::Quit]);
    }

    #[test]
    fn end_task_never_ends_pixelperch_or_explorer_and_ends_each_program_once() {
        let running = [(10, "C:\\A\\app.exe"), (10, "C:\\A\\app.exe"), (11, "C:\\A\\app.exe"), (7, "C:\\Windows\\Explorer.EXE"), (5, "E:\\pp\\pixelperch.exe")];
        assert_eq!(to_end(&running, 5), [10, 11]);
    }

    #[test]
    fn pixelperchs_own_pin_or_window_is_recognised() {
        let own_exe = r"C:\Users\me\AppData\Local\Programs\PixelPerch\pixelperch.exe";
        let store_id = "Rover1218.PixelPerch_abc!PixelPerch";
        let exe_pin = PinKeys { aumid: None, exe: Some(own_exe.to_ascii_uppercase()) };
        let store_pin = PinKeys { aumid: Some(store_id.into()), exe: None };
        let other_pin = PinKeys { aumid: None, exe: Some(r"C:\Windows\notepad.exe".into()) };

        assert!(is_own_group(Some(&exe_pin), None, own_exe, None));
        assert!(is_own_group(Some(&store_pin), None, own_exe, Some(store_id)));
        assert!(!is_own_group(Some(&other_pin), None, own_exe, Some(store_id)));

        let own_win = TaskWindow { hwnd: 1, title: "PixelPier Settings".into(), aumid: None, exe: own_exe.into() };
        let other_win = TaskWindow { hwnd: 2, title: "Notepad".into(), aumid: None, exe: r"C:\Windows\notepad.exe".into() };
        assert!(is_own_group(None, Some(&own_win), own_exe, None));
        assert!(!is_own_group(None, Some(&other_win), own_exe, None));
    }
}
