//! The output devices for the quick-settings popup (`quickbar`, which lists
//! them under the volume): listed on a thread of their own (`ask_outputs`),
//! they come back as `AppEvent::AudioOutputs` and are kept for the list's
//! next opening, so it opens with something to show. The dock's own sound
//! popup, which this was the host's part of, is gone: the speaker is one of
//! the status group now.

use std::cell::RefCell;

use super::Host;
use super::soundpop;
use crate::controls::audio::{Audio, Output, set_default_output};
use crate::events::{AppEvent, EventSender};

thread_local! {
    /// The output devices as last listed: at the dock's start, whenever the
    /// speaker became another one, and each time the list opened.
    static OUTPUTS: RefCell<Vec<Output>> = const { RefCell::new(Vec::new()) };
}

/// Lists the output devices on a thread of its own; `AppEvent::AudioOutputs`
/// brings them.
fn ask_outputs(tx: EventSender) {
    crate::net::spawn("dock-outputs", move || {
        let outputs = Audio::new().map(|a| a.list_outputs()).unwrap_or_default();
        tx.send(AppEvent::AudioOutputs(outputs));
    });
}

/// The output devices as last listed.
pub(super) fn last_outputs() -> Vec<Output> {
    OUTPUTS.with_borrow(Vec::clone)
}

impl Host {
    /// Has the output devices listed, for the list's next opening. One may
    /// have been plugged in or taken away since: Windows only tells when
    /// the one in use changes.
    pub(super) fn ask_sound_devices(&self) {
        ask_outputs(self.tx.clone());
    }

    /// The output devices were listed: kept for the list's next opening,
    /// and the open one shows them.
    pub(super) fn on_outputs(&mut self, outputs: Vec<Output>) {
        OUTPUTS.with_borrow_mut(|o| o.clone_from(&outputs));
        self.show_outputs(soundpop::shown(outputs));
    }

    /// Device `id` plays from now on. Windows' word that the speaker is
    /// another one brings the list again.
    pub(super) fn use_output(&self, id: String) {
        let tx = self.tx.clone();
        crate::net::spawn("dock-output", move || {
            // Told why by `guard` when this Windows can't; the list then
            // says what plays in truth.
            if set_default_output(&id).ok().is_none() {
                ask_outputs(tx);
            }
        });
    }
}
