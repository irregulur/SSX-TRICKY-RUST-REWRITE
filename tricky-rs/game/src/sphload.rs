//! The course's `.ssf` on the game's memory (board row E1k2g2e): `Course_LoadSphereTrees` 0x25f598 (each object's
//! physics record, the splines' words, the sphere trees and the poly models), `SphereTree::SphereTree` 0x239ba8 and
//! `SphTree_Load` 0x239340, as the start host runs them for the front end's world. Checked byte for byte against the
//! game on every course (`tests/sphload_game.rs`). The trees as Rust structs for the casts are in `sphtree`.

use crate::fe3dstate::FeEnv;
use crate::pf::Mem;

/// `Course_LoadSphereTrees` 0x25f598(w, path); its frame 0xb0 bytes
pub const LOAD_SPHERE_TREES: u32 = 0x25f598;
pub const FRAME: u32 = 0xb0;
/// `SphereTree::SphereTree` 0x239ba8(t) and the class's table 0x3a40b8
pub const SPHERE_TREE_CTOR: u32 = 0x239ba8;
pub const SPHERE_TREE_VT: u32 = 0x3a40b8;
/// `bxSphereTree`'s table 0x3a4018 (given to each tree after its construction)
pub const BX_SPHERE_TREE_VT: u32 = 0x3a4018;
/// `SphTree_Load` 0x239340(t, src, id); its frame 0x50 bytes
pub const SPH_TREE_LOAD: u32 = 0x239340;
pub const LOAD_FRAME: u32 = 0x50;
/// `SphereTreeCache_Init` 0x238af0 and `SphereTreeBufCache::~SphereTreeBufCache` 0x23b520 (`rendertail`), the
/// cache's table 0x3a40f8
pub const CACHE_INIT: u32 = 0x238af0;
pub const CACHE_DTOR: u32 = 0x23b520;
pub const CACHE_VT: u32 = crate::course_resolve::SPHERE_CACHE_VT;
/// 0x3439d0: the octants' directions (`sphtree::DIRS`)
pub const DIRS: u32 = 0x3439d0;
/// `gCourse_DefaultPhys` 0x3d2d70: the physics record every object gets before the `.ssf` (0x18 bytes)
pub const DEFAULT_PHYS: u32 = 0x3d2d70;
/// "SphereTrees" 0x3a7d18 and "Poly Models" 0x3a7d28, the heap's names for the two kinds of block
pub const STR_SPHERE_TREES: u32 = 0x3a7d18;
pub const STR_POLY_MODELS: u32 = 0x3a7d28;

const EAMEM_SET: u32 = 0x2cc808;
const EAMEM_COPY: u32 = 0x2ce114;
const EAMEM_ALLOC: u32 = 0x2ccf70;
const MEM_FREE: u32 = 0x14a040;
const FILE_EXISTS: u32 = 0x2c7e38;
const FILE_LOAD: u32 = 0x2c8a70;
const GET_INSTANCE: u32 = 0x254a28;
const GET_SPLINE_SEGMENT: u32 = 0x254b20;
const ONE: u32 = 0x3f80_0000;

/// `SphereTree::SphereTree` 0x239ba8(t): its table; +0xa0 0; the eight directions (0x3439d0) at +0x10..+0x90;
/// +0x90 (0, 0, 0, 1)
pub fn sphere_tree_construct(m: &mut Mem, t: u32) -> u32 {
    m.w32(t, SPHERE_TREE_VT);
    m.w32(t + 0xa0, 0);
    for k in 0..0x20 {
        m.w32(t + 0x10 + 4 * k, m.r32(DIRS + 4 * k));
    }
    for (k, v) in [0, 0, 0, ONE].into_iter().enumerate() {
        m.w32(t + 0x90 + 4 * k as u32, v);
    }
    t
}

/// `SphTree_Load` 0x239340(t, src, id) (`sp` its frame): 0 with no `src`; else +0xd0 `id`, +0xd4 0, +0xe0 1, +0xa0
/// the header at +0xd0; the file's first two words copied to the frame (+0x10, +0x14) and its header into +0xd0
/// (`EAMem_Copy`: +8 ← +8, +0xc ← +0xc, +0x14 ← +0x10 (0xc), +0x2c ← +0x1c (0xc), +0x38 ← +0x28 (0x24), +0x5c ←
/// +0x4c (0x24)); the header's +0x20 the levels (`src` + 0x70), +0x24 the masks after its +0xc + 1 levels of 0xc
/// bytes, +0x28 the masks again when +8 (packed) is 0, else 0; +0x90 the centre (+0x14) with w 1 (through the
/// frame); the bytes the tree takes (the masks' end, +4 and +0 of the file past them, less `src`)
pub fn sph_tree_load(m: &mut Mem, e: &mut dyn FeEnv, t: u32, src: u32, id: u32, sp: u32) -> u32 {
    if src == 0 {
        return 0;
    }
    let h = t + 0xd0;
    m.w32(h, id);
    m.w32(h + 4, 0);
    m.w32(h + 0x10, 1);
    m.w32(t + 0xa0, h);
    e.call(m, EAMEM_COPY, &[sp + 0x10, src, 4]);
    e.call(m, EAMEM_COPY, &[sp + 0x14, src + 4, 4]);
    for (to, from, n) in [(8, 8, 4), (0xc, 0xc, 4), (0x14, 0x10, 0xc), (0x2c, 0x1c, 0xc), (0x38, 0x28, 0x24), (0x5c, 0x4c, 0x24)] {
        let h = m.r32(t + 0xa0);
        e.call(m, EAMEM_COPY, &[h + to, src + from, n]);
    }
    let h = m.r32(t + 0xa0);
    let levels = src + 0x70;
    m.w32(h + 0x20, levels);
    let masks = (m.r32(h + 0xc).wrapping_add(1)).wrapping_mul(0xc).wrapping_add(levels);
    m.w32(h + 0x24, masks);
    let end = masks.wrapping_add(m.r32(sp + 0x14)).wrapping_add(m.r32(sp + 0x10));
    let packed = if m.r32(h + 8) == 0 { m.r32(h + 0x24) } else { 0 };
    m.w32(h + 0x28, packed);
    for k in 0..3 {
        m.w32(sp + 4 * k, m.r32(h + 0x14 + 4 * k));
    }
    m.w32(sp + 0xc, ONE);
    for k in 0..4 {
        m.w32(t + 0x90 + 4 * k, m.r32(sp + 4 * k));
    }
    end.wrapping_sub(src)
}

/// Turn the word at `at` from an offset in the file `f` to its address
fn fix(m: &mut Mem, f: u32, at: u32) {
    m.w32(f + at, f.wrapping_add(m.r32(f + at)));
}

/// `EAMem_Alloc` (name, `n`, 0) filled with 0xdeadc0ed
fn alloc(m: &mut Mem, e: &mut dyn FeEnv, name: u32, n: u32) -> u32 {
    let p = e.call(m, EAMEM_ALLOC, &[name, n, 0]);
    if p != 0 {
        e.call(m, EAMEM_SET, &[p, 0xdead_c0ed, n]);
    }
    p
}

/// `Course_LoadSphereTrees` 0x25f598(w, path) (`sp` its frame, 0xb0 bytes):
/// 1. `gCourse_DefaultPhys` (0x3d2d70) cleared (0x18), +0 1000.0, +4 0.5, +8 0x30000, +0xc −1, the halfwords +0x12
///    and +0x14 −1; every object (`Course_GetInstance`, the count the `.ltg` header's +0xc, `*(w+4)`) given it at
///    +0xec and its +8 at +0xe8;
/// 2. with the file (`FileSys_Exists`, `File_Load` with 0, kept at w+0x14): unless its +4 halfword is 0x1500 and its
///    +0x3c the objects' count, it is freed (`Mem_Free`) and w+0x14 cleared; else its offsets +0x30, +0x10, +0x18,
///    +0x20, +0x28, +0x38, +0x40, +0x48 made addresses; the +0x28 table's (+0x24 of 8 bytes) and the +0x30 table's
///    (+0x2c of 0x18 bytes) +4 offsets from the end of the +0x28 table;
/// 3. each object's physics record (+0x38, 0x18 bytes, numbered by the +0x40 words) at +0xec and its +8 at +0xe8;
///    with its bit 0x2000 (of the top half) the object's +0xc0's +0x10 given 0x10 (twice when +0xea has it too);
/// 4. each spline segment (`Course_GetSplineSegment`, +0x44 of them) given the +0x48 table's pair (through the
///    frame): +0x24 the second word, +0x18 the first with its halves' low one swapped for its high one;
/// 5. the sphere trees (+0x14 groups of 0xc bytes at +0x18): a "SphereTrees" block of +0x14 pairs after a 0x10-byte
///    count header kept at w+0x18, a `SphereTreeBufCache` on the frame (`SphereTreeCache_Init` 10, 4, 2, 5), a block
///    of every group's trees (+8 each, 0x150 bytes; `SphereTree::SphereTree` then the `bxSphereTree` table) kept at
///    w+0x1c; each group's pair its first tree and count, its +0 made an address and each tree loaded from there in
///    turn (`SphTree_Load`, numbered across all groups); the cache destroyed (2);
/// 6. the poly models (+0x1c groups of 0xc bytes at +0x20): a "Poly Models" block of pairs (no header) at w+0x20,
///    one of every group's models (0x14 bytes) at w+0x24; each group's pair its first model and count; each model
///    from its record (three words, then its parts): +0 and +4 the counts, +8 the record's end, +0xc past +0
///    entries of 0xc and +8 bytes more, +0x10 past +4 entries of 0x10; the next record past +0 more of 0x10
pub fn load_sphere_trees(m: &mut Mem, e: &mut dyn FeEnv, w: u32, path: u32, sp: u32) {
    let d = DEFAULT_PHYS;
    e.call(m, EAMEM_SET, &[d, 0, 0x18]);
    m.w32(d + 0xc, u32::MAX);
    m.w32(d + 8, ((m.r32(d + 8) | 1) & 0xffff_fffb | 2) << 16);
    m.w32(d, 0x447a_0000);
    let objects = m.r32(m.r32(w + 4) + 0xc) as i32;
    m.w32(d + 4, 0x3f00_0000);
    m.w16(d + 0x12, 0xffff);
    m.w16(d + 0x14, 0xffff);
    for i in 0..objects.max(0) as u32 {
        let o = e.call(m, GET_INSTANCE, &[w, i]);
        m.w32(o + 0xec, d);
        m.w32(o + 0xe8, m.r32(d + 8));
    }
    if e.call(m, FILE_EXISTS, &[path]) == 0 {
        return;
    }
    let f = e.call(m, FILE_LOAD, &[path, 0]);
    m.w32(w + 0x14, f);
    // (the game reads the halfword at 4 when the load gives nothing)
    if f == 0 || m.r16(f + 4) != 0x1500 || m.r32(f + 0x3c) != m.r32(m.r32(w + 4) + 0xc) {
        if f != 0 {
            e.call(m, MEM_FREE, &[f]);
        }
        m.w32(w + 0x14, 0);
        return;
    }
    for at in [0x30, 0x10, 0x18, 0x20, 0x28, 0x38, 0x40, 0x48] {
        let f = m.r32(w + 0x14);
        fix(m, f, at);
    }
    let f = m.r32(w + 0x14);
    let end = m.r32(f + 0x28).wrapping_add(m.r32(f + 0x24) << 3);
    let mut i = 0;
    while (i as i32) < m.r32(f + 0x24) as i32 {
        let p = m.r32(f + 0x28) + 8 * i;
        m.w32(p + 4, end.wrapping_add(m.r32(p + 4)));
        i += 1;
    }
    let end = m.r32(f + 0x28).wrapping_add(m.r32(f + 0x24) << 3);
    let mut i = 0;
    while (i as i32) < m.r32(f + 0x2c) as i32 {
        let p = m.r32(f + 0x30) + 0x18 * i;
        m.w32(p + 4, end.wrapping_add(m.r32(p + 4)));
        i += 1;
    }
    // the objects' physics records
    let mut ids = m.r32(f + 0x40);
    for i in 0..objects.max(0) as u32 {
        let o = e.call(m, GET_INSTANCE, &[w, i]);
        let n = m.r32(ids);
        ids += 4;
        let rec = m.r32(m.r32(w + 0x14) + 0x38).wrapping_add(n.wrapping_mul(0x18));
        let bits = m.r32(rec + 8);
        m.w32(o + 0xec, rec);
        m.w32(o + 0xe8, bits);
        if (bits as i32 >> 16) & 0x2000 != 0 {
            let p = m.r32(o + 0xc0);
            m.w32(p + 0x10, m.r32(p + 0x10) | 0x10);
            if m.r16(o + 0xea) & 0x2000 != 0 {
                let p = m.r32(o + 0xc0);
                m.w32(p + 0x10, m.r32(p + 0x10) | 0x10);
            }
        }
    }
    // the spline segments' words
    let segs = m.r32(f + 0x44) as i32;
    for i in 0..segs.max(0) as u32 {
        let s = e.call(m, GET_SPLINE_SEGMENT, &[w, i]);
        let p = m.r32(m.r32(w + 0x14) + 0x48) + 8 * i;
        m.w32(sp, m.r32(p));
        m.w32(sp + 4, m.r32(p + 4));
        m.w32(s + 0x24, m.r32(sp + 4));
        let v = m.r32(sp);
        m.w32(s + 0x18, (v & 0xffff_0000) | (v >> 16));
    }
    // the sphere trees
    let groups = m.r32(f + 0x14) as i32;
    if groups > 0 {
        let groups = groups as u32;
        let p = alloc(m, e, STR_SPHERE_TREES, groups * 8 + 0x10);
        m.w32(p, groups);
        let pairs = p + 0x10;
        for k in 0..groups {
            m.w32(pairs + 8 * k + 4, 0);
            m.w32(pairs + 8 * k, 0);
        }
        m.w32(w + 0x18, pairs);
        m.w32(sp, CACHE_VT);
        e.call(m, CACHE_INIT, &[sp, 10, 4, 2, 5]);
        let f = m.r32(w + 0x14);
        let mut trees = 0u32;
        let mut i = 0;
        while (i as i32) < m.r32(f + 0x14) as i32 {
            trees = trees.wrapping_add(m.r32(m.r32(f + 0x18) + 0xc * i + 8));
            i += 1;
        }
        let n = trees.wrapping_mul(0x150).wrapping_add(0x10);
        let p = alloc(m, e, STR_SPHERE_TREES, n);
        m.w32(p, trees);
        let first = p + 0x10;
        for k in 0..trees {
            let t = first + 0x150 * k;
            e.call(m, SPHERE_TREE_CTOR, &[t]);
            m.w32(t, BX_SPHERE_TREE_VT);
        }
        m.w32(w + 0x1c, first);
        let mut before = 0u32;
        let mut id = 0u32;
        let mut i = 0;
        loop {
            let f = m.r32(w + 0x14);
            if (i as i32) >= m.r32(f + 0x14) as i32 {
                break;
            }
            let g = m.r32(f + 0x18) + 0xc * i;
            let pair = m.r32(w + 0x18) + 8 * i;
            let count = m.r32(g + 8);
            m.w32(pair, m.r32(w + 0x1c).wrapping_add(before.wrapping_mul(0x150)));
            m.w32(pair + 4, count);
            before = before.wrapping_add(count);
            let mut src = f.wrapping_add(m.r32(g));
            m.w32(g, src);
            let mut j = 0;
            while (j as i32) < m.r32(pair + 4) as i32 {
                let t = m.r32(pair) + 0x150 * j;
                src = src.wrapping_add(e.call(m, SPH_TREE_LOAD, &[t, src, id]));
                id += 1;
                j += 1;
            }
            i += 1;
        }
        e.call(m, CACHE_DTOR, &[sp, 2]);
    }
    // the poly models
    let f = m.r32(w + 0x14);
    let groups = m.r32(f + 0x1c) as i32;
    if groups <= 0 {
        return;
    }
    let groups = groups as u32;
    let pairs = alloc(m, e, STR_POLY_MODELS, groups << 3);
    for k in 0..groups {
        m.w32(pairs + 8 * k + 4, 0);
        m.w32(pairs + 8 * k, 0);
    }
    m.w32(w + 0x20, pairs);
    let f = m.r32(w + 0x14);
    let mut models = 0u32;
    let mut i = 0;
    while (i as i32) < m.r32(f + 0x1c) as i32 {
        models = models.wrapping_add(m.r32(m.r32(f + 0x20) + 0xc * i + 8));
        i += 1;
    }
    let all = alloc(m, e, STR_POLY_MODELS, models.wrapping_mul(0x14));
    m.w32(w + 0x24, all);
    let mut before = 0u32;
    let mut i = 0;
    loop {
        let f = m.r32(w + 0x14);
        if (i as i32) >= m.r32(f + 0x1c) as i32 {
            break;
        }
        let g = m.r32(f + 0x20) + 0xc * i;
        let pair = m.r32(w + 0x20) + 8 * i;
        let count = m.r32(g + 8);
        m.w32(pair, m.r32(w + 0x24).wrapping_add(before.wrapping_mul(0x14)));
        m.w32(pair + 4, count);
        before = before.wrapping_add(count);
        let mut rec = f.wrapping_add(m.r32(g));
        m.w32(g, rec);
        let mut j = 0;
        while (j as i32) < m.r32(pair + 4) as i32 {
            let out = m.r32(pair) + 0x14 * j;
            let (n0, n1, extra) = (m.r32(rec), m.r32(rec + 4), m.r32(rec + 8));
            rec += 0xc;
            m.w32(out + 4, n1);
            m.w32(out + 8, rec);
            m.w32(out, n0);
            rec = rec.wrapping_add(n0.wrapping_mul(0xc)).wrapping_add(extra);
            m.w32(out + 0xc, rec);
            rec = rec.wrapping_add(n1 << 4);
            m.w32(out + 0x10, rec);
            rec = rec.wrapping_add(n0 << 4);
            j += 1;
        }
        i += 1;
    }
}
