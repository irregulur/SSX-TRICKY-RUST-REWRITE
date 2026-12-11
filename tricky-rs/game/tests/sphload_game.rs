//! The course's `.ssf` on the game's memory (board row E1k2g2e) against the game: every course's `.ltg` and `.pbd`
//! (TRICKY_DISC; TRICKY_ELF for the function runner; skipped without them) resolved in the runner's memory by the game
//! (`cCourseResolve_Common::Resolve` 0x252350), then `Course_LoadSphereTrees` 0x25f598 run with the `.ssf` by the game
//! and by `sphload::load_sphere_trees` on a copy of the whole memory (the file's tests and loads answered the same on
//! both sides, the heap one bump allocator): every byte compared, the stack only where the ports write it.

use std::cell::Cell;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::fe3dstate::FeEnv;
use tricky_game::pf::Mem;
use tricky_game::sphload as sl;

const GWORLD: u32 = 0x346488;
const WORLD_VT: u32 = 0x3a7d50;
const SP: u32 = 0x01ff_0000; // the runner's stack top (r5900 `STACK_TOP`), set by `call`
const COURSES: [&str; 12] = ["gari", "snow", "elysium", "mesa", "merquer", "aloha", "pipe", "untrack", "megaple", "trick", "alaska", "ssxfe"];

fn files(name: &str) -> Option<(Vec<u8>, Vec<u8>, Option<Vec<u8>>)> {
    let disc = std::env::var("TRICKY_DISC").ok()?;
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).ok()?);
    files.mount(&format!("data/models/{name}.big")).ok()?;
    let mut get = |ext: &str| files.load(&format!("|data/models/{name}.{ext}")).ok().flatten();
    Some((get("ltg")?, get("pbd")?, get("ssf")))
}

/// The bump allocator both sides use for `EAMem_Alloc`, in memory below the runner's test blocks (0x180_0000)
const HEAP: u32 = 0x100_0000;
const HEAP_SIZE: u32 = 0x80_0000;
fn bump(heap: &Cell<u32>, n: u32) -> u32 {
    let at = heap.get();
    heap.set((at + n + 15) & !15);
    at
}

/// Our side's calls: the ports on the memory, the file and heap answered as the runner's stubs answer them
struct Ours {
    sp: u32,
    heap: Rc<Cell<u32>>,
    ssf: u32,
}

impl FeEnv for Ours {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> u32 {
        let x = |i: usize| a.get(i).copied().unwrap_or(0);
        match f {
            0x2cc808 => tricky_game::eamem::set(m, x(0), x(1), x(2)),
            0x2ce114 => tricky_game::eamem::copy(m, x(0), x(1), x(2)),
            0x254a28 => return tricky_game::course_lookup::instance(m, x(0), x(1)),
            0x254b20 => return tricky_game::course_lookup::spline_segment(m, x(0), x(1)),
            0x2c7e38 => return (self.ssf != 0) as u32,
            0x2c8a70 => return self.ssf,
            0x2ccf70 => return bump(&self.heap, x(1)),
            0x14a040 => {}
            sl::SPHERE_TREE_CTOR => return sl::sphere_tree_construct(m, x(0)),
            sl::SPH_TREE_LOAD => {
                let top = self.sp;
                self.sp -= sl::LOAD_FRAME;
                let sp = self.sp;
                let r = sl::sph_tree_load(m, self, x(0), x(1), x(2), sp);
                self.sp = top;
                return r;
            }
            sl::CACHE_INIT => {
                let (na, da, nb, db) = (x(1) as i32, x(2) as i32, x(3) as i32, x(4) as i32);
                tricky_game::rendertail::sphere_tree_cache_init(m, self, x(0), na, da, nb, db);
            }
            sl::CACHE_DTOR => tricky_game::rendertail::sphere_tree_buf_cache_dtor(m, self, x(0), x(1)),
            _ => panic!("unanswered {f:#x}"),
        }
        0
    }
}

impl tricky_game::rendertail::RenderEnv for Ours {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> u32 {
        FeEnv::call(self, m, f, a)
    }
}

#[test]
fn the_sphere_trees_load_matches_the_original() {
    let mut seen = 0;
    for name in COURSES {
        let Some(mut r) = Runner::from_env() else { return };
        let Some((ltg_b, pbd_b, ssf_b)) = files(name) else { continue };
        r.step_limit = 400_000_000;
        for a in [
            0x252350u32, 0x255630, 0x255310, 0x253fb0, 0x254af0, 0x254e58, 0x254e98, 0x254600, 0x254678, 0x253540, 0x2535b0,
            0x253630, 0x2f7aa8, 0x2f7018, 0x2f6728, 0x2f5ab8, 0x2537d8, 0x2539b0, 0x255c20, 0x253b60, 0x253bd0, 0x253c50,
            0x253d30, 0x255cc0, 0x253400, 0x2522e0, 0x254a28, 0x2534c8, 0x252318, 0x254160, 0x254b20, 0x254b50, 0x2541e8,
            0x2542a8, 0x254318, 0x2546a8, 0x254a80, 0x252470, 0x252748, 0x2527e0, 0x252b88, 0x2549f8, 0x254a50, 0x102f50,
            0x254120, 0x254078, 0x254398, 0x254b78,
            // the `.ssf`'s
            0x25f598, 0x2cc808, 0x2ce114, 0x238af0, 0x239ba8, 0x239340, 0x23b520,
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
        let ssf = ssf_b.as_deref().map_or(0, |b| put(&mut r, b));
        for o in (0..0x40).step_by(4) {
            r.mem.write_u32(GWORLD + o, 0);
        }
        r.mem.write_u32(GWORLD + 0x10, WORLD_VT);
        r.cpu.set_gpr(4, GWORLD as u64);
        r.cpu.set_gpr(5, ltg as u64);
        r.cpu.set_gpr(6, pbd as u64);
        r.call(0x252350).unwrap_or_else(|e| panic!("{name}: the resolve: {e:?}"));
        assert_eq!(r.cpu.gpr(2), 0, "{name}: resolved");
        // the file's test and load, the heap
        let heap0 = HEAP;
        let heap = Rc::new(Cell::new(heap0));
        r.stub(0x2c7e38, move |c, _| c.set_gpr(2, (ssf != 0) as u64));
        r.stub(0x2c8a70, move |c, _| c.set_gpr(2, ssf as u64));
        r.stub(0x14a040, |_, _| {});
        let h = heap.clone();
        r.stub(0x2ccf70, move |c, _| c.set_gpr(2, bump(&h, c.gpr(5) as u32) as u64));
        // the same memory for the port
        let mut ram = vec![0u8; SP as usize];
        r.mem.read(0, &mut ram).unwrap();
        let mut m = Mem { regions: vec![(0, ram)] };
        let path = 0x1000;
        r.cpu.set_gpr(4, GWORLD as u64);
        r.cpu.set_gpr(5, path as u64);
        r.call(0x25f598).unwrap_or_else(|e| panic!("{name}: the load: {e:?}"));
        let theirs_heap = heap.get();
        assert!(theirs_heap <= heap0 + HEAP_SIZE, "{name}: the test's heap");
        heap.set(heap0);
        let mut ours = Ours { sp: SP - sl::FRAME, heap: heap.clone(), ssf };
        sl::load_sphere_trees(&mut m, &mut ours, GWORLD, path, SP - sl::FRAME);
        assert_eq!(heap.get(), theirs_heap, "{name}: the heap taken");
        assert!(m.r32(GWORLD + 0x14) != 0 || ssf == 0, "{name}: the .ssf taken");
        let mut theirs = vec![0u8; SP as usize];
        r.mem.read(0, &mut theirs).unwrap();
        let ours_b = &m.regions[0].1;
        // the stack: the loader's frame's first 8 bytes and the last tree load's first 0x18 (the rest the game's saved
        // registers and the constructor's scratch)
        let frame = SP - sl::FRAME;
        let skip = |a: u32| {
            a >= SP - 0x1000 && !(frame..frame + 8).contains(&a) && !(frame - sl::LOAD_FRAME..frame - sl::LOAD_FRAME + 0x18).contains(&a)
        };
        if let Some(k) = (0..SP as usize).find(|&k| theirs[k] != ours_b[k] && !skip(k as u32)) {
            let o = k & !3;
            let w = |v: &[u8]| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
            panic!("{name}: {o:#x}: ours {:#x}, the game's {:#x}", w(ours_b), w(&theirs));
        }
        seen += 1;
    }
    if seen > 0 {
        assert_eq!(seen, COURSES.len(), "every course found on the disc");
    }
}
