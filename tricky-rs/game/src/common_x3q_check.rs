//! 1:1 port of all 15 remaining `ported` `common` functions (`0x102f50..0x2576a8`,
//! row X3q) from `SLUS_203.26`, bringing `common` to 100% `checked`.

use crate::libsnd_dsp::SndMem;
use crate::render_x3_check::RenderX3Env;

fn r_f32(mem: &dyn SndMem, addr: u32) -> f32 {
    f32::from_bits(mem.r32(addr))
}

fn w_f32(mem: &mut dyn SndMem, addr: u32, val: f32) {
    mem.w32(addr, val.to_bits());
}

/// `Vec4_Scale` 0x102f50
pub fn vec4_scale_102f50(mem: &mut dyn SndMem, dst: u32, src: u32, s: f32) -> u32 {
    let v = [
        r_f32(mem, src) * s,
        r_f32(mem, src.wrapping_add(4)) * s,
        r_f32(mem, src.wrapping_add(8)) * s,
        r_f32(mem, src.wrapping_add(12)) * s,
    ];
    for i in 0..4 {
        w_f32(mem, dst.wrapping_add((i * 4) as u32), v[i]);
    }
    dst
}

/// `Vec4_Set` 0x10c120
pub fn vec4_set_10c120(mem: &mut dyn SndMem, dst: u32, x: f32, y: f32, z: f32, w: f32) -> u32 {
    w_f32(mem, dst, x);
    w_f32(mem, dst.wrapping_add(4), y);
    w_f32(mem, dst.wrapping_add(8), z);
    w_f32(mem, dst.wrapping_add(12), w);
    dst
}

/// `Vec3_Div` 0x137108
pub fn vec3_div(mem: &mut dyn SndMem, dst: u32, src: u32, denom: f32) -> u32 {
    let inv = 1.0f32 / denom;
    let x = r_f32(mem, src) * inv;
    let y = r_f32(mem, src.wrapping_add(4)) * inv;
    let z = r_f32(mem, src.wrapping_add(8)) * inv;
    w_f32(mem, dst.wrapping_add(8), z);
    w_f32(mem, dst, x);
    w_f32(mem, dst.wrapping_add(4), y);
    dst
}

/// `Vec3_Dot` 0x137140
pub fn vec3_dot(mem: &dyn SndMem, a: u32, b: u32) -> f32 {
    let p0 = r_f32(mem, a) * r_f32(mem, b);
    let p1 = r_f32(mem, a.wrapping_add(4)) * r_f32(mem, b.wrapping_add(4));
    let p2 = r_f32(mem, a.wrapping_add(8)) * r_f32(mem, b.wrapping_add(8));
    (p0 + p1) + p2
}

/// `Vec4_Set` 0x14f5f0
pub fn vec4_set_14f5f0(mem: &mut dyn SndMem, dst: u32, x: f32, y: f32, z: f32, w: f32) {
    w_f32(mem, dst.wrapping_add(12), w);
    w_f32(mem, dst, x);
    w_f32(mem, dst.wrapping_add(4), y);
    w_f32(mem, dst.wrapping_add(8), z);
}

/// `Vec4_Scale` 0x170440
pub fn vec4_scale_170440(mem: &mut dyn SndMem, dst: u32, src: u32, s: f32) -> u32 {
    vec4_scale_102f50(mem, dst, src, s)
}

/// `Mat4_TransformVec4` 0x178078
pub fn mat4_transform_vec4(mem: &mut dyn SndMem, dst: u32, mat: u32, v: u32) -> u32 {
    let vx = r_f32(mem, v);
    let vy = r_f32(mem, v.wrapping_add(4));
    let vz = r_f32(mem, v.wrapping_add(8));
    let vw = r_f32(mem, v.wrapping_add(12));
    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let c0 = r_f32(mem, mat.wrapping_add((i * 4) as u32));
        let c1 = r_f32(mem, mat.wrapping_add((0x10 + i * 4) as u32));
        let c2 = r_f32(mem, mat.wrapping_add((0x20 + i * 4) as u32));
        let c3 = r_f32(mem, mat.wrapping_add((0x30 + i * 4) as u32));
        out[i] = ((c0 * vx + c1 * vy) + c2 * vz) + c3 * vw;
    }
    for i in 0..4 {
        w_f32(mem, dst.wrapping_add((i * 4) as u32), out[i]);
    }
    dst
}

/// `WStr_Format` 0x17ce38
///
/// Packs the 6 register varargs (`va_args`) into 8-byte slots at `va_buf` (`$sp+0x50`)
/// and calls `0x2c48e8(dst, fmt, va_buf)`.
pub fn wstr_format(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    dst: u32,
    fmt: u32,
    va_args: &[u64; 6],
    va_buf: u32,
) -> u32 {
    for (i, &v) in va_args.iter().enumerate() {
        let p = va_buf.wrapping_add((i as u32) * 8);
        mem.w32(p, v as u32);
        mem.w32(p.wrapping_add(4), (v >> 32) as u32);
    }
    env.call(mem, 0x002c_48e8, &[dst, fmt, va_buf])
}

/// `WStr_FormatAscii` 0x17ce70
///
/// Widens the ASCII format string `ascii_fmt` into `u16` characters at `wide_buf`
/// (sign-extending each byte as `i8 as i16 as u16`) and calls `0x2c48e8(dst, wide_buf, va_buf)`.
pub fn wstr_format_ascii(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    dst: u32,
    ascii_fmt: u32,
    va_args: &[u64; 6],
    wide_buf: u32,
    va_buf: u32,
) -> u32 {
    for (i, &v) in va_args.iter().enumerate() {
        let p = va_buf.wrapping_add((i as u32) * 8);
        mem.w32(p, v as u32);
        mem.w32(p.wrapping_add(4), (v >> 32) as u32);
    }
    let len = env.call(mem, 0x002f_d260, &[ascii_fmt]) as i32;
    for i in 0..len {
        let ch = mem.r8(ascii_fmt.wrapping_add(i as u32)) as i8 as i16 as u16;
        mem.w16(wide_buf.wrapping_add((i as u32) * 2), ch);
    }
    mem.w16(wide_buf.wrapping_add((len.max(0) as u32) * 2), 0);
    env.call(mem, 0x002c_48e8, &[dst, wide_buf, va_buf])
}

/// `Color_SetRGB` 0x182040
pub fn color_set_rgb(mem: &mut dyn SndMem, dst: u32, r: f32, g: f32, b: f32) {
    w_f32(mem, dst.wrapping_add(12), b);
    w_f32(mem, dst, 1.0f32);
    w_f32(mem, dst.wrapping_add(4), r);
    w_f32(mem, dst.wrapping_add(8), g);
}

/// `RingQueue_Destroy` 0x209b40
pub fn ring_queue_destroy(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32, flags: u32) {
    let buf = mem.r32(this.wrapping_add(4));
    if buf != 0 {
        env.call(mem, 0x0014_a040, &[buf]);
    }
    if (flags & 1) != 0 {
        env.call(mem, 0x0011_4f80, &[this]);
    }
}

/// `List_PickRandom` 0x21ed98
pub fn list_pick_random(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, list: u32) -> u32 {
    if mem.r32(list) == 0 {
        return 0;
    }
    let r = env.call(mem, 0x0023_d4a8, &[]);
    let n = mem.r32(list);
    let idx = r % n;
    mem.r32(list.wrapping_add(4).wrapping_add(idx.wrapping_mul(4)))
}

/// `Name_ElfHash` 0x240e80
pub fn name_elf_hash(mem: &mut dyn SndMem, out_hash: u32, mut s: u32) -> u32 {
    let mut h = 0u32;
    while mem.r8(s) != 0 {
        let ch = mem.r8(s) as i8 as i32 as u32;
        h = h.wrapping_shl(4).wrapping_add(ch);
        let top = h & 0xf000_0000;
        if top != 0 {
            h = (h ^ (top >> 23)) ^ top;
        }
        s = s.wrapping_add(1);
    }
    mem.w32(out_hash, h);
    h
}

/// `Mat4_ToPosQuat` 0x2504f0
pub fn mat4_to_pos_quat(mem: &mut dyn SndMem, dst: u32, mat: u32) -> u32 {
    for c in 0..4u32 {
        let v = r_f32(mem, mat.wrapping_add(0x30 + c * 4));
        w_f32(mem, dst.wrapping_add(c * 4), v);
    }

    let m = |r: usize, c: usize| -> f32 {
        r_f32(mem, mat.wrapping_add(((r * 4 + c) * 4) as u32))
    };

    let tr = (m(0, 0) + m(1, 1)) + m(2, 2);
    if 0.0f32 < tr {
        let s = (tr + 1.0f32).sqrt();
        let w = s * 0.5f32;
        let inv = 0.5f32 / s;
        let qx = (m(1, 2) - m(2, 1)) * inv;
        let qy = (m(2, 0) - m(0, 2)) * inv;
        let qz = (m(0, 1) - m(1, 0)) * inv;
        w_f32(mem, dst.wrapping_add(0x10), w);
        w_f32(mem, dst.wrapping_add(0x14), qx);
        w_f32(mem, dst.wrapping_add(0x18), qy);
        w_f32(mem, dst.wrapping_add(0x1c), qz);
    } else {
        let mut i = if m(0, 0) < m(1, 1) { 1usize } else { 0usize };
        if m(i, i) < m(2, 2) {
            i = 2;
        }
        let j = (i + 1) % 3;
        let k = (j + 1) % 3;

        let s = ((m(i, i) - m(j, j)) - m(k, k) + 1.0f32).sqrt();
        let mut q = [0.0f32; 4];
        q[i] = s * 0.5f32;
        let inv = if s == 0.0f32 { s } else { 0.5f32 / s };
        q[3] = (m(j, k) - m(k, j)) * inv;
        q[j] = (m(i, j) + m(j, i)) * inv;
        q[k] = (m(i, k) + m(k, i)) * inv;

        w_f32(mem, dst.wrapping_add(0x10), q[3]);
        w_f32(mem, dst.wrapping_add(0x14), q[0]);
        w_f32(mem, dst.wrapping_add(0x18), q[1]);
        w_f32(mem, dst.wrapping_add(0x1c), q[2]);
    }
    dst
}

/// `Vu0_RunPatchProgram` 0x2576a8
///
/// Loads `vf1..=vf16` from `a1 + 0x00..0xf0`, sets `CMSAR0 = 0`, and invokes
/// the VU0 microprogram at micro-address 0 (`vcallmsr vi27`).
pub fn vu0_run_patch_program(
    mem: &dyn SndMem,
    _a0: u32,
    src: u32,
    vf_out: &mut [[f32; 4]; 16],
) -> u32 {
    for i in 0..16 {
        let base = src.wrapping_add((i * 16) as u32);
        for c in 0..4 {
            vf_out[i][c] = r_f32(mem, base.wrapping_add((c * 4) as u32));
        }
    }
    0 // CMSAR0 value passed to vcallmsr
}
