use std::collections::VecDeque;
use the_blockheads_tools_lib::game::{block::BlockBytes, coord::BlockCoord};

// Keeps track of previous and maybe future states.
// The undo and redo are reversible operations, see `Diff` trait.
pub struct DiffStack<D> {
    undos: VecDeque<D>,
    redos: VecDeque<D>,

    // FIFO, discard oldest diffs once the `undos` size exceeds the value if it is `Some`
    max_undos: Option<usize>,
}

impl<D> DiffStack<D> {
    pub fn new(max_undos: Option<usize>) -> Self {
        Self {
            undos: VecDeque::new(),
            redos: VecDeque::new(),

            max_undos,
        }
    }
}

pub trait Diff {
    type State;

    // say user replaced block at 123, 45 from stone to dirt, undo is change that from dirt to stone
    // i.e. backwards
    // must be idempotent
    fn undo(&self, state: &mut Self::State);

    // forwards
    // must be idempotent
    fn redo(&self, state: &mut Self::State);
}

impl<S, D: Diff<State = S>> DiffStack<D> {
    // ui needs to use this info to disable or enable the undo button
    pub fn can_undo(&self) -> bool {
        !self.undos.is_empty()
    }

    // same for redo
    pub fn can_redo(&self) -> bool {
        !self.redos.is_empty()
    }

    pub fn undo(&mut self, state: &mut S) {
        if let Some(diff) = self.undos.pop_back() {
            diff.undo(state);
            self.redos.push_back(diff);
        }
    }

    pub fn redo(&mut self, state: &mut S) {
        if let Some(diff) = self.redos.pop_back() {
            diff.redo(state);
            self.undos.push_back(diff);
        }
    }

    pub fn push(&mut self, diff: D, state: &mut S) {
        self.redos.clear();
        diff.redo(state);
        self.undos.push_back(diff);
        if let Some(max_undos) = self.max_undos
            && self.undos.len() > max_undos
        {
            self.undos.pop_front();
        }
    }
}

struct BlockDiff {
    pos: BlockCoord,
    prev: BlockBytes, // is this efficient? for 99% of the time it's just fg/bg/content type...
    next: BlockBytes,
}

// stores all diffs in a single draw, i.e. from mouse button down, to mouse botton up
pub struct DrawBlocksDiff {
    diffs: Vec<BlockDiff>,
}

// Amend a larger diff with some smaller diff.
pub trait Amend {}
