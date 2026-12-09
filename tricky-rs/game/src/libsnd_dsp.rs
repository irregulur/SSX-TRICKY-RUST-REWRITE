//! EA `lib-snd` software DSP, FX, resampler, and math functions (`SLUS_203.26`, row G10w):
//! - `SndFx_PcmOut_Init` `0x2e3a48`
//! - `SndMix_ClampToPcm16` `0x2e3b2c`
//! - `SndFx_Lowpass_Pull` `0x2e3c00`, `SndFx_Lowpass_SetCoef` `0x2e3c90`, `SndFx_Lowpass_Init` `0x2e3cc0`
//! - `SndFx_Fir_Process` `0x2e3ce8`, `SndFx_Fir_Init` `0x2e3e08`, `SndFx_Fir_Design` `0x2e3fe0`,
//!   `SndFx_Fir_DesignUnity` `0x2e4238`, `SndFx_Fir_DesignGain` `0x2e4260`, `SndFx_Fir_Pull` `0x2e4280`
//! - `SndMath_Sin` `0x2e3e40`, `SndMath_Cos` `0x2e3f10`, `SndMath_ISqrt` `0x2e4bd8`
//! - `SndFx_Distort_Pull` `0x2e4300`, `SndFx_Distort_SetLevel` `0x2e4480`, `SndFx_Distort_Init` `0x2e4500`
//! - `SndFx_Resample_Interp` `0x2e45a0`, `SndFx_Resample_SetStep` `0x2e46c8`,
//!   `SndFx_Resample_Pull` `0x2e46e8`, `SndFx_Resample_Init` `0x2e4a78`

/// Flat little-endian EE memory interface used by `lib-snd` ports.
pub trait SndMem {
    fn r8(&self, addr: u32) -> u8;
    fn w8(&mut self, addr: u32, val: u8);

    fn r16(&self, addr: u32) -> u16 {
        u16::from_le_bytes([self.r8(addr), self.r8(addr.wrapping_add(1))])
    }
    fn w16(&mut self, addr: u32, val: u16) {
        let b = val.to_le_bytes();
        self.w8(addr, b[0]);
        self.w8(addr.wrapping_add(1), b[1]);
    }
    fn r32(&self, addr: u32) -> u32 {
        u32::from_le_bytes([
            self.r8(addr),
            self.r8(addr.wrapping_add(1)),
            self.r8(addr.wrapping_add(2)),
            self.r8(addr.wrapping_add(3)),
        ])
    }
    fn w32(&mut self, addr: u32, val: u32) {
        let b = val.to_le_bytes();
        self.w8(addr, b[0]);
        self.w8(addr.wrapping_add(1), b[1]);
        self.w8(addr.wrapping_add(2), b[2]);
        self.w8(addr.wrapping_add(3), b[3]);
    }
    fn rf32(&self, addr: u32) -> f32 {
        f32::from_bits(self.r32(addr))
    }
    fn wf32(&mut self, addr: u32, val: f32) {
        self.w32(addr, val.to_bits());
    }
    /// The engine's memory itself when this is one (a host's, [`crate::starthost`]), for calls into the parts that
    /// work on it
    fn pf(&mut self) -> Option<&mut crate::pf::Mem> {
        None
    }
}

/// Callback dispatch for indirect FX chain pull/process calls and `Snd_MemCopy` (`0x2decac`).
pub trait FxCall<M: SndMem> {
    fn call(&mut self, mem: &mut M, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32;
}

/// R5900 `cvt.w.s`: truncate toward zero; out-of-range or NaN saturates by sign bit.
#[inline]
fn cvt_w_s(x: f32) -> i32 {
    if x.is_nan() || x >= 2147483648.0 || x < -2147483648.0 {
        if x.to_bits() & 0x8000_0000 != 0 {
            i32::MIN
        } else {
            i32::MAX
        }
    } else {
        x as i32
    }
}

pub const FN_SND_MEM_COPY: u32 = 0x002d_ecac;
pub const FN_PCM_OUT_PULL: u32 = 0x002e_39d0;
pub const FN_LOWPASS_PROCESS: u32 = 0x002e_3bb0;
pub const FN_LOWPASS_PULL: u32 = 0x002e_3c00;
pub const FN_FIR_PULL: u32 = 0x002e_4280;
pub const FN_DISTORT_PULL: u32 = 0x002e_4300;
pub const FN_RESAMPLE_NEAREST: u32 = 0x002e_4510;
pub const FN_RESAMPLE_INTERP: u32 = 0x002e_45a0;
pub const FN_RESAMPLE_PULL: u32 = 0x002e_46e8;

/// `SndFx_PcmOut_Init` 0x2e3a48
pub fn pcm_out_init<M: SndMem>(mem: &mut M, node: u32) {
    mem.w32(node.wrapping_add(8), 0);
    mem.w32(node.wrapping_add(4), FN_PCM_OUT_PULL);
}

/// `SndMix_ClampToPcm16` 0x2e3b2c
///
/// Shifts 32-bit mix samples right by 7 (`psraw 7`), clamps to `[-0x8000, 0x7fff]`,
/// and packs 16 samples per iteration into 16-bit PCM using `lq`/`sq` alignment.
pub fn clamp_to_pcm16<M: SndMem>(mem: &mut M, mut count: i32, mut src: u32, mut dst: u32) {
    loop {
        count = count.wrapping_sub(16);
        let s_base = src & !0xf;
        let d_base = dst & !0xf;
        for i in 0u32..16 {
            let v = (mem.r32(s_base.wrapping_add(i * 4)) as i32) >> 7;
            let clamped = v.min(0x7fff).max(-0x8000) as i16;
            mem.w16(d_base.wrapping_add(i * 2), clamped as u16);
        }
        src = src.wrapping_add(0x40);
        dst = dst.wrapping_add(0x20);
        if count <= 0 {
            break;
        }
    }
}

/// `SndFx_Lowpass_Pull` 0x2e3c00
pub fn lowpass_pull<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    count: i32,
    buf_a: u32,
    buf_b: u32,
) -> i32 {
    let prev = mem.r32(node);
    if prev != 0 {
        let prev_fn = mem.r32(prev.wrapping_add(4));
        let r = cb.call(mem, prev_fn, prev, count, buf_b, buf_a);
        if r <= 0 {
            return r;
        }
    }
    cb.call(
        mem,
        FN_SND_MEM_COPY,
        buf_b,
        buf_a as i32,
        (count << 1) as u32,
        0,
    );
    let proc_fn = mem.r32(node.wrapping_add(0x18));
    cb.call(mem, proc_fn, node.wrapping_add(0x10), count, buf_b, 0);
    count
}

/// `SndFx_Lowpass_SetCoef` 0x2e3c90
pub fn lowpass_set_coef<M: SndMem>(mem: &mut M, node: u32, coef: f32) {
    let v0 = cvt_w_s(coef * f32::from_bits(0x4700_0000));
    let v1 = 0x8000i32.wrapping_sub(v0);
    mem.w16(node.wrapping_add(0x16), v0 as u16);
    mem.w16(node.wrapping_add(0x14), v1 as u16);
}

/// `SndFx_Lowpass_Init` 0x2e3cc0
pub fn lowpass_init<M: SndMem>(mem: &mut M, node: u32) {
    mem.w32(node.wrapping_add(4), FN_LOWPASS_PULL);
    mem.w32(node.wrapping_add(0x18), FN_LOWPASS_PROCESS);
    mem.w32(node.wrapping_add(8), 0);
    mem.w16(node.wrapping_add(0x10), 0);
}

/// `SndFx_Fir_Process` 0x2e3ce8
pub fn fir_process<M: SndMem>(
    mem: &mut M,
    fir: u32,
    mut count: i32,
    mut src: u32,
    mut dst: u32,
) {
    if count <= 0 {
        return;
    }
    loop {
        let x0 = (mem.r16(src) as i16) as f32;
        let d7 = mem.rf32(fir.wrapping_add(0x40));
        let d6 = mem.rf32(fir.wrapping_add(0x3c));
        let d0 = mem.rf32(fir.wrapping_add(0x24));
        let h0 = mem.rf32(fir.wrapping_add(0x0c));
        let h1 = mem.rf32(fir.wrapping_add(0x10));
        let d1 = mem.rf32(fir.wrapping_add(0x28));
        let d5 = mem.rf32(fir.wrapping_add(0x38));
        let h2 = mem.rf32(fir.wrapping_add(0x14));
        let d2 = mem.rf32(fir.wrapping_add(0x2c));
        let d4 = mem.rf32(fir.wrapping_add(0x34));
        let h3 = mem.rf32(fir.wrapping_add(0x18));
        let h4 = mem.rf32(fir.wrapping_add(0x1c));
        let d3 = mem.rf32(fir.wrapping_add(0x30));
        let gain = mem.rf32(fir.wrapping_add(0x04));

        let t0 = h0 * (x0 + d7);
        let t1 = h1 * (d0 + d6);
        let mut acc = t0 + t1;
        let t2 = h2 * (d1 + d5);
        let t4 = h4 * d3;
        acc += t2;
        let t3 = h3 * (d2 + d4);
        acc += t3;
        acc += t4;
        let out = gain * acc;

        let vi = cvt_w_s(out);
        let sample = if vi > 0x7fff {
            0x7fffi16
        } else if vi < -0x8000 {
            -0x8000i16
        } else {
            vi as i16
        };
        mem.w16(dst, sample as u16);
        dst = dst.wrapping_add(2);
        count = count.wrapping_sub(1);

        let r_d4 = mem.rf32(fir.wrapping_add(0x34));
        let r_d6 = mem.rf32(fir.wrapping_add(0x3c));
        let r_d5 = mem.rf32(fir.wrapping_add(0x38));
        let r_d3 = mem.rf32(fir.wrapping_add(0x30));
        let r_d2 = mem.rf32(fir.wrapping_add(0x2c));
        let r_d1 = mem.rf32(fir.wrapping_add(0x28));
        let r_d0 = mem.rf32(fir.wrapping_add(0x24));
        mem.wf32(fir.wrapping_add(0x38), r_d4);
        mem.wf32(fir.wrapping_add(0x40), r_d6);
        mem.wf32(fir.wrapping_add(0x3c), r_d5);
        mem.wf32(fir.wrapping_add(0x34), r_d3);
        mem.wf32(fir.wrapping_add(0x30), r_d2);
        mem.wf32(fir.wrapping_add(0x2c), r_d1);
        mem.wf32(fir.wrapping_add(0x28), r_d0);

        let x_reload = (mem.r16(src) as i16) as f32;
        src = src.wrapping_add(2);
        mem.wf32(fir.wrapping_add(0x24), x_reload);

        if count == 0 {
            break;
        }
    }
}

/// `SndFx_Fir_Init` 0x2e3e08
pub fn fir_init<M: SndMem>(mem: &mut M, node: u32) {
    mem.w32(node.wrapping_add(0x50), 0);
    mem.w32(node.wrapping_add(8), 0);
    mem.w32(node.wrapping_add(4), FN_FIR_PULL);
    for off in [0x34u32, 0x38, 0x3c, 0x40, 0x44, 0x48, 0x4c] {
        mem.w32(node.wrapping_add(off), 0);
    }
}

/// `SndMath_Sin` 0x2e3e40
pub fn snd_sin(mut x: f32) -> f32 {
    let two_pi = f32::from_bits(0x40c9_0fdb);
    while two_pi < x {
        x -= two_pi;
    }
    let x2 = x * x;
    let mut p = x2 * x;
    let c3 = f32::from_bits(0x3e2a_aaab);
    let c5 = f32::from_bits(0x3c08_8885);
    let c7 = f32::from_bits(0x3950_0d01);
    let c9 = f32::from_bits(0x3638_ef1d);
    let c11 = f32::from_bits(0x32d7_322b);
    let c13 = f32::from_bits(0x2f30_9211);

    let mut r = x - (p * c3);
    p = x2 * p;
    r += p * c5;
    p = x2 * p;
    r -= p * c7;
    p = x2 * p;
    r += p * c9;
    p = x2 * p;
    r -= p * c11;
    let p13 = x2 * p;
    r + (p13 * c13)
}

/// `SndMath_Cos` 0x2e3f10
pub fn snd_cos(mut x: f32) -> f32 {
    let two_pi = f32::from_bits(0x40c9_0fdb);
    while two_pi < x {
        x -= two_pi;
    }
    let x2 = x * x;
    let c2 = f32::from_bits(0x3f00_0000);
    let c4 = f32::from_bits(0x3d2a_aaab);
    let c6 = f32::from_bits(0x3ab6_0b61);
    let c8 = f32::from_bits(0x37d0_0d01);
    let c10 = f32::from_bits(0x3493_f27e);
    let c12 = f32::from_bits(0x310f_76c8);

    let t2 = x2 * c2;
    let x4 = x2 * x2;
    let mut r = 1.0f32 - t2;
    let x6 = x2 * x4;
    let t4 = x4 * c4;
    let x8 = x4 * x4;
    let t6 = x6 * c6;
    r += t4;
    let t8 = x8 * c8;
    let x10 = x2 * x8;
    r -= t6;
    let x12 = x6 * x6;
    let t10 = x10 * c10;
    r += t8;
    let t12 = x12 * c12;
    r -= t10;
    r + t12
}

/// `SndFx_Fir_Design` 0x2e3fe0
pub fn fir_design<M: SndMem>(mem: &mut M, node: u32, cutoff_hz: i32, sample_rate: i32) {
    let f_cut = cutoff_hz as f32;
    let f_sr = sample_rate as f32;
    let max_norm = f32::from_bits(0x3f4c_cccd);
    let mut norm = (f_cut + f_cut) / f_sr;
    if max_norm < norm {
        norm = max_norm;
    }
    mem.wf32(node.wrapping_add(0x18), norm);
    mem.w32(node.wrapping_add(0x30), 4);
    mem.wf32(node.wrapping_add(0x2c), norm);

    let pi = f32::from_bits(0x4049_0fdb);
    let mut dst = node.wrapping_add(0x28);
    for k in 1i32..=4 {
        let kpi = (k as f32) * pi;
        let v = snd_sin(mem.rf32(node.wrapping_add(0x18)) * kpi) / kpi;
        mem.wf32(dst, v);
        dst = dst.wrapping_sub(4);
    }

    let step = f32::from_bits(0x3f49_0fdb);
    let a0 = f32::from_bits(0x3f0a_3d71);
    let a1 = f32::from_bits(0x3eeb_851f);
    let mut sum = 0.0f32;
    for i in 0u32..=4 {
        let w = -(a0 - (snd_cos(step * (i as f32)) * a1));
        let addr = node.wrapping_add(0x1c + i * 4);
        let h = mem.rf32(addr) * w;
        mem.wf32(addr, h);
        if (i & 1) == 0 {
            sum += h;
        } else {
            sum -= h;
        }
    }

    let h4 = mem.rf32(node.wrapping_add(0x2c)) + 1.0f32;
    sum += 1.0f32;
    sum = (sum + sum) - h4;
    mem.wf32(node.wrapping_add(0x2c), h4);
    if sum < 0.0f32 {
        sum = ((sum as f64) * (-1.0f64)) as f32;
    }
    for i in 0u32..=4 {
        let addr = node.wrapping_add(0x1c + i * 4);
        let h = mem.rf32(addr) / sum;
        mem.wf32(addr, h);
    }
}

/// `SndFx_Fir_DesignUnity` 0x2e4238
pub fn fir_design_unity<M: SndMem>(mem: &mut M, node: u32, cutoff_hz: i32, sample_rate: i32) {
    mem.wf32(node.wrapping_add(0x14), 1.0f32);
    fir_design(mem, node, cutoff_hz, sample_rate);
}

/// `SndFx_Fir_DesignGain` 0x2e4260
pub fn fir_design_gain<M: SndMem>(
    mem: &mut M,
    node: u32,
    cutoff_hz: i32,
    sample_rate: i32,
    gain: f32,
) {
    mem.wf32(node.wrapping_add(0x14), gain);
    fir_design(mem, node, cutoff_hz, sample_rate);
}

/// `SndFx_Fir_Pull` 0x2e4280
pub fn fir_pull<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    count: i32,
    src: u32,
    dst: u32,
) -> i32 {
    let prev = mem.r32(node);
    if prev != 0 {
        let prev_fn = mem.r32(prev.wrapping_add(4));
        let r = cb.call(mem, prev_fn, prev, count, dst, src);
        if r <= 0 {
            return r;
        }
    }
    fir_process(mem, node.wrapping_add(0x10), count, src, dst);
    count
}

/// `SndFx_Distort_Pull` 0x2e4300
pub fn distort_pull<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    count: i32,
    src: u32,
    dst: u32,
) -> i32 {
    let prev = mem.r32(node);
    if prev != 0 {
        let prev_fn = mem.r32(prev.wrapping_add(4));
        let r = cb.call(mem, prev_fn, prev, count, dst, src);
        if r <= 0 {
            return r;
        }
    }
    if count > 0 {
        let mut s = src;
        let mut d = dst;
        let mut i = 0i32;
        while i < count {
            let max_v = mem.r16(node.wrapping_add(0x20)) as i16 as i32;
            let clamp_one = |mem: &M, x: i32| -> i32 {
                if x > max_v {
                    max_v
                } else {
                    let min_v = mem.r16(node.wrapping_add(0x10)) as i16 as i32;
                    if x < min_v { min_v } else { x }
                }
            };
            let v0 = clamp_one(mem, mem.r16(s) as i16 as i32);
            let v1 = clamp_one(mem, mem.r16(s.wrapping_add(2)) as i16 as i32);
            let v2 = clamp_one(mem, mem.r16(s.wrapping_add(4)) as i16 as i32);
            let v3 = clamp_one(mem, mem.r16(s.wrapping_add(6)) as i16 as i32);

            let g0 = mem.r16(node.wrapping_add(0x30)) as i16 as i32;
            mem.w16(d, (v0.wrapping_mul(g0) >> 7) as u16);
            let g1 = mem.r16(node.wrapping_add(0x30)) as i16 as i32;
            mem.w16(d.wrapping_add(2), (v1.wrapping_mul(g1) >> 7) as u16);
            let g2 = mem.r16(node.wrapping_add(0x30)) as i16 as i32;
            mem.w16(d.wrapping_add(4), (v2.wrapping_mul(g2) >> 7) as u16);
            let g3 = mem.r16(node.wrapping_add(0x30)) as i16 as i32;
            mem.w16(d.wrapping_add(6), (v3.wrapping_mul(g3) >> 7) as u16);

            s = s.wrapping_add(8);
            d = d.wrapping_add(8);
            i = i.wrapping_add(4);
        }
    }
    count
}

/// `SndFx_Distort_SetLevel` 0x2e4480
pub fn distort_set_level<M: SndMem>(mem: &mut M, node: u32, level: i32) {
    let s = level.wrapping_mul(0x7d00) >> 15;
    let max_v = 0x7fffi32.wrapping_sub(s) as i16;
    let min_v = s.wrapping_add(-0x8000) as i16;
    let gain = (0x003f_de00i32 / (max_v as i32)) as i16;
    for k in 0u32..8 {
        mem.w16(node.wrapping_add(0x10 + k * 2), min_v as u16);
        mem.w16(node.wrapping_add(0x20 + k * 2), max_v as u16);
        mem.w16(node.wrapping_add(0x30 + k * 2), gain as u16);
    }
}

/// `SndFx_Distort_Init` 0x2e4500
pub fn distort_init<M: SndMem>(mem: &mut M, node: u32) {
    mem.w32(node.wrapping_add(4), FN_DISTORT_PULL);
}

/// `SndFx_Resample_Interp` 0x2e45a0
pub fn resample_interp<M: SndMem>(
    mem: &mut M,
    node: u32,
    count: i32,
    src: u32,
    mut dst: u32,
) {
    if count <= 0 {
        return;
    }
    let mut i = 0i32;
    while i < count {
        i = i.wrapping_add(4);
        let p0 = mem.r32(node.wrapping_add(0x24));
        let p1 = p0.wrapping_add(mem.r32(node.wrapping_add(0x14)));
        let p2 = p0.wrapping_add(mem.r32(node.wrapping_add(0x18)));
        let p3 = p0.wrapping_add(mem.r32(node.wrapping_add(0x1c)));

        for (k, p) in [p0, p1, p2, p3].into_iter().enumerate() {
            let idx = (p >> 16) << 1;
            let frac = (p & 0xffff) as i32;
            let addr = src.wrapping_add(idx);
            let a_u = mem.r16(addr);
            let a = a_u as i16 as i32;
            let b = mem.r16(addr.wrapping_add(2)) as i16 as i32;
            let delta = (b.wrapping_sub(a).wrapping_mul(frac) as u32) >> 16;
            mem.w16(dst.wrapping_add((k as u32) * 2), (a_u as u32).wrapping_add(delta) as u16);
        }

        dst = dst.wrapping_add(8);
        let next_p = mem
            .r32(node.wrapping_add(0x24))
            .wrapping_add(mem.r32(node.wrapping_add(0x20)));
        mem.w32(node.wrapping_add(0x24), next_p);
    }
}

/// `SndFx_Resample_SetStep` 0x2e46c8
pub fn resample_set_step<M: SndMem>(mem: &mut M, node: u32, step: u32) {
    let s2 = step << 1;
    let s4 = step << 2;
    let s3 = step.wrapping_add(s2);
    mem.w32(node.wrapping_add(0x14), step);
    mem.w32(node.wrapping_add(0x18), s2);
    mem.w32(node.wrapping_add(0x1c), s3);
    mem.w32(node.wrapping_add(0x20), s4);
}

/// `SndFx_Resample_Pull` 0x2e46e8
pub fn resample_pull<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    count: i32,
    scratch: u32,
    dst: u32,
) -> i32 {
    let step = mem.r32(node.wrapping_add(0x14));
    if step == 0x1_0000 {
        let mut write_ptr = dst;
        let mut req = count;
        if (mem.r8(node.wrapping_add(0x28)) as i8) == 0 {
            let lead = (mem.r8(node.wrapping_add(0x2a)) as i8 as i32)
                .wrapping_sub(mem.r8(node.wrapping_add(0x29)) as i8 as i32);
            req = count.wrapping_add(lead);
        } else {
            let mut idx = 0i32;
            loop {
                let off_a = mem.r8(node.wrapping_add(0x2a)) as i8 as i32;
                let off_b = mem.r8(node.wrapping_add(0x29)) as i8 as i32;
                if idx >= off_a.wrapping_sub(off_b) {
                    break;
                }
                let src_h = mem.r16(
                    node.wrapping_add(0x2c)
                        .wrapping_add(((idx.wrapping_add(off_b)) << 1) as u32),
                );
                mem.w16(dst.wrapping_add((idx << 1) as u32), src_h);
                idx = idx.wrapping_add(1);
            }
            let lead = (mem.r8(node.wrapping_add(0x2a)) as i8 as i32)
                .wrapping_sub(mem.r8(node.wrapping_add(0x29)) as i8 as i32);
            write_ptr = dst.wrapping_add((lead << 1) as u32);
        }

        let mut got = 1i32;
        let prev = mem.r32(node);
        if prev != 0 {
            let prev_fn = mem.r32(prev.wrapping_add(4));
            got = cb.call(mem, prev_fn, prev, req, scratch, write_ptr);
        }
        if got <= 0 {
            mem.w8(node.wrapping_add(0x28), 1);
            let n = mem.r8(node.wrapping_add(0x2a)) as i8 as i32;
            for i in 0..n {
                mem.w16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32), 0);
            }
            return got;
        }
        if (mem.r8(node.wrapping_add(0x28)) as i8) == 0 {
            mem.w8(node.wrapping_add(0x28), 1);
            let mut i = 0i32;
            while i < (mem.r8(node.wrapping_add(0x2a)) as i8 as i32) {
                let off_b = mem.r8(node.wrapping_add(0x29)) as i8 as i32;
                let pos = count.wrapping_add(i).wrapping_sub(off_b);
                let h = mem.r16(write_ptr.wrapping_add((pos << 1) as u32));
                mem.w16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32), h);
                i = i.wrapping_add(1);
            }
            return count;
        } else {
            let mut i = 0i32;
            while i < (mem.r8(node.wrapping_add(0x2a)) as i8 as i32) {
                let off_a = mem.r8(node.wrapping_add(0x2a)) as i8 as i32;
                let pos = count.wrapping_add(i).wrapping_sub(off_a);
                let h = mem.r16(write_ptr.wrapping_add((pos << 1) as u32));
                mem.w16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32), h);
                i = i.wrapping_add(1);
            }
            return count;
        }
    }

    // Non-unity step resampling path
    let total = (step.wrapping_mul(count as u32)).wrapping_add(mem.r32(node.wrapping_add(0x24)));
    let mut req = (total >> 16) as i32;
    let mut pull_dst = scratch;
    if (mem.r8(node.wrapping_add(0x28)) as i8) == 0 {
        let off_a = mem.r8(node.wrapping_add(0x2a)) as i8 as i32;
        let off_b = mem.r8(node.wrapping_add(0x29)) as i8 as i32;
        req = req.wrapping_add(off_a.wrapping_sub(off_b));
        let mut i = 0i32;
        while i < (mem.r8(node.wrapping_add(0x29)) as i8 as i32) {
            mem.w16(pull_dst, 0);
            pull_dst = pull_dst.wrapping_add(2);
            i = i.wrapping_add(1);
        }
    } else {
        let mut i = 0i32;
        while i < (mem.r8(node.wrapping_add(0x2a)) as i8 as i32) {
            let h = mem.r16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32));
            mem.w16(scratch.wrapping_add((i << 1) as u32), h);
            i = i.wrapping_add(1);
        }
        let off_a = mem.r8(node.wrapping_add(0x2a)) as i8 as i32;
        pull_dst = scratch.wrapping_add((off_a << 1) as u32);
    }

    if req > 0 {
        let prev = mem.r32(node);
        if prev != 0 {
            let prev_fn = mem.r32(prev.wrapping_add(4));
            let got = cb.call(mem, prev_fn, prev, req, dst, pull_dst);
            if got <= 0 {
                mem.w8(node.wrapping_add(0x28), 1);
                let mut i = 0i32;
                while i < (mem.r8(node.wrapping_add(0x2a)) as i8 as i32) {
                    mem.w16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32), 0);
                    i = i.wrapping_add(1);
                }
                return got;
            }
        }
    }

    if (mem.r8(node.wrapping_add(0x28)) as i8) == 0 {
        mem.w8(node.wrapping_add(0x28), 1);
    } else {
        let lead = (mem.r8(node.wrapping_add(0x2a)) as i8 as i32)
            .wrapping_sub(mem.r8(node.wrapping_add(0x29)) as i8 as i32);
        pull_dst = pull_dst.wrapping_sub((lead << 1) as u32);
    }

    let interp_fn = mem.r32(node.wrapping_add(0x10));
    cb.call(mem, interp_fn, node, count, pull_dst, dst);

    let mut i = 0i32;
    while i < (mem.r8(node.wrapping_add(0x2a)) as i8 as i32) {
        let phase_hi = mem.r16(node.wrapping_add(0x26)) as i32;
        let off_b = mem.r8(node.wrapping_add(0x29)) as i8 as i32;
        let pos = phase_hi.wrapping_add(i).wrapping_sub(off_b);
        let h = mem.r16(pull_dst.wrapping_add((pos << 1) as u32));
        mem.w16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32), h);
        i = i.wrapping_add(1);
    }

    let phase_lo = mem.r16(node.wrapping_add(0x24)) as u32;
    mem.w32(node.wrapping_add(0x24), phase_lo);
    count
}

/// `SndFx_Resample_Init` 0x2e4a78
pub fn resample_init<M: SndMem>(mem: &mut M, node: u32, _unused: i32, quality: i32) {
    mem.w32(node.wrapping_add(8), 0);
    mem.w32(node.wrapping_add(4), FN_RESAMPLE_PULL);
    mem.w32(node.wrapping_add(0x24), 0);
    mem.w8(node.wrapping_add(0x28), 0);
    if quality == 1 {
        mem.w8(node.wrapping_add(0x2a), 2);
        mem.w32(node.wrapping_add(0x10), FN_RESAMPLE_INTERP);
        mem.w8(node.wrapping_add(0x29), 0);
    } else {
        mem.w8(node.wrapping_add(0x2a), 1);
        mem.w32(node.wrapping_add(0x10), FN_RESAMPLE_NEAREST);
        mem.w8(node.wrapping_add(0x29), 0);
    }
    let n = mem.r8(node.wrapping_add(0x2a)) as i8 as i32;
    for i in 0..n {
        mem.w16(node.wrapping_add(0x2c).wrapping_add((i << 1) as u32), 0);
    }
}

/// `SndMath_ISqrt` 0x2e4bd8
pub fn snd_isqrt(n: i32) -> i32 {
    let mut i = 0i32;
    loop {
        let sq = i.wrapping_mul(i);
        i = i.wrapping_add(1);
        if sq == n {
            return i.wrapping_sub(1);
        }
        if n < sq {
            return i.wrapping_sub(2);
        }
    }
}
