//! Whose size a terminal has when views of different sizes show it (`remote-1` §3.7).
//!
//! A terminal has one size. It is the computer's by default; a browser may ask for it, and
//! typing at the computer takes it back. Pure state: knows neither the clock nor the process.

use crate::TermSize;

/// A view on this computer: a pane of the interface or an attached terminal.
pub type LocalView = u64;
/// A browser's view of the terminal.
pub type RemoteView = u64;

/// Who decides the terminal's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Computer,
    Remote(RemoteView),
    /// Nothing on the computer shows the terminal and no browser asked for its size.
    None,
}

/// The size or its owner became another; the process is resized only if the size did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub size: TermSize,
    pub owner: Owner,
}

/// Decides one terminal's size.
#[derive(Debug)]
pub struct SizeArbiter {
    size: TermSize,
    owner: Owner,
    /// Views on this computer and their sizes; the one whose size counts comes last.
    local: Vec<(LocalView, TermSize)>,
}

impl SizeArbiter {
    /// A terminal that nothing shows yet.
    pub fn new(size: TermSize) -> Self {
        SizeArbiter {
            size,
            owner: Owner::None,
            local: Vec::new(),
        }
    }

    /// A view on this computer has this size; its first call says that it is there. Leaves the
    /// size alone while a browser has it: a larger window does not take it back.
    pub fn local_size(&mut self, view: LocalView, size: TermSize) -> Option<Change> {
        self.local.retain(|(v, _)| *v != view);
        self.local.push((view, size));
        match self.owner {
            Owner::Remote(_) => None,
            Owner::Computer | Owner::None => self.back_to_computer(),
        }
    }

    /// Someone typed in this view: the size returns to the computer, as that view has it.
    pub fn local_typed(&mut self, view: LocalView) -> Option<Change> {
        let Owner::Remote(_) = self.owner else {
            return None;
        };
        let at = self.local.iter().position(|(v, _)| *v == view)?;
        let typed_in = self.local.remove(at);
        self.local.push(typed_in);
        self.back_to_computer()
    }

    /// A view on this computer closed.
    pub fn local_left(&mut self, view: LocalView) -> Option<Change> {
        self.local.retain(|(v, _)| *v != view);
        match self.owner {
            Owner::Remote(_) => None,
            Owner::Computer | Owner::None => self.back_to_computer(),
        }
    }

    /// A browser asks for the size; the last one to ask has it.
    pub fn remote_claim(&mut self, view: RemoteView, size: TermSize) -> Option<Change> {
        self.settle(size, Owner::Remote(view))
    }

    /// A browser gives the size back, or stops showing the terminal.
    pub fn remote_release(&mut self, view: RemoteView) -> Option<Change> {
        if self.owner != Owner::Remote(view) {
            return None;
        }
        self.back_to_computer()
    }

    pub fn current(&self) -> (TermSize, &Owner) {
        (self.size, &self.owner)
    }

    fn back_to_computer(&mut self) -> Option<Change> {
        match self.local.last() {
            Some((_, size)) => self.settle(*size, Owner::Computer),
            None => self.settle(self.size, Owner::None),
        }
    }

    fn settle(&mut self, size: TermSize, owner: Owner) -> Option<Change> {
        if (self.size, self.owner) == (size, owner) {
            return None;
        }
        self.size = size;
        self.owner = owner;
        Some(Change { size, owner })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const DESK: TermSize = TermSize {
        cols: 120,
        rows: 40,
    };
    const PHONE: TermSize = TermSize { cols: 45, rows: 30 };
    const TABLET: TermSize = TermSize { cols: 90, rows: 35 };
    const START: TermSize = TermSize { cols: 80, rows: 24 };

    fn change(size: TermSize, owner: Owner) -> Option<Change> {
        Some(Change { size, owner })
    }

    /// A terminal shown in the computer's view 1.
    fn on_the_desk() -> SizeArbiter {
        let mut sizes = SizeArbiter::new(START);
        assert_eq!(sizes.local_size(1, DESK), change(DESK, Owner::Computer));
        sizes
    }

    #[test]
    fn ac_12_typing_at_the_computer_takes_the_size_back() {
        let mut sizes = on_the_desk();
        assert_eq!(sizes.local_typed(1), None, "the computer has it already");
        assert_eq!(
            sizes.remote_claim(7, PHONE),
            change(PHONE, Owner::Remote(7))
        );
        assert_eq!(sizes.local_typed(1), change(DESK, Owner::Computer));
        assert_eq!(sizes.current(), (DESK, &Owner::Computer));
    }

    #[test]
    fn ac_12_the_size_is_the_computers_until_a_browser_asks() {
        let mut sizes = on_the_desk();
        assert_eq!(sizes.current(), (DESK, &Owner::Computer));
        assert_eq!(sizes.remote_release(7), None, "it never had the size");
        assert_eq!(sizes.local_size(1, TABLET), change(TABLET, Owner::Computer));
    }

    #[test]
    fn ac_12_a_larger_window_does_not_take_the_size_back() {
        let mut sizes = on_the_desk();
        sizes.remote_claim(7, PHONE);
        let larger = TermSize {
            cols: 200,
            rows: 60,
        };
        assert_eq!(sizes.local_size(1, larger), None);
        assert_eq!(sizes.local_size(2, DESK), None, "nor does another view");
        assert_eq!(sizes.current(), (PHONE, &Owner::Remote(7)));
        assert_eq!(
            sizes.local_typed(1),
            change(larger, Owner::Computer),
            "the size of the view typed in, as it is now"
        );
    }

    #[test]
    fn ac_12_a_browser_that_gives_up_or_leaves_returns_the_size() {
        let mut sizes = on_the_desk();
        sizes.remote_claim(7, PHONE);
        assert_eq!(sizes.remote_release(7), change(DESK, Owner::Computer));
        assert_eq!(sizes.remote_release(7), None, "leaving after giving up");
    }

    #[test]
    fn ac_12_without_a_view_on_the_computer_nobody_owns_the_size() {
        let mut sizes = SizeArbiter::new(START);
        assert_eq!(sizes.current(), (START, &Owner::None));
        sizes.local_size(1, DESK);
        assert_eq!(sizes.local_left(1), change(DESK, Owner::None));
        assert_eq!(sizes.local_left(1), None);
        // A browser that sees this asks; when it leaves, nobody has the size again.
        assert_eq!(
            sizes.remote_claim(7, PHONE),
            change(PHONE, Owner::Remote(7))
        );
        assert_eq!(sizes.remote_release(7), change(PHONE, Owner::None));
        assert_eq!(sizes.local_size(2, DESK), change(DESK, Owner::Computer));
    }

    #[test]
    fn ac_12_the_browser_keeps_the_size_when_the_last_local_view_closes() {
        let mut sizes = on_the_desk();
        sizes.remote_claim(7, PHONE);
        assert_eq!(sizes.local_left(1), None);
        assert_eq!(sizes.local_typed(1), None, "a view that is gone");
        assert_eq!(sizes.remote_release(7), change(PHONE, Owner::None));
    }

    #[test]
    fn ac_12_the_last_browser_to_ask_has_the_size() {
        let mut sizes = on_the_desk();
        sizes.remote_claim(7, PHONE);
        assert_eq!(
            sizes.remote_claim(8, TABLET),
            change(TABLET, Owner::Remote(8))
        );
        assert_eq!(sizes.remote_release(7), None, "it lost the size before");
        assert_eq!(sizes.current(), (TABLET, &Owner::Remote(8)));
        assert_eq!(sizes.remote_release(8), change(DESK, Owner::Computer));
    }

    #[test]
    fn ac_12_nothing_changes_when_the_result_is_the_same() {
        let mut sizes = on_the_desk();
        assert_eq!(sizes.local_size(1, DESK), None);
        sizes.remote_claim(7, PHONE);
        assert_eq!(sizes.remote_claim(7, PHONE), None);
        assert_eq!(
            sizes.remote_claim(8, PHONE),
            change(PHONE, Owner::Remote(8)),
            "same size, but the other browser must learn that it lost it"
        );
    }

    #[test]
    fn the_last_resized_view_of_the_computer_counts_as_before() {
        let mut sizes = on_the_desk();
        assert_eq!(sizes.local_size(2, TABLET), change(TABLET, Owner::Computer));
        assert_eq!(sizes.local_typed(1), None, "typing moves nothing there");
        assert_eq!(sizes.local_left(1), None);
        sizes.local_size(1, DESK);
        assert_eq!(
            sizes.local_left(1),
            change(TABLET, Owner::Computer),
            "the view that is still there"
        );
    }
}
