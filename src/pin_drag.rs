//! 置顶's rows dragged into an order of their own (`fdl_core::pins`), as the tree's rows are
//! (`sidebar_drag`): a press opens the page unless it moves, the row lifts and follows the
//! pointer up and down, the others make room, and the drop writes the moved pin's key alone
//! (the first among pins from before 置顶 had an order places them all). One ⌘Z puts it back.

use crate::design::motion::{Fade, Spring};
use gpui::*;
use rustc_hash::FxHashMap;
use std::{cell::RefCell, rc::Rc};
use web_time::Instant;

pub(crate) const PITCH: f32 = crate::sidebar::ROW_H + crate::sidebar::ROW_GAP;

pub(crate) struct PinDrag {
    pub(crate) id: String,
    /// 置顶's order when it was picked up.
    pub(crate) order: Vec<String>,
    pub(crate) start: Point<Pixels>,
    pub(crate) at: Point<Pixels>,
    /// The pointer from the row's top left.
    pub(crate) offset: Point<Pixels>,
    pub(crate) left: Pixels,
    pub(crate) width: Pixels,
    pub(crate) started: bool,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) lift: Fade,
}

#[derive(Default)]
pub(crate) struct PinRows {
    pub active: Option<PinDrag>,
    /// Each row's place as laid out last frame (before it is moved aside), by id.
    pub(crate) laid: Rc<RefCell<FxHashMap<String, Bounds<Pixels>>>>,
    /// How far each row stands from its place: making room, or settling after a drop.
    pub(crate) springs: FxHashMap<String, Spring<1>>,
    pub(crate) last_frame: Option<Instant>,
}

/// Where the row picked up at `from` goes when its middle is at `y`, among rows whose
/// middles are `mids` (in order, its own included): before the first of the others below it.
pub(crate) fn slot(mids: &[f32], from: usize, y: f32) -> usize {
    mids.iter().enumerate().filter(|(i, m)| *i != from && **m < y).count()
}

/// How far row `i` moves aside while the one picked up at `from` is held over slot `to`.
pub(crate) fn aside(i: usize, from: usize, to: usize) -> f32 {
    if from < to && i > from && i <= to { -PITCH } else if to < from && i >= to && i < from { PITCH } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::{PITCH, aside, slot};

    #[test]
    fn a_held_pin_lands_where_its_middle_is() {
        let mids = [15., 45., 75., 105.];
        // picked up second, held over the fourth's middle and past it
        assert_eq!(slot(&mids, 1, 50.), 1);
        assert_eq!(slot(&mids, 1, 80.), 2);
        assert_eq!(slot(&mids, 1, 200.), 3);
        assert_eq!(slot(&mids, 3, 0.), 0);
        // the rows between make room, toward where it came from
        assert_eq!([0, 1, 2, 3].map(|i| aside(i, 1, 3)), [0., 0., -PITCH, -PITCH]);
        assert_eq!([0, 1, 2, 3].map(|i| aside(i, 3, 0)), [PITCH, PITCH, PITCH, 0.]);
    }
}
