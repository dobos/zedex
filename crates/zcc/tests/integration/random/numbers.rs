//! Random numbers that are the same each time.

/// A source of random numbers.
///
/// This is `SplitMix64`: a counter that goes on in large steps, and a function
/// that mixes its bits. From: G. L. Steele, D. Lea, C. H. Flood, *Fast
/// splittable pseudorandom number generators*, OOPSLA 2014.
pub struct RandomSource {
    counter: u64,
}

impl RandomSource {
    /// Begin a sequence of numbers.
    ///
    /// # Arguments
    /// * `seed` - Each seed has its own sequence.
    ///
    /// # Returns
    /// The source.
    pub fn new(seed: u64) -> Self {
        Self { counter: seed }
    }

    /// Select a number.
    ///
    /// # Arguments
    /// * `first` - The smallest possible number.
    /// * `last` - The largest one.
    ///
    /// # Returns
    /// The number.
    pub fn select_number(&mut self, first: i64, last: i64) -> i64 {
        self.counter = self.counter.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.counter;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^= mixed >> 31;
        let count = (last - first + 1) as u64;
        first + (mixed % count) as i64
    }

    /// Select one item of a list.
    ///
    /// # Arguments
    /// * `items` - The list, not empty.
    ///
    /// # Returns
    /// The item.
    pub fn select<T: Clone>(&mut self, items: &[T]) -> T {
        let last = items.len() as i64 - 1;
        items[self.select_number(0, last) as usize].clone()
    }

    /// Say yes in some of all cases.
    ///
    /// # Arguments
    /// * `percent` - In how many of 100.
    ///
    /// # Returns
    /// Whether this is one of them.
    pub fn is_chosen(&mut self, percent: i64) -> bool {
        self.select_number(0, 99) < percent
    }
}
