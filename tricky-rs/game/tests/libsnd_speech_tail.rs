//! Bit-for-bit runner verification for the 4 remaining `lib-snd` `SpeechLib_*` functions not directly
//! invoked as top-level targets in `tests/speech{lib,pick,play,rows,start,sys}.rs` (row X3c):
//! - `SpeechLib_ClearBankTable` (`0x2bb078`)
//! - `SpeechLib_BankTableBytes` (`0x2bb090`)
//! - `SpeechLib_FindEventBank`  (`0x2bb650`)
//! - `SpeechLib_GetTime`        (`0x2bebb0`)
//!
//! Together with `tests/speech{lib,pick,play,rows,start,sys}.rs`, this verifies all 85 remaining
//! `lib-snd` `SpeechLib_*` functions bit-for-bit against `SLUS_203.26`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::speechlib::{clear_bank_table, find_event_bank, get_time, shl2, Mem};

const EVENT_BANKS: u32 = 0x348e08;
const TABLE_ADDR: u32 = 0x348dcc;
const COUNT_ADDR: u32 = 0x348dd0;
const CLOCK_HOOK_ADDR: u32 = 0x348e00;
const MOCK_HOOK_A: u32 = 0x007f_1100;
const MOCK_HOOK_B: u32 = 0x007f_1200;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

#[derive(Default)]
struct Sm(HashMap<u32, u8>);
impl Mem for Sm {
    fn r8(&self, a: u32) -> u8 {
        *self.0.get(&a).unwrap_or(&0)
    }
    fn r16(&self, a: u32) -> u16 {
        self.r8(a) as u16 | ((self.r8(a + 1) as u16) << 8)
    }
    fn r32(&self, a: u32) -> u32 {
        self.r16(a) as u32 | ((self.r16(a + 2) as u32) << 16)
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.0.insert(a, v);
    }
    fn w16(&mut self, a: u32, v: u16) {
        self.w8(a, v as u8);
        self.w8(a + 1, (v >> 8) as u8);
    }
    fn w32(&mut self, a: u32, v: u32) {
        self.w16(a, v as u16);
        self.w16(a + 2, (v >> 16) as u16);
    }
}

fn w32_both(r: &mut Runner, sm: &mut Sm, addr: u32, v: u32) {
    r.mem.write_u32(addr, v);
    sm.w32(addr, v);
}

fn w8_both(r: &mut Runner, sm: &mut Sm, addr: u32, v: u8) {
    r.mem.write(addr, &[v]).unwrap();
    sm.w8(addr, v);
}

#[test]
fn speechlib_clear_bank_table_and_bytes_match() {
    let Some(mut r) = Runner::from_env() else { return };
    let mut sm = Sm::default();
    let mut g = Rng(0x50e3_c401);

    // SpeechLib_ClearBankTable (0x2bb078)
    for case in 0..256u32 {
        let t = g.next();
        let c = g.next();
        w32_both(&mut r, &mut sm, TABLE_ADDR, t);
        w32_both(&mut r, &mut sm, COUNT_ADDR, c);
        r.call(0x002b_b078).unwrap();
        clear_bank_table(&mut sm);
        assert_eq!(sm.r32(TABLE_ADDR), r.mem.read_u32(TABLE_ADDR), "clear table case {case}");
        assert_eq!(sm.r32(COUNT_ADDR), r.mem.read_u32(COUNT_ADDR), "clear count case {case}");
        assert_eq!(sm.r32(TABLE_ADDR), 0);
        assert_eq!(sm.r32(COUNT_ADDR), 0);
    }

    // SpeechLib_BankTableBytes (0x2bb090)
    let edge_vals: [i32; 8] = [0, 1, 2, 300, -1, i32::MAX, i32::MIN, 0x3fff_ffff];
    for &v in &edge_vals {
        r.cpu.set_gpr(4, v as i64 as u64);
        r.call(0x002b_b090).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        assert_eq!(shl2(v), want, "bank_table_bytes edge {v:#x}");
    }
    for case in 0..1024u32 {
        let v = g.next() as i32;
        r.cpu.set_gpr(4, v as i64 as u64);
        r.call(0x002b_b090).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        assert_eq!(shl2(v), want, "bank_table_bytes case {case}");
    }
}

#[test]
fn speechlib_find_event_bank_matches() {
    let Some(mut r) = Runner::from_env() else { return };
    let mut sm = Sm::default();
    let mut g = Rng(0x50e3_c402);

    let ev_addr = 0x0120_0000u32;
    let out_addr = 0x0120_0040u32;
    let bank_base = 0x0120_0100u32;

    for case in 0..4000u32 {
        // Populate 8 event bank slots
        for i in 0..8u32 {
            let slot = EVENT_BANKS + 8 * i;
            if g.below(3) == 0 {
                w32_both(&mut r, &mut sm, slot, 0);
                w32_both(&mut r, &mut sm, slot + 4, g.next());
            } else {
                let bp = bank_base + 0x20 * i;
                w32_both(&mut r, &mut sm, slot, bp);
                w32_both(&mut r, &mut sm, slot + 4, g.next());
                w8_both(&mut r, &mut sm, bp + 8, g.below(6) as u8);
                w8_both(&mut r, &mut sm, bp + 9, g.below(6) as u8);
            }
        }
        w8_both(&mut r, &mut sm, ev_addr + 0, g.next() as u8);
        w8_both(&mut r, &mut sm, ev_addr + 1, g.next() as u8);
        w8_both(&mut r, &mut sm, ev_addr + 2, g.below(6) as u8);
        w8_both(&mut r, &mut sm, ev_addr + 3, g.below(6) as u8);

        let sentinel = 0xdead_beefu32 ^ case;
        w32_both(&mut r, &mut sm, out_addr, sentinel);

        r.cpu.set_gpr(4, ev_addr as u64);
        r.cpu.set_gpr(5, out_addr as u64);
        r.call(0x002b_b650).unwrap();
        let want_ret = r.cpu.gpr(2) as u32;
        let want_out = r.mem.read_u32(out_addr);

        let got = find_event_bank(&sm, ev_addr);
        let (got_ret, got_out) = match got {
            Some(slot) => (1u32, slot),
            None => (0u32, sentinel),
        };
        assert_eq!(got_ret, want_ret, "find_event_bank ret case {case}");
        assert_eq!(got_out, want_out, "find_event_bank out case {case}");
    }
}

#[test]
fn speechlib_get_time_matches() {
    let Some(mut r) = Runner::from_env() else { return };
    let mut sm = Sm::default();
    let mut g = Rng(0x50e3_c403);

    let next_ret = Rc::new(RefCell::new(0i32));
    let called = Rc::new(RefCell::new(Vec::<u32>::new()));

    for hook in [MOCK_HOOK_A, MOCK_HOOK_B] {
        let nr = next_ret.clone();
        let cl = called.clone();
        r.stub(hook, move |cpu, _| {
            cl.borrow_mut().push(hook);
            cpu.set_gpr(2, *nr.borrow() as i64 as u64);
        });
    }

    for case in 0..512u32 {
        let hook = match g.below(3) {
            0 => 0u32,
            1 => MOCK_HOOK_A,
            _ => MOCK_HOOK_B,
        };
        let ret_val = g.next() as i32;
        *next_ret.borrow_mut() = ret_val;
        called.borrow_mut().clear();

        w32_both(&mut r, &mut sm, CLOCK_HOOK_ADDR, hook);
        r.call(0x002b_ebb0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let want_calls = called.borrow().clone();

        let mut got_calls = Vec::new();
        let got = get_time(&sm, &mut |h| {
            got_calls.push(h);
            ret_val
        });
        assert_eq!(got, want, "get_time ret case {case}");
        assert_eq!(got_calls, want_calls, "get_time calls case {case}");
    }
}
