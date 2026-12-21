//! The dock's part of the tabs popup (this fork, step 6): the toolbox, a
//! button after Search, asks the app for it. The app owns the popup, as it
//! owns the tabs it shows (Clipboard, Tools...): two of a tab would each keep
//! a history of their own (see `app/docktabs.rs`).

use std::cell::Cell;

use super::Host;
use super::bar::BarHit;
use crate::events::AppEvent;

thread_local! {
    /// The popup would have a tab to show (`app::dock_has_tabs`): its
    /// button is on the dock only then.
    static ANY: Cell<bool> = const { Cell::new(true) };
}

/// Takes from the config whether there is a tab for the popup.
pub fn set_any(any: bool) {
    ANY.set(any);
}

pub fn any() -> bool {
    ANY.get()
}

impl Host {
    /// A click on the toolbox of bar `i`: the app opens the popup over the
    /// button, or closes it when it is open.
    pub(super) fn ask_tabs(&mut self, i: usize) {
        // Only one popup at a time: the dock's own make way.
        self.close_flyout();
        let bar = &self.bars[i];
        let anchor = bar.part_on_screen(BarHit::Tabs).unwrap_or_else(|| bar.frame());
        self.tx.send(AppEvent::DockTabs { anchor, monitor: bar.monitor.clone(), side: self.side });
    }
}
