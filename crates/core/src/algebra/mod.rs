//! Exact algebra: fractions, roots and multiples of π instead of decimals, and formulas instead of numbers.
//!
//! Every step here is an identity, not an approximation. A result is shown only if the engine of
//! [`crate::interval`] finds the same values for it as for what was asked.

pub mod form;
pub mod int;
pub mod poly;

use std::cell::Cell;

/// Steps after which a calculation is given up. This is about a second on a slow phone.
const STEPS: usize = 6_000_000;

thread_local! {
    static LEFT: Cell<usize> = const { Cell::new(0) };
}

/// Counts the steps of a calculation. None if there were too many.
pub(crate) fn spend(n: usize) -> Option<()> {
    LEFT.set(LEFT.get().checked_sub(n.max(1))?);
    Some(())
}

/// Runs a calculation with its own number of steps and its own list of kernels.
pub(crate) fn alone<T>(f: impl FnOnce() -> T) -> T {
    let before = LEFT.replace(STEPS);
    let r = form::with_table(f);
    LEFT.set(before);
    r
}
