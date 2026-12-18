//! The window's side of `sidebar_slide` (its `impl Workspace`): moved here from src/sidebar_slide.rs,
//! which keeps the feature's own types and logic.
use crate::app::Workspace;
use gpui::Window;
use web_time::Instant;
use crate::sidebar_slide::{Slide, reduce_motion};

impl Workspace {
    /// The sidebar is about to be shown or hidden by hand (`set_sidebar`).
    pub(crate) fn begin_slide(&mut self, open: bool) {
        if open == self.sidebar_open { return }
        let now = Instant::now();
        let from = self.slide.and_then(|s| s.out(now - s.since)).unwrap_or(if open { 0. } else { 1. });
        self.slide = (crate::prefs::motion_high() && !cfg!(mobile) && !reduce_motion()).then_some(Slide { open, from, since: now });
    }

    /// Each frame: how much of the sidebar shows while it slides; None at rest, in a phone-sized window (its drawer
    /// slides by itself) and when something else has shown or hidden it meanwhile.
    pub(crate) fn slide_out(&mut self, window: &mut Window) -> Option<f32> {
        let s = self.slide.filter(|s| s.open == self.sidebar_open && !self.drawer(window));
        let out = s.and_then(|s| s.out(s.since.elapsed()));
        if out.is_some() { window.request_animation_frame(); } else { self.slide = None; }
        out
    }
}
