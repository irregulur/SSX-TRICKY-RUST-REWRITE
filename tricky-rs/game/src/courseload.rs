//! The course's render data loaded into the world (`gWorld` 0x346488, a `cCourseResolve`; board rows E1k2g2a/b):
//! the world's static constructor and `Course_LoadRenderData`, on the game's bytes ([`Mem`]), every call out through
//! [`FeEnv`].
//!
//! `Course_LoadRenderData` names the course's files `|data/models/<name><ext>` (the front end's name "ssxfe",
//! otherwise the course's file name, `Course_GetInfo` 0x186350): `.ltg` (the grid), `.pbd` (patches, objects,
//! models), `.ssh` (textures), `.ssf` (sphere trees and scripts), `.aip` (`.sop` in the show-off modes 3 and 5: the AI
//! paths), `.adl` (the sound's TGroups) and the lightmaps' `<name>_L.ssh` (a name of 7 or more letters cut to 6). The
//! renderer's two specular textures come from `data/textures/specmap.ssh` (the table 0x346f60: per course two 12-byte
//! entries, the shape's name and a word for the renderer), or the loader's defaults.

use crate::fe3dstate::FeEnv;
use crate::pf::Mem;

/// `gWorld`, the course's world
pub const WORLD: u32 = 0x346488;
pub const GAPP: u32 = 0x337c58;
/// The course played (`CAREER` +0x2af8) and the game mode (+0x2afc)
pub const COURSE: u32 = 0x32de88;
pub const MODE: u32 = 0x32de8c;
/// The specular textures' table: 12 rows of two (name[8], word)
pub const SPEC_TABLE: u32 = 0x346f60;
/// The light manager (`cLightMan`)
pub const LIGHT_MAN: u32 = 0x33efb8;
pub const SKY: u32 = 0x337ce8;
pub const AI_PATHS: u32 = 0x337fb8;
/// The UV scrollers' registry (0x600 bytes)
pub const UV_SCROLL_REGISTRY: u32 = 0x31d938;

pub const STR_SPECMAP: u32 = 0x3a7b80;
pub const STR_FRONT_END: u32 = 0x3a7ba0;
pub const STR_MODEL_PATH: u32 = 0x3a7bb8;
pub const STR_SOP: u32 = 0x3a8540;
pub const STR_AIP: u32 = 0x3a8538;
pub const STR_LTG: u32 = 0x3a8528;
pub const STR_PBD: u32 = 0x3a7b58;
pub const STR_SSH: u32 = 0x3a7bd0;
pub const STR_SSF: u32 = 0x3a8530;
pub const STR_ADL: u32 = 0x3a8548;
pub const STR_LIGHTMAP: u32 = 0x3a7be8;
pub const STR_PERCENT_S: u32 = 0x3a7bf0;
pub const STR_WORLD_SOUND: u32 = 0x3a7c78;

pub const COURSE_RESOLVE_CTOR: u32 = 0x25ece8;
pub const FILE_LOAD_ALLOC: u32 = 0x2c8018;
pub const FILE_LOAD: u32 = 0x2c8a70;
pub const SHAPE_FIND: u32 = 0x2c2528;
pub const EAMEM_ALLOC: u32 = 0x2ccf70;
pub const EAMEM_SET: u32 = 0x2cc808;
pub const EAMEM_FREE: u32 = 0x2ccfc0;
pub const COURSE_GET_INFO: u32 = 0x186350;
pub const SPRINTF: u32 = 0x2fca28;
pub const STRLEN: u32 = 0x2fd260;
pub const COLL_CACHE_INIT: u32 = 0x251ef8;
pub const LOAD_SPHERE_TREES: u32 = 0x25f598;
pub const TRY_RESOLVE_MODELS: u32 = 0x255df0;
pub const REMAP_TEXTURES: u32 = 0x2606f8;
pub const REMAP_LIGHTMAPS: u32 = 0x260898;
pub const SKY_INIT_LAYERS: u32 = 0x1859c0;
pub const SKY_LOAD: u32 = 0x185b18;
pub const AIP_LOAD: u32 = 0x197da0;
pub const AUDIO_TGROUPS_INIT: u32 = 0x22a470;
pub const AUDIO_TGROUPS_LOAD: u32 = 0x22a518;
pub const UV_SCROLL_CLEAR: u32 = 0x149a88;

/// The world's static constructor 0x260ea8 (`StaticInit_World`): seven vectors at 0x3d2d88 (16 bytes apart) set,
/// then the world made (`cCourseResolve::cCourseResolve` 0x25ece8 on 0x346488)
pub fn static_init_world(m: &mut Mem, e: &mut dyn FeEnv) {
    const ONE: u32 = 0x3f80_0000;
    const HALF: u32 = 0x3f00_0000;
    for (at, v) in [
        (0x3d2dc0u32, HALF),
        (0x3d2db0, 0x3b03_126f),
        (0x3d2d88, ONE),
        (0x3d2de8, ONE),
        (0x3d2df0, ONE),
        (0x3d2dd8, HALF),
        (0x3d2dc8, 0),
        (0x3d2da8, ONE),
        (0x3d2db8, 0),
        (0x3d2de0, HALF),
        (0x3d2dd0, ONE),
        (0x3d2dac, 0x3d9b_3d08),
        (0x3d2d98, ONE),
        (0x3d2d9c, 0x3ef2_fec5),
        (0x3d2da0, 0),
        (0x3d2d8c, 0x3f76_e979),
        (0x3d2d90, 0),
        (0x3d2dec, 0),
        (0x3d2ddc, 0),
        (0x3d2dcc, 0),
        (0x3d2dbc, 0),
    ] {
        m.w32(at, v);
    }
    e.call(m, COURSE_RESOLVE_CTOR, &[WORLD]);
}

/// `CellList_Clear` 0x260f90(w): the world's visible list (+0x3c) cleared (`VisList_Clear` 0x25ec88)
pub fn cell_list_clear(m: &mut Mem, w: u32) {
    crate::terraindraw::vis_clear(m, w + 0x3c);
}

/// `UVScroll_ClearRegistry` 0x149a88: the UV scrollers' registry (0x31d938, 0x600 bytes) zeroed (`EAMem_Set`)
pub fn uv_scroll_clear_registry(m: &mut Mem, e: &mut dyn FeEnv) {
    e.call(m, EAMEM_SET, &[UV_SCROLL_REGISTRY, 0, 0x600]);
}

/// A virtual call through the table at `obj + at`: the adjust halfword at `off`, the function at `off + 4`
fn vcall(m: &mut Mem, e: &mut dyn FeEnv, obj: u32, at: u32, off: u32, rest: &[u32]) -> u32 {
    let vt = m.r32(obj.wrapping_add(at));
    let me = obj.wrapping_add(m.r16(vt.wrapping_add(off)) as i16 as u32);
    let f = m.r32(vt.wrapping_add(off + 4));
    let mut a = vec![me];
    a.extend_from_slice(rest);
    e.call(m, f, &a)
}

/// The patch cache's records for the course played (`Course_LoadRenderData`'s first jump table, 0x3a7cb0): 0x50
/// for courses 1, 6, 7, 8 and 10, otherwise 0x28
fn cache_records(course: u32) -> u32 {
    match course.wrapping_sub(1) {
        0 | 5 | 6 | 7 | 9 => 0x50,
        _ => 0x28,
    }
}

/// The specular table's row for a course number (the second jump table, 0x3a7ce0; 12 the front end): Tokyo (9)
/// shares the front end's row 11, Alaska (10) has 9 and the 11th course 10; past 12, 11
fn spec_row(c: u32) -> u32 {
    match c {
        0..=8 => c,
        9 => 11,
        10 => 9,
        11 => 10,
        _ => 11,
    }
}

/// `Course_LoadRenderData` 0x25edf0(w, course) (`course` −1 the front end; `buf` 0x400 bytes of its stack for the
/// eight names, 0x80 each: `.ltg` +0, `.pbd` +0x80, `.ssh` +0x100, `.ssf` +0x180, `.aip` +0x200, `.adl` +0x280, the
/// lightmaps' `.ssh` +0x300, their name +0x380):
/// 1. the visible list cleared, +0xac8 cleared and the 0x200 words before it (+0x2c8..+0xac4, from the last) −1;
/// 2. the specular textures: `specmap.ssh` loaded (`File_LoadAlloc`, 0x10), each of the course's two names looked up
///    (`Shape_FindByName`) and given to the renderer (gApp+0x724, its virtual +0x150 with the shape, the entry and
///    its word), else the loader's (gApp+0x30) +0x8c / +0x90; the file freed; the renderer's +0x644 / +0x648;
/// 3. the names made (`sprintf`, the lightmaps' name by `strlen`); the patch cache (+0x28) made with 1 record for
///    the front end, else [`cache_records`] of the course played;
/// 4. the `.ltg` and `.pbd` loaded (`File_Load`, 0) and resolved (the world's virtual +0x28), the sphere trees and
///    scripts loaded (0x25f598 with the `.ssf`), the models' DMA resolved when that gave 0 (0x255df0), the textures
///    and lightmaps remapped (0x2606f8, 0x260898); the sky's layers reset (0x1859c0) and, past the front end, the
///    course played's skies loaded (0x185b18); the light manager's virtuals +0x18 (the `.pbd`'s +0x1c) and +0x28
///    (its +0x58, +0x1c, 0);
/// 5. past the front end: the AI paths (0x197da0 on 0x337fb8), the world's sound ("cWorldSound", 0x34 bytes filled
///    with 0xdeadc0de, `AudioTGroups_Init` 0x22a470 with 0, kept at +0xad0, loaded from the `.adl` 0x22a518); for the
///    front end: every object of every INode of every TGroup of the grid (`*gWorld`: +0x34 TGroups at +0x4c, each
///    +0x48 INodes 0x4c bytes apart from its +0x38; an INode's +0x28 objects at its +0x38; the TGroup numbered
///    0xffff skipped) gets the flags 0x102 and 2 merged into its +0xe8's top half and copied to its low half;
/// 6. the UV scrollers' registry cleared (0x149a88).
pub fn load_render_data(m: &mut Mem, e: &mut dyn FeEnv, w: u32, course: u32, buf: u32) {
    let front_end = course == u32::MAX;
    let (ltg, pbd, ssh, ssf, aip, adl, lm_ssh, lm) =
        (buf, buf + 0x80, buf + 0x100, buf + 0x180, buf + 0x200, buf + 0x280, buf + 0x300, buf + 0x380);
    cell_list_clear(m, w);
    m.w32(w + 0xac8, 0);
    for k in (0..0x200u32).rev() {
        m.w32(w + 0x2c8 + 4 * k, u32::MAX);
    }
    let records = if front_end { 1 } else { cache_records(m.r32(COURSE)) };
    let app = m.r32(GAPP);
    let r = m.r32(app + 0x724);
    let row = spec_row(if front_end { 12 } else { m.r32(COURSE) });
    // the specular textures
    let spec = e.call(m, FILE_LOAD_ALLOC, &[STR_SPECMAP, 0x10]);
    let mut tex = [0u32; 2];
    for (k, t) in tex.iter_mut().enumerate() {
        let entry = SPEC_TABLE + 0x18 * row + 0xc * k as u32;
        let found = e.call(m, SHAPE_FIND, &[spec, entry]);
        *t = if found != 0 {
            let word = m.r32(entry + 8);
            vcall(m, e, r, 0x10, 0x150, &[found, entry, word])
        } else {
            m.r32(m.r32(m.r32(GAPP) + 0x30) + 0x8c + 4 * k as u32)
        };
    }
    e.call(m, EAMEM_FREE, &[spec]);
    m.w32(r + 0x644, tex[0]);
    m.w32(r + 0x648, tex[1]);
    // the names
    let name = if front_end { STR_FRONT_END } else { e.call(m, COURSE_GET_INFO, &[m.r32(GAPP) + 0x64, course]) };
    let mode = m.r32(MODE);
    let paths_ext = if mode == 3 || mode == 5 { STR_SOP } else { STR_AIP };
    for (to, ext) in [(aip, paths_ext), (ltg, STR_LTG), (pbd, STR_PBD), (ssh, STR_SSH), (ssf, STR_SSF), (adl, STR_ADL)] {
        e.call(m, SPRINTF, &[to, STR_MODEL_PATH, name, ext]);
    }
    if (e.call(m, STRLEN, &[name]) as i32) < 7 {
        e.call(m, SPRINTF, &[lm, STR_LIGHTMAP, name]);
    } else {
        e.call(m, SPRINTF, &[lm, STR_PERCENT_S, name]);
        m.w8(lm + 6, b'_');
        m.w8(lm + 7, b'L');
        m.w8(lm + 8, 0);
    }
    e.call(m, SPRINTF, &[lm_ssh, STR_MODEL_PATH, lm, STR_SSH]);
    // the patch cache, the grid and the course's data
    e.call(m, COLL_CACHE_INIT, &[w + 0x28, records]);
    let grid = e.call(m, FILE_LOAD, &[ltg, 0]);
    let data = e.call(m, FILE_LOAD, &[pbd, 0]);
    let resolved = vcall(m, e, w, 0x10, 0x28, &[grid, data]);
    e.call(m, LOAD_SPHERE_TREES, &[w, ssf]);
    if resolved == 0 {
        e.call(m, TRY_RESOLVE_MODELS, &[w, data]);
    }
    e.call(m, REMAP_TEXTURES, &[w, ssh]);
    e.call(m, REMAP_LIGHTMAPS, &[w, lm_ssh]);
    e.call(m, SKY_INIT_LAYERS, &[SKY]);
    if !front_end {
        e.call(m, SKY_LOAD, &[SKY, m.r32(COURSE)]);
    }
    // the light manager
    let lights = m.r32(LIGHT_MAN);
    let a = m.r32(data + 0x1c);
    vcall(m, e, lights, 0, 0x18, &[a]);
    let lights = m.r32(LIGHT_MAN);
    let (a, b) = (m.r32(data + 0x58), m.r32(data + 0x1c));
    vcall(m, e, lights, 0, 0x28, &[a, b, 0]);
    if !front_end {
        e.call(m, AIP_LOAD, &[AI_PATHS, aip]);
        let s = e.call(m, EAMEM_ALLOC, &[STR_WORLD_SOUND, 0x34, 0]);
        if s != 0 {
            e.call(m, EAMEM_SET, &[s, 0xdead_c0de, 0x34]);
        }
        let g = e.call(m, AUDIO_TGROUPS_INIT, &[s, 0]);
        m.w32(w + 0xad0, g);
        e.call(m, AUDIO_TGROUPS_LOAD, &[g, adl]);
    } else {
        flag_front_end_objects(m);
    }
    e.call(m, UV_SCROLL_CLEAR, &[]);
}

/// `Course_LoadRenderData`'s front-end pass: each object of each INode of each TGroup of the grid (`*gWorld`) gets
/// 0x102 merged into its +0xe8's top half, copied to the low half, then 2 merged into the top half and copied again
fn flag_front_end_objects(m: &mut Mem) {
    let g = m.r32(WORLD);
    let mut i = 0u32;
    while (i as i32) < m.r32(g + 0x34) as i32 {
        let tg = if i == 0xffff { 0 } else { m.r32(m.r32(g + 0x4c).wrapping_add(4 * i)) };
        if tg != 0 && (m.r32(g + 0x48) as i32) > 0 {
            let nodes = m.r32(tg + 0x38);
            let mut k = 0u32;
            while (k as i32) < m.r32(g + 0x48) as i32 {
                let node = k.wrapping_mul(0x4c).wrapping_add(nodes);
                if node != 0 {
                    let n = (m.r16(node + 0x28) as u32) << 16;
                    if (n as i32) > 0 {
                        let list = m.r32(node + 0x38);
                        for j in 0..(n as i32 >> 16) as u32 {
                            let o = m.r32(list + 4 * j);
                            let hi = m.r32(o + 0xe8) & 0xffff_0000;
                            let v = (hi | (hi as i32 >> 16) as u32 | 0x102) << 16;
                            m.w32(o + 0xe8, v | (v as i32 >> 16) as u32 | 2);
                        }
                    }
                }
                k += 1;
            }
        }
        i += 1;
    }
}
