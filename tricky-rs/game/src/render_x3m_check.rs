//! 1:1 port of the final 17 `ported` `render` functions (`0x1d8488..0x2b9fd8`)
//! from `SLUS_203.26` (row X3m), bringing `render` to 100% `checked`.

use crate::libsnd_dsp::SndMem;
use crate::render_x3_check::RenderX3Env;

pub const RO_PS2_LIGHTMAN_TAG: u32 = 0x0039_3170;
pub const RO_PS2_GRAPHICSMAN_TAG: u32 = 0x0039_3180;
pub const PS2_LIGHTMAN_VTABLE: u32 = 0x0039_3958;
pub const RO_PS2_VIDEOPLAYER_TAG: u32 = 0x003b_8c80;
pub const GLOBAL_ALLOC_FLAGS: u32 = 0x003b_b978;
pub const GLOBAL_MEM_HEAP: u32 = 0x0034_5e48;

pub const GLOBAL_SPHTREE_SMALL_PTRS: u32 = 0x0034_39a0;
pub const GLOBAL_SPHTREE_SMALL_TAGS: u32 = 0x0034_39a4;
pub const GLOBAL_SPHTREE_SMALL_CAP: u32 = 0x0034_39a8;
pub const GLOBAL_SPHTREE_SMALL_CURSOR: u32 = 0x0034_39ac;
pub const GLOBAL_SPHTREE_LARGE_PTRS: u32 = 0x0034_39b0;
pub const GLOBAL_SPHTREE_LARGE_TAGS: u32 = 0x0034_39b4;
pub const GLOBAL_SPHTREE_LARGE_CAP: u32 = 0x0034_39b8;
pub const GLOBAL_SPHTREE_LARGE_CURSOR: u32 = 0x0034_39bc;
pub const GLOBAL_SPHTREE_SMALL_LIMIT: u32 = 0x0034_39c0;

pub const GIF_MODE: u32 = 0x1000_3010;
pub const D2_CHCR: u32 = 0x1000_a000;
pub const D2_MADR: u32 = 0x1000_a010;
pub const D2_QWC: u32 = 0x1000_a020;
pub const D2_TADR: u32 = 0x1000_a030;

fn r64(mem: &dyn SndMem, addr: u32) -> u64 {
    let lo = mem.r32(addr) as u64;
    let hi = mem.r32(addr.wrapping_add(4)) as u64;
    lo | (hi << 32)
}

fn w64(mem: &mut dyn SndMem, addr: u32, val: u64) {
    mem.w32(addr, val as u32);
    mem.w32(addr.wrapping_add(4), (val >> 32) as u32);
}

fn r_f32(mem: &dyn SndMem, addr: u32) -> f32 {
    f32::from_bits(mem.r32(addr))
}

fn w_f32(mem: &mut dyn SndMem, addr: u32, val: f32) {
    mem.w32(addr, val.to_bits());
}

fn read_mat4(mem: &dyn SndMem, addr: u32) -> [[f32; 4]; 4] {
    let mut m = [[0.0f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            m[c][r] = r_f32(mem, addr.wrapping_add(((c * 4 + r) * 4) as u32));
        }
    }
    m
}

fn write_mat4(mem: &mut dyn SndMem, addr: u32, m: &[[f32; 4]; 4]) {
    for c in 0..4 {
        for r in 0..4 {
            w_f32(mem, addr.wrapping_add(((c * 4 + r) * 4) as u32), m[c][r]);
        }
    }
}

/// VU0 4x4 matrix multiply (`vmulax`/`vmadday`/`vmaddaz`/`vmaddw`):
/// `out[j][i] = a[0][i]*b[j][0] + a[1][i]*b[j][1] + a[2][i]*b[j][2] + a[3][i]*b[j][3]`.
fn vu0_mul4x4(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for j in 0..4 {
        for i in 0..4 {
            let acc0 = a[0][i] * b[j][0];
            let acc1 = acc0 + a[1][i] * b[j][1];
            let acc2 = acc1 + a[2][i] * b[j][2];
            out[j][i] = acc2 + a[3][i] * b[j][3];
        }
    }
    out
}

/// `ParticleNode_InitMem` 0x1d8488
pub fn particle_node_init_mem(a0: u32) -> u32 {
    a0
}

/// `PS2LightMan_Create` 0x1db9f0
pub fn ps2_light_man_create(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env) -> u32 {
    let p = env.call(mem, 0x002c_cf70, &[RO_PS2_LIGHTMAN_TAG, 0x90, 0]);
    if p != 0 {
        env.call(mem, 0x002c_c808, &[p, 0xdead_c0de, 0x90]);
    }
    env.call(mem, 0x001c_e0f0, &[p]);
    mem.w32(p, PS2_LIGHTMAN_VTABLE);
    p
}

/// `PS2GraphicsMan_Create` 0x1dba58
pub fn ps2_graphics_man_create(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env) -> u32 {
    let p = env.call(mem, 0x002c_cf70, &[RO_PS2_GRAPHICSMAN_TAG, 0x1da0, 0]);
    if p != 0 {
        env.call(mem, 0x002c_c808, &[p, 0xdead_c0de, 0x1da0]);
    }
    env.call(mem, 0x001e_a0c0, &[p])
}

/// `cPS2GraphicsMan::vf99_1dee80` 0x1dee80
pub fn cps2_graphics_man_vf99(mem: &mut dyn SndMem, this: u32, count: i32, ptrs: u32) {
    let orig_p = mem.r32(this.wrapping_add(0x680));
    let mut cur = orig_p;
    let c4 = (count as u32).wrapping_shl(2);
    w64(mem, cur, (c4.wrapping_add(9) | 0x6000_0000) as u64);
    cur = cur.wrapping_add(8);
    w64(mem, cur, 0);
    cur = cur.wrapping_add(8);
    w64(mem, cur, (0x8800u64).wrapping_shl(45));
    cur = cur.wrapping_add(8);
    let unpack = (c4.wrapping_add(7).wrapping_shl(16) | 0x6c00_0007) as u64;
    w64(mem, cur, unpack << 32);
    cur = cur.wrapping_add(8);
    for i in 0..6u32 {
        let v = r64(mem, this.wrapping_add(0x17f0 + i * 8));
        w64(mem, cur, v);
        cur = cur.wrapping_add(8);
    }
    for i in 0..8u32 {
        let v = r64(mem, this.wrapping_add(0x1830 + i * 8));
        w64(mem, cur, v);
        cur = cur.wrapping_add(8);
    }
    mem.w32(this.wrapping_add(0x680), cur);

    for i in 0..count {
        let src = mem.r32(ptrs.wrapping_add((i as u32).wrapping_mul(4)));
        let mut dst = mem.r32(this.wrapping_add(0x680));
        for k in 0..8u32 {
            let v = r64(mem, src.wrapping_add(k * 8));
            w64(mem, dst, v);
            dst = dst.wrapping_add(8);
        }
        mem.w32(this.wrapping_add(0x680), dst);
    }

    let q = mem.r32(this.wrapping_add(0x680));
    w64(mem, q, 0);
    w64(mem, q.wrapping_add(8), (0x1400_000eu64) << 32);
    mem.w32(this.wrapping_add(0x680), q.wrapping_add(0x10));

    let s = mem.r32(this.wrapping_add(0x470));
    if mem.r8(s.wrapping_add(0x10)) != 8 || mem.r32(s) != orig_p {
        mem.w32(s, orig_p);
        mem.w32(this.wrapping_add(0x474), 1);
        mem.w8(s.wrapping_add(0x10), 8);
    }
}

/// `cPS2GraphicsMan::vf101_1df120` 0x1df120
pub fn cps2_graphics_man_vf101(mem: &mut dyn SndMem, this: u32, scale: f32) {
    let orig_p = mem.r32(this.wrapping_add(0x680));
    let mut cur = orig_p;
    w64(mem, cur, 0x6000_0008u64);
    cur = cur.wrapping_add(8);
    w64(mem, cur, 0);
    cur = cur.wrapping_add(8);
    w64(mem, cur, (0x8800u64).wrapping_shl(45));
    cur = cur.wrapping_add(8);
    w64(mem, cur, 0x6c07_0007u64 << 32);
    cur = cur.wrapping_add(8);
    mem.w32(this.wrapping_add(0x680), cur);

    let inv = 1.0f32 / scale;
    for i in 0..16u32 {
        let addr = this.wrapping_add(0x17f0 + i * 4);
        let v = r_f32(mem, addr) * inv;
        w_f32(mem, addr, v);
    }

    cur = mem.r32(this.wrapping_add(0x680));
    for i in 0..6u32 {
        let v = r64(mem, this.wrapping_add(0x17f0 + i * 8));
        w64(mem, cur, v);
        cur = cur.wrapping_add(8);
    }
    for i in 0..8u32 {
        let v = r64(mem, this.wrapping_add(0x1830 + i * 8));
        w64(mem, cur, v);
        cur = cur.wrapping_add(8);
    }
    mem.w32(this.wrapping_add(0x680), cur);

    let s = mem.r32(this.wrapping_add(0x470));
    if mem.r8(s.wrapping_add(0x10)) != 8 || mem.r32(s) != orig_p {
        mem.w32(s, orig_p);
        mem.w32(this.wrapping_add(0x474), 1);
        mem.w8(s.wrapping_add(0x10), 8);
    }
}

/// `cPS2GraphicsMan::vf100_1df2d8` 0x1df2d8
pub fn cps2_graphics_man_vf100(mem: &mut dyn SndMem, this: u32, count: i32, ptrs: u32) {
    let mut cur = mem.r32(this.wrapping_add(0x680));
    let c = count as u32;
    w64(mem, cur, (c.wrapping_shl(2) | 0x1000_0002) as u64);
    cur = cur.wrapping_add(8);
    w64(mem, cur, 0);
    cur = cur.wrapping_add(8);
    w64(mem, cur, (0x8800u64).wrapping_shl(45));
    cur = cur.wrapping_add(8);
    let unpack = (c.wrapping_shl(18) | 0x6c00_000e) as u64;
    w64(mem, cur, unpack << 32);
    cur = cur.wrapping_add(8);
    mem.w32(this.wrapping_add(0x680), cur);

    for i in 0..count {
        let src = mem.r32(ptrs.wrapping_add((i as u32).wrapping_mul(4)));
        let mut dst = mem.r32(this.wrapping_add(0x680));
        for k in 0..8u32 {
            let v = r64(mem, src.wrapping_add(k * 8));
            w64(mem, dst, v);
            dst = dst.wrapping_add(8);
        }
        mem.w32(this.wrapping_add(0x680), dst);
    }

    let q = mem.r32(this.wrapping_add(0x680));
    w64(mem, q, ((c as u64) << 32) | 0x6001_03ffu64);
    w64(mem, q.wrapping_add(8), (0x1400_000eu64 << 32) | 0x1100_0000u64);
    mem.w32(this.wrapping_add(0x680), q.wrapping_add(0x10));
}

/// `Render_SetColorScale` 0x1e0db8
pub fn render_set_color_scale(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    rgb_ptr: u32,
) {
    for c in 0..3u32 {
        let mut f = r_f32(mem, rgb_ptr.wrapping_add(c * 4));
        if f > 1.0f32 {
            f = 1.0f32;
        }
        if f < 0.0f32 {
            f = 0.0f32;
        }
        let v = env.call_f(mem, 0x002f_79a8, &[], f * 128.0f32);
        mem.w32(this.wrapping_add(0x66c + c * 4), v);
    }
}

/// `Gfx_GetBrightness` 0x1e0eb8
pub fn gfx_get_brightness(mem: &mut dyn SndMem, out_ptr: u32, this: u32) -> u32 {
    for c in 0..3u32 {
        let raw = mem.r32(this.wrapping_add(0x66c + c * 4));
        let f = if (raw as i32) < 0 {
            (((raw >> 1) | (raw & 1)) as i32 as f32) * 2.0f32
        } else {
            (raw as i32) as f32
        };
        w_f32(mem, out_ptr.wrapping_add(c * 4), f * (1.0f32 / 128.0f32));
    }
    out_ptr
}

/// `Render_SetFade` 0x1e0fb8
pub fn render_set_fade(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    fade: f32,
) {
    let mut f = fade;
    if f > 1.0f32 {
        f = 1.0f32;
    }
    if f < 0.0f32 {
        f = 0.0f32;
    }
    let v = env.call_f(mem, 0x002f_79a8, &[], (1.0f32 - f) * 128.0f32);
    mem.w32(this.wrapping_add(0x678), v);
}

/// `PS2Render_UpdateModelMatrices` 0x1e85b0
pub fn ps2_render_update_model_matrices(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
) {
    if mem.r32(this.wrapping_add(0x17d0)) != 0 {
        return;
    }
    mem.w32(this.wrapping_add(0x17d0), 1);

    let m_cur_ptr = mem.r32(this.wrapping_add(0x3f4));
    let m_1730 = read_mat4(mem, this.wrapping_add(0x1730));
    let m_cur = read_mat4(mem, m_cur_ptr);
    let m_1770 = vu0_mul4x4(&m_1730, &m_cur);
    write_mat4(mem, this.wrapping_add(0x1770), &m_1770);

    // Reload m_cur_ptr and copy 64 bytes into this+0x490.
    let m_cur_ptr2 = mem.r32(this.wrapping_add(0x3f4));
    let m_490 = read_mat4(mem, m_cur_ptr2);
    write_mat4(mem, this.wrapping_add(0x490), &m_490);

    let m_4d0 = read_mat4(mem, this.wrapping_add(0x4d0));
    let m_510 = vu0_mul4x4(&m_4d0, &m_490);
    write_mat4(mem, this.wrapping_add(0x510), &m_510);

    let m_570 = read_mat4(mem, this.wrapping_add(0x570));
    let m_5b0 = vu0_mul4x4(&m_570, &m_490);
    write_mat4(mem, this.wrapping_add(0x5b0), &m_5b0);

    let light_man = mem.r32(this.wrapping_add(0x480));
    env.call(mem, 0x001c_4650, &[light_man, this.wrapping_add(0x490)]);
    let light_man2 = mem.r32(this.wrapping_add(0x480));
    env.call(mem, 0x001c_4c38, &[light_man2, this.wrapping_add(0x610)]);
}

/// `Tex_Swizzle` 0x1fbe98
///
/// Uses `scratch` (0x4000 bytes in guest memory: `buf0` at `scratch`, `buf1` at `scratch+0x2000`)
/// so the call to `0x1fb920(a0, 0x80, 0x40, buf0, buf1)` uses real guest pointers.
pub fn tex_swizzle(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    a0: u32,
    w: i32,
    h: i32,
    src: u32,
    dst: u32,
    scratch: u32,
) -> i32 {
    let is_pow2_le_1024 = |v: i32| -> bool {
        (0..11).any(|shift| v == (1024 >> shift))
    };
    if !is_pow2_le_1024(w) || !is_pow2_le_1024(h) {
        return -1;
    }

    let buf0 = scratch;
    let buf1 = scratch.wrapping_add(0x2000);
    for i in 0..0x2000u32 {
        mem.w8(buf0.wrapping_add(i), 0);
        mem.w8(buf1.wrapping_add(i), 0);
    }

    let blocks_y = ((h - 1) >> 6) + 1;
    let blocks_x = ((w - 1) >> 7) + 1;
    let (row_w, dst_row_w) = if blocks_x == 1 {
        (w, w << 1)
    } else {
        (0x80, 0x100)
    };
    let (blk_h, dst_blk_h) = if blocks_y == 1 {
        (h, h / 2)
    } else {
        (0x40, 0x20)
    };

    let src_stride = row_w * blocks_x;
    let dst_stride = dst_row_w * blocks_x;

    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut s_ptr = src
                .wrapping_add(((row_w * by) << 6).wrapping_mul(blocks_x) as u32)
                .wrapping_add((row_w * bx) as u32);
            let mut b0_ptr = buf0;
            for _ in 0..blk_h {
                for k in 0..(row_w as u32) {
                    let b = mem.r8(s_ptr.wrapping_add(k));
                    mem.w8(b0_ptr.wrapping_add(k), b);
                }
                b0_ptr = b0_ptr.wrapping_add(0x80);
                s_ptr = s_ptr.wrapping_add(src_stride as u32);
            }

            env.call(mem, 0x001f_b920, &[a0, 0x80, 0x40, buf0, buf1]);

            let mut d_ptr = dst
                .wrapping_add((dst_stride * (by * dst_blk_h)) as u32)
                .wrapping_add((dst_row_w * bx) as u32);
            let mut b1_ptr = buf1;
            for _ in 0..dst_blk_h {
                for k in 0..(dst_row_w as u32) {
                    let b = mem.r8(b1_ptr.wrapping_add(k));
                    mem.w8(d_ptr.wrapping_add(k), b);
                }
                d_ptr = d_ptr.wrapping_add(dst_stride as u32);
                b1_ptr = b1_ptr.wrapping_add(0x100);
            }
        }
    }

    0
}

/// `MpfFile_Open` 0x208468
pub fn mpf_file_open(mem: &mut dyn SndMem, this: u32, data: u32) {
    mem.w32(this, data);
    let hdr_off = mem.r16(data.wrapping_add(6)) as i16 as i32 as u32;
    let data_off = mem.r32(data.wrapping_add(8));
    mem.w32(this.wrapping_add(4), data.wrapping_add(hdr_off));
    mem.w32(this.wrapping_add(8), data.wrapping_add(data_off));
}

/// `MpfFile_AddPart` 0x208488
pub fn mpf_file_add_part(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    name: u32,
    a2: u32,
) {
    let hdr = mem.r32(this);
    let count = mem.r16(hdr.wrapping_add(4)) as i16 as i32;
    for i in 0..count {
        let entry = mem.r32(this.wrapping_add(4)).wrapping_add((i as u32).wrapping_mul(0x50));
        if env.call(mem, 0x002f_d398, &[entry, name, 0xf]) == 0 {
            let part_data = mem.r32(this.wrapping_add(8)).wrapping_add(mem.r32(entry.wrapping_add(0x10)));
            env.call(mem, 0x0020_6ac0, &[a2, entry, part_data]);
            return;
        }
    }
}

/// `SphereTreeCache_Get` 0x238f50
pub fn sphere_tree_cache_get(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    _a0: u32,
    req: u32,
) -> u32 {
    let limit = mem.r32(GLOBAL_SPHTREE_SMALL_LIMIT) as i32;
    let size = mem.r32(req.wrapping_add(0xc)) as i32;
    let (ptrs_addr, tags_addr, cap_addr, cursor_addr) = if size < limit {
        (
            GLOBAL_SPHTREE_SMALL_PTRS,
            GLOBAL_SPHTREE_SMALL_TAGS,
            GLOBAL_SPHTREE_SMALL_CAP,
            GLOBAL_SPHTREE_SMALL_CURSOR,
        )
    } else {
        (
            GLOBAL_SPHTREE_LARGE_PTRS,
            GLOBAL_SPHTREE_LARGE_TAGS,
            GLOBAL_SPHTREE_LARGE_CAP,
            GLOBAL_SPHTREE_LARGE_CURSOR,
        )
    };

    let id = mem.r32(req);
    let slot = mem.r32(req.wrapping_add(4));
    let tags = mem.r32(tags_addr);
    if mem.r32(tags.wrapping_add(slot.wrapping_mul(4))) == id {
        let ptrs = mem.r32(ptrs_addr);
        return mem.r32(ptrs.wrapping_add(slot.wrapping_mul(4)));
    }

    let cap = mem.r32(cap_addr) as i32;
    for i in 0..cap {
        let tags_now = mem.r32(tags_addr);
        if mem.r32(tags_now.wrapping_add((i as u32).wrapping_mul(4))) == id {
            mem.w32(req.wrapping_add(4), i as u32);
            let ptrs = mem.r32(ptrs_addr);
            return mem.r32(ptrs.wrapping_add((i as u32).wrapping_mul(4)));
        }
    }

    let ptrs = mem.r32(ptrs_addr);
    let cursor = mem.r32(cursor_addr);
    let dst = mem.r32(ptrs.wrapping_add(cursor.wrapping_mul(4)));
    let src = mem.r32(req.wrapping_add(0x24));
    env.call(mem, 0x0023_9b20, &[dst, src]);

    let cur2 = mem.r32(cursor_addr);
    let tags2 = mem.r32(tags_addr);
    mem.w32(tags2.wrapping_add(cur2.wrapping_mul(4)), id);
    mem.w32(req.wrapping_add(4), cur2);

    let next = (mem.r32(cursor_addr) as i32).wrapping_add(1);
    let cap2 = mem.r32(cap_addr) as i32;
    mem.w32(cursor_addr, if next >= cap2 { 0 } else { next as u32 });

    let final_slot = mem.r32(req.wrapping_add(4));
    let ptrs2 = mem.r32(ptrs_addr);
    mem.r32(ptrs2.wrapping_add(final_slot.wrapping_mul(4)))
}

/// `Dma_SendGif` 0x2403a8
pub fn dma_send_gif(mem: &mut dyn SndMem, addr: u32, qwc: u32, flags: u32) {
    if (flags & 4) != 0 {
        while (mem.r32(D2_CHCR) & 0x100) != 0 {}
    }
    mem.w32(GIF_MODE, 0);
    let madr = if addr > 0x6fff_ffff {
        (addr & 0x3ff0) | 0x8000_0000
    } else {
        addr
    };
    mem.w32(D2_MADR, madr);
    mem.w32(D2_QWC, qwc);
    mem.w32(D2_CHCR, 0x101);
    if (flags & 2) != 0 {
        while (mem.r32(D2_CHCR) & 0x100) != 0 {}
    }
}

/// `Dma_SendGifChain` 0x2408c8
pub fn dma_send_gif_chain(mem: &mut dyn SndMem, addr: u32, flags: u32) {
    if (flags & 4) != 0 {
        while (mem.r32(D2_CHCR) & 0x100) != 0 {}
    }
    mem.w32(GIF_MODE, 0);
    let tadr = if addr > 0x6fff_ffff {
        (addr & 0x3ff0) | 0x8000_0000
    } else {
        addr
    };
    mem.w32(D2_TADR, tadr);
    mem.w32(D2_CHCR, if (flags & 1) != 0 { 0x144 } else { 0x104 });
    if (flags & 2) != 0 {
        while (mem.r32(D2_CHCR) & 0x100) != 0 {}
    }
}

/// `PS2VideoPlayer_Create` 0x2b9fd8
pub fn ps2_video_player_create(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env) -> u32 {
    let flags = mem.r32(GLOBAL_ALLOC_FLAGS);
    let p = if (flags & 0x4000_0000) != 0 {
        env.call(
            mem,
            0x0023_d3b0,
            &[GLOBAL_MEM_HEAP, 0xc0, flags, RO_PS2_VIDEOPLAYER_TAG, 0, 0],
        )
    } else {
        env.call(
            mem,
            0x002c_cf70,
            &[RO_PS2_VIDEOPLAYER_TAG, 0xc0, flags & 0x03ff_ffff],
        )
    };
    if p != 0 {
        if (flags as i32) < 0 {
            env.call(mem, 0x002c_c808, &[p, 0, 0xc0]);
        } else {
            env.call(mem, 0x002c_c808, &[p, 0xdead_c0de, 0xc0]);
        }
    }
    env.call(mem, 0x002b_a098, &[p])
}
