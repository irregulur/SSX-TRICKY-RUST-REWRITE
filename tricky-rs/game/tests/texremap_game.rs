//! The course's textures on the game's memory (board row E1k2g2f) against the game: every course's `.ltg` and
//! `.pbd` (TRICKY_DISC; TRICKY_ELF for the function runner; skipped without them) resolved in the runner's memory by
//! the game (`cCourseResolve_Common::Resolve` 0x252350), then `Course_RemapTextures` 0x2606f8 with the course's
//! `.ssh` and `Course_RemapLightmapTextures` 0x260898 with its lightmaps' (and once with a file that is not there)
//! run by the game and by `texremap` on a copy of the whole memory (the files' tests and loads, the heap and the
//! renderer's texture call answered the same on both sides): every byte compared, the stack only where the ports
//! write it.

use std::cell::Cell;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::fe3dstate::FeEnv;
use tricky_game::pf::Mem;
use tricky_game::texremap as tr;

const GWORLD: u32 = 0x346488;
const WORLD_VT: u32 = 0x3a7d50;
const SP: u32 = 0x01ff_0000; // the runner's stack top (r5900 `STACK_TOP`), set by `call`
const COURSES: [&str; 12] = ["gari", "snow", "elysium", "mesa", "merquer", "aloha", "pipe", "untrack", "megaple", "trick", "alaska", "ssxfe"];
/// A stand-in `gApp` (0x337c58) whose renderer's (+0x724) table (+0x10) has its +0x154 at `RFN` (+0x150 0)
const APP: u32 = 0x17f_0000;
const REND: u32 = 0x17f_1000;
const RVT: u32 = 0x17f_2000;
const RFN: u32 = 0x17f_3000;
/// The two paths' addresses (only compared, never read)
const SSH: u32 = 0x1000;
const LM: u32 = 0x1100;
const NONE: u32 = 0x1200;

fn files(name: &str) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>, Option<Vec<u8>>)> {
    let disc = std::env::var("TRICKY_DISC").ok()?;
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).ok()?);
    files.mount(&format!("data/models/{name}.big")).ok()?;
    let lm = if name.len() < 7 { format!("{name}_L") } else { format!("{}_L", &name[..6]) };
    let mut get = |f: &str| files.load(&format!("|data/models/{f}")).ok().flatten();
    Some((get(&format!("{name}.ltg"))?, get(&format!("{name}.pbd"))?, get(&format!("{name}.ssh"))?, get(&format!("{lm}.ssh"))))
}

/// The bump allocator both sides use for `EAMem_Alloc`, in memory below the runner's test blocks (0x180_0000)
const HEAP: u32 = 0x100_0000;
const HEAP_SIZE: u32 = 0x70_0000;
fn bump(heap: &Cell<u32>, n: u32) -> u32 {
    let at = heap.get();
    heap.set((at + n + 15) & !15);
    at
}

/// The files' answers: the path's file, 0 when it is not there
fn file(path: u32, ssh: u32, lm: u32) -> u32 {
    match path {
        SSH => ssh,
        LM => lm,
        _ => 0,
    }
}

/// The renderer's answer for a texture: a count from 0x40
fn texture(n: &Cell<u32>) -> u32 {
    n.set(n.get() + 1);
    0x40 + n.get()
}

/// Our side's calls: the ports on the memory, the files, the heap and the renderer answered as the runner's stubs
struct Ours {
    sp: u32,
    heap: Rc<Cell<u32>>,
    tex: Rc<Cell<u32>>,
    ssh: u32,
    lm: u32,
}

impl FeEnv for Ours {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> u32 {
        let x = |i: usize| a.get(i).copied().unwrap_or(0);
        match f {
            0x2cc808 => tricky_game::eamem::set(m, x(0), x(1), x(2)),
            0x2fb468 => return tricky_game::libc::memset(m, x(0), x(1), x(2)),
            0x2c266c => return tricky_game::shapelib::get_entry(m, x(0), x(1)),
            0x2c2694 => return tricky_game::shapelib::get_entry_name(m, x(0), x(1), x(2)),
            0x254af0 => return tricky_game::course_lookup::material(m, x(0), x(1)),
            0x2549f8 => return tricky_game::course_lookup::patch(m, x(0), x(1)),
            0x2c7e38 => return (file(x(0), self.ssh, self.lm) != 0) as u32,
            0x2c8a70 => return file(x(0), self.ssh, self.lm),
            0x2ccf70 => return bump(&self.heap, x(1)),
            0x2ccfc0 | 0x14a040 => {}
            RFN => return texture(&self.tex),
            tr::LOAD_TEXTURES => {
                let sp = self.sp - tr::LOAD_FRAME;
                return tr::load_textures(m, self, x(0), x(1), x(2), sp);
            }
            _ => panic!("unanswered {f:#x}"),
        }
        0
    }
}

#[test]
fn the_texture_remaps_match_the_original() {
    let mut seen = 0;
    for name in COURSES {
        let Some(mut r) = Runner::from_env() else { return };
        let Some((ltg_b, pbd_b, ssh_b, lm_b)) = files(name) else { continue };
        r.step_limit = 400_000_000;
        for a in [
            0x252350u32, 0x255630, 0x255310, 0x253fb0, 0x254af0, 0x254e58, 0x254e98, 0x254600, 0x254678, 0x253540, 0x2535b0,
            0x253630, 0x2f7aa8, 0x2f7018, 0x2f6728, 0x2f5ab8, 0x2537d8, 0x2539b0, 0x255c20, 0x253b60, 0x253bd0, 0x253c50,
            0x253d30, 0x255cc0, 0x253400, 0x2522e0, 0x254a28, 0x2534c8, 0x252318, 0x254160, 0x254b20, 0x254b50, 0x2541e8,
            0x2542a8, 0x254318, 0x2546a8, 0x254a80, 0x252470, 0x252748, 0x2527e0, 0x252b88, 0x2549f8, 0x254a50, 0x102f50,
            0x254120, 0x254078, 0x254398, 0x254b78,
            // the remaps'
            tr::REMAP_TEXTURES, tr::REMAP_LIGHTMAPS, tr::LOAD_TEXTURES, 0x2cc808, 0x2fb468, 0x2c266c, 0x2c2694,
        ] {
            r.allow(a);
        }
        let put = |r: &mut Runner, b: &[u8]| {
            let at = (r.mem.alloc(b.len() as u32 + 0x100) + 0x7f) & !0x7f;
            r.mem.write(at, b).unwrap();
            at
        };
        let ltg = put(&mut r, &ltg_b);
        let pbd = put(&mut r, &pbd_b);
        // the textures' files below the heap, past the game's memory (its ELF ends at 0x40c174)
        let mut low = 0x50_0000u32;
        let mut put_low = |r: &mut Runner, b: &[u8]| {
            let at = low;
            low = (low + b.len() as u32 + 0x7f) & !0x7f;
            assert!(low <= HEAP, "{name}: the textures' room");
            r.mem.write(at, b).unwrap();
            at
        };
        let ssh = put_low(&mut r, &ssh_b);
        let lm = lm_b.as_deref().map_or(0, |b| put_low(&mut r, b));
        for o in (0..0x40).step_by(4) {
            r.mem.write_u32(GWORLD + o, 0);
        }
        r.mem.write_u32(GWORLD + 0x10, WORLD_VT);
        r.cpu.set_gpr(4, GWORLD as u64);
        r.cpu.set_gpr(5, ltg as u64);
        r.cpu.set_gpr(6, pbd as u64);
        r.call(0x252350).unwrap_or_else(|e| panic!("{name}: the resolve: {e:?}"));
        assert_eq!(r.cpu.gpr(2), 0, "{name}: resolved");
        // the stand-in renderer, the files, the heap
        r.mem.write_u32(0x337c58, APP);
        r.mem.write_u32(APP + 0x724, REND);
        r.mem.write_u32(REND + 0x10, RVT);
        r.mem.write_u32(RVT + 0x150, 0);
        r.mem.write_u32(RVT + 0x154, RFN);
        let heap = Rc::new(Cell::new(HEAP));
        let tex = Rc::new(Cell::new(0));
        r.stub(0x2c7e38, move |c, _| c.set_gpr(2, (file(c.gpr(4) as u32, ssh, lm) != 0) as u64));
        r.stub(0x2c8a70, move |c, _| c.set_gpr(2, file(c.gpr(4) as u32, ssh, lm) as u64));
        r.stub(0x14a040, |_, _| {});
        r.stub(0x2ccfc0, |_, _| {});
        let h = heap.clone();
        r.stub(0x2ccf70, move |c, _| c.set_gpr(2, bump(&h, c.gpr(5) as u32) as u64));
        let t = tex.clone();
        r.stub(RFN, move |c, _| c.set_gpr(2, texture(&t) as u64));
        let mut ram = vec![0u8; SP as usize];
        r.mem.read(0, &mut ram).unwrap();
        let mut m = Mem { regions: vec![(0, ram)] };
        // the textures, the lightmaps, then a lightmap file that is not there
        for (f, frame, path) in [
            (tr::REMAP_TEXTURES, tr::REMAP_FRAME, SSH),
            (tr::REMAP_LIGHTMAPS, tr::REMAP_LIGHTMAPS_FRAME, LM),
            (tr::REMAP_LIGHTMAPS, tr::REMAP_LIGHTMAPS_FRAME, NONE),
        ] {
            let (heap0, tex0) = (heap.get(), tex.get());
            r.cpu.set_gpr(4, GWORLD as u64);
            r.cpu.set_gpr(5, path as u64);
            r.call(f).unwrap_or_else(|e| panic!("{name}: {f:#x}: {e:?}"));
            let (theirs_heap, theirs_tex) = (heap.get(), tex.get());
            assert!(theirs_heap <= HEAP + HEAP_SIZE, "{name}: the test's heap");
            heap.set(heap0);
            tex.set(tex0);
            let mut ours = Ours { sp: SP - frame, heap: heap.clone(), tex: tex.clone(), ssh, lm };
            if f == tr::REMAP_TEXTURES {
                tr::remap_textures(&mut m, &mut ours, GWORLD, path, SP - frame);
            } else {
                tr::remap_lightmaps(&mut m, &mut ours, GWORLD, path, SP - frame);
            }
            assert_eq!((heap.get(), tex.get()), (theirs_heap, theirs_tex), "{name}: {f:#x}: the heap taken, the textures made");
            let mut theirs = vec![0u8; SP as usize];
            r.mem.read(0, &mut theirs).unwrap();
            // the stack: the remap's table word and the load's name (the rest the game's saved registers)
            let (top, load) = (SP - frame, SP - frame - tr::LOAD_FRAME);
            let skip = |a: u32| a >= SP - 0x1000 && !(top..top + 4).contains(&a) && !(load..load + 5).contains(&a);
            let ours_b = &m.regions[0].1;
            if let Some(k) = (0..SP as usize).find(|&k| theirs[k] != ours_b[k] && !skip(k as u32)) {
                let o = k & !3;
                let w = |v: &[u8]| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
                panic!("{name}: {f:#x} ({path:#x}): {o:#x}: ours {:#x}, the game's {:#x}", w(ours_b), w(&theirs));
            }
            // the next call starts from the game's memory (its saved registers on the stack too)
            m.regions[0].1 = theirs;
        }
        assert!(tex.get() > 0, "{name}: textures made");
        seen += 1;
    }
    if seen > 0 {
        assert_eq!(seen, COURSES.len(), "every course found on the disc");
    }
}
