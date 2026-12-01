//! EA `lib-snd` DTS 5.1 / Quad encoder control, bitstream packing, scratchpad DMA & VU0 register
//! save/restore (`SLUS_203.26`, row `G10z8`, 19 functions):
//! - `Dts_InstallEncoder` `0x2d6ad0`
//! - `Dma_ToScratchpad` `0x2d6b08`, `Dma_FromScratchpad` `0x2d6b88`
//! - `SndBits_Write` `0x2d6c08`, `Dts_WriteFrameHeader` `0x2d6cc0`
//! - `Dts_EncodeLfe` `0x2d7198`, `Dts_AnalyzeChannel` `0x2d7350`
//! - `Dts_QuantizeChannelQuad` `0x2d76d0`, `Dts_PackScalesQuad` `0x2d7af0`
//! - `Dts_QuantizeChannel51` `0x2d7f38`, `Dts_PackScales51` `0x2d8828`
//! - `Dts_GetWorkSize` `0x2d8de8`, `Dts_Init` `0x2d8e78`, `Dts_EncodeFrame` `0x2d9220`
//! - `Vu0_RestoreFlags` `0x2da8d8`, `Vu0_SaveRegs` `0x2da980`, `Vu0_RestoreRegs` `0x2daa20`
//! - `SND_SaveScratchpad` `0x2daae0`, `SND_RestoreScratchpad` `0x2dab88`

use crate::libsnd_dsp::SndMem;
use crate::libsnd_xfer::{snd_dma_from_scratchpad, snd_dma_to_scratchpad};

pub const G_DTS_CTX: u32 = 0x0040_3b00;
pub const G_DTS_WORK: u32 = 0x0040_3b04;
pub const G_SND_SPR_ADDR: u32 = 0x0035_100c;
pub const G_SND_IOP: u32 = 0x0035_31c0;
pub const G_DTS_ENCODER_VTABLE: u32 = 0x0035_3d40;

pub const TBL_DTS_SCALE_BASE: u32 = 0x0035_1b00;
pub const TBL_DTS_QUANT_STEP: u32 = 0x0035_1b60;
pub const TBL_DTS_TWIDDLE_1: u32 = 0x0035_1d80;
pub const TBL_DTS_TWIDDLE_2: u32 = 0x0035_1d90;
pub const TBL_DTS_TWIDDLE_3: u32 = 0x0035_1db0;
pub const TBL_DTS_TWIDDLE_4: u32 = 0x0035_1de0;
pub const TBL_DTS_OUTPUT_SCALE: u32 = 0x0035_1e40;
pub const TBL_DTS_WIN224: u32 = 0x0035_1f00;
pub const TBL_DTS_WIN352: u32 = 0x0035_2300;
pub const TBL_DTS_WIN480: u32 = 0x0035_2900;
pub const TBL_DTS_LFE_COEFFS: u32 = 0x0035_3100;
pub const TBL_DTS_SMALL_SCALE: u32 = 0x0035_3138;

pub const FN_DTS_GET_WORK_SIZE: u32 = 0x002d_8de8;
pub const FN_DTS_INIT: u32 = 0x002d_8e78;
pub const FN_DTS_ENCODE_FRAME: u32 = 0x002d_9220;

pub const FN_DTS_COPY_BLOCKS: u32 = 0x002d_9510;
pub const FN_DTS_PCM16_TO_FLOAT: u32 = 0x002d_9570;
pub const FN_DTS_WINDOW224: u32 = 0x002d_95f0;
pub const FN_DTS_WINDOW352: u32 = 0x002d_96d0;
pub const FN_DTS_WINDOW480: u32 = 0x002d_97e0;
pub const FN_DTS_FB_PASS1: u32 = 0x002d_9930;
pub const FN_DTS_FB_PASS2: u32 = 0x002d_9a00;
pub const FN_DTS_FB_PASS3: u32 = 0x002d_9a90;
pub const FN_DTS_FB_PASS4: u32 = 0x002d_9bf0;
pub const FN_DTS_FB_PASS5: u32 = 0x002d_9cc0;
pub const FN_DTS_FB_TWIDDLE1: u32 = 0x002d_9d80;
pub const FN_DTS_FB_TWIDDLE2: u32 = 0x002d_9e90;
pub const FN_DTS_FB_TWIDDLE3: u32 = 0x002d_9fb0;
pub const FN_DTS_FB_TWIDDLE4: u32 = 0x002d_a0d0;
pub const FN_DTS_FB_OUTPUT: u32 = 0x002d_a2d0;
pub const FN_DTS_FIND_PEAKS: u32 = 0x002d_a510;
pub const FN_DTS_QUANTIZE10: u32 = 0x002d_a694;
pub const FN_DTS_QUANTIZE8: u32 = 0x002d_a710;
pub const FN_DTS_QUANTIZE5: u32 = 0x002d_a770;
pub const FN_DTS_DECIMATE_LFE: u32 = 0x002d_a7e0;

/// Callbacks for the VU0-macro DSP kernels called by the DTS encoder control layer (`G10z9`).
pub trait DtsCallbacks<M: SndMem> {
    fn call(&mut self, mem: &mut M, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32);
    fn call_f12(&mut self, mem: &mut M, addr: u32, a0: u32, a1: u32, f12: f32);
    /// Scratch buffer in EE memory for stack-allocated temporary buffers (e.g. 32 bytes for LFE floats).
    fn scratch(&mut self, bytes: u32) -> u32;
}

/// VU0 register bank snapshot for `Vu0_RestoreFlags`, `Vu0_SaveRegs`, and `Vu0_RestoreRegs`.
#[derive(Clone, Debug)]
pub struct Vu0State {
    pub vf: [[f32; 4]; 32],
    pub acc: [f32; 4],
    pub mac: u32,
    pub status: u32,
}

impl Default for Vu0State {
    fn default() -> Self {
        let mut vf = [[0.0f32; 4]; 32];
        vf[0] = [0.0, 0.0, 0.0, 1.0];
        Self { vf, acc: [0.0; 4], mac: 0, status: 0 }
    }
}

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

/// EE COP1 `cvt.s.w` under `Rules::default()` (`Round::Chop`: toward zero).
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

/// EE COP1 `cvt.w.s` (toward zero, saturating to `i32`).
#[inline]
fn ps2_cvt_w_s(x: f32) -> i32 {
    let a = ps2_load(x) as f64;
    if a >= i32::MAX as f64 {
        i32::MAX
    } else if a <= i32::MIN as f64 {
        i32::MIN
    } else {
        a.trunc() as i32
    }
}

#[inline]
fn ps2_mul(a: f32, b: f32) -> f32 {
    ps2_round_nearest(ps2_load(a) as f64 * ps2_load(b) as f64)
}

#[inline]
fn ps2_add(a: f32, b: f32) -> f32 {
    ps2_round_nearest(ps2_load(a) as f64 + ps2_load(b) as f64)
}

#[inline]
fn ps2_div(a: f32, b: f32) -> f32 {
    let (a, b) = (ps2_load(a), ps2_load(b));
    if b == 0.0 {
        let neg = a.is_sign_negative() != b.is_sign_negative();
        return if neg { -f32::MAX } else { f32::MAX };
    }
    ps2_round_nearest(a as f64 / b as f64)
}

fn vu0_update_mac(vu: &mut Vu0State, res: [f32; 4], exact: [f64; 4]) {
    let mut mac = 0u32;
    for i in 0..4 {
        let sh = 3 - i;
        let b = res[i].to_bits();
        if (b >> 31) != 0 {
            mac |= 0x10 << sh;
        }
        let a = exact[i].abs();
        if (b & 0x7fff_ffff) == 0 {
            mac |= 1 << sh;
            if a != 0.0 && a < f32::MIN_POSITIVE as f64 {
                mac |= 0x100 << sh;
            }
        } else if a > f32::MAX as f64 {
            mac |= 0x1000 << sh;
        }
    }
    vu.mac = mac;
    let cur = ((mac & 0x000f != 0) as u32)
        | (((mac & 0x00f0 != 0) as u32) << 1)
        | (((mac & 0x0f00 != 0) as u32) << 2)
        | (((mac & 0xf000 != 0) as u32) << 3);
    vu.status = (vu.status & !0x000f) | cur | (cur << 6);
}

#[inline]
fn dts_scale_index<M: SndMem>(mem: &M, val: f32) -> u8 {
    if val < 4.0f32 {
        let idx = ps2_cvt_w_s(val) as u32;
        mem.r8(TBL_DTS_SMALL_SCALE.wrapping_add(idx))
    } else {
        let bits = val.to_bits() as i32;
        let v = ps2_cvt_w_s(ps2_mul(ps2_cvt_s_w(bits), f32::from_bits(0x352f_2507)));
        let a1 = v.wrapping_sub(0x2b8);
        let tbl = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add((a1 as u32).wrapping_mul(4))) as i32);
        if val < tbl {
            a1 as u8
        } else {
            v.wrapping_sub(0x2b7) as u8
        }
    }
}

/// `Dts_InstallEncoder` 0x2d6ad0
pub fn dts_install_encoder<M: SndMem>(mem: &mut M) {
    mem.w32(G_DTS_ENCODER_VTABLE, FN_DTS_GET_WORK_SIZE);
    mem.w32(G_DTS_ENCODER_VTABLE + 4, FN_DTS_INIT);
    mem.w32(G_DTS_ENCODER_VTABLE + 8, FN_DTS_ENCODE_FRAME);
}

/// `Dma_ToScratchpad` 0x2d6b08
pub fn dma_to_scratchpad<M: SndMem>(mem: &mut M, madr: u32, sadr: u32, qwc: u32, flags: u32) {
    while (mem.r32(0x1000_d400) & 0x100) != 0 {}
    mem.w32(0x1000_d410, madr);
    mem.w32(0x1000_d480, sadr);
    mem.w32(0x1000_d420, qwc);
    mem.w32(0x1000_d400, 0x100);
    if (flags & 0x1_0000) != 0 {
        while (mem.r32(0x1000_d400) & 0x100) != 0 {}
    }
}

/// `Dma_FromScratchpad` 0x2d6b88
pub fn dma_from_scratchpad<M: SndMem>(mem: &mut M, sadr: u32, madr: u32, qwc: u32, flags: u32) {
    while (mem.r32(0x1000_d000) & 0x100) != 0 {}
    mem.w32(0x1000_d010, madr);
    mem.w32(0x1000_d080, sadr);
    mem.w32(0x1000_d020, qwc);
    mem.w32(0x1000_d000, 0x100);
    if (flags & 0x1_0000) != 0 {
        while (mem.r32(0x1000_d000) & 0x100) != 0 {}
    }
}

/// `SndBits_Write` 0x2d6c08
pub fn snd_bits_write<M: SndMem>(mem: &mut M, val: u32, nbits: i32) {
    let shift = 32u32.wrapping_sub(nbits as u32) & 31;
    let masked = (val << shift) >> shift;
    let mut rem = nbits;
    while rem > 0 {
        let ctx = mem.r32(G_DTS_CTX);
        let bit_pos = mem.r16(ctx + 6) as u32;
        let byte_idx = (bit_pos >> 3) ^ 1;
        let ctx2 = mem.r32(G_DTS_CTX);
        let avail = 8 - ((mem.r16(ctx2 + 6) & 7) as i32);
        if avail == 8 {
            let out = mem.r32(ctx2 + 8);
            mem.w8(out.wrapping_add(byte_idx), 0);
        }
        let take = if avail < rem { avail } else { rem };
        let new_rem = rem - take;
        let lshift = (avail - take) as u32;
        let out = mem.r32(mem.r32(G_DTS_CTX) + 8);
        let addr = out.wrapping_add(byte_idx);
        let bits = (masked >> ((new_rem as u32) & 31)) << (lshift & 31);
        mem.w8(addr, mem.r8(addr) | (bits as u8));
        rem = new_rem;
        let ctx3 = mem.r32(G_DTS_CTX);
        mem.w16(ctx3 + 6, mem.r16(ctx3 + 6).wrapping_add(take as u16));
    }
}

/// `Dts_WriteFrameHeader` 0x2d6cc0
pub fn dts_write_frame_header<M: SndMem>(mem: &mut M) {
    let ctx = mem.r32(G_DTS_CTX);
    mem.w16(ctx + 6, 0);
    snd_bits_write(mem, 0xf872_4e1f, 32);
    snd_bits_write(mem, 0x000b_3ee8, 32);
    snd_bits_write(mem, 0x7ffe_8001, 32);
    snd_bits_write(mem, 0x0fc3_c7dc, 28);
    let mode = mem.r8(mem.r32(G_DTS_CTX));
    snd_bits_write(mem, if mode == 1 { 8 } else { 9 }, 6);
    snd_bits_write(mem, 0x0006_e000, 19);
    let n_ch = mem.r8(mem.r32(G_DTS_CTX) + 1) as u32;
    snd_bits_write(mem, 0x021c_0000 | n_ch.wrapping_sub(1), 26);

    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 0x16, 5);
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 0x17, 5);
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 0, 3);
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 3, 2);
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 6, 3);
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 6, 3);
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 1, 1);
    }
    for _ in 0..4 {
        for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
            snd_bits_write(mem, 3, 2);
        }
    }
    for _ in 0..5 {
        for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
            snd_bits_write(mem, 7, 3);
        }
    }
    snd_bits_write(mem, 8, 5);
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 0, 24);
    }
    let ch_count = mem.r8(mem.r32(G_DTS_CTX) + 1);
    for _ in 0..ch_count {
        if mem.r8(mem.r32(G_DTS_CTX)) == 1 {
            for _ in 0..14 {
                snd_bits_write(mem, 0xd, 5);
            }
            for _ in 14..24 {
                snd_bits_write(mem, 0xb, 5);
            }
        } else {
            for _ in 0..5 {
                snd_bits_write(mem, 0xd, 5);
            }
            for _ in 5..14 {
                snd_bits_write(mem, 0xb, 5);
            }
            for _ in 14..24 {
                snd_bits_write(mem, 8, 5);
            }
        }
    }
    for _ in 0..mem.r8(mem.r32(G_DTS_CTX) + 1) {
        snd_bits_write(mem, 0, 24);
        snd_bits_write(mem, 0, 24);
    }

    let ctx = mem.r32(G_DTS_CTX);
    let out = mem.r32(ctx + 8);
    if mem.r8(ctx) == 1 {
        mem.w8(out.wrapping_add(0xe8), 0);
        mem.w8(out.wrapping_add(0x7cb), 0xff);
        mem.w8(out.wrapping_add(0x7ca), 0xff);
    } else {
        let b = mem.r8(out.wrapping_add(0x7d5));
        mem.w8(out.wrapping_add(0x7d5), b | 7);
        mem.w8(out.wrapping_add(0x7d4), 0xff);
        mem.w8(out.wrapping_add(0x7d7), 0xf8);
    }
}

/// `Dts_EncodeLfe` 0x2d7198
pub fn dts_encode_lfe<M: SndMem, C: DtsCallbacks<M>>(
    mem: &mut M,
    cb: &mut C,
    pcm_ptr: u32,
    scale_out: u32,
    q_out: u32,
) {
    let ctx = mem.r32(G_DTS_CTX);
    let tmp = cb.scratch(32);
    cb.call(mem, FN_DTS_DECIMATE_LFE, pcm_ptr, tmp, ctx.wrapping_add(0x6c), TBL_DTS_LFE_COEFFS);

    let mut max_v = 0.0f32;
    let mut min_v = 0.0f32;
    for i in 0..8u32 {
        let x = f32::from_bits(mem.r32(tmp.wrapping_add(i * 4)));
        if max_v < x {
            max_v = x;
        } else if x < min_v {
            min_v = x;
        }
    }
    let neg_min = -min_v;
    if max_v < neg_min {
        max_v = neg_min;
    }

    let scale_idx = dts_scale_index(mem, max_v);
    mem.w8(scale_out, scale_idx);

    let tbl = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add((scale_idx as u32) * 4)) as i32);
    let inv = ps2_mul(ps2_div(1.0f32, tbl), f32::from_bits(0x41e4_9249));
    for i in 0..8u32 {
        let x = f32::from_bits(mem.r32(tmp.wrapping_add(i * 4)));
        let q = ps2_cvt_w_s(ps2_mul(x, inv));
        mem.w8(q_out.wrapping_add(i), q as u8);
    }
}

/// `Dts_AnalyzeChannel` 0x2d7350
pub fn dts_analyze_channel<M: SndMem, C: DtsCallbacks<M>>(
    mem: &mut M,
    cb: &mut C,
    mut pcm_ptr: u32,
    mut out_subbands: u32,
    hist_ptr: u32,
) {
    let work = mem.r32(G_DTS_WORK);
    let use_dma = mem.r8(work + 0xa3c) != 0
        && (pcm_ptr & 0x7000_0000) != 0x7000_0000
        && (hist_ptr & 0x7000_0000) != 0x7000_0000;

    if use_dma {
        let w = mem.r32(G_DTS_WORK);
        let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
        dma_to_scratchpad(mem, hist_ptr, mem.r32(w + 0xa20), win_len >> 2, 0);
        let w = mem.r32(G_DTS_WORK);
        let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
        cb.call(
            mem,
            FN_DTS_PCM16_TO_FLOAT,
            pcm_ptr,
            mem.r32(w + 0xa20).wrapping_add(win_len << 2),
            0x200,
            0,
        );
        while (mem.r32(0x1000_d400) & 0x100) != 0 {}
    } else {
        let w = mem.r32(G_DTS_WORK);
        let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
        cb.call(mem, FN_DTS_COPY_BLOCKS, hist_ptr, mem.r32(w + 0xa20), win_len, 0);
    }

    for s2 in 0..4u32 {
        if use_dma {
            let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4);
            let w = mem.r32(G_DTS_WORK);
            let src = mem.r32(w + 0xa20).wrapping_add(s2 << 9);
            let win_fn = match win_len {
                0xe0 => FN_DTS_WINDOW224,
                0x160 => FN_DTS_WINDOW352,
                _ => FN_DTS_WINDOW480,
            };
            cb.call(mem, win_fn, src, mem.r32(w + 0xa24), w.wrapping_add(0x600), 0);
        } else {
            let w = mem.r32(G_DTS_WORK);
            let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
            cb.call(
                mem,
                FN_DTS_PCM16_TO_FLOAT,
                pcm_ptr,
                mem.r32(w + 0xa20).wrapping_add(win_len << 2),
                0x80,
                0,
            );
            let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4);
            let w = mem.r32(G_DTS_WORK);
            let win_fn = match win_len {
                0xe0 => FN_DTS_WINDOW224,
                0x160 => FN_DTS_WINDOW352,
                _ => FN_DTS_WINDOW480,
            };
            cb.call(mem, win_fn, mem.r32(w + 0xa20), mem.r32(w + 0xa24), w.wrapping_add(0x600), 0);
            let w = mem.r32(G_DTS_WORK);
            let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
            let base = mem.r32(w + 0xa20);
            cb.call(mem, FN_DTS_COPY_BLOCKS, base.wrapping_add(0x200), base, win_len, 0);
        }

        pcm_ptr = pcm_ptr.wrapping_add(0x100);

        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_PASS1, w.wrapping_add(0x600), 0, 0, 0);
        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_PASS2, w.wrapping_add(0x600), w.wrapping_add(0x800), 0, 0);
        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_PASS3, w.wrapping_add(0x800), w.wrapping_add(0x600), 0, 0);
        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_PASS4, w.wrapping_add(0x600), w.wrapping_add(0x800), 0, 0);
        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_PASS5, w.wrapping_add(0x800), w.wrapping_add(0x600), 0, 0);
        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_TWIDDLE1, w.wrapping_add(0x600), mem.r32(w + 0xa28), 0, 0);
        let w = mem.r32(G_DTS_WORK);
        cb.call(
            mem,
            FN_DTS_FB_TWIDDLE2,
            w.wrapping_add(0x600),
            mem.r32(w + 0xa2c),
            w.wrapping_add(0x800),
            0,
        );
        let w = mem.r32(G_DTS_WORK);
        cb.call(
            mem,
            FN_DTS_FB_TWIDDLE3,
            w.wrapping_add(0x800),
            mem.r32(w + 0xa30),
            w.wrapping_add(0x600),
            0,
        );
        let w = mem.r32(G_DTS_WORK);
        cb.call(
            mem,
            FN_DTS_FB_TWIDDLE4,
            w.wrapping_add(0x600),
            mem.r32(w + 0xa34),
            w.wrapping_add(0x800),
            0,
        );
        let w = mem.r32(G_DTS_WORK);
        cb.call(mem, FN_DTS_FB_OUTPUT, w.wrapping_add(0x800), mem.r32(w + 0xa38), out_subbands, 0x40);
        out_subbands = out_subbands.wrapping_add(0x10);
    }

    if use_dma {
        let w = mem.r32(G_DTS_WORK);
        let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
        dma_from_scratchpad(mem, mem.r32(w + 0xa20).wrapping_add(0x800), hist_ptr, win_len >> 2, 0x1_0000);
    } else {
        let w = mem.r32(G_DTS_WORK);
        let win_len = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
        cb.call(mem, FN_DTS_COPY_BLOCKS, mem.r32(w + 0xa20), hist_ptr, win_len, 0);
    }
}

/// `Dts_QuantizeChannelQuad` 0x2d76d0
pub fn dts_quantize_channel_quad<M: SndMem, C: DtsCallbacks<M>>(mem: &mut M, cb: &mut C, ch: i32) {
    let w = mem.r32(G_DTS_WORK);
    let ctx = mem.r32(G_DTS_CTX);
    let ch_state = mem.r32(ctx.wrapping_add(0x84).wrapping_add((ch as u32) << 2));
    cb.call(mem, FN_DTS_FIND_PEAKS, w, mem.r32(w + 0xa20), 0, 0);

    let scales_ptr = ch_state.wrapping_add(4);
    for band in 0..24u32 {
        let w = mem.r32(G_DTS_WORK);
        let ctx = mem.r32(G_DTS_CTX);
        let thresh = f32::from_bits(mem.r32(ctx.wrapping_add(0xc).wrapping_add(band << 2)));
        let peak = f32::from_bits(mem.r32(mem.r32(w + 0xa20).wrapping_add(band << 2)));
        let idx = dts_scale_index(mem, ps2_mul(peak, thresh));
        mem.w8(scales_ptr.wrapping_add(band), idx);
    }

    let s0 = mem.r32(G_DTS_WORK).wrapping_add(0xa00);
    let out = mem.r32(mem.r32(G_DTS_CTX) + 8);
    let mut s1 = out.wrapping_add(((ch as u32).wrapping_mul(0xdc)).wrapping_add(0xea));

    for band in 0..14u32 {
        let idx = mem.r8(scales_ptr.wrapping_add(band)) as u32;
        let tbl = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add(idx << 2)) as i32);
        let inv = ps2_div(1.0f32, tbl);
        let src = mem.r32(G_DTS_WORK).wrapping_add(band << 6);
        cb.call_f12(mem, FN_DTS_QUANTIZE10, src, s0, inv);

        let pack8 = |mem: &mut M, qbase: u32, dst: u32| {
            let h0 = mem.r16(qbase);
            let h1 = mem.r16(qbase + 2);
            let h2 = mem.r16(qbase + 4);
            let h3 = mem.r16(qbase + 6);
            let h4 = mem.r16(qbase + 8);
            let h5 = mem.r16(qbase + 10);
            let h6 = mem.r16(qbase + 12);
            let h7 = mem.r16(qbase + 14);
            mem.w8(dst + 1, (h0 >> 2) as u8);
            mem.w8(dst, ((h0 as u8) << 6) | ((h1 >> 4) as u8));
            mem.w8(dst + 3, ((h1 as u8) << 4) | ((h2 >> 6) as u8));
            mem.w8(dst + 2, ((h2 as u8) << 2) | ((h3 >> 8) as u8));
            mem.w8(dst + 5, h3 as u8);
            mem.w8(dst + 4, (h4 >> 2) as u8);
            mem.w8(dst + 7, ((h4 as u8) << 6) | ((h5 >> 4) as u8));
            mem.w8(dst + 6, ((h5 as u8) << 4) | ((h6 >> 6) as u8));
            mem.w8(dst + 9, ((h6 as u8) << 2) | ((h7 >> 8) as u8));
            mem.w8(dst + 8, h7 as u8);
        };
        pack8(mem, s0, s1);
        pack8(mem, s0 + 0x10, s1.wrapping_add(0x370));
        s1 = s1.wrapping_add(10);
    }

    for band in 14..24u32 {
        let idx = mem.r8(scales_ptr.wrapping_add(band)) as u32;
        let tbl = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add(idx << 2)) as i32);
        let inv = ps2_div(1.0f32, tbl);
        let src = mem.r32(G_DTS_WORK).wrapping_add(band << 6);
        cb.call_f12(mem, FN_DTS_QUANTIZE8, src, s0, inv);

        for k in 0..4u32 {
            let b0 = mem.r8(s0 + k * 2);
            let b1 = mem.r8(s0 + k * 2 + 1);
            mem.w8(s1 + k * 2 + 1, b0);
            mem.w8(s1 + k * 2, b1);
        }
        for k in 0..4u32 {
            let b0 = mem.r8(s0 + 8 + k * 2);
            let b1 = mem.r8(s0 + 8 + k * 2 + 1);
            mem.w8(s1 + 0x370 + k * 2 + 1, b0);
            mem.w8(s1 + 0x370 + k * 2, b1);
        }
        s1 = s1.wrapping_add(8);
    }
}

/// `Dts_PackScalesQuad` 0x2d7af0
pub fn dts_pack_scales_quad<M: SndMem>(mem: &mut M) {
    let ctx = mem.r32(G_DTS_CTX);
    let n_ch = mem.r8(ctx + 1) as i32;
    if n_ch == 0 {
        return;
    }
    let mut dst = mem.r32(ctx + 8).wrapping_add(0x8d);
    let mut ch = 0i32;
    while ch < n_ch {
        let ctx = mem.r32(G_DTS_CTX);
        let s0 = mem.r32(ctx.wrapping_add(0x84).wrapping_add((ch as u32) << 2)).wrapping_add(4);
        let pack_even = |mem: &mut M, sc: u32, dst: u32| {
            let b: [u8; 24] = core::array::from_fn(|i| mem.r8(sc + i as u32));
            let offs: [i32; 21] = [
                -1, 2, 1, 4, 3, 6, 5, 8, 7, 10, 9, 12, 11, 14, 13, 16, 15, 18, 17, 20, 19,
            ];
            for grp in 0..3usize {
                let si = grp * 8;
                let di = grp * 7;
                mem.w8(dst.wrapping_add(offs[di] as u32), (b[si] << 1) | (b[si + 1] >> 6));
                mem.w8(dst.wrapping_add(offs[di + 1] as u32), (b[si + 1] << 2) | (b[si + 2] >> 5));
                mem.w8(dst.wrapping_add(offs[di + 2] as u32), (b[si + 2] << 3) | (b[si + 3] >> 4));
                mem.w8(dst.wrapping_add(offs[di + 3] as u32), (b[si + 3] << 4) | (b[si + 4] >> 3));
                mem.w8(dst.wrapping_add(offs[di + 4] as u32), (b[si + 4] << 5) | (b[si + 5] >> 2));
                mem.w8(dst.wrapping_add(offs[di + 5] as u32), (b[si + 5] << 6) | (b[si + 6] >> 1));
                mem.w8(dst.wrapping_add(offs[di + 6] as u32), (b[si + 6] << 7) | b[si + 7]);
            }
        };
        pack_even(mem, s0, dst);

        let ctx = mem.r32(G_DTS_CTX);
        let s1 = mem.r32(ctx.wrapping_add(0x84).wrapping_add(((ch + 1) as u32) << 2)).wrapping_add(4);
        let pack_odd = |mem: &mut M, sc: u32, dst: u32| {
            let b: [u8; 24] = core::array::from_fn(|i| mem.r8(sc + i as u32));
            let offs: [u32; 21] = [
                0x16, 0x15, 0x18, 0x17, 0x1a, 0x19, 0x1c, 0x1b, 0x1e, 0x1d, 0x20, 0x1f, 0x22,
                0x21, 0x24, 0x23, 0x26, 0x25, 0x28, 0x27, 0x2a,
            ];
            for grp in 0..3usize {
                let si = grp * 8;
                let di = grp * 7;
                mem.w8(dst.wrapping_add(offs[di]), (b[si] << 1) | (b[si + 1] >> 6));
                mem.w8(dst.wrapping_add(offs[di + 1]), (b[si + 1] << 2) | (b[si + 2] >> 5));
                mem.w8(dst.wrapping_add(offs[di + 2]), (b[si + 2] << 3) | (b[si + 3] >> 4));
                mem.w8(dst.wrapping_add(offs[di + 3]), (b[si + 3] << 4) | (b[si + 4] >> 3));
                mem.w8(dst.wrapping_add(offs[di + 4]), (b[si + 4] << 5) | (b[si + 5] >> 2));
                mem.w8(dst.wrapping_add(offs[di + 5]), (b[si + 5] << 6) | (b[si + 6] >> 1));
                mem.w8(dst.wrapping_add(offs[di + 6]), (b[si + 6] << 7) | b[si + 7]);
            }
        };
        pack_odd(mem, s1, dst);

        ch += 2;
        dst = dst.wrapping_add(0x2a);
    }
}

/// `Dts_QuantizeChannel51` 0x2d7f38
pub fn dts_quantize_channel_51<M: SndMem, C: DtsCallbacks<M>>(mem: &mut M, cb: &mut C, ch: i32) {
    let w = mem.r32(G_DTS_WORK);
    let ctx = mem.r32(G_DTS_CTX);
    let ch_state = mem.r32(ctx.wrapping_add(0x84).wrapping_add((ch as u32) << 2));
    cb.call(mem, FN_DTS_FIND_PEAKS, w, mem.r32(w + 0xa20), 0, 0);

    let scales_ptr = ch_state.wrapping_add(4);
    for band in 0..24u32 {
        let w = mem.r32(G_DTS_WORK);
        let ctx = mem.r32(G_DTS_CTX);
        let thresh = f32::from_bits(mem.r32(ctx.wrapping_add(0xc).wrapping_add(band << 2)));
        let peak = f32::from_bits(mem.r32(mem.r32(w + 0xa20).wrapping_add(band << 2)));
        let idx = dts_scale_index(mem, ps2_mul(peak, thresh));
        mem.w8(scales_ptr.wrapping_add(band), idx);
    }

    let s0 = mem.r32(G_DTS_WORK).wrapping_add(0xa00);
    let out = mem.r32(mem.r32(G_DTS_CTX) + 8);
    let mut s1 = out.wrapping_add(((ch as u32).wrapping_mul(0xac)).wrapping_add(0x11c));

    // Bands 0..5: 10-bit
    for band in 0..5u32 {
        let idx = mem.r8(scales_ptr.wrapping_add(band)) as u32;
        let tbl = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add(idx << 2)) as i32);
        let inv = ps2_div(1.0f32, tbl);
        let src = mem.r32(G_DTS_WORK).wrapping_add(band << 6);
        cb.call_f12(mem, FN_DTS_QUANTIZE10, src, s0, inv);

        let pack10_51 = |mem: &mut M, qbase: u32, dst: u32| {
            let h0 = mem.r16(qbase);
            let h1 = mem.r16(qbase + 2);
            let h2 = mem.r16(qbase + 4);
            let h3 = mem.r16(qbase + 6);
            let h4 = mem.r16(qbase + 8);
            let h5 = mem.r16(qbase + 10);
            let h6 = mem.r16(qbase + 12);
            let h7 = mem.r16(qbase + 14);
            let head = mem.r8(dst + 1) & 0xf8;
            let tail = mem.r8(dst + 0xb) & 7;
            mem.w8(dst + 1, head | ((h0 >> 7) as u8));
            mem.w8(dst, ((h0 as u8) << 1) | ((h1 >> 9) as u8));
            mem.w8(dst + 3, (h1 >> 1) as u8);
            mem.w8(dst + 2, ((h1 as u8) << 7) | ((h2 >> 3) as u8));
            mem.w8(dst + 5, ((h2 as u8) << 5) | ((h3 >> 5) as u8));
            mem.w8(dst + 4, ((h3 as u8) << 3) | ((h4 >> 7) as u8));
            mem.w8(dst + 7, ((h4 as u8) << 1) | ((h5 >> 9) as u8));
            mem.w8(dst + 6, (h5 >> 1) as u8);
            mem.w8(dst + 9, ((h5 as u8) << 7) | ((h6 >> 3) as u8));
            mem.w8(dst + 8, ((h6 as u8) << 5) | ((h7 >> 5) as u8));
            mem.w8(dst + 0xb, tail | ((h7 as u8) << 3));
        };
        pack10_51(mem, s0, s1);
        pack10_51(mem, s0 + 0x10, s1.wrapping_add(0x35c));
        s1 = s1.wrapping_add(10);
    }

    // Bands 5..14: 8-bit
    for band in 5..14u32 {
        let idx = mem.r8(scales_ptr.wrapping_add(band)) as u32;
        let tbl = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add(idx << 2)) as i32);
        let inv = ps2_div(1.0f32, tbl);
        let src = mem.r32(G_DTS_WORK).wrapping_add(band << 6);
        cb.call_f12(mem, FN_DTS_QUANTIZE8, src, s0, inv);

        let pack8_51 = |mem: &mut M, qbase: u32, dst: u32| {
            let b: [u8; 8] = core::array::from_fn(|i| mem.r8(qbase + i as u32));
            let head = mem.r8(dst + 1) & 0xf8;
            let tail = mem.r8(dst + 9) & 7;
            mem.w8(dst + 1, head | (b[0] >> 5));
            mem.w8(dst, (b[0] << 3) | (b[1] >> 5));
            mem.w8(dst + 3, (b[1] << 3) | (b[2] >> 5));
            mem.w8(dst + 2, (b[2] << 3) | (b[3] >> 5));
            mem.w8(dst + 5, (b[3] << 3) | (b[4] >> 5));
            mem.w8(dst + 4, (b[4] << 3) | (b[5] >> 5));
            mem.w8(dst + 7, (b[5] << 3) | (b[6] >> 5));
            mem.w8(dst + 6, (b[6] << 3) | (b[7] >> 5));
            mem.w8(dst + 9, tail | (b[7] << 3));
        };
        pack8_51(mem, s0, s1);
        pack8_51(mem, s0 + 8, s1.wrapping_add(0x35c));
        s1 = s1.wrapping_add(8);
    }

    // Bands 14..24 in pairs: 5-bit
    let mut band = 14u32;
    while band < 24 {
        // Even band
        let idx0 = mem.r8(scales_ptr.wrapping_add(band)) as u32;
        let tbl0 = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add(idx0 << 2)) as i32);
        let inv0 = ps2_div(1.0f32, tbl0);
        let src0 = mem.r32(G_DTS_WORK).wrapping_add(band << 6);
        cb.call_f12(mem, FN_DTS_QUANTIZE5, src0, s0, inv0);

        let pack5_even = |mem: &mut M, qbase: u32, dst: u32| {
            let b: [u8; 8] = core::array::from_fn(|i| mem.r8(qbase + i as u32));
            let head = mem.r8(dst + 1) & 0xf8;
            let tail = mem.r8(dst + 4) & 7;
            mem.w8(dst + 1, head | (b[0] >> 2));
            mem.w8(dst, (b[0] << 6) | (b[1] << 1) | (b[2] >> 4));
            mem.w8(dst + 3, (b[2] << 4) | (b[3] >> 1));
            mem.w8(dst + 2, (b[3] << 7) | (b[4] << 2) | (b[5] >> 3));
            mem.w8(dst + 5, (b[5] << 5) | b[6]);
            mem.w8(dst + 4, tail | (b[7] << 3));
        };
        pack5_even(mem, s0, s1);
        pack5_even(mem, s0 + 8, s1.wrapping_add(0x35c));

        // Odd band
        let idx1 = mem.r8(scales_ptr.wrapping_add(band + 1)) as u32;
        let tbl1 = ps2_cvt_s_w(mem.r32(TBL_DTS_QUANT_STEP.wrapping_add(idx1 << 2)) as i32);
        let inv1 = ps2_div(1.0f32, tbl1);
        let src1 = mem.r32(G_DTS_WORK).wrapping_add((band + 1) << 6);
        cb.call_f12(mem, FN_DTS_QUANTIZE5, src1, s0, inv1);

        let pack5_odd = |mem: &mut M, qbase: u32, dst: u32| {
            let b: [u8; 8] = core::array::from_fn(|i| mem.r8(qbase + i as u32));
            let head = mem.r8(dst + 4) & 0xf8;
            let tail = mem.r8(dst + 0xb) & 7;
            mem.w8(dst + 4, head | (b[0] >> 2));
            mem.w8(dst + 7, (b[0] << 6) | (b[1] << 1) | (b[2] >> 4));
            mem.w8(dst + 6, (b[2] << 4) | (b[3] >> 1));
            mem.w8(dst + 9, (b[3] << 7) | (b[4] << 2) | (b[5] >> 3));
            mem.w8(dst + 8, (b[5] << 5) | b[6]);
            mem.w8(dst + 0xb, tail | (b[7] << 3));
        };
        pack5_odd(mem, s0, s1);
        pack5_odd(mem, s0 + 8, s1.wrapping_add(0x35c));

        band += 2;
        s1 = s1.wrapping_add(10);
    }
}

/// `Dts_PackScales51` 0x2d8828
pub fn dts_pack_scales_51<M: SndMem, C: DtsCallbacks<M>>(mem: &mut M, cb: &mut C, ch_ptrs: u32) {
    let ctx = mem.r32(G_DTS_CTX);
    let n_ch = mem.r8(ctx + 1) as i32;
    let mut dst = mem.r32(ctx + 8).wrapping_add(0xaa);

    for ch in 0..n_ch {
        let ctx = mem.r32(G_DTS_CTX);
        let sc = mem.r32(ctx.wrapping_add(0x84).wrapping_add((ch as u32) << 2)).wrapping_add(4);
        let b: [u8; 24] = core::array::from_fn(|i| mem.r8(sc + i as u32));
        let offs: [i32; 22] = if (ch & 1) != 0 {
            [-1, 2, 1, 4, 3, 6, 5, 8, 7, 10, 9, 12, 11, 14, 13, 16, 15, 18, 17, 20, 19, 21]
        } else {
            [1, 0, 3, 2, 5, 4, 7, 6, 9, 8, 11, 10, 13, 12, 15, 14, 17, 16, 19, 18, 21, 20]
        };

        let head = mem.r8(dst.wrapping_add(offs[0] as u32)) & 0xf8;
        let tail = mem.r8(dst.wrapping_add(offs[21] as u32)) & 7;
        mem.w8(dst.wrapping_add(offs[0] as u32), head | (b[0] >> 4));
        mem.w8(dst.wrapping_add(offs[1] as u32), (b[0] << 4) | (b[1] >> 3));
        mem.w8(dst.wrapping_add(offs[2] as u32), (b[1] << 5) | (b[2] >> 2));
        mem.w8(dst.wrapping_add(offs[3] as u32), (b[2] << 6) | (b[3] >> 1));
        mem.w8(dst.wrapping_add(offs[4] as u32), (b[3] << 7) | b[4]);

        mem.w8(dst.wrapping_add(offs[5] as u32), (b[5] << 1) | (b[6] >> 6));
        mem.w8(dst.wrapping_add(offs[6] as u32), (b[6] << 2) | (b[7] >> 5));
        mem.w8(dst.wrapping_add(offs[7] as u32), (b[7] << 3) | (b[8] >> 4));
        mem.w8(dst.wrapping_add(offs[8] as u32), (b[8] << 4) | (b[9] >> 3));
        mem.w8(dst.wrapping_add(offs[9] as u32), (b[9] << 5) | (b[10] >> 2));
        mem.w8(dst.wrapping_add(offs[10] as u32), (b[10] << 6) | (b[11] >> 1));
        mem.w8(dst.wrapping_add(offs[11] as u32), (b[11] << 7) | b[12]);

        mem.w8(dst.wrapping_add(offs[12] as u32), (b[13] << 1) | (b[14] >> 6));
        mem.w8(dst.wrapping_add(offs[13] as u32), (b[14] << 2) | (b[15] >> 5));
        mem.w8(dst.wrapping_add(offs[14] as u32), (b[15] << 3) | (b[16] >> 4));
        mem.w8(dst.wrapping_add(offs[15] as u32), (b[16] << 4) | (b[17] >> 3));
        mem.w8(dst.wrapping_add(offs[16] as u32), (b[17] << 5) | (b[18] >> 2));
        mem.w8(dst.wrapping_add(offs[17] as u32), (b[18] << 6) | (b[19] >> 1));
        mem.w8(dst.wrapping_add(offs[18] as u32), (b[19] << 7) | b[20]);

        mem.w8(dst.wrapping_add(offs[19] as u32), (b[21] << 1) | (b[22] >> 6));
        mem.w8(dst.wrapping_add(offs[20] as u32), (b[22] << 2) | (b[23] >> 5));
        mem.w8(dst.wrapping_add(offs[21] as u32), tail | (b[23] << 3));

        dst = dst.wrapping_add(0x15);
    }

    // LFE channel (ch_ptrs[5])
    let lfe_buf = cb.scratch(20);
    let lfe_scale = lfe_buf.wrapping_add(0x10);
    let lfe_pcm = mem.r32(ch_ptrs.wrapping_add(0x14));
    dts_encode_lfe(mem, cb, lfe_pcm, lfe_scale, lfe_buf);

    let out = mem.r32(mem.r32(G_DTS_CTX) + 8);
    let s0 = out.wrapping_add(0x113);
    // Exact original sign-extending `sll 24; sra 29; or` sequence on signed 8-bit LFE samples:
    let q: [u8; 8] = core::array::from_fn(|i| mem.r8(lfe_buf + i as u32));
    let sc = mem.r8(lfe_scale);
    let shr_s5 = |v: u8| ((v as i8) >> 5) as u8;

    let head = mem.r8(out.wrapping_add(0x112)) & 0xf8;
    mem.w8(out.wrapping_add(0x112), head | shr_s5(q[0]));
    let tail = mem.r8(s0.wrapping_add(0xa)) & 7;
    mem.w8(s0.wrapping_add(2), (q[0] << 5) | shr_s5(q[1]));
    mem.w8(s0.wrapping_add(1), (q[1] << 5) | shr_s5(q[2]));
    mem.w8(s0.wrapping_add(4), (q[2] << 5) | shr_s5(q[3]));
    mem.w8(s0.wrapping_add(3), (q[3] << 5) | shr_s5(q[4]));
    mem.w8(s0.wrapping_add(6), (q[4] << 5) | shr_s5(q[5]));
    mem.w8(s0.wrapping_add(5), (q[5] << 5) | shr_s5(q[6]));
    mem.w8(s0.wrapping_add(8), (q[6] << 5) | shr_s5(q[7]));
    mem.w8(s0.wrapping_add(7), (q[7] << 5) | (sc >> 5));
    mem.w8(s0.wrapping_add(0xa), tail | (sc << 5));
}

/// `Dts_GetWorkSize` 0x2d8de8
pub fn dts_get_work_size<M: SndMem>(
    mem: &mut M,
    mode: i32,
    opt: i32,
    out_ctx_size: u32,
    out_work_size: u32,
) -> i32 {
    if opt < 0 {
        return -2;
    }
    let win: u32 = if opt < 0x22 {
        0xe0
    } else if opt < 0x43 {
        0x160
    } else if opt < 0x65 {
        0x1e0
    } else {
        return -2;
    };
    let n_ch: u32 = if mode == 1 {
        4
    } else if mode == 2 {
        5
    } else {
        return -1;
    };
    let ctx_size = ((win << 2).wrapping_add(0x3c)).wrapping_mul(n_ch).wrapping_add(0xa8);
    let work_size = ((win.wrapping_add(0x200).wrapping_add(win)) << 2).wrapping_add(0xc00);
    mem.w32(out_ctx_size, ctx_size);
    mem.w32(out_work_size, work_size);
    0
}

/// `Dts_Init` 0x2d8e78
pub fn dts_init<M: SndMem>(mem: &mut M, mode: i32, opt: i32, ctx_mem: u32) -> i32 {
    let base_mask = ctx_mem.wrapping_sub(1) | 0xf;
    let ctx = base_mask.wrapping_add(1);
    mem.w32(G_DTS_CTX, ctx);
    let mut cur = base_mask.wrapping_add(0x99);
    if opt < 0 {
        return -2;
    }
    let win: u16 = if opt < 0x22 {
        0xe0
    } else if opt < 0x43 {
        0x160
    } else if opt < 0x65 {
        0x1e0
    } else {
        return -2;
    };
    mem.w16(ctx + 4, win);

    let n_ch: u8 = if mode == 1 {
        4
    } else if mode == 2 {
        5
    } else {
        return -1;
    };
    mem.w8(ctx + 1, n_ch);
    mem.w8(ctx, mode as u8);
    mem.w32(ctx + 8, 0);

    for ch in 0..(n_ch as u32) {
        let v1 = cur.wrapping_sub(1) | 0xf;
        let ch_state = v1.wrapping_add(1);
        mem.w32(ctx.wrapping_add(0x84).wrapping_add(ch << 2), ch_state);
        let hist = (v1.wrapping_add(0x1c) | 0xf).wrapping_add(1);
        mem.w32(ch_state, hist);
        let wlen = mem.r16(ctx + 4) as u32;
        cur = hist.wrapping_add(wlen << 2);
        for i in 0..wlen {
            let h = mem.r32(mem.r32(ctx.wrapping_add(0x84).wrapping_add(ch << 2)));
            mem.w32(h.wrapping_add(i << 2), 0);
        }
    }

    for i in (0..6u32).rev() {
        mem.w32(ctx.wrapping_add(0x6c).wrapping_add(i << 2), 0);
    }

    let init_range = |mem: &mut M, start: u32, end: u32, thresh_bits: u32, div_bits: u32| {
        let thresh = f32::from_bits(thresh_bits);
        let divisor = f32::from_bits(div_bits);
        let ctx = mem.r32(G_DTS_CTX);
        for band in start..end {
            mem.w32(ctx.wrapping_add(0xc).wrapping_add(band << 2), thresh.to_bits());
            let s = f32::from_bits(mem.r32(TBL_DTS_SCALE_BASE.wrapping_add(band << 2)));
            mem.w32(TBL_DTS_OUTPUT_SCALE.wrapping_add(band << 2), ps2_div(s, divisor).to_bits());
        }
    };

    if mode == 1 {
        init_range(mem, 0, 14, 0x3b00_4020, 0x3c34_3900);
        init_range(mem, 14, 24, 0x3c01_0204, 0x3d0f_5c40);
    } else {
        init_range(mem, 0, 5, 0x3b00_4020, 0x3c34_3900);
        init_range(mem, 5, 14, 0x3c01_0204, 0x3d0f_5c40);
        init_range(mem, 14, 24, 0x3d88_8889, 0x3e42_8f60);
    }
    0
}

/// `Dts_EncodeFrame` 0x2d9220
pub fn dts_encode_frame<M: SndMem, C: DtsCallbacks<M>>(
    mem: &mut M,
    cb: &mut C,
    ch_ptrs: u32,
    out_buf: u32,
    work_mem: u32,
) -> i32 {
    if (out_buf & 1) != 0 {
        return -3;
    }
    let s0 = work_mem.wrapping_sub(1) | 0xf;
    let work = s0.wrapping_add(1);
    mem.w32(G_DTS_WORK, work);
    let use_spr = ((work & 0x7000_0000) == 0x7000_0000) as u8;
    mem.w8(work.wrapping_add(0xa3c), use_spr);

    if use_spr != 0 {
        let mut ptr = s0.wrapping_add(0xa41);
        mem.w32(work.wrapping_add(0xa24), ptr);
        let win = mem.r16(mem.r32(G_DTS_CTX) + 4);
        if win == 0xe0 {
            dma_to_scratchpad(mem, TBL_DTS_WIN224, ptr, 0x40, 0);
            ptr = s0.wrapping_add(0xe41);
        } else if win == 0x160 {
            dma_to_scratchpad(mem, TBL_DTS_WIN352, ptr, 0x60, 0);
            ptr = s0.wrapping_add(0x1041);
        } else {
            dma_to_scratchpad(mem, TBL_DTS_WIN480, ptr, 0x80, 0);
            ptr = s0.wrapping_add(0x1241);
        }
        let w = mem.r32(G_DTS_WORK);
        mem.w32(w.wrapping_add(0xa20), ptr);
        let win = mem.r16(mem.r32(G_DTS_CTX) + 4) as u32;
        let tw = ptr.wrapping_add(win.wrapping_add(0x200) << 2);
        mem.w32(w.wrapping_add(0xa38), tw.wrapping_add(0xc0));
        mem.w32(w.wrapping_add(0xa2c), tw.wrapping_add(0x10));
        mem.w32(w.wrapping_add(0xa30), tw.wrapping_add(0x30));
        mem.w32(w.wrapping_add(0xa34), tw.wrapping_add(0x60));
        mem.w32(w.wrapping_add(0xa28), tw);
        dma_to_scratchpad(mem, TBL_DTS_TWIDDLE_1, tw, 0x12, 0x1_0000);
    } else {
        mem.w32(work.wrapping_add(0xa20), s0.wrapping_add(0xa41));
        let win = mem.r16(mem.r32(G_DTS_CTX) + 4);
        if win == 0xe0 {
            mem.w32(work.wrapping_add(0xa24), TBL_DTS_WIN224);
        } else if win == 0x160 {
            mem.w32(work.wrapping_add(0xa24), TBL_DTS_WIN352);
        } else if win == 0x1e0 {
            mem.w32(work.wrapping_add(0xa24), TBL_DTS_WIN480);
        }
        let w = mem.r32(G_DTS_WORK);
        mem.w32(w.wrapping_add(0xa28), TBL_DTS_TWIDDLE_1);
        mem.w32(w.wrapping_add(0xa38), TBL_DTS_OUTPUT_SCALE);
        mem.w32(w.wrapping_add(0xa2c), TBL_DTS_TWIDDLE_2);
        mem.w32(w.wrapping_add(0xa30), TBL_DTS_TWIDDLE_3);
        mem.w32(w.wrapping_add(0xa34), TBL_DTS_TWIDDLE_4);
    }

    let ctx = mem.r32(G_DTS_CTX);
    if mem.r32(ctx + 8) != out_buf {
        mem.w32(ctx + 8, out_buf);
        mem.w16(ctx + 6, 0);
        dts_write_frame_header(mem);
    }

    let n_ch = mem.r8(mem.r32(G_DTS_CTX) + 1) as i32;
    for ch in 0..n_ch {
        let pcm = mem.r32(ch_ptrs.wrapping_add((ch as u32) << 2));
        if (pcm & 0xf) != 0 {
            return -3;
        }
        let ctx = mem.r32(G_DTS_CTX);
        let ch_state = mem.r32(ctx.wrapping_add(0x84).wrapping_add((ch as u32) << 2));
        let w = mem.r32(G_DTS_WORK);
        dts_analyze_channel(mem, cb, pcm, w, mem.r32(ch_state));
        if mem.r8(mem.r32(G_DTS_CTX)) == 1 {
            dts_quantize_channel_quad(mem, cb, ch);
        } else {
            dts_quantize_channel_51(mem, cb, ch);
        }
    }

    if mem.r8(mem.r32(G_DTS_CTX)) == 1 {
        dts_pack_scales_quad(mem);
    } else {
        dts_pack_scales_51(mem, cb, ch_ptrs);
    }
    0
}

/// `Vu0_RestoreFlags` 0x2da8d8
pub fn vu0_restore_flags(vu: &mut Vu0State, mut flags: u32) {
    let mut a = [0.0f32; 4];
    let mut b = [0.0f32; 4];
    for i in 0..4 {
        let mut f = if (flags & 0x8800) != 0 {
            if (flags & 8) != 0 {
                f32::from_bits(0x0da2_4260)
            } else {
                f32::from_bits(0x7149_f2ca)
            }
        } else if (flags & 8) != 0 {
            0.0f32
        } else {
            1.0f32
        };
        a[i] = f;
        if (flags & 0x80) != 0 {
            f = -f;
        }
        b[i] = f;
        flags <<= 1;
    }
    vu.vf[1] = a;
    vu.vf[2] = b;
    let res = core::array::from_fn(|i| ps2_mul(a[i], b[i]));
    let exact = core::array::from_fn(|i| ps2_load(a[i]) as f64 * ps2_load(b[i]) as f64);
    vu.vf[1] = res;
    vu0_update_mac(vu, res, exact);
}

/// `Vu0_SaveRegs` 0x2da980
pub fn vu0_save_regs<M: SndMem>(mem: &mut M, vu: &mut Vu0State, buf: u32) {
    let mac = vu.mac & 0xffff;
    for r in 1..32usize {
        let base = buf.wrapping_add(((r - 1) as u32) << 4);
        for lane in 0..4usize {
            mem.w32(base.wrapping_add((lane as u32) << 2), vu.vf[r][lane].to_bits());
        }
    }
    mem.w32(buf.wrapping_add(0x200), mac);
    // Original `0x2da99c: ctc2 $t1, vi16` writes `mac` to status and stores the same `mac` at +0x204.
    vu.status = mac & 0xfff;
    mem.w32(buf.wrapping_add(0x204), mac);

    // `0x2da9b4: vmaddx.xyzw vf1, vf0, vf0` -> `vf1 = ACC + vf0 * vf0.x`
    let vf0 = vu.vf[0];
    let bc = vf0[0];
    let res = core::array::from_fn(|i| ps2_add(vu.acc[i], ps2_mul(vf0[i], bc)));
    let exact = core::array::from_fn(|i| ps2_load(vu.acc[i]) as f64 + ps2_load(vf0[i]) as f64 * ps2_load(bc) as f64);
    vu.vf[1] = res;
    vu0_update_mac(vu, res, exact);

    let acc_base = buf.wrapping_add(0x1f0);
    for lane in 0..4usize {
        mem.w32(acc_base.wrapping_add((lane as u32) << 2), vu.vf[1][lane].to_bits());
    }
}

/// `Vu0_RestoreRegs` 0x2daa20
pub fn vu0_restore_regs<M: SndMem>(mem: &M, vu: &mut Vu0State, buf: u32) {
    let acc_base = buf.wrapping_add(0x1f0);
    for lane in 0..4usize {
        vu.vf[1][lane] = f32::from_bits(mem.r32(acc_base.wrapping_add((lane as u32) << 2)));
    }
    // `0x2daa38: vaddax.xyzw ACC, vf1, vf0`
    let bc = vu.vf[0][0];
    let acc_res = core::array::from_fn(|i| ps2_add(vu.vf[1][i], bc));
    let acc_exact = core::array::from_fn(|i| ps2_load(vu.vf[1][i]) as f64 + ps2_load(bc) as f64);
    vu.acc = acc_res;
    vu0_update_mac(vu, acc_res, acc_exact);

    for r in 1..=6usize {
        let base = buf.wrapping_add(((r - 1) as u32) << 4);
        for lane in 0..4usize {
            vu.vf[r][lane] = f32::from_bits(mem.r32(base.wrapping_add((lane as u32) << 2)));
        }
    }
    // Clobbers vf1/vf2, matching the original call order at `0x2daa54`.
    vu0_restore_flags(vu, mem.r32(buf.wrapping_add(0x200)));

    for r in 7..32usize {
        let base = buf.wrapping_add(((r - 1) as u32) << 4);
        for lane in 0..4usize {
            vu.vf[r][lane] = f32::from_bits(mem.r32(base.wrapping_add((lane as u32) << 2)));
        }
    }
    vu.status = mem.r32(buf.wrapping_add(0x204)) & 0xfff;
}

/// `SND_SaveScratchpad` 0x2daae0
pub fn snd_save_scratchpad<M: SndMem>(mem: &mut M) {
    mem.w32(G_SND_IOP + 0xb3c, mem.r32(0x1000_d010));
    mem.w32(G_SND_IOP + 0xb40, mem.r32(0x1000_d080));
    mem.w32(G_SND_IOP + 0xb44, mem.r32(0x1000_d020));
    mem.w32(G_SND_IOP + 0xb48, mem.r32(0x1000_d410));
    mem.w32(G_SND_IOP + 0xb4c, mem.r32(0x1000_d430));
    mem.w32(G_SND_IOP + 0xb50, mem.r32(0x1000_d480));
    mem.w32(G_SND_IOP + 0xb54, mem.r32(0x1000_d420));
    let sadr = mem.r32(G_SND_SPR_ADDR);
    let madr = mem.r32(G_SND_IOP + 0xb58);
    let qwc = (mem.r16(G_SND_IOP + 0xace) as u32) >> 4;
    snd_dma_from_scratchpad(mem, sadr, madr, qwc, 0x1_0000);
}

/// `SND_RestoreScratchpad` 0x2dab88
pub fn snd_restore_scratchpad<M: SndMem>(mem: &mut M) {
    let madr = mem.r32(G_SND_IOP + 0xb58);
    let sadr = mem.r32(G_SND_SPR_ADDR);
    let qwc = (mem.r16(G_SND_IOP + 0xace) as u32) >> 4;
    snd_dma_to_scratchpad(mem, madr, sadr, qwc, 0x1_0000);
    mem.w32(0x1000_d010, mem.r32(G_SND_IOP + 0xb3c));
    mem.w32(0x1000_d080, mem.r32(G_SND_IOP + 0xb40));
    mem.w32(0x1000_d020, mem.r32(G_SND_IOP + 0xb44));
    mem.w32(0x1000_d410, mem.r32(G_SND_IOP + 0xb48));
    mem.w32(0x1000_d430, mem.r32(G_SND_IOP + 0xb4c));
    mem.w32(0x1000_d480, mem.r32(G_SND_IOP + 0xb50));
    mem.w32(0x1000_d420, mem.r32(G_SND_IOP + 0xb54));
}
