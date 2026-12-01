//! EA `lib-snd` DTS 5.1 / Quad VU0-macro DSP kernels (`SLUS_203.26`, row `G10z9`, final 20 functions):
//! - `Dts_CopyBlocks` `0x2d9510`, `Dts_Pcm16ToFloat` `0x2d9570`
//! - `Dts_Window224` `0x2d95f0`, `Dts_Window352` `0x2d96d0`, `Dts_Window480` `0x2d97e0`
//! - `Dts_FbPass1` `0x2d9930`, `Dts_FbPass2` `0x2d9a00`, `Dts_FbPass3` `0x2d9a90`,
//!   `Dts_FbPass4` `0x2d9bf0`, `Dts_FbPass5` `0x2d9cc0`
//! - `Dts_FbTwiddle1` `0x2d9d80`, `Dts_FbTwiddle2` `0x2d9e90`, `Dts_FbTwiddle3` `0x2d9fb0`,
//!   `Dts_FbTwiddle4` `0x2da0d0`, `Dts_FbOutput` `0x2da2d0`
//! - `Dts_FindPeaks` `0x2da510`
//! - `Dts_Quantize10Bit` `0x2da694`, `Dts_Quantize8Bit` `0x2da710`, `Dts_Quantize5Bit` `0x2da770`
//! - `Dts_DecimateLfe` `0x2da7e0`

use crate::libsnd_dsp::SndMem;
use crate::libsnd_dts::*;

type Vec4 = [f32; 4];

#[inline]
fn ps2_load(x: f32) -> f32 {
    let b = x.to_bits();
    match (b >> 23) & 0xff {
        0 => f32::from_bits(b & 0x8000_0000),
        0xff => f32::from_bits((b & 0x8000_0000) | f32::MAX.to_bits()),
        _ => x,
    }
}

#[inline]
fn ps2_round_nearest(r: f64) -> f32 {
    let neg = r.is_sign_negative();
    let a = r.abs();
    let mag = if a == 0.0 || a < f32::MIN_POSITIVE as f64 {
        0.0
    } else if a >= f32::MAX as f64 {
        f32::MAX
    } else {
        a as f32
    };
    if neg { -mag } else { mag }
}

/// EE COP1 `cvt.s.w` / VU0 `vitof0` under `Rules::default()` (`Round::Chop`: toward zero).
#[inline]
fn ps2_cvt_s_w(i: i32) -> f32 {
    let r = i as f64;
    let neg = r.is_sign_negative();
    let a = r.abs();
    let mut f = a as f32;
    if (f as f64) > a {
        f = f32::from_bits(f.to_bits() - 1);
    }
    if neg { -f } else { f }
}

/// VU0 `vftoi0` (toward zero, saturating to `i32`).
#[inline]
fn vu_ftoi0(x: f32) -> i32 {
    (x as f64).clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

#[inline]
fn ps2_add(a: f32, b: f32) -> f32 {
    ps2_round_nearest(ps2_load(a) as f64 + ps2_load(b) as f64)
}

#[inline]
fn ps2_sub(a: f32, b: f32) -> f32 {
    ps2_add(a, -b)
}

#[inline]
fn ps2_mul(a: f32, b: f32) -> f32 {
    ps2_round_nearest(ps2_load(a) as f64 * ps2_load(b) as f64)
}

#[inline]
fn rvec4<M: SndMem>(mem: &M, addr: u32) -> Vec4 {
    let a = addr & !15;
    [
        f32::from_bits(mem.r32(a)),
        f32::from_bits(mem.r32(a + 4)),
        f32::from_bits(mem.r32(a + 8)),
        f32::from_bits(mem.r32(a + 12)),
    ]
}

#[inline]
fn wvec4<M: SndMem>(mem: &mut M, addr: u32, v: Vec4) {
    let a = addr & !15;
    mem.w32(a, v[0].to_bits());
    mem.w32(a + 4, v[1].to_bits());
    mem.w32(a + 8, v[2].to_bits());
    mem.w32(a + 12, v[3].to_bits());
}

#[inline]
fn vadd(a: Vec4, b: Vec4) -> Vec4 {
    [ps2_add(a[0], b[0]), ps2_add(a[1], b[1]), ps2_add(a[2], b[2]), ps2_add(a[3], b[3])]
}

#[inline]
fn vsub(a: Vec4, b: Vec4) -> Vec4 {
    [ps2_sub(a[0], b[0]), ps2_sub(a[1], b[1]), ps2_sub(a[2], b[2]), ps2_sub(a[3], b[3])]
}

#[inline]
fn vmul(a: Vec4, b: Vec4) -> Vec4 {
    [ps2_mul(a[0], b[0]), ps2_mul(a[1], b[1]), ps2_mul(a[2], b[2]), ps2_mul(a[3], b[3])]
}

#[inline]
fn vmul_bc(a: Vec4, s: f32) -> Vec4 {
    [ps2_mul(a[0], s), ps2_mul(a[1], s), ps2_mul(a[2], s), ps2_mul(a[3], s)]
}

#[inline]
fn vmadd(acc: Vec4, a: Vec4, b: Vec4) -> Vec4 {
    vadd(acc, vmul(a, b))
}

#[inline]
fn transpose4(r: [Vec4; 4]) -> [Vec4; 4] {
    [
        [r[0][0], r[1][0], r[2][0], r[3][0]],
        [r[0][1], r[1][1], r[2][1], r[3][1]],
        [r[0][2], r[1][2], r[2][2], r[3][2]],
        [r[0][3], r[1][3], r[2][3], r[3][3]],
    ]
}

/// `Dts_CopyBlocks` 0x2d9510
pub fn dts_copy_blocks<M: SndMem>(mem: &mut M, mut src: u32, mut dst: u32, count: u32) {
    let mut n = count >> 5;
    loop {
        for q in 0..8u32 {
            let v = rvec4(mem, src.wrapping_add(q << 4));
            wvec4(mem, dst.wrapping_add(q << 4), v);
        }
        src = src.wrapping_add(0x80);
        dst = dst.wrapping_add(0x80);
        n = n.wrapping_sub(1);
        if n == 0 {
            break;
        }
    }
}

/// `Dts_Pcm16ToFloat` 0x2d9570
pub fn dts_pcm16_to_float<M: SndMem>(mem: &mut M, mut src: u32, mut dst: u32, count: u32) {
    let mut n = count >> 4;
    loop {
        for i in 0..16u32 {
            let s = mem.r16(src.wrapping_add(i << 1)) as i16 as i32;
            let f = ps2_cvt_s_w(s << 8);
            mem.w32(dst.wrapping_add(i << 2), f.to_bits());
        }
        src = src.wrapping_add(0x20);
        dst = dst.wrapping_add(0x40);
        n = n.wrapping_sub(1);
        if n == 0 {
            break;
        }
    }
}

fn dts_window_n<M: SndMem, const TAPS: usize>(
    mem: &mut M,
    mut hist: u32,
    mut coeffs: u32,
    mut out: u32,
) {
    for _ in 0..16 {
        let mut c = [[0.0f32; 4]; TAPS];
        for (k, ck) in c.iter_mut().enumerate() {
            *ck = rvec4(mem, coeffs.wrapping_add((k as u32) << 8));
        }
        let mut r = [[0.0f32; 4]; 4];
        for (j, rj) in r.iter_mut().enumerate() {
            let mut acc = vmul(c[0], rvec4(mem, hist.wrapping_add((j as u32) << 7)));
            for (k, &ck) in c.iter().enumerate().skip(1) {
                let h = rvec4(mem, hist.wrapping_add(((j + 2 * k) as u32) << 7));
                acc = vmadd(acc, ck, h);
            }
            *rj = acc;
        }
        let t = transpose4(r);
        for (j, &tj) in t.iter().enumerate() {
            wvec4(mem, out.wrapping_add((j as u32) << 4), tj);
        }
        hist = hist.wrapping_add(0x10);
        coeffs = coeffs.wrapping_add(0x10);
        out = out.wrapping_add(0x40);
    }
}

/// `Dts_Window224` 0x2d95f0
pub fn dts_window224<M: SndMem>(mem: &mut M, hist: u32, coeffs: u32, out: u32) {
    dts_window_n::<M, 4>(mem, hist, coeffs, out);
}

/// `Dts_Window352` 0x2d96d0
pub fn dts_window352<M: SndMem>(mem: &mut M, hist: u32, coeffs: u32, out: u32) {
    dts_window_n::<M, 6>(mem, hist, coeffs, out);
}

/// `Dts_Window480` 0x2d97e0
pub fn dts_window480<M: SndMem>(mem: &mut M, hist: u32, coeffs: u32, out: u32) {
    dts_window_n::<M, 8>(mem, hist, coeffs, out);
}

/// `Dts_FbPass1` 0x2d9930
pub fn dts_fb_pass1<M: SndMem>(mem: &mut M, mut a0: u32) {
    let mut a1 = a0.wrapping_add(0x1f0);
    for _ in 0..4 {
        let v9 = rvec4(mem, a0.wrapping_add(0x200));
        let v10 = rvec4(mem, a0.wrapping_add(0x210));
        let v11 = rvec4(mem, a0.wrapping_add(0x220));
        let v12 = rvec4(mem, a0.wrapping_add(0x230));
        let v13 = rvec4(mem, a1.wrapping_add(0x1d0));
        let v14 = rvec4(mem, a1.wrapping_add(0x1e0));
        let v15 = rvec4(mem, a1.wrapping_add(0x1f0));
        let v16 = rvec4(mem, a1.wrapping_add(0x200));

        let v1 = rvec4(mem, a0);
        let v2 = rvec4(mem, a0.wrapping_add(0x10));
        let v3 = rvec4(mem, a0.wrapping_add(0x20));
        let v4 = rvec4(mem, a0.wrapping_add(0x30));
        let v5 = rvec4(mem, a1.wrapping_sub(0x30));
        let v6 = rvec4(mem, a1.wrapping_sub(0x20));
        let v7 = rvec4(mem, a1.wrapping_sub(0x10));
        let v8 = rvec4(mem, a1);

        let s16 = vadd(v9, v16);
        let s15 = vadd(v10, v15);
        let s14 = vadd(v11, v14);
        let s13 = vadd(v12, v13);

        let d9 = vsub(v1, v8);
        let d10 = vsub(v2, v7);
        let d11 = vsub(v3, v6);
        let d12 = vsub(v4, v5);

        let e8 = vsub(v8, v1);
        let e7 = vsub(v7, v2);
        let e6 = vsub(v6, v3);
        let e5 = vsub(v5, v4);

        wvec4(mem, a0, vsub(d9, s16));
        wvec4(mem, a0.wrapping_add(0x10), vsub(d10, s15));
        wvec4(mem, a0.wrapping_add(0x20), vsub(d11, s14));
        wvec4(mem, a0.wrapping_add(0x30), vsub(d12, s13));

        wvec4(mem, a1.wrapping_sub(0x30), vsub(e5, s13));
        wvec4(mem, a1.wrapping_sub(0x20), vsub(e6, s14));
        wvec4(mem, a1.wrapping_sub(0x10), vsub(e7, s15));
        wvec4(mem, a1, vsub(e8, s16));

        a0 = a0.wrapping_add(0x40);
        a1 = a1.wrapping_sub(0x40);
    }
}

/// `Dts_FbPass2` 0x2d9a00
pub fn dts_fb_pass2<M: SndMem>(mem: &mut M, mut src: u32, mut dst: u32) {
    let mut prev = [0.0f32; 4];
    for _ in 0..4 {
        let v2 = rvec4(mem, src);
        let v3 = rvec4(mem, src.wrapping_add(0x10));
        let v4 = rvec4(mem, src.wrapping_add(0x20));
        let v5 = rvec4(mem, src.wrapping_add(0x30));
        let v6 = rvec4(mem, src.wrapping_add(0x40));
        let v7 = rvec4(mem, src.wrapping_add(0x50));
        let v8 = rvec4(mem, src.wrapping_add(0x60));
        let v9 = rvec4(mem, src.wrapping_add(0x70));

        let w1 = vadd(prev, v2);
        let w2 = vadd(v2, v3);
        let w3 = vadd(v3, v4);
        let w4 = vadd(v4, v5);
        let w5 = vadd(v5, v6);
        let w6 = vadd(v6, v7);
        let w7 = vadd(v7, v8);
        let w8 = vadd(v8, v9);

        wvec4(mem, dst, w2);
        wvec4(mem, dst.wrapping_add(0x10), w4);
        wvec4(mem, dst.wrapping_add(0x20), w6);
        wvec4(mem, dst.wrapping_add(0x30), w8);
        wvec4(mem, dst.wrapping_add(0x100), w1);
        wvec4(mem, dst.wrapping_add(0x110), w3);
        wvec4(mem, dst.wrapping_add(0x120), w5);
        wvec4(mem, dst.wrapping_add(0x130), w7);

        prev = v9;
        src = src.wrapping_add(0x80);
        dst = dst.wrapping_add(0x40);
    }
}

/// `Dts_FbPass3` 0x2d9a90
pub fn dts_fb_pass3<M: SndMem>(mem: &mut M, src: u32, dst: u32) {
    let v: [Vec4; 16] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
    wvec4(mem, dst.wrapping_add(0x80), v[0]);
    for i in 0..8usize {
        wvec4(mem, dst.wrapping_add((i as u32) << 4), vadd(v[i * 2], v[i * 2 + 1]));
    }
    for i in 0..7usize {
        wvec4(mem, dst.wrapping_add(0x90 + ((i as u32) << 4)), vadd(v[i * 2 + 1], v[i * 2 + 2]));
    }
    for i in 0..8u32 {
        let ev = rvec4(mem, src.wrapping_add(0x100 + (i << 5)));
        wvec4(mem, dst.wrapping_add(0x100 + (i << 4)), ev);
    }
    let u: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x110 + ((i as u32) << 5))));
    wvec4(mem, dst.wrapping_add(0x180), u[0]);
    for i in 0..7usize {
        wvec4(mem, dst.wrapping_add(0x190 + ((i as u32) << 4)), vadd(u[i], u[i + 1]));
    }
}

/// `Dts_FbPass4` 0x2d9bf0
pub fn dts_fb_pass4<M: SndMem>(mem: &mut M, mut src: u32, mut dst: u32) {
    let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
    wvec4(mem, dst.wrapping_add(0x40), v[0]);
    wvec4(mem, dst, vadd(v[0], v[1]));
    wvec4(mem, dst.wrapping_add(0x10), vadd(v[2], v[3]));
    wvec4(mem, dst.wrapping_add(0x20), vadd(v[4], v[5]));
    wvec4(mem, dst.wrapping_add(0x30), vadd(v[6], v[7]));
    wvec4(mem, dst.wrapping_add(0x50), vadd(v[1], v[2]));
    wvec4(mem, dst.wrapping_add(0x60), vadd(v[3], v[4]));
    wvec4(mem, dst.wrapping_add(0x70), vadd(v[5], v[6]));
    src = src.wrapping_add(0x80);
    dst = dst.wrapping_add(0x80);

    for _ in 0..3 {
        let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
        wvec4(mem, dst, v[0]);
        wvec4(mem, dst.wrapping_add(0x10), v[2]);
        wvec4(mem, dst.wrapping_add(0x20), v[4]);
        wvec4(mem, dst.wrapping_add(0x30), v[6]);
        wvec4(mem, dst.wrapping_add(0x40), v[1]);
        wvec4(mem, dst.wrapping_add(0x50), vadd(v[1], v[3]));
        wvec4(mem, dst.wrapping_add(0x60), vadd(v[3], v[5]));
        wvec4(mem, dst.wrapping_add(0x70), vadd(v[5], v[7]));
        src = src.wrapping_add(0x80);
        dst = dst.wrapping_add(0x80);
    }
}

/// `Dts_FbPass5` 0x2d9cc0
pub fn dts_fb_pass5<M: SndMem>(mem: &mut M, mut src: u32, mut dst: u32) {
    let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
    wvec4(mem, dst, vadd(v[0], v[1]));
    wvec4(mem, dst.wrapping_add(0x10), vadd(v[2], v[3]));
    wvec4(mem, dst.wrapping_add(0x20), v[0]);
    wvec4(mem, dst.wrapping_add(0x30), vadd(v[1], v[2]));
    wvec4(mem, dst.wrapping_add(0x40), v[4]);
    wvec4(mem, dst.wrapping_add(0x50), v[6]);
    wvec4(mem, dst.wrapping_add(0x60), v[5]);
    wvec4(mem, dst.wrapping_add(0x70), vadd(v[5], v[7]));
    src = src.wrapping_add(0x80);
    dst = dst.wrapping_add(0x80);

    for _ in 0..3 {
        let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
        wvec4(mem, dst, v[0]);
        wvec4(mem, dst.wrapping_add(0x10), v[2]);
        wvec4(mem, dst.wrapping_add(0x20), v[1]);
        wvec4(mem, dst.wrapping_add(0x30), vadd(v[1], v[3]));
        wvec4(mem, dst.wrapping_add(0x40), v[4]);
        wvec4(mem, dst.wrapping_add(0x50), v[6]);
        wvec4(mem, dst.wrapping_add(0x60), v[5]);
        wvec4(mem, dst.wrapping_add(0x70), vadd(v[5], v[7]));
        src = src.wrapping_add(0x80);
        dst = dst.wrapping_add(0x80);
    }
}

/// `Dts_FbTwiddle1` 0x2d9d80
pub fn dts_fb_twiddle1<M: SndMem>(mem: &mut M, mut buf: u32, tw: u32) {
    let c = rvec4(mem, tw);
    let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, buf.wrapping_add((i as u32) << 4)));
    let v9 = vmul_bc(vadd(v[0], v[1]), c[0]);
    let v10 = vmul_bc(v[3], c[0]);
    let v11 = vmul_bc(v[5], c[0]);
    let v12 = vmul_bc(v[7], c[0]);
    wvec4(mem, buf, vmul_bc(vadd(v[0], v9), c[2]));
    wvec4(mem, buf.wrapping_add(0x10), vmul_bc(vsub(v[0], v9), c[1]));
    wvec4(mem, buf.wrapping_add(0x20), vadd(v[2], v10));
    wvec4(mem, buf.wrapping_add(0x30), vsub(v[2], v10));
    wvec4(mem, buf.wrapping_add(0x40), vadd(v[4], v11));
    wvec4(mem, buf.wrapping_add(0x50), vsub(v[4], v11));
    wvec4(mem, buf.wrapping_add(0x60), vadd(v[6], v12));
    wvec4(mem, buf.wrapping_add(0x70), vsub(v[6], v12));
    buf = buf.wrapping_add(0x80);

    for _ in 0..3 {
        let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, buf.wrapping_add((i as u32) << 4)));
        for pair in 0..4usize {
            let t = vmul_bc(v[pair * 2 + 1], c[0]);
            wvec4(mem, buf.wrapping_add(((pair * 2) as u32) << 4), vadd(v[pair * 2], t));
            wvec4(mem, buf.wrapping_add(((pair * 2 + 1) as u32) << 4), vsub(v[pair * 2], t));
        }
        buf = buf.wrapping_add(0x80);
    }
}

/// `Dts_FbTwiddle2` 0x2d9e90
pub fn dts_fb_twiddle2<M: SndMem>(mem: &mut M, mut src: u32, tw: u32, mut dst: u32) {
    let c15 = rvec4(mem, tw);
    let c16 = rvec4(mem, tw.wrapping_add(0x10));

    let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
    wvec4(mem, dst, vmul_bc(vadd(v[0], v[2]), c15[0]));
    wvec4(mem, dst.wrapping_add(0x10), vmul_bc(vadd(v[1], v[3]), c15[1]));
    wvec4(mem, dst.wrapping_add(0x20), vmul_bc(vsub(v[3], v[1]), c15[2]));
    wvec4(mem, dst.wrapping_add(0x30), vmul_bc(vsub(v[2], v[0]), c15[3]));
    let m6 = vmul_bc(v[6], c16[0]);
    let m7 = vmul_bc(v[7], c16[1]);
    wvec4(mem, dst.wrapping_add(0x40), vadd(v[4], m6));
    wvec4(mem, dst.wrapping_add(0x50), vadd(v[5], m7));
    wvec4(mem, dst.wrapping_add(0x60), vsub(v[5], m7));
    wvec4(mem, dst.wrapping_add(0x70), vsub(v[4], m6));
    src = src.wrapping_add(0x80);
    dst = dst.wrapping_add(0x80);

    for _ in 0..3 {
        let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
        let m2 = vmul_bc(v[2], c16[0]);
        let m3 = vmul_bc(v[3], c16[1]);
        let m6 = vmul_bc(v[6], c16[0]);
        let m7 = vmul_bc(v[7], c16[1]);
        wvec4(mem, dst, vadd(v[0], m2));
        wvec4(mem, dst.wrapping_add(0x10), vadd(v[1], m3));
        wvec4(mem, dst.wrapping_add(0x20), vsub(v[1], m3));
        wvec4(mem, dst.wrapping_add(0x30), vsub(v[0], m2));
        wvec4(mem, dst.wrapping_add(0x40), vadd(v[4], m6));
        wvec4(mem, dst.wrapping_add(0x50), vadd(v[5], m7));
        wvec4(mem, dst.wrapping_add(0x60), vsub(v[5], m7));
        wvec4(mem, dst.wrapping_add(0x70), vsub(v[4], m6));
        src = src.wrapping_add(0x80);
        dst = dst.wrapping_add(0x80);
    }
}

/// `Dts_FbTwiddle3` 0x2d9fb0
pub fn dts_fb_twiddle3<M: SndMem>(mem: &mut M, mut src: u32, tw: u32, mut dst: u32) {
    let c15 = rvec4(mem, tw);
    let c16 = rvec4(mem, tw.wrapping_add(0x10));
    let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
    for i in 0..4usize {
        wvec4(mem, dst.wrapping_add((i as u32) << 4), vmul_bc(vadd(v[i], v[i + 4]), c15[i]));
    }
    for i in 0..4usize {
        wvec4(
            mem,
            dst.wrapping_add(0x40 + ((i as u32) << 4)),
            vmul_bc(vsub(v[7 - i], v[3 - i]), c16[i]),
        );
    }
    src = src.wrapping_add(0x80);
    dst = dst.wrapping_add(0x80);

    let c_loop = rvec4(mem, tw.wrapping_add(0x20));
    for _ in 0..3 {
        let v: [Vec4; 8] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
        let m: [Vec4; 4] = core::array::from_fn(|i| vmul_bc(v[i + 4], c_loop[i]));
        for i in 0..4usize {
            wvec4(mem, dst.wrapping_add((i as u32) << 4), vadd(v[i], m[i]));
        }
        for i in 0..4usize {
            wvec4(mem, dst.wrapping_add(0x40 + ((i as u32) << 4)), vsub(v[3 - i], m[3 - i]));
        }
        src = src.wrapping_add(0x80);
        dst = dst.wrapping_add(0x80);
    }
}

/// `Dts_FbTwiddle4` 0x2da0d0
pub fn dts_fb_twiddle4<M: SndMem>(mem: &mut M, src: u32, tw: u32, dst: u32) {
    let c0 = rvec4(mem, tw);
    let c3 = rvec4(mem, tw.wrapping_add(0x30));
    let a: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add((i as u32) << 4)));
    let b: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x80 + ((i as u32) << 4))));
    for i in 0..4usize {
        wvec4(mem, dst.wrapping_add((i as u32) << 4), vmul_bc(vadd(a[i], b[i]), c0[i]));
        wvec4(
            mem,
            dst.wrapping_add(0xc0 + ((i as u32) << 4)),
            vmul_bc(vsub(b[3 - i], a[3 - i]), c3[i]),
        );
    }

    let c1 = rvec4(mem, tw.wrapping_add(0x10));
    let c2 = rvec4(mem, tw.wrapping_add(0x20));
    let a: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x40 + ((i as u32) << 4))));
    let b: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0xc0 + ((i as u32) << 4))));
    for i in 0..4usize {
        wvec4(mem, dst.wrapping_add(0x40 + ((i as u32) << 4)), vmul_bc(vadd(a[i], b[i]), c1[i]));
        wvec4(
            mem,
            dst.wrapping_add(0x80 + ((i as u32) << 4)),
            vmul_bc(vsub(b[3 - i], a[3 - i]), c2[i]),
        );
    }

    let c4 = rvec4(mem, tw.wrapping_add(0x40));
    let c5 = rvec4(mem, tw.wrapping_add(0x50));
    let m0: [Vec4; 4] = core::array::from_fn(|i| {
        vmul_bc(rvec4(mem, src.wrapping_add(0x180 + ((i as u32) << 4))), c4[i])
    });
    let m1: [Vec4; 4] = core::array::from_fn(|i| {
        vmul_bc(rvec4(mem, src.wrapping_add(0x1c0 + ((i as u32) << 4))), c5[i])
    });

    let p0: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x100 + ((i as u32) << 4))));
    for i in 0..4usize {
        wvec4(mem, dst.wrapping_add(0x100 + ((i as u32) << 4)), vadd(p0[i], m0[i]));
        wvec4(mem, dst.wrapping_add(0x1c0 + ((i as u32) << 4)), vsub(p0[3 - i], m0[3 - i]));
    }

    let p1: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x140 + ((i as u32) << 4))));
    for i in 0..4usize {
        wvec4(mem, dst.wrapping_add(0x140 + ((i as u32) << 4)), vadd(p1[i], m1[i]));
        wvec4(mem, dst.wrapping_add(0x180 + ((i as u32) << 4)), vsub(p1[3 - i], m1[3 - i]));
    }
}

/// `Dts_FbOutput` 0x2da2d0
pub fn dts_fb_output<M: SndMem>(mem: &mut M, src: u32, scales: u32, mut out: u32, stride: u32) {
    let mut last_a = [[0.0f32; 4]; 4];
    let mut last_b = [[0.0f32; 4]; 4];
    for grp in 0..4u32 {
        let sc = rvec4(mem, scales.wrapping_add(grp << 4));
        let base = grp << 6;
        for i in 0..4usize {
            let a = rvec4(mem, src.wrapping_add(base + ((i as u32) << 4)));
            let b = rvec4(mem, src.wrapping_add(0x100 + base + ((i as u32) << 4)));
            last_a[i] = a;
            last_b[i] = b;
            wvec4(mem, out, vmul_bc(vadd(a, b), sc[i]));
            out = out.wrapping_add(stride);
        }
    }

    let sc4 = rvec4(mem, scales.wrapping_add(0x40));
    for i in 0..4usize {
        wvec4(mem, out, vmul_bc(vsub(last_b[3 - i], last_a[3 - i]), sc4[i]));
        out = out.wrapping_add(stride);
    }

    let sc5 = rvec4(mem, scales.wrapping_add(0x50));
    let a: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x80 + ((i as u32) << 4))));
    let b: [Vec4; 4] = core::array::from_fn(|i| rvec4(mem, src.wrapping_add(0x180 + ((i as u32) << 4))));
    for i in 0..4usize {
        wvec4(mem, out, vmul_bc(vsub(b[3 - i], a[3 - i]), sc5[i]));
        out = out.wrapping_add(stride);
    }
}

/// `Dts_FindPeaks` 0x2da510
pub fn dts_find_peaks<M: SndMem>(mem: &mut M, mut subbands: u32, mut out_peaks: u32) {
    for _ in 0..6 {
        let mut peaks = [0i32; 4];
        for b in 0..4u32 {
            let base = subbands.wrapping_add(b << 6);
            let mut max_bits = 0i32;
            for i in 0..16u32 {
                let abs_bits = (mem.r32(base.wrapping_add(i << 2)) & 0x7fff_ffff) as i32;
                if abs_bits > max_bits {
                    max_bits = abs_bits;
                }
            }
            peaks[b as usize] = max_bits;
        }
        for b in 0..4u32 {
            mem.w32(out_peaks.wrapping_add(b << 2), peaks[b as usize] as u32);
        }
        subbands = subbands.wrapping_add(0x100);
        out_peaks = out_peaks.wrapping_add(0x10);
    }
}

/// `Dts_Quantize10Bit` 0x2da694
pub fn dts_quantize10_bit<M: SndMem>(mem: &mut M, src: u32, dst: u32, scale: f32) {
    for i in 0..16u32 {
        let x = f32::from_bits(mem.r32(src.wrapping_add(i << 2)));
        let q = (vu_ftoi0(ps2_mul(x, scale)) as u16) & 0x3ff;
        mem.w16(dst.wrapping_add(i << 1), q);
    }
}

/// `Dts_Quantize8Bit` 0x2da710
pub fn dts_quantize8_bit<M: SndMem>(mem: &mut M, src: u32, dst: u32, scale: f32) {
    for i in 0..16u32 {
        let x = f32::from_bits(mem.r32(src.wrapping_add(i << 2)));
        let q = vu_ftoi0(ps2_mul(x, scale)) as u8;
        mem.w8(dst.wrapping_add(i), q);
    }
}

/// `Dts_Quantize5Bit` 0x2da770
pub fn dts_quantize5_bit<M: SndMem>(mem: &mut M, src: u32, dst: u32, scale: f32) {
    for i in 0..16u32 {
        let x = f32::from_bits(mem.r32(src.wrapping_add(i << 2)));
        let q = (vu_ftoi0(ps2_mul(x, scale)) as u8) & 0x1f;
        mem.w8(dst.wrapping_add(i), q);
    }
}

/// `Dts_DecimateLfe` 0x2da7e0
pub fn dts_decimate_lfe<M: SndMem>(
    mem: &mut M,
    mut pcm_ptr: u32,
    mut out_floats: u32,
    state_ptr: u32,
    coeffs_ptr: u32,
) {
    let f: [f32; 13] = core::array::from_fn(|i| f32::from_bits(mem.r32(coeffs_ptr.wrapping_add((i as u32) << 2))));
    let mut s0 = f32::from_bits(mem.r32(state_ptr));
    let mut s1 = f32::from_bits(mem.r32(state_ptr.wrapping_add(4)));
    let mut s2 = f32::from_bits(mem.r32(state_ptr.wrapping_add(8)));
    let mut s3 = f32::from_bits(mem.r32(state_ptr.wrapping_add(12)));
    let mut s4 = f32::from_bits(mem.r32(state_ptr.wrapping_add(16)));
    let mut s5 = f32::from_bits(mem.r32(state_ptr.wrapping_add(20)));

    let mut acc = 0.0f32;
    for _ in 0..8 {
        for _ in 0..64 {
            let x = ps2_cvt_s_w(mem.r16(pcm_ptr) as i16 as i32);
            pcm_ptr = pcm_ptr.wrapping_add(2);

            acc = ps2_mul(f[0], x);
            acc = ps2_add(acc, ps2_mul(s0, f[1]));
            acc = ps2_add(acc, ps2_mul(s1, f[2]));
            let y1 = ps2_add(acc, 0.0);
            acc = ps2_add(acc, ps2_mul(s0, f[3]));
            acc = ps2_add(acc, ps2_mul(s1, f[4]));
            s0 = s1;
            s1 = y1;

            acc = ps2_add(acc, ps2_mul(s2, f[5]));
            acc = ps2_add(acc, ps2_mul(s3, f[6]));
            let y2 = ps2_add(acc, 0.0);
            acc = ps2_add(acc, ps2_mul(s2, f[7]));
            acc = ps2_add(acc, ps2_mul(s3, f[8]));
            s2 = s3;
            s3 = y2;

            acc = ps2_add(acc, ps2_mul(s4, f[9]));
            acc = ps2_add(acc, ps2_mul(s5, f[10]));
            let y3 = ps2_add(acc, 0.0);
            acc = ps2_add(acc, ps2_mul(s4, f[11]));
            acc = ps2_add(acc, ps2_mul(s5, f[12]));
            s4 = s5;
            s5 = y3;
        }
        let out_v = ps2_add(acc, 0.0);
        mem.w32(out_floats, out_v.to_bits());
        out_floats = out_floats.wrapping_add(4);
    }

    mem.w32(state_ptr, s0.to_bits());
    mem.w32(state_ptr.wrapping_add(4), s1.to_bits());
    mem.w32(state_ptr.wrapping_add(8), s2.to_bits());
    mem.w32(state_ptr.wrapping_add(12), s3.to_bits());
    mem.w32(state_ptr.wrapping_add(16), s4.to_bits());
    mem.w32(state_ptr.wrapping_add(20), s5.to_bits());
}

/// Real `DtsCallbacks` implementation wiring `libsnd_dts` directly to the 20 ported DSP kernels in
/// `libsnd_dts_dsp` (zero stubs!).
pub struct RealDtsDsp {
    pub scratch_cursor: u32,
}

impl RealDtsDsp {
    pub fn new(scratch_base: u32) -> Self {
        Self { scratch_cursor: scratch_base }
    }
}

impl<M: SndMem> DtsCallbacks<M> for RealDtsDsp {
    fn call(&mut self, mem: &mut M, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32) {
        match addr {
            FN_DTS_COPY_BLOCKS => dts_copy_blocks(mem, a0, a1, a2),
            FN_DTS_PCM16_TO_FLOAT => dts_pcm16_to_float(mem, a0, a1, a2),
            FN_DTS_WINDOW224 => dts_window224(mem, a0, a1, a2),
            FN_DTS_WINDOW352 => dts_window352(mem, a0, a1, a2),
            FN_DTS_WINDOW480 => dts_window480(mem, a0, a1, a2),
            FN_DTS_FB_PASS1 => dts_fb_pass1(mem, a0),
            FN_DTS_FB_PASS2 => dts_fb_pass2(mem, a0, a1),
            FN_DTS_FB_PASS3 => dts_fb_pass3(mem, a0, a1),
            FN_DTS_FB_PASS4 => dts_fb_pass4(mem, a0, a1),
            FN_DTS_FB_PASS5 => dts_fb_pass5(mem, a0, a1),
            FN_DTS_FB_TWIDDLE1 => dts_fb_twiddle1(mem, a0, a1),
            FN_DTS_FB_TWIDDLE2 => dts_fb_twiddle2(mem, a0, a1, a2),
            FN_DTS_FB_TWIDDLE3 => dts_fb_twiddle3(mem, a0, a1, a2),
            FN_DTS_FB_TWIDDLE4 => dts_fb_twiddle4(mem, a0, a1, a2),
            FN_DTS_FB_OUTPUT => dts_fb_output(mem, a0, a1, a2, a3),
            FN_DTS_FIND_PEAKS => dts_find_peaks(mem, a0, a1),
            FN_DTS_DECIMATE_LFE => dts_decimate_lfe(mem, a0, a1, a2, a3),
            _ => panic!("unexpected DTS DSP callback {addr:#x}"),
        }
    }

    fn call_f12(&mut self, mem: &mut M, addr: u32, a0: u32, a1: u32, f12: f32) {
        match addr {
            FN_DTS_QUANTIZE10 => dts_quantize10_bit(mem, a0, a1, f12),
            FN_DTS_QUANTIZE8 => dts_quantize8_bit(mem, a0, a1, f12),
            FN_DTS_QUANTIZE5 => dts_quantize5_bit(mem, a0, a1, f12),
            _ => panic!("unexpected DTS quantize callback {addr:#x}"),
        }
    }

    fn scratch(&mut self, bytes: u32) -> u32 {
        let p = self.scratch_cursor;
        self.scratch_cursor = (self.scratch_cursor + bytes + 15) & !15;
        p
    }
}
