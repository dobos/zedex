//! The blocks of a function while it is translated.
//!
//! A jump often leads to a place that is not written yet: at the beginning of
//! an `if`, nobody knows where its end will be. So a block gets a *label*
//! first, which is only a number. Jumps use the label, and the block is
//! written when its place in the function has come:
//!
//! ```text
//! end = add_label("end")          a number for later
//! end_block(... else end)         a jump to it
//! begin_block(end)                now it is written
//! ```
//!
//! In the end, labels become places on the list. Blocks that nothing leads to
//! are left out, such as the body of `while (false)`.

use std::collections::BTreeMap;

use crate::intermediate::{Block, End, Step};
use crate::messages::Place;

/// Blocks are those of one function, by their labels.
pub(super) struct Blocks {
    /// What is known about each label.
    labels: Vec<Label>,
    /// The blocks that have ended, with their labels, in the order in which
    /// they are written. Their ends have labels, too.
    written: Vec<(usize, Block)>,
    /// The block that is open. Nothing if the program never comes here.
    open: Option<(usize, Vec<Step>)>,
}

/// A label is a block that can be named before it is written.
struct Label {
    /// What the block is for. Others can have the same name.
    name: String,
    /// Whether something leads to it.
    is_used: bool,
}

impl Blocks {
    /// Build the first block and open it.
    ///
    /// # Returns
    /// The blocks.
    pub fn new() -> Self {
        let mut blocks = Self {
            labels: vec![],
            written: vec![],
            open: None,
        };
        let start = blocks.add_label("start");
        blocks.open = Some((start, vec![]));
        blocks
    }

    /// Check whether a block is open.
    ///
    /// # Returns
    /// False if the program never comes here, so that no steps are needed.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Add a label.
    ///
    /// # Arguments
    /// * `name` - What the block is for.
    ///
    /// # Returns
    /// The label.
    pub fn add_label(&mut self, name: &str) -> usize {
        self.labels.push(Label {
            name: name.to_string(),
            is_used: false,
        });
        self.labels.len() - 1
    }

    /// Notice that something will lead to a block that is written first.
    ///
    /// # Arguments
    /// * `label` - The label of the block, such as the body of a loop.
    pub fn notice_use(&mut self, label: usize) {
        self.labels[label].is_used = true;
    }

    /// Add a step to the open block. If there is none, it is not needed.
    ///
    /// # Arguments
    /// * `step` - The step.
    pub fn add_step(&mut self, step: Step) {
        if let Some((_, steps)) = &mut self.open {
            steps.push(step);
        }
    }

    /// End the open block, if there is one.
    ///
    /// # Arguments
    /// * `end` - How the function goes on, with labels.
    /// * `place` - Where this is in the source.
    pub fn end_block(&mut self, end: End, place: Place) {
        let Some((label, steps)) = self.open.take() else {
            return;
        };
        for target in end.list_targets() {
            self.notice_use(target);
        }
        let block = Block {
            name: self.labels[label].name.clone(),
            steps,
            end,
            place,
        };
        self.written.push((label, block));
    }

    /// Begin a block. If the one before it is still open, it goes on here.
    ///
    /// # Arguments
    /// * `label` - The label. If nothing leads to it, no block is opened.
    /// * `place` - Where this is in the source.
    pub fn begin_block(&mut self, label: usize, place: Place) {
        self.end_block(End::Jump(label), place);
        if self.labels[label].is_used {
            self.open = Some((label, vec![]));
        }
    }

    /// Finish the function.
    ///
    /// # Returns
    /// All blocks that can be reached, in the order in which they were
    /// written. Their ends have places on this list, and each name is there
    /// only once.
    pub fn finish(self) -> Vec<Block> {
        let blocks: BTreeMap<usize, &Block> =
            self.written.iter().map(|(label, b)| (*label, b)).collect();
        // Follow all ways from the first block.
        let mut reached = vec![false; self.labels.len()];
        let mut waiting: Vec<usize> = self
            .written
            .iter()
            .take(1)
            .map(|(label, _)| *label)
            .collect();
        while let Some(label) = waiting.pop() {
            if !std::mem::replace(&mut reached[label], true) {
                waiting.extend(blocks[&label].end.list_targets());
            }
        }
        let mut finished = self.written;
        finished.retain(|(label, _)| reached[*label]);
        let places = finished.iter().enumerate();
        let places: BTreeMap<usize, usize> =
            places.map(|(place, (label, _))| (*label, place)).collect();
        let mut counts = BTreeMap::new();
        let finished = finished.into_iter().map(|(_, mut block)| {
            block.end.update_targets(|label| places[&label]);
            let count = counts.entry(block.name.clone()).or_insert(0);
            *count += 1;
            if *count > 1 {
                block.name = format!("{}.{count}", block.name);
            }
            block
        });
        finished.collect()
    }
}
