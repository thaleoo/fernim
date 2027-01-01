//! [`Moment`]: an instant, or the end of what comes before it.

/// When something is evaluated.
///
/// What is recorded takes effect at an instant and lasts until another one, which is already of
/// what comes next. Just before an instant, what ends there is at its very end and what starts
/// there has not started. To go back a bit in time is not the same: an animation would be a bit
/// before its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Moment {
    /// In seconds.
    pub(crate) t: f32,
    is_before: bool,
}

impl From<f32> for Moment {
    fn from(t: f32) -> Self {
        Self {
            t,
            is_before: false,
        }
    }
}

impl Moment {
    /// Just before `t`.
    pub(crate) fn before(t: f32) -> Self {
        Self { t, is_before: true }
    }

    /// Whether what takes effect at `from` has done it.
    pub(crate) fn has_reached(self, from: f32) -> bool {
        if self.is_before {
            from < self.t
        } else {
            from <= self.t
        }
    }

    /// Whether it is in `[from, until)`.
    pub(crate) fn is_in(self, from: f32, until: f32) -> bool {
        self.has_reached(from) && !self.has_reached(until)
    }
}
