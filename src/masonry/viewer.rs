//! A 瀑布流's picture viewer: the picture grows out of its card to fill the window as the
//! page dims behind it, and shrinks back into the card on closing (into the card it is on
//! then, if that one is in view; otherwise it fades). ← → slide the pictures past like a
//! strip, as does a sideways swipe; the zoom, pan and keys are the document lightbox's
//! (`editor::image`, its actions and their bindings), and so is the dark glass of its controls.

use super::Pic;
use crate::design::motion::Fade;
use gpui::*;
use std::rc::Rc;
use web_time::Instant;

/// Opening and closing: a stiff spring a touch under critical, about 0.15 s, so the picture
/// lands at once with the faintest give.
pub(crate) const OPEN: Fade = Fade::new(0., 1000., 60.);
/// The strip sliding to the next picture: critical, about 0.13 s.
pub(crate) const SLIDE: Fade = Fade::new(0., 1200., 69.);
/// The page behind, at its darkest.
pub(crate) const DIM: f32 = 0.88;
/// Room kept around a fitted picture: the sides, and above and below for the name and controls.
const MARGIN_X: f32 = 48.;
const MARGIN_TOP: f32 = 64.;
const MARGIN_BOTTOM: f32 = 92.;
/// A sideways swipe this long turns the page.
pub(crate) const SWIPE: f32 = 70.;

pub(crate) struct Viewer {
    pub(crate) pics: Rc<Vec<Pic>>,
    /// The pictures in the page's order (indices into `pics`), and the one shown.
    pub(crate) order: Rc<Vec<usize>>,
    pub(crate) ix: usize,
    pub(crate) open: Fade,
    pub(crate) closing: bool,
    /// Shrunk all the way back: the page takes it away before it draws its cards next, so the
    /// card shows again in the frame the viewer leaves (the cards are drawn before the viewer).
    pub(crate) ended: bool,
    /// The card it grew from, or shrinks to (window coordinates); none: it fades.
    pub(crate) from: Option<Bounds<Pixels>>,
    pub(crate) slide: Fade,
    /// The picture sliding away, and the side it leaves by (-1 left, 1 right).
    pub(crate) leaving: Option<(usize, f32)>,
    /// Over the fitted size, and the pan from the centre.
    pub(crate) zoom: f32,
    pub(crate) pan: (f32, f32),
    pub(crate) last: Instant,
    pub(crate) focus: FocusHandle,
    pub(crate) back: Option<FocusHandle>,
    pub(crate) press: Option<(Point<Pixels>, (f32, f32))>,
    pub(crate) moved: bool,
    pub(crate) swipe: (f32, Instant),
    /// The column width the cards decoded for: the card's own pixels are drawn under the
    /// larger ones until those come in.
    pub(crate) col: f32,
    /// The glass's colour now, on its way to the picture's (`glass`).
    pub(crate) tint: Option<Rgba>,
}

impl Viewer {
    pub(crate) fn pic(&self, ix: usize) -> &Pic { &self.pics[self.order[ix]] }
    /// The picture shown, then the next and the one before: decoded first, in that order.
    pub(crate) fn near(&self) -> Vec<&Pic> {
        [Some(self.ix), self.ix.checked_add(1).filter(|i| *i < self.order.len()), self.ix.checked_sub(1)].into_iter().flatten().map(|i| self.pic(i)).collect()
    }
    pub(crate) fn key(&self) -> SharedString { self.pic(self.ix).path.to_string_lossy().into_owned().into() }
    /// The card left empty under the viewer: the picture is out of it.
    pub(crate) fn hides(&self) -> Option<SharedString> { Some(self.key()) }
}

/// Pixel size of `p`, square when unknown.
fn dims(p: &Pic) -> (f32, f32) { if p.w == 0 || p.h == 0 { (1200., 1200.) } else { (p.w as f32, p.h as f32) } }

/// The scale that fits `p` in a `vw` × `vh` window, small pictures enlarged a little (as the
/// lightbox does), and the box it fills there.
pub(crate) fn fit(p: &Pic, vw: f32, vh: f32) -> (f32, [f32; 4]) {
    let (w, h) = dims(p);
    let cap: f32 = if w.min(h) < 400. { 2. } else if w.min(h) < 800. { 1.5 } else { 1. };
    let s = cap.min((vw - MARGIN_X * 2.).max(80.) / w).min((vh - MARGIN_TOP - MARGIN_BOTTOM).max(80.) / h);
    let (sw, sh) = (w * s, h * s);
    let cy = MARGIN_TOP + (vh - MARGIN_TOP - MARGIN_BOTTOM) / 2.;
    (s, [(vw - sw) / 2., cy - sh / 2., sw, sh])
}

/// The viewer's glass for a picture whose colours average `mean`: its hue, a little of its
/// saturation, kept dark so the white controls and the picture stand out on it.
pub(crate) fn glass(mean: Hsla) -> Rgba { hsla(mean.h, (mean.s * 0.85).min(0.42), 0.09 + 0.1 * mean.l, 1.).to_rgb() }

/// The long edge, in points, `p` is shown at fitted in a viewer `vw` × `vh`: what a card decodes
/// ahead under the pointer, so the viewer opens on it sharp.
pub(crate) fn shown_long(p: &Pic, vw: f32, vh: f32) -> f32 { let [_, _, w, h] = fit(p, vw, vh).1; w.max(h) }

pub(crate) fn lerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
pub(crate) fn rect(b: Bounds<Pixels>) -> [f32; 4] { [f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height)] }
