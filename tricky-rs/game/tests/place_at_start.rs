//! `Boarder_PlaceAtStart` 0x11a840 and `Boarder_GetGateBodyOffset` 0x11e9d8 against the original (board row G1p),
//! in the function runner on the player's SLUS_203.26 (TRICKY_ELF; skipped without it). The placement (the rider's
//! virtual +0x4c) and the animation calls are stubbed and recorded; the stance, the facing, the lean, the body offset
//! and the clips played are compared with `tricky_game::gate::place_at_start` bit for bit.

use std::cell::RefCell;
use std::rc::Rc;

use r5900::ps2float::Rules;
use r5900::Runner;
use tricky_game::gate;

/// where the rider's virtual +0x4c is sent (a stub; any address the game never calls)
const VF8: u32 = 0x116ab8;

#[test]
fn place_at_start_is_the_originals() {
    let Some(mut r) = Runner::from_env() else { return };
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    let log: Rc<RefCell<Vec<(&'static str, u64)>>> = Rc::new(RefCell::new(Vec::new()));
    for (addr, name) in [(VF8, "place"), (0x15fcf8, "clip"), (0x15f390, "layers"), (0x2083d8, "root"), (0x2083e8, "child"), (0x15ee30, "reset")] {
        let l = log.clone();
        r.stub(addr, move |cpu, _| {
            let v = if name == "layers" { cpu.f(12).to_bits() as u64 } else { cpu.gpr(5) };
            l.borrow_mut().push((name, v));
        });
    }
    let rd = r.mem.alloc(0x6000);
    let stats = r.mem.alloc(0x80);
    let vt = r.mem.alloc(0x60);
    let mats = r.mem.alloc(0x2000);
    let (body, board) = (r.mem.alloc(0x10), r.mem.alloc(0x10));
    r.mem.write_u32(rd, vt);
    r.mem.write_u16(vt + 0x48, 0);
    r.mem.write_u32(vt + 0x4c, VF8);
    r.mem.write_u32(rd + 0x464, stats);
    r.mem.write_u32(body + 4, mats);
    r.mem.write_u32(board + 4, mats + 0x1000);
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 16) as u32
    };
    let mut ran = 0;
    for case in 0..4000 {
        ran += 1;
        let natural = next() % 2;
        let character = (next() % 16) as i32;
        let scale = match case % 4 { 0 => 1.0, 1 => 0.7, 2 => 0.95, _ => 0.5 + (next() % 1000) as f32 / 1000.0 };
        let gate = next() % 2 == 1;
        // with and without skin parts (the feet's bindings read them)
        let skinned = case % 3 != 0;
        r.mem.write_u32(rd + 0x4494, if skinned { body } else { 0 });
        r.mem.write_u32(rd + 0x4498, if skinned { board } else { 0 });
        r.mem.write_u32(stats + 0x40, natural);
        r.mem.write_u32(stats + 0x3c, character as u32);
        r.mem.write_f32(stats + 0x60, scale);
        let junk = [next() as f32 / 1e6, 0.25, 0.5, 3.0];
        for (k, o) in [0x238u32, 0x23c, 0x240, 0x1c0].into_iter().enumerate() {
            r.mem.write_f32(rd + o, junk[k]);
        }
        r.mem.write_u32(rd + 0x1b4, 7);
        log.borrow_mut().clear();
        r.cpu.set_gpr(4, rd as u64);
        r.cpu.set_gpr(5, gate as u64);
        r.call(0x11a840).unwrap();

        let want = gate::place_at_start(natural, character, scale, gate);
        let ctl = rd + 0x46c0;
        assert_eq!(r.mem.read_u32(rd + 0x1b4), want.stance, "case {case}: stance");
        assert_eq!(r.mem.read_u32(ctl + 0x14), want.stance, "case {case}: controller stance");
        assert_eq!(r.mem.read_f32(ctl + 0x20).to_bits(), want.facing.to_bits(), "case {case}: facing");
        assert_eq!(r.mem.read_f32(rd + 0x1c0).to_bits(), want.body.to_bits(), "case {case}: body offset");
        let lean: Vec<u32> = [0x238u32, 0x23c, 0x240].iter().map(|&o| r.mem.read_f32(rd + o).to_bits()).collect();
        let lean_want: Vec<u32> = if want.lean_cleared { vec![0; 3] } else { junk[..3].iter().map(|x| x.to_bits()).collect() };
        assert_eq!(lean, lean_want, "case {case}: lean");
        let calls = log.borrow().clone();
        let one = 1.0f32.to_bits() as u64;
        let expect: Vec<(&str, u64)> = vec![
            ("place", gate as u64), // a1 is still the gate flag when the virtual is called
            ("clip", 0x1ff),
            ("layers", one),
            ("root", calls.get(3).map_or(0, |c| c.1)),
            ("child", calls.get(4).map_or(0, |c| c.1)),
            ("reset", calls.get(5).map_or(0, |c| c.1)),
            ("clip", want.clips[0] as u64),
            ("clip", want.clips[1] as u64),
        ];
        assert_eq!(calls, expect, "case {case}: calls");
        assert_eq!(gate::gate_body_offset(scale).to_bits(), {
            r.cpu.set_gpr(4, rd as u64);
            r.call(0x11e9d8).unwrap();
            r.cpu.f(0).to_bits()
        }, "case {case}: Boarder_GetGateBodyOffset");
    }
    assert_eq!(ran, 4000);
    eprintln!("Boarder_PlaceAtStart: {ran} cases match");
}
