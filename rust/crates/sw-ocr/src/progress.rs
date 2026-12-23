//! How far the read under way is, for a screen that shows it: lines read of the lines found on the page. One pair of
//! numbers for the process: the apps read one page at a time. A page can be read more than once (turned, cleaned), and
//! each of those starts over at 0, so whoever shows it keeps its bar from going back. PaddleOCR only: Vision reads a
//! page in one call and leaves this at 0 of 0.

use std::sync::atomic::{AtomicU64, Ordering};

/// Found in the high half, read in the low half: one value, so a reader never sees one without the other.
static NOW: AtomicU64 = AtomicU64::new(0);

pub(crate) fn set(read: usize, found: usize) {
    let half = |n: usize| n.min(u32::MAX as usize) as u64;
    NOW.store(half(found) << 32 | half(read), Ordering::Relaxed);
}

/// Nothing is being read any more: the next page must not start with this one's count.
pub fn done() {
    set(0, 0);
}

/// `(read, found)`; found is 0 while the lines are still being looked for, and when nothing is being read.
pub fn now() -> (u32, u32) {
    let v = NOW.load(Ordering::Relaxed);
    (v as u32, (v >> 32) as u32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_numbers_come_back() {
        super::set(7, 31);
        assert_eq!(super::now(), (7, 31));
        super::done();
        assert_eq!(super::now(), (0, 0));
    }
}
