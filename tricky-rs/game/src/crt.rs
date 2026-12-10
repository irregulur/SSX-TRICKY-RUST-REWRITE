//! The C library's start-up the game's `main` runs first (gcc's `__main`, board row E1k2g2a): the static
//! constructors, on the game's bytes ([`Mem`]), each called through [`FeEnv`].
//!
//! The list 0x348698: its first word the count (0x89, so 137 constructors; −1 would mean "count to the first 0"),
//! then the constructors, run from the last to the first.

use crate::fe3dstate::FeEnv;
use crate::pf::Mem;

/// The static constructors' list
pub const CTOR_LIST: u32 = 0x348698;
/// `__main`'s once flag
pub const MAIN_DONE: u32 = 0x406b80;

/// `__main` 0x2f44c0: the first time only (the flag 0x406b80 set first), the static constructors
pub fn main(m: &mut Mem, e: &mut dyn FeEnv) {
    if m.r32(MAIN_DONE) != 0 {
        return;
    }
    m.w32(MAIN_DONE, 1);
    do_global_ctors(m, e);
}

/// `__do_global_ctors` 0x2f4410: the count (the list's first word; −1: the entries up to the first 0), then each
/// constructor from the last to the first, with no arguments
pub fn do_global_ctors(m: &mut Mem, e: &mut dyn FeEnv) {
    let mut n = m.r32(CTOR_LIST);
    if n == u32::MAX {
        n = 0;
        while m.r32(CTOR_LIST.wrapping_add(4 * (n + 1))) != 0 {
            n += 1;
        }
    }
    let mut k = n;
    while k != 0 {
        let f = m.r32(CTOR_LIST.wrapping_add(k << 2));
        e.call(m, f, &[]);
        k = k.wrapping_sub(1);
    }
}

/// The constructors in the order `__do_global_ctors` runs them (for a host that answers only some of them)
pub fn ctors(m: &Mem) -> Vec<u32> {
    let n = m.r32(CTOR_LIST);
    (1..=n.min(0x1000)).rev().map(|k| m.r32(CTOR_LIST + 4 * k)).collect()
}
