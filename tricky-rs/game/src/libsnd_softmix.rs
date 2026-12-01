//! EA `lib-snd` `SoftMix` / `SoftVoice` / `SoftReverb` / `SndFxChain` control & codec-registration
//! functions (`SLUS_203.26`, row G10y):
//! - `SoftMix_ShutdownStub` `0x2e00d8`, `SoftVoice_CalcGain` `0x2e00e0`,
//!   `SoftMix_SetDefaultMixer` `0x2e0610`, `SoftMix_SetResampleQuality` `0x2e0630`
//! - `SoftReverb_Clear` `0x2e0c10`, `SoftReverb_AddInput` `0x2e0c40`, `SoftReverb_SetPaused` `0x2e0ff0`
//! - `SoftVoice_SetFxSend` `0x2e1000`, `SoftVoice_GetPosition` `0x2e1030`,
//!   `SoftVoice_SetPitch` `0x2e1078`, `SoftVoice_SetFxA` `0x2e1130`,
//!   `SoftVoice_SetDistortion` `0x2e1138`, `SoftVoice_SetFirHz` `0x2e11e8`,
//!   `SoftVoice_SetLowpass` `0x2e12a0`, `SoftVoice_AddFx` `0x2e1360`, `SoftVoice_RemoveFx` `0x2e13f8`
//! - `SndFxChain_Insert` `0x2e1480`, `SndFxChain_Remove` `0x2e14e0`
//! - `SoftMix_RegisterPcm16` `0x2e1530`, `SoftMix_RegisterXa` `0x2e1578`,
//!   `SoftMix_RegisterMicroTalk` `0x2e15c0`

use crate::libsnd_codecs::FN_MEMSET;
use crate::libsnd_dsp::{self, FxCall, SndMem, FN_SND_MEM_COPY};

pub const G_SOFTMIX: u32 = 0x0035_8cb8;
pub const G_SOFTMIX_VOICES: u32 = 0x0035_8e80; // G_SOFTMIX + 0x1c8
pub const G_SOFTMIX_MIX_FN: u32 = 0x0035_8e84; // G_SOFTMIX + 0x1cc
pub const G_SOFTREVERB: u32 = 0x0035_8ec0;
pub const G_SOFTREVERB_DELAYS: u32 = 0x0035_ab98;
pub const G_SOFTREVERB_STAGE_COUNTS: u32 = 0x0035_ad28;
pub const G_SND_SAMPLE_RATE: u32 = 0x0035_0fde;
pub const G_SND_RESAMPLE_ARG: u32 = 0x0035_1197;

pub const FN_SND_LOCK: u32 = 0x002d_0908;
pub const FN_SND_UNLOCK: u32 = 0x002d_0938;
pub const FN_SND_MEM_ALLOC: u32 = 0x002d_0b98;
pub const FN_SND_MEM_FREE: u32 = 0x002d_0dd0;
pub const FN_DEFAULT_MIXER: u32 = 0x002e_4af8;
pub const FN_SNDMIX_ADD_SAT32: u32 = 0x002e_4f18;
pub const FN_SOFTREVERB_RUN_DELAY: u32 = 0x002e_4f98;

pub const FN_PCM_INIT_ONESHOT: u32 = 0x002e_1ab0;
pub const FN_PCM_INIT_LOOP: u32 = 0x002e_1ba8;
pub const FN_PCM_INIT_STREAM: u32 = 0x002e_1d08;
pub const FN_XA_INIT_ONESHOT: u32 = 0x002e_1fa8;
pub const FN_XA_INIT_LOOP: u32 = 0x002e_24b8;
pub const FN_XA_INIT_STREAM: u32 = 0x002e_27c0;
pub const FN_MT_INIT_ONESHOT: u32 = 0x002e_1760;
pub const FN_MT_INIT_STREAM: u32 = 0x002e_1968;

const VOICE_STRIDE: u32 = 0x64;

/// `SoftMix_ShutdownStub` 0x2e00d8
pub fn softmix_shutdown_stub() {}

/// `SoftVoice_CalcGain` 0x2e00e0
pub fn softvoice_calc_gain<M: SndMem>(mem: &mut M, voice: u32) {
    let vol = mem.r32(voice.wrapping_add(0x0c)) as i32;
    let send = mem.r32(voice.wrapping_add(0x04)) as i32;
    let prod = vol.wrapping_mul(send);
    let gain = (prod >> 15).wrapping_add(prod >> 16);
    mem.w32(voice.wrapping_add(0x08), gain as u32);
}

/// `SoftMix_SetDefaultMixer` 0x2e0610
pub fn softmix_set_default_mixer<M: SndMem>(mem: &mut M) {
    mem.w32(G_SOFTMIX_MIX_FN, FN_DEFAULT_MIXER);
    mem.w16(G_SOFTMIX.wrapping_add(0x0c), 0x400);
}

/// `SoftMix_SetResampleQuality` 0x2e0630
pub fn softmix_set_resample_quality<M: SndMem>(mem: &mut M, quality: u8) {
    mem.w8(G_SOFTMIX.wrapping_add(0x0e), quality);
}

/// `SoftReverb_Clear` 0x2e0c10
pub fn softreverb_clear<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    mem.w32(G_SOFTREVERB.wrapping_add(0x1800), 0x7d0);
    cb.call(mem, FN_MEMSET, G_SOFTREVERB, 0, 0x800, 0);
}

/// `SoftReverb_AddInput` 0x2e0c40
pub fn softreverb_add_input<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice: u32,
    count: i32,
    src: u32,
    offset_samples: u32,
) {
    let gain = mem.r32(voice.wrapping_add(8)) as i32;
    if gain == 0 {
        return;
    }
    let mix_fn = mem.r32(G_SOFTMIX_MIX_FN);
    let dst = G_SOFTREVERB.wrapping_add(offset_samples << 2);
    cb.call(mem, mix_fn, count as u32, gain, src, dst);
    mem.w32(G_SOFTREVERB.wrapping_add(0x1800), 0);
}

/// `SoftReverb_SetPaused` 0x2e0ff0
pub fn softreverb_set_paused<M: SndMem>(mem: &mut M, paused: u32) {
    mem.w32(G_SOFTMIX.wrapping_add(0x1c), paused);
}

/// `SoftVoice_SetFxSend` 0x2e1000
pub fn softvoice_set_fx_send<M: SndMem>(mem: &mut M, voice_idx: i32, send: i32) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    mem.w32(voice.wrapping_add(4), send as u32);
    softvoice_calc_gain(mem, voice);
}

/// `SoftVoice_GetPosition` 0x2e1030
pub fn softvoice_get_position<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
) -> i32 {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    let fn_ptr = mem.r32(voice.wrapping_add(0x48));
    if fn_ptr == 0 {
        return -1;
    }
    let codec_node = mem.r32(voice.wrapping_add(0x4c));
    cb.call(mem, fn_ptr, codec_node, 0, 0, 0)
}

/// `SoftVoice_SetPitch` 0x2e1078
pub fn softvoice_set_pitch<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    step: i32,
) {
    let clamped = if step > 0x4_0000 { 0x4_0000 } else { step };
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    if mem.r32(voice.wrapping_add(0x54)) == 0 {
        let node = cb.call(mem, FN_SND_MEM_ALLOC, 0x34, 0, 0, 0) as u32;
        mem.w32(voice.wrapping_add(0x54), node);
        mem.w32(node.wrapping_add(8), 0);
        let node = mem.r32(voice.wrapping_add(0x54));
        mem.w16(node.wrapping_add(0x0c), 0xa0);
        let qual_byte = mem.r8(G_SOFTMIX.wrapping_add(0x0e));
        let quality = if qual_byte > 0x18 { 1 } else { 0 };
        let arg1 = mem.r8(G_SND_RESAMPLE_ARG) as i32;
        libsnd_dsp::resample_init(mem, node, arg1, quality);
        let node = mem.r32(voice.wrapping_add(0x54));
        fx_chain_insert(mem, voice.wrapping_add(0x44), node);
    }
    let node = mem.r32(voice.wrapping_add(0x54));
    libsnd_dsp::resample_set_step(mem, node, clamped as u32);
}

/// `SoftVoice_SetFxA` 0x2e1130
pub fn softvoice_set_fx_a() {}

/// `SoftVoice_SetDistortion` 0x2e1138
pub fn softvoice_set_distortion<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    level: i32,
) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    if level > 0 {
        if mem.r32(voice.wrapping_add(0x58)) == 0 {
            let node = cb.call(mem, FN_SND_MEM_ALLOC, 0x40, 0, 0, 0) as u32;
            mem.w32(voice.wrapping_add(0x58), node);
            mem.w32(node.wrapping_add(8), 0);
            let node = mem.r32(voice.wrapping_add(0x58));
            mem.w16(node.wrapping_add(0x0c), 0x78);
            libsnd_dsp::distort_init(mem, node);
            let node = mem.r32(voice.wrapping_add(0x58));
            fx_chain_insert(mem, voice.wrapping_add(0x44), node);
        }
        let node = mem.r32(voice.wrapping_add(0x58));
        libsnd_dsp::distort_set_level(mem, node, level);
    } else {
        let node = mem.r32(voice.wrapping_add(0x58));
        if node != 0 {
            fx_chain_remove(mem, voice.wrapping_add(0x44), node);
            let node = mem.r32(voice.wrapping_add(0x58));
            cb.call(mem, FN_SND_MEM_FREE, node, 0, 0, 0);
            mem.w32(voice.wrapping_add(0x58), 0);
        }
    }
}

/// `SoftVoice_SetFirHz` 0x2e11e8
pub fn softvoice_set_fir_hz<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    hz: i32,
) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    if hz > 0 {
        if mem.r32(voice.wrapping_add(0x60)) == 0 {
            let node = cb.call(mem, FN_SND_MEM_ALLOC, 0x54, 0, 0, 0) as u32;
            mem.w32(voice.wrapping_add(0x60), node);
            mem.w32(node.wrapping_add(8), 0);
            let node = mem.r32(voice.wrapping_add(0x60));
            mem.w16(node.wrapping_add(0x0c), 0x50);
            libsnd_dsp::fir_init(mem, node);
            let node = mem.r32(voice.wrapping_add(0x60));
            fx_chain_insert(mem, voice.wrapping_add(0x44), node);
        }
        let node = mem.r32(voice.wrapping_add(0x60));
        let sr = mem.r16(G_SND_SAMPLE_RATE) as i32;
        libsnd_dsp::fir_design_unity(mem, node, hz, sr);
    } else {
        let node = mem.r32(voice.wrapping_add(0x60));
        if node != 0 {
            fx_chain_remove(mem, voice.wrapping_add(0x44), node);
            let node = mem.r32(voice.wrapping_add(0x60));
            cb.call(mem, FN_SND_MEM_FREE, node, 0, 0, 0);
            mem.w32(voice.wrapping_add(0x60), 0);
        }
    }
}

/// `SoftVoice_SetLowpass` 0x2e12a0
pub fn softvoice_set_lowpass<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    coef: f32,
) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    if coef < 1.0f32 {
        if mem.r32(voice.wrapping_add(0x5c)) == 0 {
            let node = cb.call(mem, FN_SND_MEM_ALLOC, 0x1c, 0, 0, 0) as u32;
            mem.w32(voice.wrapping_add(0x5c), node);
            mem.w32(node.wrapping_add(8), 0);
            let node = mem.r32(voice.wrapping_add(0x5c));
            mem.w16(node.wrapping_add(0x0c), 0x28);
            libsnd_dsp::lowpass_init(mem, node);
            let node = mem.r32(voice.wrapping_add(0x5c));
            fx_chain_insert(mem, voice.wrapping_add(0x44), node);
        }
        let node = mem.r32(voice.wrapping_add(0x5c));
        libsnd_dsp::lowpass_set_coef(mem, node, coef);
    } else {
        let node = mem.r32(voice.wrapping_add(0x5c));
        if node != 0 {
            fx_chain_remove(mem, voice.wrapping_add(0x44), node);
            let node = mem.r32(voice.wrapping_add(0x5c));
            cb.call(mem, FN_SND_MEM_FREE, node, 0, 0, 0);
            mem.w32(voice.wrapping_add(0x5c), 0);
        }
    }
}

/// `SoftVoice_AddFx` 0x2e1360
pub fn softvoice_add_fx<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    param: u32,
    desc: u32,
) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    let sz = mem.r32(desc.wrapping_add(4));
    let node = cb.call(mem, FN_SND_MEM_ALLOC, sz, 0, 0, 0) as u32;
    let init_fn = mem.r32(desc.wrapping_add(0x0c));
    let a1 = mem.r32(desc) as i32;
    cb.call(mem, init_fn, node, a1, param, 0);
    mem.w16(node.wrapping_add(0x0c), mem.r16(desc.wrapping_add(8)));
    mem.w32(node.wrapping_add(4), mem.r32(desc.wrapping_add(0x10)));
    mem.w32(node.wrapping_add(8), mem.r32(desc.wrapping_add(0x14)));
    fx_chain_insert(mem, voice.wrapping_add(0x44), node);
}

/// `SoftVoice_RemoveFx` 0x2e13f8
pub fn softvoice_remove_fx<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    prio: i32,
) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    let mut cur = mem.r32(voice.wrapping_add(0x44));
    while cur != 0 {
        if (mem.r16(cur.wrapping_add(0x0c)) as i16 as i32) == prio {
            let dtor = mem.r32(cur.wrapping_add(8));
            if dtor != 0 {
                cb.call(mem, dtor, cur, 0, 0, 0);
            }
            fx_chain_remove(mem, voice.wrapping_add(0x44), cur);
            cb.call(mem, FN_SND_MEM_FREE, cur, 0, 0, 0);
            return;
        }
        cur = mem.r32(cur);
    }
}

/// `SndFxChain_Insert` 0x2e1480
pub fn fx_chain_insert<M: SndMem>(mem: &mut M, head_ptr: u32, node: u32) {
    let mut cur = mem.r32(head_ptr);
    let mut prev = 0u32;
    let new_prio = mem.r16(node.wrapping_add(0x0c)) as i16;
    while cur != 0 && (mem.r16(cur.wrapping_add(0x0c)) as i16) < new_prio {
        prev = cur;
        cur = mem.r32(cur);
    }
    mem.w32(node, cur);
    if prev == 0 {
        mem.w32(head_ptr, node);
    } else {
        mem.w32(prev, node);
    }
}

/// `SndFxChain_Remove` 0x2e14e0
pub fn fx_chain_remove<M: SndMem>(mem: &mut M, head_ptr: u32, node: u32) {
    let mut prev = mem.r32(head_ptr);
    if prev == node {
        let next = mem.r32(prev);
        mem.w32(head_ptr, next);
        return;
    }
    let mut cur = mem.r32(prev);
    while cur != 0 && cur != node {
        prev = cur;
        cur = mem.r32(prev);
    }
    if cur == node {
        let next = mem.r32(node);
        mem.w32(prev, next);
    }
}

/// `SoftMix_RegisterPcm16` 0x2e1530
pub fn softmix_register_pcm16<M: SndMem>(mem: &mut M) {
    mem.w32(G_SOFTMIX.wrapping_add(0x2c), FN_PCM_INIT_ONESHOT);
    mem.w32(G_SOFTMIX.wrapping_add(0x30), FN_PCM_INIT_LOOP);
    mem.w32(G_SOFTMIX.wrapping_add(0x34), FN_PCM_INIT_STREAM);
    mem.w32(G_SOFTMIX.wrapping_add(0x98), 0x20);
    mem.w32(G_SOFTMIX.wrapping_add(0x9c), 0x24);
    mem.w32(G_SOFTMIX.wrapping_add(0xa0), 0x28);
}

/// `SoftMix_RegisterXa` 0x2e1578
pub fn softmix_register_xa<M: SndMem>(mem: &mut M) {
    mem.w32(G_SOFTMIX.wrapping_add(0x38), FN_XA_INIT_ONESHOT);
    mem.w32(G_SOFTMIX.wrapping_add(0x3c), FN_XA_INIT_LOOP);
    mem.w32(G_SOFTMIX.wrapping_add(0x40), FN_XA_INIT_STREAM);
    mem.w32(G_SOFTMIX.wrapping_add(0xa4), 0x6c);
    mem.w32(G_SOFTMIX.wrapping_add(0xa8), 0xb4);
    mem.w32(G_SOFTMIX.wrapping_add(0xac), 0x74);
}

/// `SoftMix_RegisterMicroTalk` 0x2e15c0
pub fn softmix_register_microtalk<M: SndMem>(mem: &mut M) {
    mem.w32(G_SOFTMIX.wrapping_add(0x44), FN_MT_INIT_ONESHOT);
    mem.w32(G_SOFTMIX.wrapping_add(0x4c), FN_MT_INIT_STREAM);
    mem.w32(G_SOFTMIX.wrapping_add(0xb0), 0xd6c);
    mem.w32(G_SOFTMIX.wrapping_add(0xb8), 0xd78);
}

/// `SoftVoice_Mix` 0x2e0100
pub fn softvoice_mix<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice: u32,
    count: i32,
) -> i32 {
    let n = if count < 0x21 { count } else { 0x20 };
    let chain = mem.r32(voice.wrapping_add(0x44));
    let pull_fn = mem.r32(chain.wrapping_add(4));
    let scratch = mem.r32(G_SOFTMIX.wrapping_add(0x100));
    let pcm_buf = mem.r32(G_SOFTMIX.wrapping_add(0x104));
    let got = cb.call(mem, pull_fn, chain, n, scratch, pcm_buf);
    if got <= 0 {
        let tgt = mem.r32(voice.wrapping_add(0x10));
        mem.w32(voice.wrapping_add(0x0c), tgt);
        let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
        for ch in 0..num_ch {
            let v = mem.r32(voice.wrapping_add(0x2c + ch * 4));
            mem.w32(voice.wrapping_add(0x14 + ch * 4), v);
        }
        return 0;
    }

    let vol_step = (mem.r32(voice.wrapping_add(0x10)) as i32)
        .wrapping_sub(mem.r32(voice.wrapping_add(0x0c)) as i32)
        / n;
    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let cur_addr = voice.wrapping_add(0x14 + ch * 4);
        let tgt_addr = voice.wrapping_add(0x2c + ch * 4);
        let ch_step = (mem.r32(tgt_addr) as i32).wrapping_sub(mem.r32(cur_addr) as i32) / n;
        for i in 0..n {
            let v = (mem.r32(cur_addr) as i32).wrapping_add(ch_step);
            mem.w32(cur_addr, v as u32);
            let src = mem
                .r32(G_SOFTMIX.wrapping_add(0x104))
                .wrapping_add((i << 1) as u32);
            let dst = mem
                .r32(G_SOFTMIX.wrapping_add(0x120 + ch * 4))
                .wrapping_add((i << 2) as u32);
            let mix_fn = mem.r32(G_SOFTMIX_MIX_FN);
            cb.call(mem, mix_fn, 1, v, src, dst);

            let last_ch = (mem.r8(G_SOFTMIX.wrapping_add(5)) as u32).wrapping_sub(1);
            if ch == last_ch {
                let cur_v = (mem.r32(voice.wrapping_add(0x0c)) as i32).wrapping_add(vol_step);
                mem.w32(voice.wrapping_add(0x0c), cur_v as u32);
                softvoice_calc_gain(mem, voice);
                let rev_add = mem.r32(G_SOFTMIX.wrapping_add(0x14));
                if rev_add != 0 {
                    let src2 = mem
                        .r32(G_SOFTMIX.wrapping_add(0x104))
                        .wrapping_add((i << 1) as u32);
                    cb.call(mem, rev_add, voice, 1, src2, i as u32);
                }
            }
        }
        let tgt_ch = mem.r32(tgt_addr);
        mem.w32(cur_addr, tgt_ch);
    }
    let tgt = mem.r32(voice.wrapping_add(0x10));
    mem.w32(voice.wrapping_add(0x0c), tgt);
    n
}

/// `SoftMix_Init` 0x2e0348
pub fn softmix_init<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, cfg: u32) {
    for i in 0u32..12 {
        let b = mem.r8(cfg.wrapping_add(i));
        mem.w8(G_SOFTMIX.wrapping_add(i), b);
    }
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    for i in 0u32..2 {
        let raw = cb.call(mem, FN_SND_MEM_ALLOC, 0x107e, 0, 0, 0) as u32;
        mem.w32(G_SOFTMIX.wrapping_add(0xf8 + i * 4), raw);
        let mut aligned = raw.wrapping_add(4);
        while (aligned & 0x3f) != 0 {
            aligned = aligned.wrapping_add(2);
        }
        mem.w32(G_SOFTMIX.wrapping_add(0x100 + i * 4), aligned);
    }
    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let raw = cb.call(mem, FN_SND_MEM_ALLOC, 0x840, 0, 0, 0) as u32;
        mem.w32(G_SOFTMIX.wrapping_add(0x108 + ch * 4), raw);
        let mut aligned = raw;
        while (aligned & 0x3f) != 0 {
            aligned = aligned.wrapping_add(4);
        }
        mem.w32(G_SOFTMIX.wrapping_add(0x120 + ch * 4), aligned);
    }
    let num_voices = mem.r8(G_SOFTMIX.wrapping_add(4)) as u32;
    if num_voices != 0 {
        let sz = num_voices.wrapping_mul(VOICE_STRIDE);
        let vp = cb.call(mem, FN_SND_MEM_ALLOC, sz, 0, 0, 0) as u32;
        mem.w32(G_SOFTMIX_VOICES, vp);
        let sz2 = (mem.r8(G_SOFTMIX.wrapping_add(4)) as u32).wrapping_mul(VOICE_STRIDE);
        cb.call(mem, FN_MEMSET, vp, 0, sz2, 0);
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    softmix_register_pcm16(mem);
    softmix_register_xa(mem);
    softmix_register_microtalk(mem);
    softmix_set_default_mixer(mem);
    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let bus = mem.r32(G_SOFTMIX.wrapping_add(0x120 + ch * 4));
        cb.call(mem, FN_MEMSET, bus, 0, 0x800, 0);
    }
}

/// `SoftMix_Shutdown` 0x2e0538
pub fn softmix_shutdown<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let vp = mem.r32(G_SOFTMIX_VOICES);
    if vp != 0 {
        cb.call(mem, FN_SND_MEM_FREE, vp, 0, 0, 0);
        mem.w32(G_SOFTMIX_VOICES, 0);
    }
    for i in 0u32..2 {
        let p = mem.r32(G_SOFTMIX.wrapping_add(0xf8 + i * 4));
        if p != 0 {
            cb.call(mem, FN_SND_MEM_FREE, p, 0, 0, 0);
            mem.w32(G_SOFTMIX.wrapping_add(0xf8 + i * 4), 0);
        }
    }
    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let p = mem.r32(G_SOFTMIX.wrapping_add(0x108 + ch * 4));
        if p != 0 {
            cb.call(mem, FN_SND_MEM_FREE, p, 0, 0, 0);
            mem.w32(G_SOFTMIX.wrapping_add(0x108 + ch * 4), 0);
        }
    }
    softmix_shutdown_stub();
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
}

/// `SoftVoice_Start` 0x2e0640
///
/// `info_scratch` is a 36-byte scratch address representing the stack `info` struct passed to the
/// registered codec initializer.
#[allow(clippy::too_many_arguments)]
pub fn softvoice_start<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    codec_id: i32,
    mode: i32,
    data_ptr: u32,
    arg5: u32,
    length: u32,
    loop_start: u32,
    loop_end: i32,
    flags_i16: u16,
    info_scratch: u32,
) {
    let base_voices = mem.r32(G_SOFTMIX_VOICES);
    let voice = base_voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    mem.w32(voice.wrapping_add(0x44), 0);
    mem.w32(voice.wrapping_add(0x4c), 0);
    mem.w32(voice.wrapping_add(0x54), 0);
    mem.w32(voice.wrapping_add(0x5c), 0);
    mem.w32(voice.wrapping_add(0x60), 0);
    mem.w32(voice.wrapping_add(0x50), 0);

    let mut active_flag = 1u32;
    let base_slot: u32 = match codec_id {
        7 | 8 => 3,
        9 => {
            active_flag = 0;
            0
        }
        10 => 6,
        4 => 9,
        14 => 12,
        15 => 15,
        16 => 18,
        0x40 => 21,
        _ => 0,
    };
    let slot = if mode == 1 {
        base_slot + if loop_end > 0 { 1 } else { 0 }
    } else if mode == 0 {
        base_slot + 2
    } else {
        base_slot
    };

    let init_fn = mem.r32(G_SOFTMIX.wrapping_add(0x20 + slot * 4));
    if init_fn != 0 {
        let sz = mem.r32(G_SOFTMIX.wrapping_add(0x8c + slot * 4));
        let node = cb.call(mem, FN_SND_MEM_ALLOC, sz, 0, 0, 0) as u32;
        mem.w32(voice.wrapping_add(0x4c), node);

        mem.w32(info_scratch, data_ptr);
        mem.w32(info_scratch.wrapping_add(4), arg5);
        mem.w32(info_scratch.wrapping_add(8), length);
        mem.w32(info_scratch.wrapping_add(0x0c), loop_start);
        mem.w32(info_scratch.wrapping_add(0x10), loop_end as u32);
        mem.w32(info_scratch.wrapping_add(0x14), active_flag);
        mem.w32(info_scratch.wrapping_add(0x18), voice_idx as u32);
        mem.w32(info_scratch.wrapping_add(0x1c), mem.r8(G_SND_RESAMPLE_ARG) as u32);
        mem.w32(info_scratch.wrapping_add(0x20), 0);

        let node = mem.r32(voice.wrapping_add(0x4c));
        mem.w32(node.wrapping_add(8), 0);
        mem.w16(node.wrapping_add(0x0c), 0xf0);
        mem.w16(node.wrapping_add(0x0e), flags_i16);
        cb.call(mem, init_fn, node, info_scratch as i32, 0, 0);

        let get_pos = mem.r32(info_scratch.wrapping_add(0x20));
        mem.w32(voice.wrapping_add(0x48), get_pos);
        let node = mem.r32(voice.wrapping_add(0x4c));
        fx_chain_insert(mem, voice.wrapping_add(0x44), node);
    }
    mem.w8(voice, 1);
}

/// `SoftVoice_SetPlaying` 0x2e0828
pub fn softvoice_set_playing<M: SndMem>(mem: &mut M, voice_idx: i32) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let v = mem.r32(voice.wrapping_add(0x2c + ch * 4));
        mem.w32(voice.wrapping_add(0x14 + ch * 4), v);
    }
    mem.w8(voice.wrapping_add(1), 0);
    let tgt = mem.r32(voice.wrapping_add(0x10));
    mem.w32(voice.wrapping_add(0x0c), tgt);
    softvoice_calc_gain(mem, voice);
    mem.w8(voice, 2);
}

/// `SoftVoice_Stop` 0x2e08e0
///
/// `zero_scratch` is a 12-byte scratch address matching the zeroed pan array on the stack.
pub fn softvoice_stop<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    zero_scratch: u32,
) {
    cb.call(mem, FN_MEMSET, zero_scratch, 0, 12, 0);
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    softvoice_set_volume(mem, voice_idx, 0, zero_scratch);
    softvoice_mix(mem, cb, voice, 0x200);
    loop {
        let node = mem.r32(voice.wrapping_add(0x44));
        let dtor = mem.r32(node.wrapping_add(8));
        if dtor != 0 {
            cb.call(mem, dtor, node, 0, 0, 0);
        }
        let node = mem.r32(voice.wrapping_add(0x44));
        let next = mem.r32(node);
        cb.call(mem, FN_SND_MEM_FREE, node, 0, 0, 0);
        mem.w32(voice.wrapping_add(0x44), next);
        if next == 0 {
            break;
        }
    }
    mem.w8(voice, 0);
}

/// `SoftVoice_StopAndNotify` 0x2e08a8
pub fn softvoice_stop_and_notify<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    zero_scratch: u32,
) {
    softvoice_stop(mem, cb, voice_idx, zero_scratch);
    let notify_fn = mem.r32(G_SOFTMIX.wrapping_add(8));
    cb.call(mem, notify_fn, voice_idx as u32, 0, 0, 0);
}

/// `SoftVoice_SetVolume` 0x2e0980
pub fn softvoice_set_volume<M: SndMem>(
    mem: &mut M,
    voice_idx: i32,
    vol: i32,
    pan_table: u32,
) {
    let base = mem.r32(G_SOFTMIX_VOICES);
    let voice = base.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_STRIDE));
    mem.w8(voice.wrapping_add(1), 1);
    mem.w32(voice.wrapping_add(0x10), vol as u32);
    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let pan = mem.r16(pan_table.wrapping_add(ch * 2)) as i16 as i32;
        let scaled = pan.wrapping_mul(vol) >> 15;
        mem.w32(voice.wrapping_add(0x2c + ch * 4), scaled as u32);
    }
}

/// `SoftMix_Mix` 0x2e09e8
pub fn softmix_mix<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    out_ptrs: u32,
    total_samples: i32,
    zero_scratch: u32,
) {
    let mut v_idx = 0i32;
    while v_idx < (mem.r8(G_SOFTMIX.wrapping_add(4)) as i32) {
        let base = mem.r32(G_SOFTMIX_VOICES);
        let voice = base.wrapping_add((v_idx as u32).wrapping_mul(VOICE_STRIDE));
        if mem.r8(voice) == 2 {
            let (offset, rem) = if (mem.r8(voice.wrapping_add(1)) as i8) != 0 {
                let off = softvoice_mix(mem, cb, voice, total_samples);
                mem.w8(voice.wrapping_add(1), 0);
                (off, total_samples.wrapping_sub(off))
            } else {
                (0, total_samples)
            };
            if rem != 0 {
                let chain = mem.r32(voice.wrapping_add(0x44));
                let pull_fn = mem.r32(chain.wrapping_add(4));
                let scratch = mem.r32(G_SOFTMIX.wrapping_add(0x100));
                let pcm_buf = mem.r32(G_SOFTMIX.wrapping_add(0x104));
                let got = cb.call(mem, pull_fn, chain, rem, scratch, pcm_buf);
                if got < 0 {
                    softvoice_stop_and_notify(mem, cb, v_idx, zero_scratch);
                } else if got > 0 {
                    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
                    for ch in 0..num_ch {
                        let ch_vol = mem.r32(voice.wrapping_add(0x14 + ch * 4)) as i32;
                        if ch_vol != 0 {
                            let bus = mem.r32(G_SOFTMIX.wrapping_add(0x120 + ch * 4));
                            let mix_fn = mem.r32(G_SOFTMIX_MIX_FN);
                            let pcm = mem.r32(G_SOFTMIX.wrapping_add(0x104));
                            cb.call(
                                mem,
                                mix_fn,
                                got as u32,
                                ch_vol,
                                pcm,
                                bus.wrapping_add((offset << 2) as u32),
                            );
                        }
                    }
                    let rev_add = mem.r32(G_SOFTMIX.wrapping_add(0x14));
                    if rev_add != 0 {
                        let pcm = mem.r32(G_SOFTMIX.wrapping_add(0x104));
                        cb.call(mem, rev_add, voice, got, pcm, offset as u32);
                    }
                }
            }
        }
        v_idx = v_idx.wrapping_add(1);
    }

    let rev_proc = mem.r32(G_SOFTMIX.wrapping_add(0x18));
    if rev_proc != 0 {
        cb.call(mem, rev_proc, total_samples as u32, 0, 0, 0);
    }

    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as u32;
    for ch in 0..num_ch {
        let bus = mem.r32(G_SOFTMIX.wrapping_add(0x120 + ch * 4));
        let out = mem.r32(out_ptrs.wrapping_add(ch * 4));
        libsnd_dsp::clamp_to_pcm16(mem, total_samples, bus, out);
        cb.call(mem, FN_MEMSET, bus, 0, (total_samples << 2) as u32, 0);
    }
}

/// `SoftReverb_Process` 0x2e0c90
pub fn softreverb_process<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, count: i32) {
    let bytes = (count << 2) as u32;
    let capture_dst = mem.r32(G_SOFTMIX.wrapping_add(0x1c));
    if capture_dst != 0 {
        cb.call(mem, FN_SND_MEM_COPY, capture_dst, G_SOFTREVERB as i32, bytes, 0);
        cb.call(mem, FN_MEMSET, G_SOFTREVERB, 0, bytes, 0);
        return;
    }

    let idle = (mem.r32(G_SOFTREVERB.wrapping_add(0x1800)) as i32).wrapping_add(1);
    mem.w32(G_SOFTREVERB.wrapping_add(0x1800), idle as u32);
    if idle >= 0x7d0 {
        return;
    }

    let mut tap_idx = 0u32;
    let mut in_buf = G_SOFTREVERB;
    let mut out_buf = G_SOFTREVERB;

    for stage in 0u32..3 {
        let n_taps = mem.r32(G_SOFTREVERB_STAGE_COUNTS.wrapping_add(stage * 4)) as i32;
        for k in 0..n_taps {
            if stage == 1 {
                if k == 0 {
                    out_buf = G_SOFTREVERB.wrapping_add(0x800);
                } else if k == 1 {
                    in_buf = G_SOFTREVERB.wrapping_add(0x800);
                }
            } else if stage == 2 {
                if k == 0 {
                    in_buf = G_SOFTREVERB;
                    out_buf = G_SOFTREVERB.wrapping_add(0x1000);
                } else if k == 1 {
                    in_buf = G_SOFTREVERB.wrapping_add(0x1000);
                }
            }

            let delay = G_SOFTREVERB_DELAYS.wrapping_add(tap_idx.wrapping_mul(0x24));
            tap_idx = tap_idx.wrapping_add(1);
            let mut rem = count;
            while rem > 0 {
                if (mem.r32(delay) as i32) <= 0 {
                    mem.w32(delay, mem.r32(delay.wrapping_add(8)));
                }
                if (mem.r32(delay.wrapping_add(4)) as i32) <= 0 {
                    mem.w32(delay.wrapping_add(4), mem.r32(delay.wrapping_add(8)));
                }
                let d0 = mem.r32(delay) as i32;
                let d1 = mem.r32(delay.wrapping_add(4)) as i32;
                let step = d0.min(rem).min(d1);
                let off = (count.wrapping_sub(rem) << 2) as u32;
                cb.call(
                    mem,
                    FN_SOFTREVERB_RUN_DELAY,
                    delay,
                    step,
                    in_buf.wrapping_add(off),
                    out_buf.wrapping_add(off),
                );
                rem = rem.wrapping_sub(step);
                let new_d0 = (mem.r32(delay) as i32).wrapping_sub(step);
                let new_d1 = (mem.r32(delay.wrapping_add(4)) as i32).wrapping_sub(step);
                mem.w32(delay, new_d0 as u32);
                mem.w32(delay.wrapping_add(4), new_d1 as u32);
            }
        }
    }

    let num_ch = mem.r8(G_SOFTMIX.wrapping_add(5)) as i32;
    let st1 = mem.r32(G_SOFTREVERB_STAGE_COUNTS.wrapping_add(4));
    let st2 = mem.r32(G_SOFTREVERB_STAGE_COUNTS.wrapping_add(8));
    let has_voices = mem.r8(G_SOFTMIX.wrapping_add(4)) != 0;
    for ch in 0..num_ch {
        if ch == 5 {
            continue;
        }
        let bus = mem.r32(G_SOFTMIX.wrapping_add(0x120 + (ch as u32) * 4));
        let src = if (ch & 1) != 0 && st1 != 0 {
            G_SOFTREVERB.wrapping_add(0x1000)
        } else if st2 != 0 {
            G_SOFTREVERB.wrapping_add(0x800)
        } else {
            G_SOFTREVERB
        };
        if has_voices {
            cb.call(mem, FN_SNDMIX_ADD_SAT32, count as u32, src as i32, bus, 0);
        } else {
            cb.call(mem, FN_SND_MEM_COPY, bus, src as i32, bytes, 0);
        }
    }

    cb.call(mem, FN_MEMSET, G_SOFTREVERB, 0, bytes, 0);
}
