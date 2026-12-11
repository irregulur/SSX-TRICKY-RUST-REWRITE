//! The course's textures on the game's memory (board row E1k2g2f): `World_LoadTextures` 0x2609d0 (each shape of a
//! `.ssh` handed to the renderer, its answers kept in a table), `Course_RemapTextures` 0x2606f8 (the materials' and
//! the patches' texture numbers made the renderer's) and `Course_RemapLightmapTextures` 0x260898 (the patches'
//! lightmaps'), as the start host runs them for the front end's world. Checked byte for byte against the game on
//! every course (`tests/texremap_game.rs`).

use crate::fe3dstate::FeEnv;
use crate::pf::Mem;

/// `World_LoadTextures` 0x2609d0(w, path, out); its frame 0x90 bytes
pub const LOAD_TEXTURES: u32 = 0x2609d0;
pub const LOAD_FRAME: u32 = 0x90;
/// `Course_RemapTextures` 0x2606f8(w, path); its frame 0x60 bytes
pub const REMAP_TEXTURES: u32 = 0x2606f8;
pub const REMAP_FRAME: u32 = 0x60;
/// `Course_RemapLightmapTextures` 0x260898(w, path); its frame 0x80 bytes
pub const REMAP_LIGHTMAPS: u32 = 0x260898;
pub const REMAP_LIGHTMAPS_FRAME: u32 = 0x80;
/// "texidmap" 0x3a7d38, the heap's name for the table; "wrld" 0x3a7d48, the name given to the renderer
pub const STR_TEXIDMAP: u32 = 0x3a7d38;
pub const STR_WRLD: u32 = 0x3a7d48;

/// `gApp` 0x337c58 (+0x724 the renderer)
const GAPP: u32 = 0x337c58;
const FILE_EXISTS: u32 = 0x2c7e38;
const FILE_LOAD: u32 = 0x2c8a70;
const EAMEM_ALLOC: u32 = 0x2ccf70;
const EAMEM_SET: u32 = 0x2cc808;
const EAMEM_FREE: u32 = 0x2ccfc0;
const MEMSET: u32 = 0x2fb468;
const SHAPE_GET_ENTRY: u32 = 0x2c266c;
const SHAPE_GET_ENTRY_NAME: u32 = 0x2c2694;
const MEM_FREE: u32 = 0x14a040;
const GET_PATCH: u32 = crate::course_resolve::GET_PATCH;
const GET_MATERIAL: u32 = crate::course_resolve::GET_MATERIAL;

/// `World_LoadTextures` 0x2609d0(w, path, out) on its frame `sp`: 0 when the file is not there; else the `.ssh`
/// loaded (`File_Load` 0x2c8a70, 0x10), a table of a word per shape made ("texidmap", filled with 0xdeadc0ed), each
/// shape's name read into the frame (5 bytes cleared, `Shape_GetEntryName` 0x2c2694) and each shape there
/// (`Shape_GetEntry` 0x2c266c) handed to the renderer (`gApp+0x724`, its +0x154 with "wrld" and 0), the answer kept;
/// the file freed (`EAMem_Free` 0x2ccfc0), the table stored at `out`; 1. `w` is not read.
pub fn load_textures(m: &mut Mem, e: &mut dyn FeEnv, _w: u32, path: u32, out: u32, sp: u32) -> u32 {
    if e.call(m, FILE_EXISTS, &[path]) == 0 {
        return 0;
    }
    let file = e.call(m, FILE_LOAD, &[path, 0x10]);
    let size = m.r32(file + 8) << 2;
    let table = e.call(m, EAMEM_ALLOC, &[STR_TEXIDMAP, size, 0x10]);
    if table != 0 {
        e.call(m, EAMEM_SET, &[table, 0xdead_c0ed, size]);
    }
    let mut i = 0u32;
    let mut at = table;
    while (i as i32) < m.r32(file + 8) as i32 {
        e.call(m, MEMSET, &[sp, 0, 5]);
        e.call(m, SHAPE_GET_ENTRY_NAME, &[file, i, sp]);
        let shape = e.call(m, SHAPE_GET_ENTRY, &[file, i]);
        if shape != 0 {
            let r = m.r32(m.r32(GAPP) + 0x724);
            let vt = m.r32(r + 0x10);
            let me = r.wrapping_add(m.r16(vt + 0x150) as i16 as u32);
            let v = e.call(m, m.r32(vt + 0x154), &[me, shape, STR_WRLD, 0]);
            m.w32(at, v);
        }
        i += 1;
        at += 4;
    }
    e.call(m, EAMEM_FREE, &[file]);
    m.w32(out, table);
    1
}

/// The patches' four texture numbers (+0x1b0, halfwords) of the kind `kind` (3 bits each in +0x1ac): those not
/// negative made `remap(n)`
fn remap_patches(m: &mut Mem, e: &mut dyn FeEnv, w: u32, n: u32, kind: u32, remap: &dyn Fn(&Mem, u32) -> u16) {
    let mut i = 0u32;
    while (i as i32) < n as i32 {
        let p = e.call(m, GET_PATCH, &[w, i]);
        for k in 0..4 {
            let at = p + 0x1b0 + 2 * k;
            let t = m.r16(at) as i16;
            if t >= 0 && (m.r32(p + 0x1ac) as i32 >> (3 * k)) as u32 & 7 == kind {
                let v = remap(m, t as u32);
                m.w16(at, v);
            }
        }
        i += 1;
    }
}

/// `Course_RemapTextures` 0x2606f8(w, path) on its frame `sp`: the `.ssh`'s table (`World_LoadTextures`, at
/// `sp`; its answer not read); each material's (`Course_GetMaterial` 0x254af0, `*(w+4)+0x14` of them) four texture
/// numbers (halfwords, those not negative) made the table's (its word's low half), then its list (+0x44, when
/// there: a count and that many numbers) the table's words, and its first number (low half) its +0; each patch's
/// (`Course_GetPatch` 0x2549f8, `*(w+4)+8`) numbers of kind 1 the same; the table freed (`Mem_Free` 0x14a040)
pub fn remap_textures(m: &mut Mem, e: &mut dyn FeEnv, w: u32, path: u32, sp: u32) {
    e.call(m, LOAD_TEXTURES, &[w, path, sp]);
    let n = m.r32(m.r32(w + 4) + 0x14);
    let mut i = 0u32;
    while (i as i32) < n as i32 {
        let mat = e.call(m, GET_MATERIAL, &[w, i]);
        let table = m.r32(sp);
        for k in 0..4 {
            let at = mat + 2 * k;
            let t = m.r16(at) as i16;
            if t >= 0 {
                let v = m.r16(table.wrapping_add((t as i32 as u32) << 2));
                m.w16(at, v);
            }
        }
        let list = m.r32(mat + 0x44);
        if list != 0 {
            let mut k = 0u32;
            while (k as i32) < m.r32(list) as i32 {
                let at = list + 4 + 4 * k;
                let v = m.r32(m.r32(sp).wrapping_add(m.r32(at) << 2));
                m.w32(at, v);
                k += 1;
            }
            let v = m.r16(list + 4);
            m.w16(mat, v);
        }
        i += 1;
    }
    let n = m.r32(m.r32(w + 4) + 8);
    let table = m.r32(sp);
    remap_patches(m, e, w, n, 1, &|m, t| m.r16(table.wrapping_add(t << 2)));
    let table = m.r32(sp);
    if table != 0 {
        e.call(m, MEM_FREE, &[table]);
    }
}

/// `Course_RemapLightmapTextures` 0x260898(w, path) on its frame `sp`: the lightmaps' `.ssh`'s table
/// (`World_LoadTextures`, at `sp`); each patch's numbers of kind 5 made the table's, or −1 when the file was not
/// there; the table freed when it was (`Mem_Free` 0x14a040)
pub fn remap_lightmaps(m: &mut Mem, e: &mut dyn FeEnv, w: u32, path: u32, sp: u32) {
    let loaded = e.call(m, LOAD_TEXTURES, &[w, path, sp]) != 0;
    let n = m.r32(m.r32(w + 4) + 8);
    let table = m.r32(sp);
    remap_patches(m, e, w, n, 5, &|m, t| if loaded { m.r16(table.wrapping_add(t << 2)) } else { 0xffff });
    let table = m.r32(sp);
    if loaded && table != 0 {
        e.call(m, MEM_FREE, &[table]);
    }
}
