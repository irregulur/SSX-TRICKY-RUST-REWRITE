//! The forty header-vector static initializers (row X2a) and the four wide ones (X2b) ( `tricky_game::statics`) against the game in the function
//! runner (TRICKY_ELF; skipped without it): each run on random memory around its place, every byte compared. The six
//! that also build objects (row E1k2g2c2, `OBJECT_INITS`) run on the game's whole image, every byte compared.

use r5900::Runner;
use tricky_game::pf::Mem;
use tricky_game::statics::{init_blocks, init_header_vectors, init_wide, BLOCK_INITS, HEADER_INITS, WIDE_INITS};

#[test]
fn header_vector_inits_match_the_original() {
    let Some(mut r) = Runner::from_env() else { return };
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let wide = WIDE_INITS.iter().map(|&(f, b, l)| (f, b, Some(l)));
    for (f, base, layout) in HEADER_INITS.iter().map(|&(f, b)| (f, b, None)).chain(wide) {
        r.allow(f);
        let at = base - 0x10;
        let bytes: Vec<u8> = (0..0xb0)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect();
        let mut m = Mem { regions: vec![(at, bytes.clone())] };
        match layout {
            Some(l) => init_wide(&mut m, base, l),
            None => init_header_vectors(&mut m, base),
        }
        r.mem.write(at, &bytes).unwrap();
        r.call(f).unwrap_or_else(|e| panic!("{f:#x}: {e}"));
        let mut theirs = vec![0u8; 0xb0];
        r.mem.read(at, &mut theirs).unwrap();
        assert_eq!(theirs, m.regions[0].1, "{f:#x} at {base:#x}");
    }
}

/// The constant-only initializers of row E1k2g2c (`BLOCK_INITS`): each run on random memory from 0x10 before its base
/// to 0x90 after, every byte compared
#[test]
fn block_inits_match_the_original() {
    let Some(mut r) = Runner::from_env() else { return };
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    for &(f, base, parts) in BLOCK_INITS.iter() {
        r.allow(f);
        let at = base - 0x10;
        let bytes: Vec<u8> = (0..0xa0)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect();
        let mut m = Mem { regions: vec![(at, bytes.clone())] };
        init_blocks(&mut m, base, parts);
        r.mem.write(at, &bytes).unwrap();
        r.call(f).unwrap_or_else(|e| panic!("{f:#x}: {e}"));
        let mut theirs = vec![0u8; 0xa0];
        r.mem.read(at, &mut theirs).unwrap();
        assert_eq!(theirs, m.regions[0].1, "{f:#x} at {base:#x}");
    }
}

/// `StaticInit_GroundMotion` 0x10af18 against the game: the header's vectors and the load factor from 0x31d304
#[test]
fn ground_motion_init_matches_the_original() {
    let Some(mut r) = Runner::from_env() else { return };
    r.allow(0x10af18);
    for v in [30.0f32, 1.5, -7.25, 1e-30] {
        let mut m = Mem { regions: vec![(0x31d300, vec![0; 0x10]), (0x3bbe90, vec![0x5a; 0x40])] };
        m.w32(0x31d304, v.to_bits());
        r.mem.write(0x31d300, &m.regions[0].1).unwrap();
        r.mem.write(0x3bbe90, &m.regions[1].1).unwrap();
        tricky_game::statics::static_init_ground_motion(&mut m);
        r.call(0x10af18).unwrap();
        for (at, ours) in &m.regions {
            let mut theirs = vec![0u8; ours.len()];
            r.mem.read(*at, &mut theirs).unwrap();
            assert_eq!(&theirs, ours, "{v} at {at:#x}");
        }
    }
}

/// The image the object-building initializers are compared on (the executable and its zeroed data)
const LO: u32 = 0x100000;
const HI: u32 = 0x3e0000;
/// Our stack for the calls that take some (not compared)
const SP: u32 = 0x1f0_0000;
/// The id the kernel's `CreateSema` 0x3067e0 hands out on both sides
const SEMA: u32 = 5;

/// `f` run by the game on `img` (every function it calls allowed, the kernel's `CreateSema` stubbed) and by `ours`;
/// every byte of the image compared
fn compare_image(r: &mut Runner, f: u32, img: &[u8], ours: impl FnOnce(&mut Mem)) {
    r.stub(0x3067e0, |c, _| c.set_gpr(2, SEMA as u64));
    loop {
        r.mem.write(LO, img).unwrap();
        match r.call(f) {
            Ok(()) => break,
            Err(r5900::Error::UnstubbedCall { target, .. }) => r.allow(target),
            Err(e) => panic!("{f:#x}: {e}"),
        }
    }
    let mut theirs = vec![0u8; img.len()];
    r.mem.read(LO, &mut theirs).unwrap();
    let mut m = Mem { regions: vec![(LO, img.to_vec()), (SP - 0x1000, vec![0; 0x1000])] };
    ours(&mut m);
    let diff: Vec<u32> = (0..img.len()).filter(|&k| theirs[k] != m.regions[0].1[k]).map(|k| LO + k as u32).take(8).collect();
    assert!(diff.is_empty(), "{f:#x}: bytes differ at {diff:x?}");
}

fn image(r: &mut Runner) -> Vec<u8> {
    let mut img = vec![0u8; (HI - LO) as usize];
    r.mem.read(LO, &mut img).unwrap();
    img
}

/// What the cameras' and the animation bank's constructors call on our side: `CamScript_Stop` and the archive's
/// constructor on the memory, `RecMutex_Create` with the stubbed semaphore; anything else fails the test
struct Calls;

impl tricky_game::camera_ctl::CamCtlEnv for Calls {
    fn find_camera(&mut self, name: &str) -> u32 {
        panic!("find {name}")
    }
    fn cut(&mut self, _m: &mut Mem, cam: u32) {
        panic!("cut {cam:#x}")
    }
    fn script_stop(&mut self, m: &mut Mem, cam: u32) {
        tricky_game::camscript::stop_mem(m, cam, true, &mut |_, f, _| panic!("{f:#x}"));
    }
    fn rider(&mut self, i: u32) -> u32 {
        panic!("rider {i}")
    }
    fn track_rider(&mut self, _m: &mut Mem, slot: u32, _cut: u32) {
        panic!("track {slot:#x}")
    }
    fn cut_to(&mut self, _m: &mut Mem, _cam: u32, name: &str) {
        panic!("cut to {name}")
    }
}

impl tricky_game::animseq::SeqEnv for Calls {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> u32 {
        assert_eq!(f, tricky_game::animdata::BIG_CTOR);
        tricky_game::asyncbig::construct(m, self, a[0])
    }
}

impl tricky_game::asyncbig::BigEnv for Calls {
    fn call(&mut self, m: &mut Mem, f: u32, _a: &[u32]) -> u32 {
        assert_eq!(f, tricky_game::asyncbig::MUTEX_CREATE);
        tricky_game::eamem::rec_mutex_create(m, SP - 0x30, &mut |_, _| SEMA)
    }
}

/// The six object-building static initializers (row E1k2g2c2) against the game, on its image as it loads; the
/// career's once more with its tables already written (the pending word 0)
#[test]
fn object_inits_match_the_original() {
    use tricky_game::statics::*;
    let Some(mut r) = Runner::from_env() else { return };
    let img = image(&mut r);
    compare_image(&mut r, 0x26d260, &img, static_init_cheat_codes);
    compare_image(&mut r, 0x178e40, &img, |m| static_init_camera2(m, &mut Calls));
    compare_image(&mut r, 0x177c60, &img, |m| static_init_cam(m, &mut Calls));
    compare_image(&mut r, 0x169d58, &img, static_init_race_scene);
    compare_image(&mut r, 0x15a990, &img, |m| static_init_anim_layer(m, &mut Calls));
    for pending in [1u32, 0] {
        let mut img = img.clone();
        let at = (tricky_game::career::STATIC_PENDING - LO) as usize;
        img[at..at + 4].copy_from_slice(&pending.to_le_bytes());
        compare_image(&mut r, 0x167180, &img, static_init_career);
    }
}
