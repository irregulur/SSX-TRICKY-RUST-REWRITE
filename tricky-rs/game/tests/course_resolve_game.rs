//! The world's resolve on the game's memory (board row E1k2g2d) against the game: every course's `.ltg` and `.pbd`
//! (TRICKY_DISC; TRICKY_ELF for the function runner; skipped without them) loaded into the runner's memory and
//! `cCourseResolve_Common::Resolve` 0x252350 run on the world (0x346488, its table 0x3a7d50) by the game and by
//! `course_resolve::resolve` (its steps through `course_resolve::answer`) on a copy of the same memory: the answer and
//! every byte of both files, the world and the resolve's stack frame (the index tables) compared.

use r5900::Runner;
use tricky_game::course_resolve::{self as cr, ResolveEnv};
use tricky_game::pf::Mem;

const GWORLD: u32 = 0x346488;
const WORLD_VT: u32 = 0x3a7d50;
const COURSES: [&str; 12] = ["gari", "snow", "elysium", "mesa", "merquer", "aloha", "pipe", "untrack", "megaple", "trick", "alaska", "ssxfe"];

fn files(name: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let disc = std::env::var("TRICKY_DISC").ok()?;
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).ok()?);
    files.mount(&format!("data/models/{name}.big")).ok()?;
    let mut get = |ext: &str| files.load(&format!("|data/models/{name}.{ext}")).ok().flatten();
    Some((get("ltg")?, get("pbd")?))
}

/// Every call of the port answered by the port's own steps
struct Ours;
impl ResolveEnv for Ours {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        cr::answer(m, self, f, args, 0.0).unwrap_or_else(|| panic!("unanswered {f:#x}"))
    }
    fn call_f(&mut self, m: &mut Mem, f: u32, args: &[u32], f12: f32) -> u32 {
        cr::answer(m, self, f, args, f12).unwrap_or_else(|| panic!("unanswered {f:#x}"))
    }
}

#[test]
fn the_resolve_matches_the_original() {
    let mut seen = 0;
    for name in COURSES {
        let Some(mut r) = Runner::from_env() else { return };
        let Some((ltg_b, pbd_b)) = files(name) else { continue };
        r.step_limit = 400_000_000;
        for a in [
            0x252350u32, 0x255630, 0x255310, 0x253fb0, 0x254af0, 0x254e58, 0x254e98, 0x254600, 0x254678, 0x253540, 0x2535b0,
            0x253630, 0x2f7aa8, 0x2f7018, 0x2f6728, 0x2f5ab8, 0x2537d8, 0x2539b0, 0x255c20, 0x253b60, 0x253bd0, 0x253c50,
            0x253d30, 0x255cc0, 0x253400, 0x2522e0, 0x254a28, 0x2534c8, 0x252318, 0x254160, 0x254b20, 0x254b50, 0x2541e8,
            0x2542a8, 0x254318, 0x2546a8, 0x254a80, 0x252470, 0x252748, 0x2527e0, 0x252b88, 0x2549f8, 0x254a50, 0x102f50,
            0x254120, 0x254078, 0x254398, 0x254b78,
        ] {
            r.allow(a);
        }
        let ltg = (r.mem.alloc(ltg_b.len() as u32 + 0x100) + 0x7f) & !0x7f;
        let pbd = (r.mem.alloc(pbd_b.len() as u32 + 0x100) + 0x7f) & !0x7f;
        r.mem.write(ltg, &ltg_b).unwrap();
        r.mem.write(pbd, &pbd_b).unwrap();
        for o in (0..0x40).step_by(4) {
            r.mem.write_u32(GWORLD + o, 0);
        }
        r.mem.write_u32(GWORLD + 0x10, WORLD_VT);
        let sp = 0x01ff_0000; // the runner's stack top (r5900 `STACK_TOP`), set by `call`
        // the same memory for the port: the files, the world, its table and the resolve's stack frame
        let mut regions = vec![];
        for (at, n) in [(ltg, ltg_b.len() as u32), (pbd, pbd_b.len() as u32), (GWORLD, 0x40), (WORLD_VT, 0x130), (sp - 0x4e60, 0x4e60)] {
            let mut b = vec![0u8; n as usize];
            r.mem.read(at, &mut b).unwrap();
            regions.push((at, b));
        }
        let mut m = Mem { regions };
        r.cpu.set_gpr(4, GWORLD as u64);
        r.cpu.set_gpr(5, ltg as u64);
        r.cpu.set_gpr(6, pbd as u64);
        r.call(0x252350).unwrap_or_else(|e| panic!("{name}: the resolve: {e:?}"));
        let theirs = r.cpu.gpr(2) as u32;
        let ours = cr::resolve(&mut m, &mut Ours, GWORLD, ltg, pbd, sp);
        assert_eq!(ours, theirs, "{name}: the answer");
        assert_eq!(theirs, 0, "{name}: resolved");
        for (at, b) in &m.regions {
            // (the frame without the game's saved registers at its top)
            let b = if *at == sp - 0x4e60 { &b[..0x4e20] } else { &b[..] };
            let mut t = vec![0u8; b.len()];
            r.mem.read(*at, &mut t).unwrap();
            if let Some(i) = (0..b.len()).find(|&i| b[i] != t[i]) {
                let o = i & !3;
                let w = |v: &[u8]| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
                panic!("{name}: {:#x} (region {at:#x} + {o:#x}): ours {:#x}, the game's {:#x}", at + o as u32, w(b), w(&t));
            }
        }
        seen += 1;
    }
    if seen > 0 {
        assert_eq!(seen, COURSES.len(), "every course found on the disc");
    }
}
