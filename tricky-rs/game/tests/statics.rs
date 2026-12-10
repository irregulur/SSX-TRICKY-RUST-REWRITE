//! The forty header-vector static initializers (row X2a) and the four wide ones (X2b) ( `tricky_game::statics`) against the game in the function
//! runner (TRICKY_ELF; skipped without it): each run on random memory around its place, every byte compared.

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
