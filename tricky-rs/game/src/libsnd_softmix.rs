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
use crate::libsnd_dsp::{self, FxCall, SndMem};

pub const G_SOFTMIX: u32 = 0x0035_8cb8;
pub const G_SOFTMIX_VOICES: u32 = 0x0035_8e80; // G_SOFTMIX + 0x1c8
pub const G_SOFTMIX_MIX_FN: u32 = 0x0035_8e84; // G_SOFTMIX + 0x1cc
pub const G_SOFTREVERB: u32 = 0x0035_8ec0;
pub const G_SND_SAMPLE_RATE: u32 = 0x0035_0fde;
pub const G_SND_RESAMPLE_ARG: u32 = 0x0035_1197;

pub const FN_SND_MEM_ALLOC: u32 = 0x002d_0b98;
pub const FN_SND_MEM_FREE: u32 = 0x002d_0dd0;
pub const FN_DEFAULT_MIXER: u32 = 0x002e_4af8;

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
