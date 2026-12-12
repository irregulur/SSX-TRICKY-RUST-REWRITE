//! `cTexFlipNode::OnMessage` 0x1433d8 on the game's memory (`trigscript::tex_flip_node_on_message`, what the start
//! host answers for the front end's screens, row E1k2g4) against the original in the function runner: kinds 1 to 4
//! over a node of random bytes, every byte compared. Needs TRICKY_ELF (skipped without it).

use r5900::Runner;
use tricky_game::pf::Mem;

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

/// None of these is reached for kinds 1 to 4
struct NoEnv;
impl tricky_game::bxlist::NodeEnv for NoEnv {
    fn virtual_call(&mut self, _: &mut Mem, f: u32, _: u32, _: &[u32]) -> u32 {
        panic!("virtual {f:#x}")
    }
    fn alloc(&mut self, _: &mut Mem, _: u32) -> u32 {
        panic!("alloc")
    }
    fn free(&mut self, _: &mut Mem, _: u32) {
        panic!("free")
    }
    fn delete(&mut self, _: &mut Mem, _: u32) {
        panic!("delete")
    }
}
impl tricky_game::trigscript::TrigEnv for NoEnv {
    fn call(&mut self, _: &mut Mem, f: u32, _: &[u32], _: &[f32]) -> u32 {
        panic!("call {f:#x}")
    }
}

#[test]
fn the_flips_message_matches_the_original() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(0x1433d8);
    r.allow(0x142c78);
    const T: u32 = 0x0100_0000;
    const N: usize = 0x2d8;
    let mut g = Rng(0x1433_d801);
    let values = [0.0f32, 0.5, -0.5, 1.0, 2.25, 3.0, 8.5, 9.0, 61.0, -0.0];
    for case in 0..400 {
        let mut node: Vec<u8> = (0..N).map(|_| g.next() as u8).collect();
        // the frame (+0x48) small and not negative, the flip's count (+0x64) 1 to 10
        node[0x48..0x4c].copy_from_slice(&(g.next() % 12).to_le_bytes());
        node[0x64..0x68].copy_from_slice(&(1 + g.next() % 10).to_le_bytes());
        let kind = 1 + g.next() % 4;
        let v = values[(g.next() % values.len() as u32) as usize];
        r.mem.write(T, &node).unwrap();
        r.cpu.set_gpr(4, T as u64);
        r.cpu.set_gpr(5, kind as u64);
        r.cpu.set_f(12, v);
        r.call(0x1433d8).unwrap_or_else(|e| panic!("case {case}: {e}"));
        let mut theirs = vec![0u8; N];
        r.mem.read(T, &mut theirs).unwrap();
        let mut m = Mem { regions: vec![(T, node)] };
        tricky_game::trigscript::tex_flip_node_on_message(&mut m, &mut NoEnv, T, kind, v);
        assert_eq!(m.regions[0].1, theirs, "case {case}: kind {kind}, value {v}");
    }
}
