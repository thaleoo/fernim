//! What the [`Sorting`] algorithms do, step by step.

/// Something that an algorithm does with some numbers. Places are from 0 on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It looks at the numbers in two places.
    Compare(usize, usize),
    /// It puts each one of two in the place of the other.
    Swap(usize, usize),
    /// It takes the number in the first place to the second one, and those between move over.
    Move(usize, usize),
}

/// An algorithm that puts numbers in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sorting {
    /// Swaps those that are next to each other and not in order, again and again.
    Bubble,
    /// Takes each one back to its place among those before it.
    Insertion,
    /// Looks for the smallest one of what is left.
    Selection,
    /// As by insertion, but with numbers that are apart, and less so each time.
    Shell,
    /// Sorts each half, and then puts both together.
    Merge,
    /// Puts those that are smaller than one of them at its left, and then sorts each side.
    Quick,
    /// Takes the largest one from the top of a heap, again and again.
    Heap,
}

impl Sorting {
    /// All of them.
    pub const ALL: [Self; 7] = [
        Self::Bubble,
        Self::Insertion,
        Self::Selection,
        Self::Shell,
        Self::Merge,
        Self::Quick,
        Self::Heap,
    ];

    /// What it does with these numbers, until they are in order.
    ///
    /// ```
    /// use fernim_algorithms::{Sorting, Step};
    ///
    /// let steps = Sorting::Insertion.steps(&[2.0, 1.0]);
    /// assert_eq!(steps, [Step::Compare(0, 1), Step::Swap(0, 1)]);
    /// ```
    pub fn steps(self, numbers: &[f32]) -> Vec<Step> {
        let mut run = Run {
            numbers: numbers.to_vec(),
            steps: Vec::new(),
        };
        let n = numbers.len();
        match self {
            Self::Bubble => run.bubble(),
            Self::Insertion => run.gaps(&[1]),
            Self::Selection => run.selection(),
            Self::Shell => {
                let gaps: Vec<usize> = std::iter::successors(Some(n / 2), |g| Some(g / 2))
                    .take_while(|g| *g > 0)
                    .collect();
                run.gaps(&gaps);
            }
            Self::Merge => run.merge(0, n),
            Self::Quick => run.quick(0, n),
            Self::Heap => run.heap(),
        }
        run.steps
    }
}

struct Run {
    numbers: Vec<f32>,
    steps: Vec<Step>,
}

impl Run {
    /// Whether the number at `b` goes before that at `a`.
    fn is_less(&mut self, b: usize, a: usize) -> bool {
        self.steps.push(Step::Compare(a.min(b), a.max(b)));
        self.numbers[b].total_cmp(&self.numbers[a]).is_lt()
    }

    fn swap(&mut self, a: usize, b: usize) {
        if a != b {
            self.steps.push(Step::Swap(a.min(b), a.max(b)));
            self.numbers.swap(a, b);
        }
    }

    fn bubble(&mut self) {
        let mut end = self.numbers.len();
        while end > 1 {
            // what is after the last swap is in order
            let mut last = 0;
            for i in 1..end {
                if self.is_less(i, i - 1) {
                    self.swap(i - 1, i);
                    last = i;
                }
            }
            end = last;
        }
    }

    fn gaps(&mut self, gaps: &[usize]) {
        for &gap in gaps {
            for i in gap..self.numbers.len() {
                let mut j = i;
                while j >= gap && self.is_less(j, j - gap) {
                    self.swap(j - gap, j);
                    j -= gap;
                }
            }
        }
    }

    fn selection(&mut self) {
        for i in 0..self.numbers.len() {
            let mut least = i;
            for j in i + 1..self.numbers.len() {
                if self.is_less(j, least) {
                    least = j;
                }
            }
            self.swap(i, least);
        }
    }

    fn merge(&mut self, from: usize, to: usize) {
        if to - from < 2 {
            return;
        }
        let mut middle = from + (to - from) / 2;
        self.merge(from, middle);
        self.merge(middle, to);
        let mut left = from;
        while left < middle && middle < to {
            if self.is_less(middle, left) {
                self.steps.push(Step::Move(middle, left));
                self.numbers[left..=middle].rotate_right(1);
                middle += 1;
            }
            left += 1;
        }
    }

    fn quick(&mut self, mut from: usize, mut to: usize) {
        while to - from > 1 {
            // the one in the middle, so that numbers in order are not the slowest
            let last = to - 1;
            self.swap(from + (to - from) / 2, last);
            let mut edge = from;
            for i in from..last {
                if self.is_less(i, last) {
                    self.swap(edge, i);
                    edge += 1;
                }
            }
            self.swap(edge, last);
            // the shortest side first, and the other one here
            if edge - from < to - edge {
                self.quick(from, edge);
                from = edge + 1;
            } else {
                self.quick(edge + 1, to);
                to = edge;
            }
            if from >= to {
                return;
            }
        }
    }

    fn heap(&mut self) {
        let n = self.numbers.len();
        for i in (0..n / 2).rev() {
            self.sink(i, n);
        }
        for end in (1..n).rev() {
            self.swap(0, end);
            self.sink(0, end);
        }
    }

    fn sink(&mut self, mut i: usize, end: usize) {
        loop {
            let mut child = 2 * i + 1;
            if child >= end {
                return;
            }
            if child + 1 < end && self.is_less(child, child + 1) {
                child += 1;
            }
            if !self.is_less(i, child) {
                return;
            }
            self.swap(i, child);
            i = child;
        }
    }
}
