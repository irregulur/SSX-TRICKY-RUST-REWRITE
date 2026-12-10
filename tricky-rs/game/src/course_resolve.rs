//! The course resolver's steps (`cCourseResolve_Common`, board row E3g): the resolver (`r`) keeps the course at +4,
//! the instances' and particle instances' index tables at +8 / +0xc and its table at +0x10. Each step prints its
//! name (`Course_DebugPrint`, which prints nothing), walks `n` records and turns their numbers and offsets into
//! pointers, through the course's getters or the resolver's own virtuals. Every call out goes through
//! [`ResolveEnv`]. Row E3j adds the header pass (`ResolveDataHeader`) and the course's collision free
//! (`Course_FreeCollision`).

use crate::pf::Mem;

/// The calls out, with the float argument (f12) where there is one
pub trait ResolveEnv {
    fn call(&mut self, m: &mut Mem, func: u32, args: &[u32]) -> u32;
    fn call_f(&mut self, m: &mut Mem, func: u32, args: &[u32], f12: f32) -> u32;
}

pub const MEM_DELETE: u32 = 0x114f80;
pub const LOOKUP_INSTANCE: u32 = 0x2522e0;
pub const LOOKUP_PARTICLE: u32 = 0x252318;
pub const GET_INSTANCE: u32 = 0x254a28;
pub const GET_MATERIAL: u32 = 0x254af0;
pub const GET_SPLINE_SEGMENT: u32 = 0x254b20;
pub const GET_SPLINE: u32 = 0x254b50;
pub const DEBUG_PRINT: u32 = 0x255310;
/// gcc's float to double (`__extendsfdf2`, the library's)
pub const EXTENDSFDF2: u32 = 0x2f7aa8;
/// `cCourseResolve_Common`'s table
pub const VT: u32 = 0x3a7058;
/// The empty hierarchy a particle model without one points at
pub const NO_HIERARCHY: u32 = 0x346440;

fn print(m: &mut Mem, e: &mut dyn ResolveEnv, args: &[u32]) {
    e.call(m, DEBUG_PRINT, args);
}

/// The resolver's virtual at `off` (adjust) / `off + 4` (function) of its table (+0x10)
fn vcall(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, off: u32, rest: &[u32]) -> u32 {
    let vt = m.r32(r + 0x10);
    let me = r.wrapping_add(m.r16(vt + off) as i16 as u32);
    let mut a = vec![me];
    a.extend_from_slice(rest);
    e.call(m, m.r32(vt + off + 4), &a)
}

/// `cCourseResolve_Common::cCourseResolve_Common` 0x2521e8(r): its table, then vf1; `r`
pub fn construct(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32) -> u32 {
    m.w32(r + 0x10, VT);
    vf1(m, e, r);
    r
}

/// `cCourseResolve_PS2`'s table
pub const PS2_VT: u32 = 0x3a7638;

/// `cCourseResolve_PS2::cCourseResolve_PS2` 0x2555a8(r): the common resolver made (0x2521e8), then its own table and
/// vf1 again; `r`
pub fn construct_ps2(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32) -> u32 {
    construct(m, e, r);
    m.w32(r + 0x10, PS2_VT);
    vf1(m, e, r);
    r
}

/// `cCourseResolve_Common::~cCourseResolve_Common` 0x252220(r, how): its table, vf3, deleted on bit 0
pub fn destruct(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, how: u32) {
    m.w32(r + 0x10, VT);
    vf3(m, e, r);
    if how & 1 != 0 {
        e.call(m, MEM_DELETE, &[r]);
    }
}

/// `cCourseResolve_Common::vf1` 0x252278 and `vf3` 0x2522b8(r): the virtual at +0x18 (`Reset`)
pub fn vf1(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32) {
    vcall(m, e, r, 0x18, &[]);
}
pub fn vf3(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32) {
    vcall(m, e, r, 0x18, &[]);
}

/// `cCourseResolve_Common::Reset` 0x2522a0(r): +0xc, +0, +4, +8 cleared
pub fn reset(m: &mut Mem, r: u32) {
    for at in [0xc, 0, 4, 8] {
        m.w32(r + at, 0);
    }
}

/// `cCourseResolve_Common::ResolveDataOnly` 0x252408(r, course) (`sp` the stack pointer on entry): 4 without a
/// course, 6 with more than 4000 particle instances (+0x2c); else the index tables on the stack (+8 at `sp` −
/// 0x4e30, +0xc 16000 bytes above it), the course kept and the virtual at +0x58 run: 1 when it answers 0, else 0
pub fn resolve_data_only(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, course: u32, sp: u32) -> u32 {
    if course == 0 {
        return 4;
    }
    if (m.r32(course + 0x2c) as i32) >= 0xfa1 {
        return 6;
    }
    let frame = sp.wrapping_sub(0x4e30);
    m.w32(r + 0xc, frame + 0x3e80);
    m.w32(r + 4, course);
    m.w32(r + 8, frame);
    (vcall(m, e, r, 0x58, &[course]) == 0) as u32
}

/// The loops below: `n` times (none when `n` ≤ 0)
fn times(n: u32) -> u32 {
    if (n as i32) > 0 { n } else { 0 }
}

/// `cCourseResolve_Common::ResolveInstances` 0x253400(r, n, p): each instance (0x100 bytes): +0xc0 by id
/// (0x2522e0), +0xf4 cleared, +0xf0 from the index table (+8), +0xc4 / +0xc8 the instance of that number (0x254a28)
/// or 0 when negative; 1
pub fn resolve_instances(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6b70]);
    let mut p = p;
    for _ in 0..times(n) {
        let id = m.r32(p + 0xc0);
        let v = e.call(m, LOOKUP_INSTANCE, &[r, id]);
        m.w32(p + 0xc0, v);
        let i = m.r32(p + 0xf0);
        let t = m.r32(r + 8);
        let a = m.r32(p + 0xc4);
        m.w32(p + 0xf4, 0);
        let v = m.r32((i << 2).wrapping_add(t));
        m.w32(p + 0xf0, v);
        for (at, k) in [(0xc4, a), (0xc8, 0)] {
            let k = if at == 0xc8 { m.r32(p + 0xc8) } else { k };
            if (k as i32) < 0 {
                m.w32(p + at, 0);
            } else {
                let v = e.call(m, GET_INSTANCE, &[r, k]);
                m.w32(p + at, v);
            }
        }
        p = p.wrapping_add(0x100);
    }
    1
}

/// `cCourseResolve_Common::ResolveParticleInstances` 0x2534c8(r, n, p): each (0x70 bytes): +0x40 by id (0x252318),
/// +0x64 cleared; 1
pub fn resolve_particle_instances(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6b88]);
    let mut p = p;
    for _ in 0..times(n) {
        let id = m.r32(p + 0x40);
        let v = e.call(m, LOOKUP_PARTICLE, &[r, id]);
        m.w32(p + 0x40, v);
        m.w32(p + 0x64, 0);
        p = p.wrapping_add(0x70);
    }
    1
}

/// `ResolveModelPointers` 0x253540 (message 0x3a6bb0) and `ResolveParticleModelPointers` 0x253b60 (0x3a6d88)
/// (r, n, p, base): the `n` words at `p` made pointers; 1
pub fn resolve_pointers(m: &mut Mem, e: &mut dyn ResolveEnv, text: u32, n: u32, p: u32, base: u32) -> u32 {
    print(m, e, &[text]);
    let mut p = p;
    for _ in 0..times(n) {
        let v = m.r32(p).wrapping_add(base);
        m.w32(p, v);
        p = p.wrapping_add(4);
    }
    1
}

/// `ResolveModels` 0x2535b0 (message 0x3a6bd0, virtual +0x78) and `ResolveParticleModels` 0x253bd0 (0x3a6db0,
/// +0xc8) (r, n, p): each size-prefixed record handed to the virtual; 1
pub fn resolve_records(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, text: u32, off: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[text]);
    let mut p = p;
    for _ in 0..times(n) {
        vcall(m, e, r, off, &[p]);
        let s = m.r32(p);
        p = p.wrapping_add(s);
    }
    1
}

/// `cCourseResolve_Common::ResolveMeshContext` 0x253b58: 1
pub fn resolve_mesh_context() -> u32 {
    1
}

/// `cCourseResolve_Common::ResolveParticleModelHierarchies` 0x253d30(r, n, p): each (0x10 bytes) printed (its three
/// words), its +4 and +8 offsets made pointers and handed to the virtuals +0xd8 / +0xa0 when set, +0xc the
/// hierarchy (0x346440 when -1); 1
pub fn resolve_particle_hierarchies(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6df0]);
    let mut p = p;
    for _ in 0..times(n) {
        print(m, e, &[0x3a6e20]);
        for (k, t) in [(0, 0x3a6ce0), (4, 0x3a6e48), (8, 0x3a6d38)] {
            let w = m.r32(p + k);
            print(m, e, &[0x3a6610, t, w]);
        }
        let a = m.r32(p + 4);
        if a != 0 {
            let a = a.wrapping_add(p);
            m.w32(p + 4, a);
            vcall(m, e, r, 0xd8, &[a]);
        }
        let h = m.r32(p + 0xc);
        m.w32(p + 0xc, if h != u32::MAX { h.wrapping_add(p) } else { NO_HIERARCHY });
        let b = m.r32(p + 8);
        if b != 0 {
            let b = b.wrapping_add(p);
            m.w32(p + 8, b);
            vcall(m, e, r, 0xa0, &[b]);
        }
        p = p.wrapping_add(0x10);
    }
    1
}

/// `cCourseResolve_Common::ResolveParticleMesh` 0x253e80(r, mesh): its words printed (the two float triples as
/// doubles), +0x24 made a pointer; 1
pub fn resolve_particle_mesh(m: &mut Mem, e: &mut dyn ResolveEnv, mesh: u32) -> u32 {
    print(m, e, &[0x3a6e58]);
    let w = m.r32(mesh);
    print(m, e, &[0x3a6610, 0x3a6d68, w]);
    for (at, t) in [(4, 0x3a65c0), (0x10, 0x3a65d0)] {
        let mut d = [0u32; 3];
        for (k, d) in d.iter_mut().enumerate() {
            let f = f32::from_bits(m.r32(mesh + at + 4 * k as u32));
            *d = e.call_f(m, EXTENDSFDF2, &[], f);
        }
        print(m, e, &[0x3a65a0, t, d[0], d[1], d[2]]);
    }
    for (at, t) in [(0x1c, 0x3a6d70), (0x20, 0x3a6e78)] {
        let w = m.r32(mesh + at);
        print(m, e, &[0x3a6610, t, w]);
    }
    let v = m.r32(mesh + 0x24).wrapping_add(mesh);
    m.w32(mesh + 0x24, v);
    1
}

/// `cCourseResolve_Common::ResolveMaterialBlocks` 0x253fb0(r, n, p): each block (a count, then that many material
/// numbers) made pointers (0x254af0), the count read again after each; 1
pub fn resolve_material_blocks(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6e88]);
    let mut p = p;
    let mut i = 0u32;
    if (n as i32) > 0 {
        loop {
            let mut c = m.r32(p);
            if (c as i32) > 0 {
                let mut k = 0u32;
                let mut q = p + 4;
                loop {
                    let id = m.r32(q);
                    k += 1;
                    let v = e.call(m, GET_MATERIAL, &[r, id]);
                    m.w32(q, v);
                    c = m.r32(p);
                    q += 4;
                    if (k as i32) >= (c as i32) {
                        break;
                    }
                }
            }
            i += 1;
            p = p.wrapping_add((c << 2).wrapping_add(4));
            if (i as i32) >= (n as i32) {
                break;
            }
        }
    }
    1
}

/// `cCourseResolve_Common::ResolveSplines` 0x254160(r, n): each spline segment's +0x20 the spline of that number; 1
pub fn resolve_splines(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32) -> u32 {
    print(m, e, &[0x3a6ed8]);
    let mut i = 0u32;
    if (n as i32) > 0 {
        loop {
            let s = e.call(m, GET_SPLINE_SEGMENT, &[r, i]);
            i += 1;
            let k = m.r32(s + 0x20);
            let v = e.call(m, GET_SPLINE, &[r, k]);
            m.w32(s + 0x20, v);
            if (i as i32) >= (n as i32) {
                break;
            }
        }
    }
    1
}

/// `cCourseResolve_Common::ResolveSplineSegments` 0x2541e8(r, n): each spline's +0x50 / +0x54 the splines of those
/// numbers (0 for -1), +0x58 its first segment; 1
pub fn resolve_spline_segments(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32) -> u32 {
    print(m, e, &[0x3a6ef0]);
    let mut i = 0u32;
    if (n as i32) > 0 {
        loop {
            let s = e.call(m, GET_SPLINE, &[r, i]);
            for at in [0x50, 0x54] {
                let k = m.r32(s + at);
                if k == u32::MAX {
                    m.w32(s + at, 0);
                } else {
                    let v = e.call(m, GET_SPLINE, &[r, k]);
                    m.w32(s + at, v);
                }
            }
            let k = m.r32(s + 0x58);
            i += 1;
            let v = e.call(m, GET_SPLINE_SEGMENT, &[r, k]);
            m.w32(s + 0x58, v);
            if (i as i32) >= (n as i32) {
                break;
            }
        }
    }
    1
}

/// `cCourseResolve_Common::ResolveMaterials` 0x254600(r, n, p): each material (0x48 bytes) handed to the virtual
/// +0x110; 1
pub fn resolve_materials(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[0x3a7010]);
    let mut p = p;
    for _ in 0..times(n) {
        vcall(m, e, r, 0x110, &[p]);
        p = p.wrapping_add(0x48);
    }
    1
}

/// `cCourseResolve_Common::vf33` 0x254678(r, x): `x`+0x44 the particle instance of that number from the index
/// table (+0xc), 0 for -1; 1
pub fn vf33(m: &mut Mem, r: u32, x: u32) -> u32 {
    let k = m.r32(x + 0x44);
    let v = if k == u32::MAX { 0 } else { m.r32((k << 2).wrapping_add(m.r32(r + 0xc))) };
    m.w32(x + 0x44, v);
    1
}

/// The header's words printed by `ResolveDataHeader`, each with its name's text (0x3a67d0 the format)
const HEADER_WORDS: [u32; 32] = [
    0x3a6930, 0x3a6738, 0x3a6948, 0x3a6958, 0x3a6970, 0x3a6980, 0x3a6998, 0x3a6770, 0x3a69a8, 0x3a69c0, 0x3a69d8,
    0x3a69e8, 0x3a6a00, 0x3a6a10, 0x3a6a20, 0x3a6a30, 0x3a6a48, 0x3a6a58, 0x3a6a68, 0x3a6a88, 0x3a6a98, 0x3a6ab0,
    0x3a6ac0, 0x3a6ad0, 0x3a6ae8, 0x3a6b00, 0x3a6870, 0x3a6b18, 0x3a68c0, 0x3a6b38, 0x3a6b50, 0x3a6b60,
];

/// `cCourseResolve_Common::ResolveDataHeader` 0x252e18(r, h): the header `h` printed (its three version bytes, the
/// kind byte +3, which must be 0 to 3 or the answer is 0, then the words +4..+0x80); its offsets made pointers
/// when set and handed with their counts to the virtuals: +0x50, +0x54 (+0x98 with the count +0x18), the index
/// tables (`CourseResolve_IndexTable08` 0x254e58 / `0C` 0x254e98, run after +0x64 is made a pointer), +0x50 again
/// (+0x108, count +0x14), +0x68/+0x6c (+0x68 then +0x70, count +0x2c), +0x70/+0x74 (+0xb8, +0xc0, count +0x30),
/// +0x40, +0x44, +0x48 (+0x60, count +0xc), +0x4c (+0xb0, count +0x10), +0x58, +0x5c/+0x60 (+0xe0 count +0x20,
/// +0xe8 count +0x24), +0x78/+0x7c (+0xf0, +0xf8, count +0x38), +0x80 (+0x118); 1
pub fn resolve_data_header(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, h: u32) -> u32 {
    print(m, e, &[0x3a68d8]);
    let b = |m: &Mem, k: u32| m.r8(h + k) as i8 as i32 as u32;
    let v = [b(m, 0), b(m, 1), b(m, 2)];
    print(m, e, &[0x3a6568, v[0], v[1], v[2]]);
    let text = match m.r8(h + 3) as i8 {
        0 => 0x3a68f0,
        1 => 0x3a6900,
        2 => 0x3a6910,
        3 => 0x3a6920,
        _ => return 0,
    };
    print(m, e, &[text]);
    for (k, t) in HEADER_WORDS.iter().enumerate() {
        let w = m.r32(h + 4 + 4 * k as u32);
        print(m, e, &[0x3a67d0, *t, w]);
    }
    header_body(m, e, r, h, false);
    print(m, e, &[0x3a66e8]);
    1
}

/// The header's offsets made pointers and handed to the virtuals, for `ResolveDataHeader` (common, 0x252e18) and the
/// PS2's (0x255630, `ps2`): the PS2's also makes +0x84 a pointer with the +0x68 pair and +0x64 a second time after
/// +0x5c (it is already a pointer then: the course's +0x64 gets the header's address added twice)
fn header_body(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, h: u32, ps2: bool) {
    // the offset at `at` made a pointer when set: `Some(pointer)`
    let fix = |m: &mut Mem, at: u32| {
        let o = m.r32(h + at);
        (o != 0).then(|| {
            let p = o.wrapping_add(h);
            m.w32(h + at, p);
            p
        })
    };
    fix(m, 0x50);
    if let Some(p) = fix(m, 0x54) {
        let n = m.r32(h + 0x18);
        vcall(m, e, r, 0x98, &[n, p]);
    }
    fix(m, 0x64);
    crate::course_lookup::index_table_08(m, r);
    crate::course_lookup::index_table_0c(m, r);
    let p = m.r32(h + 0x50);
    if p != 0 {
        let n = m.r32(h + 0x14);
        vcall(m, e, r, 0x108, &[n, p]);
    }
    // a pair: the second offset decides, the first is made a pointer with it (without a test of its own)
    let pair = |m: &mut Mem, e: &mut dyn ResolveEnv, a: u32, n_at: u32, v1: u32, v2: u32, also: Option<u32>| {
        if let Some(q) = fix(m, a + 4) {
            let p = m.r32(h + a).wrapping_add(h);
            m.w32(h + a, p);
            if let Some(at) = also {
                let v = m.r32(h + at).wrapping_add(h);
                m.w32(h + at, v);
            }
            let n = m.r32(h + n_at);
            vcall(m, e, r, v1, &[n, p, q]);
            let n = m.r32(h + n_at);
            let q = m.r32(h + a + 4);
            vcall(m, e, r, v2, &[n, q]);
        }
    };
    pair(m, e, 0x68, 0x2c, 0x68, 0x70, ps2.then_some(0x84));
    pair(m, e, 0x70, 0x30, 0xb8, 0xc0, None);
    fix(m, 0x40);
    fix(m, 0x44);
    if let Some(p) = fix(m, 0x48) {
        let n = m.r32(h + 0xc);
        vcall(m, e, r, 0x60, &[n, p]);
    }
    if let Some(p) = fix(m, 0x4c) {
        let n = m.r32(h + 0x10);
        vcall(m, e, r, 0xb0, &[n, p]);
    }
    fix(m, 0x58);
    if let Some(p) = fix(m, 0x5c) {
        let q = m.r32(h + 0x60).wrapping_add(h);
        m.w32(h + 0x60, q);
        let n = m.r32(h + 0x20);
        vcall(m, e, r, 0xe0, &[n, p, q]);
        let n = m.r32(h + 0x24);
        let (p, q) = (m.r32(h + 0x5c), m.r32(h + 0x60));
        vcall(m, e, r, 0xe8, &[n, p, q]);
    }
    if ps2 {
        fix(m, 0x64);
    }
    pair(m, e, 0x78, 0x38, 0xf0, 0xf8, None);
    if let Some(p) = fix(m, 0x80) {
        vcall(m, e, r, 0x118, &[p]);
    }
}

/// `Mem_Free` 0x14a040
pub const MEM_FREE: u32 = 0x14a040;
/// `SphereTreeBufCache`'s table, `SphereTreeBufCache_FreeAll` 0x238dd0 and its destructor 0x23b520
pub const SPHERE_CACHE_VT: u32 = 0x3a40f8;
pub const SPHERE_CACHE_FREE_ALL: u32 = 0x238dd0;
pub const SPHERE_CACHE_DESTRUCT: u32 = 0x23b520;

/// `Course_FreeCollision` 0x25fd40(c) (`sp` the stack pointer on entry): +0x14 and +0x20 freed and cleared; the
/// array at +0x18 (8 bytes each, its count 0x10 bytes before it) emptied from the end (`Mem_DeleteIfFlag9`
/// 0x260fa0 with 0: nothing), freed from its count and cleared; +0x24 freed and cleared; the array at +0x1c (0x150
/// bytes each) destroyed from the end through each one's virtual +8 with 0, freed and cleared (both loops read the
/// array again each time); then a `SphereTreeBufCache` made on the stack (`sp` − 0x50), emptied
/// (`SphereTreeBufCache_FreeAll`) and destroyed (with 2)
pub fn free_collision(m: &mut Mem, e: &mut dyn ResolveEnv, c: u32, sp: u32) {
    let free = |m: &mut Mem, e: &mut dyn ResolveEnv, at: u32| {
        let p = m.r32(c + at);
        if p != 0 {
            e.call(m, MEM_FREE, &[p]);
            m.w32(c + at, 0);
        }
    };
    free(m, e, 0x14);
    free(m, e, 0x20);
    let a = m.r32(c + 0x18);
    if a != 0 {
        let mut s = a.wrapping_add(m.r32(a.wrapping_sub(0x10)) << 3);
        let mut a = a;
        while a != s {
            s = s.wrapping_sub(8);
            // `Mem_DeleteIfFlag9`(s, 0) (`copies::delete_if`): deletes nothing
            a = m.r32(c + 0x18);
        }
        e.call(m, MEM_FREE, &[a.wrapping_sub(0x10)]);
        m.w32(c + 0x18, 0);
    }
    free(m, e, 0x24);
    let a = m.r32(c + 0x1c);
    if a != 0 {
        let mut s = m.r32(a.wrapping_sub(0x10)).wrapping_mul(0x150).wrapping_add(a);
        let mut a = a;
        while a != s {
            s = s.wrapping_sub(0x150);
            let vt = m.r32(s);
            let me = s.wrapping_add(m.r16(vt + 8) as i16 as u32);
            e.call(m, m.r32(vt + 0xc), &[me, 0]);
            a = m.r32(c + 0x1c);
        }
        e.call(m, MEM_FREE, &[a.wrapping_sub(0x10)]);
        m.w32(c + 0x1c, 0);
    }
    let frame = sp.wrapping_sub(0x50);
    m.w32(frame, SPHERE_CACHE_VT);
    e.call(m, SPHERE_CACHE_FREE_ALL, &[frame]);
    e.call(m, SPHERE_CACHE_DESTRUCT, &[frame, 2]);
}

/// The PS2 header's words printed by its `ResolveDataHeader`: (offset, format, name's text); +0x30 and +0x4c are not
const PS2_HEADER_WORDS: [(u32, u32, u32); 30] = [
    (4, 0x3a7220, 0x3a7230),
    (8, 0x3a7220, 0x3a7248),
    (0xc, 0x3a7220, 0x3a7258),
    (0x10, 0x3a7268, 0x3a7278),
    (0x14, 0x3a7220, 0x3a7290),
    (0x18, 0x3a7220, 0x3a72a0),
    (0x1c, 0x3a7220, 0x3a72b8),
    (0x20, 0x3a7220, 0x3a72c8),
    (0x24, 0x3a7220, 0x3a72d8),
    (0x28, 0x3a7220, 0x3a72f0),
    (0x2c, 0x3a7220, 0x3a7308),
    (0x34, 0x3a7220, 0x3a7318),
    (0x38, 0x3a7220, 0x3a7328),
    (0x3c, 0x3a7220, 0x3a7338),
    (0x40, 0x3a7220, 0x3a7348),
    (0x44, 0x3a7220, 0x3a7360),
    (0x48, 0x3a7220, 0x3a7370),
    (0x50, 0x3a7220, 0x3a7380),
    (0x54, 0x3a7220, 0x3a7390),
    (0x58, 0x3a7220, 0x3a73a8),
    (0x5c, 0x3a7220, 0x3a73b8),
    (0x60, 0x3a7220, 0x3a73c8),
    (0x64, 0x3a7220, 0x3a73e0),
    (0x68, 0x3a7220, 0x3a73f8),
    (0x6c, 0x3a7220, 0x3a7410),
    (0x70, 0x3a7268, 0x3a7420),
    (0x74, 0x3a7268, 0x3a7440),
    (0x78, 0x3a7220, 0x3a7458),
    (0x7c, 0x3a7220, 0x3a7470),
    (0x80, 0x3a7220, 0x3a7480),
];

/// `cCourseResolve_PS2::ResolveDataHeader` 0x255630(r, h): the common pass (0x252e18) with the PS2's texts (the
/// version bytes, the kind 0 to 3 or the answer is 0, the words without +0x30 and +0x4c), +0x84 made a pointer with
/// the models' pair and +0x64 made one twice ([`header_body`]); 1
pub fn resolve_data_header_ps2(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, h: u32) -> u32 {
    print(m, e, &[0x3a71a8]);
    let b = |m: &Mem, k: u32| m.r8(h + k) as i8 as i32 as u32;
    let v = [b(m, 0), b(m, 1), b(m, 2)];
    print(m, e, &[0x3a71c8, v[0], v[1], v[2]]);
    let text = match m.r8(h + 3) as i8 {
        0 => 0x3a71e0,
        1 => 0x3a71f0,
        2 => 0x3a7200,
        3 => 0x3a7210,
        _ => return 0,
    };
    print(m, e, &[text]);
    for (at, fmt, t) in PS2_HEADER_WORDS {
        let w = m.r32(h + at);
        print(m, e, &[fmt, t, w]);
    }
    header_body(m, e, r, h, true);
    print(m, e, &[0x3a7490]);
    1
}

/// `cCourseResolve_Common::Resolve` 0x252350(r, ltg, pbd) (`sp` the stack pointer on entry, its frame 0x4e60
/// bytes): 3 without the grid, 4 without the data, 6 with more than 4000 particle instances (`pbd`+0x2c); else the
/// grid and data kept (+0 / +4), the index tables on the stack (+8 at its bottom, +0xc 16000 bytes above), the data
/// header resolved (virtual +0x58) and then the grid's (+0x38, with both): 0 when both answer, 1 when one fails
pub fn resolve(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, ltg: u32, pbd: u32, sp: u32) -> u32 {
    if ltg == 0 {
        return 3;
    }
    if pbd == 0 {
        return 4;
    }
    if (m.r32(pbd + 0x2c) as i32) >= 0xfa1 {
        return 6;
    }
    let frame = sp.wrapping_sub(0x4e60);
    m.w32(r + 0xc, frame + 0x3e80);
    m.w32(r, ltg);
    m.w32(r + 4, pbd);
    m.w32(r + 8, frame);
    if vcall(m, e, r, 0x58, &[pbd]) == 0 {
        return 1;
    }
    if vcall(m, e, r, 0x38, &[ltg, pbd]) == 0 {
        return 1;
    }
    0
}

/// The float at `at` as the debug print's double (`__extendsfdf2`)
fn dbl(m: &mut Mem, e: &mut dyn ResolveEnv, at: u32) -> u32 {
    let f = f32::from_bits(m.r32(at));
    e.call_f(m, EXTENDSFDF2, &[], f)
}

/// The three floats at `at` printed as doubles with `fmt` and the name `t`
fn print3(m: &mut Mem, e: &mut dyn ResolveEnv, fmt: u32, t: u32, at: u32) {
    let d = [dbl(m, e, at), dbl(m, e, at + 4), dbl(m, e, at + 8)];
    print(m, e, &[fmt, t, d[0], d[1], d[2]]);
}

/// The word at `at` printed with the name `t` (format 0x3a6610)
fn print_word(m: &mut Mem, e: &mut dyn ResolveEnv, t: u32, at: u32) {
    let w = m.r32(at);
    print(m, e, &[0x3a6610, t, w]);
}

/// The word at `at` made a pointer (`base` added) when it is not 0: `Some(pointer)`
fn fix_from(m: &mut Mem, at: u32, base: u32) -> Option<u32> {
    let o = m.r32(at);
    (o != 0).then(|| {
        let p = o.wrapping_add(base);
        m.w32(at, p);
        p
    })
}

/// `cCourseResolve_Common::ResolveTGroupHeader` 0x252470(r, ltg, pbd): the grid's header printed (the version bytes
/// and byte order read from `pbd`, as the game does; the box, sizes and counts from `ltg`), its +0x4c (the TGroups'
/// table) and +0x50 made pointers, the TGroups resolved (virtual +0x40): whether that answered
pub fn resolve_tgroup_header(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, ltg: u32, pbd: u32) -> u32 {
    print(m, e, &[0x3a6550]);
    let b = |m: &Mem, k: u32| m.r8(pbd + k) as i8 as i32 as u32;
    let v = [b(m, 0), b(m, 1), b(m, 2)];
    print(m, e, &[0x3a6568, v[0], v[1], v[2]]);
    let order = if m.r8(pbd + 3) == 0 { 0x3a6590 } else { 0x3a6598 };
    print(m, e, &[0x3a6580, order]);
    print3(m, e, 0x3a65a0, 0x3a65c0, ltg + 4);
    print3(m, e, 0x3a65a0, 0x3a65d0, ltg + 0x10);
    print3(m, e, 0x3a65a0, 0x3a65e0, ltg + 0x1c);
    let d = dbl(m, e, ltg + 0x28);
    print(m, e, &[0x3a65f0, 0x3a6600, d]);
    for (at, t) in
        [(0x2c, 0x3a6620), (0x30, 0x3a6630), (0x34, 0x3a6640), (0x38, 0x3a6650), (0x3c, 0x3a6660), (0x34, 0x3a6640)]
    {
        print_word(m, e, t, ltg + at);
    }
    let d = dbl(m, e, ltg + 0x40);
    print(m, e, &[0x3a65f0, 0x3a6670, d]);
    for (at, t) in [(0x44, 0x3a6680), (0x48, 0x3a6690), (0x4c, 0x3a66a0), (0x50, 0x3a66b8)] {
        print_word(m, e, t, ltg + at);
    }
    for at in [0x4c, 0x50] {
        let v = m.r32(ltg + at).wrapping_add(ltg);
        m.w32(ltg + at, v);
    }
    let ok = vcall(m, e, r, 0x40, &[ltg]) != 0;
    print(m, e, &[if ok { 0x3a66e8 } else { 0x3a66c8 }]);
    ok as u32
}

/// `cCourseResolve_Common::ResolveTGroups` 0x252748(r, ltg): each of the grid's TGroups (+0x34 of them, their
/// offsets at +0x4c, the count read again after each) that is set made a pointer and resolved (virtual +0x48); 1
pub fn resolve_tgroups(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, ltg: u32) -> u32 {
    print(m, e, &[0x3a6708]);
    let mut n = m.r32(ltg + 0x34);
    let mut p = m.r32(ltg + 0x4c);
    let mut i = 0u32;
    while (i as i32) < (n as i32) {
        if let Some(t) = fix_from(m, p, ltg) {
            vcall(m, e, r, 0x48, &[t]);
            n = m.r32(ltg + 0x34);
        }
        i += 1;
        p = p.wrapping_add(4);
    }
    1
}

/// The short at `at` as the debug print reads it (signed)
fn short(m: &Mem, at: u32) -> u32 {
    m.r16(at) as i16 as i32 as u32
}

/// The `n_at` (signed short) numbers in the table at the word `p_at` of `t` turned into records by `get`
fn numbers(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, t: u32, n_at: u32, p_at: u32, get: u32) {
    let mut p = m.r32(t + p_at);
    let mut i = 0i32;
    while i < short(m, t + n_at) as i32 {
        i += 1;
        let k = m.r32(p);
        let v = e.call(m, get, &[r, k]);
        m.w32(p, v);
        p = p.wrapping_add(4);
    }
}

pub const GET_PATCH: u32 = 0x2549f8;
pub const GET_PARTICLE_INSTANCE: u32 = 0x254a50;
pub const GET_LIGHT: u32 = 0x254a80;
pub const GET_CAMERA: u32 = 0x254b78;

/// `cCourseResolve_Common::ResolveTGroup` 0x2527e0(r, t): the TGroup printed (its box, its counts), +0x38 made a
/// pointer, then +0x3c, +0x40, +0x50, +0x44, +0x48, +0x4c when set; its 16 INodes (0x4c bytes each from +0x54)
/// resolved (virtual +0x50 with the TGroup); then the numbers in its tables made records: patches (+0x24 of them at
/// +0x3c), instances (+0x26, +0x40), particle instances (+0x2e, +0x50), splines (+0x28, +0x44), lights (+0x2a,
/// +0x48 and +0x2c, +0x4c), each count read again each time; 1
pub fn resolve_tgroup(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, t: u32) -> u32 {
    print(m, e, &[0x3a6720]);
    print3(m, e, 0x3a65a0, 0x3a65c0, t);
    print3(m, e, 0x3a65a0, 0x3a65d0, t + 0xc);
    print3(m, e, 0x3a65a0, 0x3a65e0, t + 0x18);
    for (at, n) in [
        (0x24, 0x3a6738),
        (0x26, 0x3a6748),
        (0x2e, 0x3a6758),
        (0x28, 0x3a6770),
        (0x2a, 0x3a6780),
        (0x2a, 0x3a6798),
        (0x34, 0x3a67b0),
    ] {
        let s = short(m, t + at);
        print(m, e, &[0x3a6610, n, s]);
    }
    let v = m.r32(t + 0x38).wrapping_add(t);
    m.w32(t + 0x38, v);
    for at in [0x3c, 0x40, 0x50, 0x44, 0x48, 0x4c] {
        fix_from(m, t + at, t);
    }
    for k in 0..16 {
        vcall(m, e, r, 0x50, &[t, t + 0x54 + 0x4c * k]);
    }
    numbers(m, e, r, t, 0x24, 0x3c, GET_PATCH);
    numbers(m, e, r, t, 0x26, 0x40, GET_INSTANCE);
    numbers(m, e, r, t, 0x2e, 0x50, GET_PARTICLE_INSTANCE);
    numbers(m, e, r, t, 0x28, 0x44, GET_SPLINE);
    numbers(m, e, r, t, 0x2a, 0x48, GET_LIGHT);
    numbers(m, e, r, t, 0x2c, 0x4c, GET_LIGHT);
    1
}

/// `cCourseResolve_Common::ResolveINode` 0x252b88(r, t, n): the INode printed, its six table offsets (+0x34..+0x48)
/// made pointers from the TGroup `t` when set; 1
pub fn resolve_inode(m: &mut Mem, e: &mut dyn ResolveEnv, t: u32, n: u32) -> u32 {
    print(m, e, &[0x3a67c0]);
    print3(m, e, 0x3a65a0, 0x3a65c0, n);
    print3(m, e, 0x3a65a0, 0x3a65d0, n + 0xc);
    print3(m, e, 0x3a65a0, 0x3a65e0, n + 0x18);
    for (at, k) in [
        (0x24, 0x3a67e0),
        (0x26, 0x3a67f8),
        (0x28, 0x3a6810),
        (0x2a, 0x3a6828),
        (0x2c, 0x3a6780),
        (0x2e, 0x3a6798),
        (0x30, 0x3a6840),
    ] {
        let s = short(m, n + at);
        print(m, e, &[0x3a67d0, k, s]);
    }
    for (at, k) in
        [(0x34, 0x3a6860), (0x38, 0x3a6870), (0x3c, 0x3a6880), (0x40, 0x3a6890), (0x44, 0x3a68a8), (0x48, 0x3a68c0)]
    {
        let w = m.r32(n + at);
        print(m, e, &[0x3a67d0, k, w]);
    }
    for at in [0x34, 0x38, 0x3c, 0x40, 0x44, 0x48] {
        fix_from(m, n + at, t);
    }
    1
}

/// `cCourseResolve_Common::ResolveModel` 0x253630(r, p): the model printed, +8 (its hierarchy) made a pointer, +0xc
/// the instance index table's (+8) word of its number, the hierarchy resolved (virtual +0x80 with the count +4); 1
pub fn resolve_model(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6be8]);
    for (at, t) in [(0, 0x3a6c00), (4, 0x3a6c10), (8, 0x3a6c20), (0xc, 0x3a6c38)] {
        print_word(m, e, t, p + at);
    }
    let d = dbl(m, e, p + 0x14);
    print(m, e, &[0x3a65f0, 0x3a6c50, d]);
    print3(m, e, 0x3a65a0, 0x3a6c60, p + 0x18);
    for (at, t) in [(0x24, 0x3a6c70), (0x2c, 0x3a6c80), (0x30, 0x3a6c90)] {
        print_word(m, e, t, p + at);
    }
    let h = m.r32(p + 8).wrapping_add(p);
    let n = m.r32(p + 4);
    m.w32(p + 8, h);
    let k = m.r32(p + 0xc);
    let v = m.r32((k << 2).wrapping_add(m.r32(r + 8)));
    m.w32(p + 0xc, v);
    vcall(m, e, r, 0x80, &[n, h]);
    1
}

/// `cCourseResolve_Common::ResolveModelHierarchies` 0x2537d8(r, n, p): each entry (6 words) printed; its three
/// meshes (+4, +8, +0xc) made pointers when set and resolved (virtual +0x88) unless one before it is the same
/// mesh; +0x14 the hierarchy (0x346440 for -1); +0x10 the animation made a pointer and resolved (+0xa0) when set; 1
pub fn resolve_model_hierarchies(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, n: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6ca0]);
    let mut p = p;
    for _ in 0..times(n) {
        print(m, e, &[0x3a6cc0]);
        for (at, t) in [(0, 0x3a6ce0), (4, 0x3a6cf0), (8, 0x3a6d08), (0xc, 0x3a6d20), (0x10, 0x3a6d38)] {
            print_word(m, e, t, p + at);
        }
        if let Some(a) = fix_from(m, p + 4, p) {
            vcall(m, e, r, 0x88, &[a]);
        }
        if let Some(b) = fix_from(m, p + 8, p) {
            if m.r32(p + 4) != b {
                vcall(m, e, r, 0x88, &[b]);
            }
        }
        if let Some(c) = fix_from(m, p + 0xc, p) {
            if m.r32(p + 4) != c && m.r32(p + 8) != c {
                vcall(m, e, r, 0x88, &[c]);
            }
        }
        let h = m.r32(p + 0x14);
        m.w32(p + 0x14, if h != u32::MAX { h.wrapping_add(p) } else { NO_HIERARCHY });
        if let Some(a) = fix_from(m, p + 0x10, p) {
            vcall(m, e, r, 0xa0, &[a]);
        }
        p = p.wrapping_add(0x18);
    }
    1
}

/// `cCourseResolve_Common::ResolveMesh` 0x2539b0(r, mesh): the mesh printed, +0x28 (its contexts' offsets) made a
/// pointer, each of the +0x20 contexts made a pointer and resolved (virtual +0x90), the count read again each time; 1
pub fn resolve_mesh(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, mesh: u32) -> u32 {
    print(m, e, &[0x3a6d50]);
    print_word(m, e, 0x3a6d68, mesh);
    print3(m, e, 0x3a65a0, 0x3a65c0, mesh + 4);
    print3(m, e, 0x3a65a0, 0x3a65d0, mesh + 0x10);
    for (at, t) in [(0x1c, 0x3a6d70), (0x20, 0x3a6c70), (0x24, 0x3a6d78)] {
        print_word(m, e, t, mesh + at);
    }
    let mut q = m.r32(mesh + 0x28).wrapping_add(mesh);
    m.w32(mesh + 0x28, q);
    let mut i = 0i32;
    while i < m.r32(mesh + 0x20) as i32 {
        i += 1;
        let c = m.r32(q).wrapping_add(q);
        m.w32(q, c);
        q = q.wrapping_add(4);
        vcall(m, e, r, 0x90, &[c]);
    }
    1
}

/// `cCourseResolve_PS2::ResolveMeshContext` 0x255c20(r, c): the context printed, +0xc (its VIF data) made a pointer
/// from the course's +0x84; 1
pub fn resolve_mesh_context_ps2(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, c: u32) -> u32 {
    print(m, e, &[0x3a74b8]);
    for (at, t) in [(0, 0x3a74d8), (4, 0x3a74e0), (0xc, 0x3a74f0)] {
        let w = m.r32(c + at);
        print(m, e, &[0x3a7220, t, w]);
    }
    let v = m.r32(c + 0xc).wrapping_add(m.r32(m.r32(r + 4) + 0x84));
    m.w32(c + 0xc, v);
    1
}

/// `cCourseResolve_Common::ResolveAnimation` 0x254078(r, a): +0x20 (its channels' offsets) made a pointer, each of
/// the +0x1c channels made a pointer from `a` and resolved (virtual +0xa8), the count read again each time; 1
pub fn resolve_animation(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, a: u32) -> u32 {
    print(m, e, &[0x3a6ea8]);
    let mut q = m.r32(a + 0x20).wrapping_add(a);
    m.w32(a + 0x20, q);
    let mut i = 0i32;
    while i < m.r32(a + 0x1c) as i32 {
        i += 1;
        let c = m.r32(q).wrapping_add(a);
        m.w32(q, c);
        q = q.wrapping_add(4);
        vcall(m, e, r, 0xa8, &[c]);
    }
    1
}

/// `cCourseResolve_Common::ResolveChannel` 0x254120(r, c): +4 made a pointer; 1
pub fn resolve_channel(m: &mut Mem, e: &mut dyn ResolveEnv, c: u32) -> u32 {
    print(m, e, &[0x3a6ec0]);
    let v = m.r32(c + 4).wrapping_add(c);
    m.w32(c + 4, v);
    1
}

/// `cCourseResolve_Common::ResolveParticleModel` 0x253c50(r, p): the model printed, +8 (its hierarchy) made a
/// pointer and resolved (virtual +0xd0 with the count +4); 1
pub fn resolve_particle_model(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, p: u32) -> u32 {
    print(m, e, &[0x3a6dd0]);
    for (at, t) in [(0, 0x3a6c00), (4, 0x3a6c10), (8, 0x3a6c20)] {
        print_word(m, e, t, p + at);
    }
    let d = dbl(m, e, p + 0x10);
    print(m, e, &[0x3a65f0, 0x3a6c50, d]);
    let h = m.r32(p + 8).wrapping_add(p);
    let n = m.r32(p + 4);
    m.w32(p + 8, h);
    vcall(m, e, r, 0xd0, &[n, h]);
    1
}

/// `cCourseResolve_PS2::ResolveParticleMesh` 0x255cc0(r, mesh): the mesh printed, +0x24 made a pointer; 1
pub fn resolve_particle_mesh_ps2(m: &mut Mem, e: &mut dyn ResolveEnv, mesh: u32) -> u32 {
    print(m, e, &[0x3a7500]);
    let w = m.r32(mesh);
    print(m, e, &[0x3a7220, 0x3a74d8, w]);
    print3(m, e, 0x3a7518, 0x3a7538, mesh + 4);
    print3(m, e, 0x3a7518, 0x3a7548, mesh + 0x10);
    for (at, t) in [(0x1c, 0x3a7558), (0x20, 0x3a7560)] {
        let w = m.r32(mesh + at);
        print(m, e, &[0x3a7220, t, w]);
    }
    let v = m.r32(mesh + 0x24).wrapping_add(mesh);
    m.w32(mesh + 0x24, v);
    1
}

/// `cCourseResolve_Common::ResolveCamera` 0x254398(r, c): the camera printed, +0x54 (its animation) made a pointer
/// and resolved (virtual +0xa0) when set; 1
pub fn resolve_camera(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, c: u32) -> u32 {
    print(m, e, &[0x3a6f48]);
    print_word(m, e, 0x3a6f60, c);
    print3(m, e, 0x3a65a0, 0x3a6f70, c + 4);
    print3(m, e, 0x3a65a0, 0x3a6f80, c + 0x10);
    print_word(m, e, 0x3a6f90, c + 0x1c);
    print_word(m, e, 0x3a6f98, c + 0x20);
    let d = dbl(m, e, c + 0x24);
    print(m, e, &[0x3a65f0, 0x3a6fa8, d]);
    for (at, t) in [(0x28, 0x3a6fd0), (0x30, 0x3a6fe0)] {
        let d = [dbl(m, e, c + at), dbl(m, e, c + at + 4)];
        print(m, e, &[0x3a6fb8, t, d[0], d[1]]);
    }
    print3(m, e, 0x3a65a0, 0x3a6ff0, c + 0x38);
    print3(m, e, 0x3a65a0, 0x3a7000, c + 0x44);
    if let Some(a) = fix_from(m, c + 0x54, c) {
        vcall(m, e, r, 0xa0, &[a]);
    }
    1
}

/// `cCourseResolve_Common::ResolveHashTable` 0x2546a8(r, t): the block printed; each of its six tables (a count,
/// then the table's offset, 8 bytes an entry: the hash, a number) made a pointer and every entry's number made a
/// record: patches, instances, instances by id (0x2522e0), lights, spline segments, cameras; 1
pub fn resolve_hash_table(m: &mut Mem, e: &mut dyn ResolveEnv, r: u32, t: u32) -> u32 {
    print(m, e, &[0x3a7028]);
    for (at, k) in [
        (0, 0x3a7048),
        (4, 0x3a6738),
        (0xc, 0x3a6948),
        (0x14, 0x3a69d8),
        (0x1c, 0x3a6998),
        (0x24, 0x3a6770),
        (0x2c, 0x3a6a10),
    ] {
        print_word(m, e, k, t + at);
    }
    for (at, get) in [
        (4, GET_PATCH),
        (0xc, GET_INSTANCE),
        (0x14, LOOKUP_INSTANCE),
        (0x1c, GET_LIGHT),
        (0x24, GET_SPLINE_SEGMENT),
        (0x2c, GET_CAMERA),
    ] {
        let v = m.r32(t + at + 4).wrapping_add(t);
        m.w32(t + at + 4, v);
        let mut i = 0u32;
        while (i as i32) < m.r32(t + at) as i32 {
            let q = m.r32(t + at + 4).wrapping_add(i << 3);
            let k = m.r32(q + 4);
            let v = e.call(m, get, &[r, k]);
            m.w32(m.r32(t + at + 4).wrapping_add(i << 3) + 4, v);
            i += 1;
        }
    }
    1
}

/// A resolver's calls handed to the camera steps (`camera_misc`), which take their own kind of host
struct Fwd<'a>(&'a mut dyn ResolveEnv);
impl crate::camera_misc::CamMiscEnv for Fwd<'_> {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.0.call(m, f, args)
    }
    fn call_f(&mut self, m: &mut Mem, f: u32, args: &[u32], f12: f32) -> u32 {
        self.0.call_f(m, f, args, f12)
    }
}

/// For a host: the resolve's steps that the world's table (0x3a7d50) reaches, the course's getters they call and
/// the loader's debug print, by address (`a` the arguments, `f12` the float one); `None` for any other address.
/// `Resolve` 0x252350 itself is the host's, which gives it its stack frame.
pub fn answer(m: &mut Mem, e: &mut dyn ResolveEnv, f: u32, a: &[u32], f12: f32) -> Option<u32> {
    let x = |k: usize| a.get(k).copied().unwrap_or(0);
    Some(match f {
        0x255630 => resolve_data_header_ps2(m, e, x(0), x(1)),
        0x252e18 => resolve_data_header(m, e, x(0), x(1)),
        0x252470 => resolve_tgroup_header(m, e, x(0), x(1), x(2)),
        0x252748 => resolve_tgroups(m, e, x(0), x(1)),
        0x2527e0 => resolve_tgroup(m, e, x(0), x(1)),
        0x252b88 => resolve_inode(m, e, x(1), x(2)),
        0x253400 => resolve_instances(m, e, x(0), x(1), x(2)),
        0x2534c8 => resolve_particle_instances(m, e, x(0), x(1), x(2)),
        0x253540 => resolve_pointers(m, e, 0x3a6bb0, x(1), x(2), x(3)),
        0x253b60 => resolve_pointers(m, e, 0x3a6d88, x(1), x(2), x(3)),
        0x2535b0 => resolve_records(m, e, x(0), 0x3a6bd0, 0x78, x(1), x(2)),
        0x253bd0 => resolve_records(m, e, x(0), 0x3a6db0, 0xc8, x(1), x(2)),
        0x253630 => resolve_model(m, e, x(0), x(1)),
        0x2537d8 => resolve_model_hierarchies(m, e, x(0), x(1), x(2)),
        0x2539b0 => resolve_mesh(m, e, x(0), x(1)),
        0x253b58 => resolve_mesh_context(),
        0x255c20 => resolve_mesh_context_ps2(m, e, x(0), x(1)),
        0x253fb0 => resolve_material_blocks(m, e, x(0), x(1), x(2)),
        0x254078 => resolve_animation(m, e, x(0), x(1)),
        0x254120 => resolve_channel(m, e, x(1)),
        0x253c50 => resolve_particle_model(m, e, x(0), x(1)),
        0x253d30 => resolve_particle_hierarchies(m, e, x(0), x(1), x(2)),
        0x253e80 => resolve_particle_mesh(m, e, x(1)),
        0x255cc0 => resolve_particle_mesh_ps2(m, e, x(1)),
        0x254160 => resolve_splines(m, e, x(0), x(1)),
        0x2541e8 => resolve_spline_segments(m, e, x(0), x(1)),
        0x2542a8 => crate::camera_misc::resolve_camera_pointers(m, &mut Fwd(e), x(1), x(2), x(3)),
        0x254318 => crate::camera_misc::resolve_cameras(m, &mut Fwd(e), x(0), x(1), x(2)),
        0x254398 => resolve_camera(m, e, x(0), x(1)),
        0x254600 => resolve_materials(m, e, x(0), x(1), x(2)),
        0x254678 => vf33(m, x(0), x(1)),
        0x2546a8 => resolve_hash_table(m, e, x(0), x(1)),
        0x254e58 => crate::course_lookup::index_table_08(m, x(0)),
        0x254e98 => crate::course_lookup::index_table_0c(m, x(0)),
        LOOKUP_INSTANCE => crate::course_lookup::instance_by_id(m, x(0), x(1)),
        LOOKUP_PARTICLE => crate::fog::fog_def(m, x(0), x(1)),
        GET_PATCH => crate::course_lookup::patch(m, x(0), x(1)),
        GET_INSTANCE => crate::course_lookup::instance(m, x(0), x(1)),
        GET_PARTICLE_INSTANCE => crate::course_lookup::particle_instance(m, x(0), x(1)),
        GET_LIGHT => crate::course_lookup::light(m, x(0), x(1)),
        GET_MATERIAL => crate::course_lookup::material(m, x(0), x(1)),
        GET_SPLINE => crate::course_lookup::spline(m, x(0), x(1)),
        GET_SPLINE_SEGMENT => crate::course_lookup::spline_segment(m, x(0), x(1)),
        GET_CAMERA => crate::camera_misc::course_get_camera(m, x(0), x(1)),
        // the loader's debug print (`Course_DebugPrint` 0x255310) prints nothing; its doubles (`__extendsfdf2`)
        DEBUG_PRINT => 0,
        EXTENDSFDF2 => (f12 as f64).to_bits() as u32,
        _ => return None,
    })
}
