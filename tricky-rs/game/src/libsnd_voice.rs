//! EA `lib-snd` voice control, lock semaphore, and FX-bus configuration functions (`SLUS_203.26`, row G10z3):
//! - `SND_NoOpHook` `0x2dc338`
//! - `SndVoice_StopChannels` `0x2dc340`, `SndVoice_UpdatePitch` `0x2dc4e8`,
//!   `SndVoice_UpdateFxSend` `0x2dc6f0`, `SndVoice_UpdateVolume` `0x2dc8e8`,
//!   `SndVoice_SetFxA` `0x2dcc88`, `SndVoice_SetDistortion` `0x2dcd40`,
//!   `SndVoice_SetLowpassHz` `0x2dcdf0`, `SndVoice_SetFirHz` `0x2dced0`
//! - `SND_InitLockSema` `0x2dcf80`, `SND_DeleteLockSema` `0x2dcfd8`,
//!   `SndSema_Lock` `0x2dd000`, `SndSema_Unlock` `0x2dd060`
//! - `SndFxBus_SendConfig` `0x2dd0d0`, `SndSpu_SetReverbMode` `0x2dd188`,
//!   `SndFxBus_Apply` `0x2dd278`, `SndFxBus_Configure` `0x2dd388`, `SndIop_SetFxLevel` `0x2dd3f0`

use crate::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use crate::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK, G_SND_SAMPLE_RATE, G_SOFTMIX};
use crate::libsnd_streamvoice::{FN_SND_VOICE_RELEASE, G_SND};
use crate::libsnd_xfer::G_SND_IOP;

pub const G_SND_PAN_TABLE: u32 = 0x0035_34f8; // G_SND_IOP + 0x338
pub const G_SND_FX_CFG: u32 = 0x0035_1200; // G_SND + 0x248
pub const G_FXBUS_DEFAULT_CFG: u32 = 0x0035_8b80; // 0x360000 - 0x7480
pub const G_SPU_REV_SIZES: u32 = 0x0035_8b98; // 0x360000 - 0x7468
pub const G_FXBUS_SEQ: u32 = 0x0035_8bc0; // 0x360000 - 0x7440
pub const G_SEMA_PARAM: u32 = 0x0040_3b70;

pub const FN_SOFTVOICE_STOP: u32 = 0x002e_08e0;
pub const FN_SOFTVOICE_SET_VOLUME: u32 = 0x002e_0980;
pub const FN_SOFTREVERB_CLEAR: u32 = 0x002e_0c10;
pub const FN_SOFTREVERB_ADD_INPUT: u32 = 0x002e_0c40;
pub const FN_SOFTREVERB_PROCESS: u32 = 0x002e_0c90;
pub const FN_SOFTVOICE_SET_FX_SEND: u32 = 0x002e_1000;
pub const FN_SOFTVOICE_SET_PITCH: u32 = 0x002e_1078;
pub const FN_SOFTVOICE_SET_FX_A: u32 = 0x002e_1130;
pub const FN_SOFTVOICE_SET_DISTORTION: u32 = 0x002e_1138;
pub const FN_SOFTVOICE_SET_FIR_HZ: u32 = 0x002e_11e8;
pub const FN_SOFTVOICE_SET_LOWPASS: u32 = 0x002e_12a0;
pub const FN_FXBUS_APPLY: u32 = 0x002d_d278;
pub const FN_SOFTREVERB_SETUP: u32 = 0x002e_4ca0;
pub const FN_SOFTREVERB_FREE_BUFFERS: u32 = 0x002e_4ec0;

pub const FN_GET_THREAD_ID: u32 = 0x0030_66d0;
pub const FN_CREATE_SEMA: u32 = 0x0030_67e0;
pub const FN_DELETE_SEMA: u32 = 0x0030_67f0;
pub const FN_SIGNAL_SEMA: u32 = 0x0030_6800;
pub const FN_WAIT_SEMA: u32 = 0x0030_6820;

const VOICE_REC_STRIDE: u32 = 0x88;

fn read_u64<M: SndMem>(mem: &M, addr: u32) -> u64 {
    let lo = mem.r32(addr) as u64;
    let hi = mem.r32(addr.wrapping_add(4)) as u64;
    lo | (hi << 32)
}

fn write_u64<M: SndMem>(mem: &mut M, addr: u32, val: u64) {
    mem.w32(addr, val as u32);
    mem.w32(addr.wrapping_add(4), (val >> 32) as u32);
}

/// `SND_NoOpHook` 0x2dc338
pub fn snd_noop_hook() {}

/// `SndVoice_StopChannels` 0x2dc340
pub fn snd_voice_stop_channels<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let mask = mem.r16(vrec.wrapping_add(0x24));
    let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;

    if (mask & 8) != 0 {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            mem.w32(shared.wrapping_add((hw << 3) as u32).wrapping_add(0x10), 0);
            cb.call(mem, FN_SND_VOICE_RELEASE, hw as u32, 0, 0, 0);
            if mem.r8(G_SND.wrapping_add(0x3d)) == 2 {
                let hw2 = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
                let shared2 = mem.r32(G_SND_IOP.wrapping_add(0x154));
                mem.w32(
                    shared2
                        .wrapping_add(((hw2 + 0x18) << 3) as u32)
                        .wrapping_add(0x10),
                    0,
                );
            }
        }
    } else if (mask & 0x100) != 0 {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let off = hw.wrapping_sub(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            mem.w32(
                shared
                    .wrapping_add((off.wrapping_mul(0x0c)) as u32)
                    .wrapping_add(0x190),
                0,
            );
            cb.call(mem, FN_SND_VOICE_RELEASE, hw as u32, 0, 0, 0);
        }
    } else {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(mem, FN_SOFTVOICE_STOP, hw.wrapping_sub(base) as u32, 0, 0, 0);
            cb.call(mem, FN_SND_VOICE_RELEASE, hw as u32, 0, 0, 0);
        }
    }
    0
}

/// `SndVoice_UpdatePitch` 0x2dc4e8
pub fn snd_voice_update_pitch<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let mask = mem.r16(vrec.wrapping_add(0x24));
    let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
    let rate = mem.r16(vrec.wrapping_add(0x20)) as i32;
    let mult = mem.r16(vrec.wrapping_add(0x86)) as u64;

    if (mask & 8) != 0 {
        let base_q = ((rate << 12) / 0xbb80i32) as i64 as u64;
        let mut p = base_q.wrapping_mul(mult) >> 12;
        if p >= 0x4000 {
            p = 0x3fff;
        }
        let p16 = p as u16;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            mem.w16(shared.wrapping_add((hw << 3) as u32).wrapping_add(0x14), p16);
            if mem.r8(G_SND.wrapping_add(0x3d)) == 2 {
                let hw2 = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
                let shared2 = mem.r32(G_SND_IOP.wrapping_add(0x154));
                mem.w16(
                    shared2
                        .wrapping_add(((hw2 + 0x18) << 3) as u32)
                        .wrapping_add(0x14),
                    p16,
                );
            }
        }
    } else if (mask & 0x100) != 0 {
        let iop_sr = mem.r16(G_SND.wrapping_add(0x28)) as i32;
        let base_q = ((rate << 12) / iop_sr) as i64 as u64;
        let p16 = (base_q.wrapping_mul(mult) >> 12) as u16;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let off = hw.wrapping_sub(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            mem.w16(
                shared
                    .wrapping_add((off.wrapping_mul(0x0c)) as u32)
                    .wrapping_add(0x194),
                p16,
            );
        }
    } else {
        let soft_sr = mem.r16(G_SND.wrapping_add(0x26)) as u64;
        let q = ((rate as u64) << 16) / soft_sr;
        let step = (q.wrapping_mul(mult) >> 12) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(
                mem,
                FN_SOFTVOICE_SET_PITCH,
                hw.wrapping_sub(base) as u32,
                step,
                0,
                0,
            );
        }
    }
    0
}

/// `SndVoice_UpdateFxSend` 0x2dc6f0
pub fn snd_voice_update_fx_send<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    _bus: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let mask = mem.r16(vrec.wrapping_add(0x24));
    let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;

    if (mask & 8) != 0 {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as u32;
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            let mut bits = read_u64(mem, shared);
            let bit = 1u64 << (hw & 63);
            if (mem.r8(vrec.wrapping_add(0x5e)) as i8) != 0 {
                bits |= bit;
            } else {
                bits &= !bit;
            }
            write_u64(mem, shared, bits);

            if mem.r8(G_SND.wrapping_add(0x3d)) == 2 {
                let hw2 = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as u32;
                let shared2 = mem.r32(G_SND_IOP.wrapping_add(0x154));
                let mut bits2 = read_u64(mem, shared2);
                let bit2 = 1u64 << ((hw2.wrapping_add(0x18)) & 63);
                if (mem.r8(vrec.wrapping_add(0x5e)) as i8) != 0 {
                    bits2 |= bit2;
                } else {
                    bits2 &= !bit2;
                }
                write_u64(mem, shared2, bits2);
            }
        }
    } else if (mask & 0x100) != 0 {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let off = hw.wrapping_sub(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            let send = mem.r8(vrec.wrapping_add(0x60));
            mem.w8(
                shared
                    .wrapping_add((off.wrapping_mul(0x0c)) as u32)
                    .wrapping_add(0x19b),
                send,
            );
        }
    } else {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let send = (mem.r8(vrec.wrapping_add(0x5f)) as i8 as i32) << 8;
            cb.call(
                mem,
                FN_SOFTVOICE_SET_FX_SEND,
                hw.wrapping_sub(base) as u32,
                send,
                0,
                0,
            );
        }
    }
    0
}

/// `SndVoice_UpdateVolume` 0x2dc8e8
pub fn snd_voice_update_volume<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let mask = mem.r16(vrec.wrapping_add(0x24));
    let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;

    if (mask & 8) != 0 {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let vol = mem.r8(vrec.wrapping_add(0x49)) as i8 as i32;
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            let pan = G_SND_PAN_TABLE.wrapping_add((hw.wrapping_mul(0x14)) as u32);
            let scale = |mem: &M, off: u32| -> u8 {
                let p = mem.r16(pan.wrapping_add(off)) as i16 as i32;
                (p.wrapping_mul(vol) >> 15) as u8
            };
            let v_entry = shared.wrapping_add((hw << 3) as u32);
            if mem.r8(G_SND.wrapping_add(0x3d)) != 2 {
                mem.w8(v_entry.wrapping_add(0x16), scale(mem, 2));
                mem.w8(v_entry.wrapping_add(0x17), scale(mem, 0));
            } else {
                let v_entry2 = shared.wrapping_add(((hw + 0x18) << 3) as u32);
                if mem.r8(G_SND.wrapping_add(0x3b)) == 4 {
                    mem.w8(v_entry.wrapping_add(0x16), scale(mem, 6));
                    mem.w8(v_entry.wrapping_add(0x17), scale(mem, 0));
                    mem.w8(v_entry2.wrapping_add(0x16), scale(mem, 4));
                    mem.w8(v_entry2.wrapping_add(0x17), scale(mem, 2));
                } else {
                    mem.w8(v_entry.wrapping_add(0x16), scale(mem, 8));
                    mem.w8(v_entry.wrapping_add(0x17), scale(mem, 2));
                    mem.w8(v_entry2.wrapping_add(0x16), scale(mem, 6));
                    mem.w8(v_entry2.wrapping_add(0x17), scale(mem, 4));
                }
            }
        }
    } else if (mask & 0x100) != 0 {
        let mode_ch = mem.r8(G_SND.wrapping_add(0x3b)) as i32;
        let out_ch = if mode_ch == 1 { 2 } else { mode_ch };
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let vol = mem.r8(vrec.wrapping_add(0x49)) as i8 as i32;
            let off = hw.wrapping_sub(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            let pan = G_SND_PAN_TABLE.wrapping_add((hw.wrapping_mul(0x14)) as u32);
            for k in 0..out_ch {
                let p = mem.r16(pan.wrapping_add((k << 1) as u32)) as i16 as i32;
                let v = (p.wrapping_mul(vol) >> 15) as u8;
                mem.w8(
                    shared
                        .wrapping_add((off.wrapping_mul(0x0c)) as u32)
                        .wrapping_add(k as u32)
                        .wrapping_add(0x196),
                    v,
                );
            }
        }
    } else {
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let pan = G_SND_PAN_TABLE.wrapping_add((hw.wrapping_mul(0x14)) as u32);
            let vol = (mem.r8(vrec.wrapping_add(0x49)) as i8 as i32) << 8;
            cb.call(
                mem,
                FN_SOFTVOICE_SET_VOLUME,
                hw.wrapping_sub(base) as u32,
                vol,
                pan,
                0,
            );
        }
    }
    0
}

/// `SndVoice_SetFxA` 0x2dcc88
pub fn snd_voice_set_fx_a<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    val: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    if (mem.r16(vrec.wrapping_add(0x24)) & 4) != 0 {
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(mem, FN_SOFTVOICE_SET_FX_A, hw.wrapping_sub(base) as u32, val, 0, 0);
        }
    }
    0
}

/// `SndVoice_SetDistortion` 0x2dcd40
pub fn snd_voice_set_distortion<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    level: i32,
) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    if (mem.r16(vrec.wrapping_add(0x24)) & 4) != 0 {
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(
                mem,
                FN_SOFTVOICE_SET_DISTORTION,
                hw.wrapping_sub(base) as u32,
                level,
                0,
                0,
            );
        }
    }
}

/// `SndVoice_SetLowpassHz` 0x2dcdf0
///
/// Passes `coef.to_bits() as i32` in `a1` to `FN_SOFTVOICE_SET_LOWPASS` (which receives `$f12`).
pub fn snd_voice_set_lowpass_hz<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    hz: i32,
) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    if (mem.r16(vrec.wrapping_add(0x24)) & 4) != 0 {
        let sr = mem.r16(G_SND.wrapping_add(0x26)) as f32;
        let inv_nyq = 1.0f32 / (sr * 0.5f32);
        let coef = (hz as f32) * inv_nyq;
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(
                mem,
                FN_SOFTVOICE_SET_LOWPASS,
                hw.wrapping_sub(base) as u32,
                coef.to_bits() as i32,
                0,
                0,
            );
        }
    }
}

/// `SndVoice_SetFirHz` 0x2dced0
pub fn snd_voice_set_fir_hz<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    hz: i32,
) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    if (mem.r16(vrec.wrapping_add(0x24)) & 4) != 0 {
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(
                mem,
                FN_SOFTVOICE_SET_FIR_HZ,
                hw.wrapping_sub(base) as u32,
                hz,
                0,
                0,
            );
        }
    }
}

/// `SND_InitLockSema` 0x2dcf80
pub fn snd_init_lock_sema<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    mem.w32(G_SND_IOP.wrapping_add(0xb34), u32::MAX);
    mem.w32(G_SEMA_PARAM.wrapping_add(4), 0x14);
    mem.w32(G_SEMA_PARAM.wrapping_add(8), 1);
    mem.w32(G_SND_IOP.wrapping_add(0xb38), 0);
    let id = cb.call(mem, FN_CREATE_SEMA, G_SEMA_PARAM, 0, 0, 0) as u32;
    mem.w32(G_SND_IOP.wrapping_add(0xb30), id);
}

/// `SND_DeleteLockSema` 0x2dcfd8
pub fn snd_delete_lock_sema<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    let id = mem.r32(G_SND_IOP.wrapping_add(0xb30));
    cb.call(mem, FN_DELETE_SEMA, id, 0, 0, 0);
}

/// `SndSema_Lock` 0x2dd000
pub fn snd_sema_lock<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    let tid = cb.call(mem, FN_GET_THREAD_ID, 0, 0, 0, 0) as u32;
    if mem.r32(G_SND_IOP.wrapping_add(0xb34)) != tid {
        let id = mem.r32(G_SND_IOP.wrapping_add(0xb30));
        cb.call(mem, FN_WAIT_SEMA, id, 0, 0, 0);
        mem.w32(G_SND_IOP.wrapping_add(0xb34), tid);
    }
    let cnt = mem.r32(G_SND_IOP.wrapping_add(0xb38)).wrapping_add(1);
    mem.w32(G_SND_IOP.wrapping_add(0xb38), cnt);
}

/// `SndSema_Unlock` 0x2dd060
pub fn snd_sema_unlock<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    let tid = cb.call(mem, FN_GET_THREAD_ID, 0, 0, 0, 0) as u32;
    if mem.r32(G_SND_IOP.wrapping_add(0xb34)) == tid {
        let cnt = mem.r32(G_SND_IOP.wrapping_add(0xb38)).wrapping_sub(1);
        mem.w32(G_SND_IOP.wrapping_add(0xb38), cnt);
        if cnt == 0 {
            mem.w32(G_SND_IOP.wrapping_add(0xb34), u32::MAX);
        }
    }
    if (mem.r32(G_SND_IOP.wrapping_add(0xb38)) as i32) <= 0 {
        let id = mem.r32(G_SND_IOP.wrapping_add(0xb30));
        cb.call(mem, FN_SIGNAL_SEMA, id, 0, 0, 0);
    }
}

/// `SndFxBus_SendConfig` 0x2dd0d0
pub fn snd_fxbus_send_config<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    mode: i32,
) {
    let seq = mem.r32(G_FXBUS_SEQ).wrapping_add(1);
    mem.w32(G_SOFTMIX.wrapping_add(0x18), FN_SOFTREVERB_PROCESS);
    mem.w32(G_SOFTMIX.wrapping_add(0x14), FN_SOFTREVERB_ADD_INPUT);
    mem.w32(G_FXBUS_SEQ, seq);
    let dst_base = mem.r32(G_SND_IOP.wrapping_add(0xb1c));
    mem.w32(dst_base, seq);
    if mode == 0 {
        let dst_base = mem.r32(G_SND_IOP.wrapping_add(0xb1c));
        mem.w32(dst_base.wrapping_add(4), 0);
        return;
    }
    let src = if mode == 1 {
        mem.r32(G_SND_FX_CFG.wrapping_add(8))
    } else {
        G_FXBUS_DEFAULT_CFG
    };
    let n = (mem.r8(src.wrapping_add(4)) as u32)
        .wrapping_add(mem.r8(src.wrapping_add(5)) as u32)
        .wrapping_add(mem.r8(src.wrapping_add(6)) as u32);
    let bytes = (n << 2).wrapping_add(8);
    let dst = mem.r32(G_SND_IOP.wrapping_add(0xb1c)).wrapping_add(4);
    cb.call(mem, FN_SND_MEM_COPY, dst, src as i32, bytes, 0);
}

/// `SndSpu_SetReverbMode` 0x2dd188
pub fn snd_spu_set_reverb_mode<M: SndMem>(
    mem: &mut M,
    mode: u32,
    depth_l: u8,
    depth_r: u8,
) {
    let mapped = if mode < 2 {
        0
    } else {
        match mode {
            5 => 1,
            10 => 2,
            20 => 3,
            30 => 4,
            40 => 5,
            50 => 6,
            100 => 9,
            110 => 8,
            120 => 7,
            other => other,
        }
    };
    let rev_sz = mem.r32(G_SPU_REV_SIZES.wrapping_add(mapped << 2));
    let hard_lim = ((0x0020_0000u32.wrapping_sub(rev_sz) as i32) >> 6) as u16;
    mem.w16(G_SND_IOP.wrapping_add(0xabe), hard_lim);
    let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
    mem.w8(shared.wrapping_add(8), mapped as u8);
    mem.w8(shared.wrapping_add(9), depth_l);
    mem.w8(shared.wrapping_add(0x0a), depth_r);
}

/// `SndFxBus_Apply` 0x2dd278
pub fn snd_fxbus_apply<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    flags: u32,
    mode: i32,
) {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    if (flags & 0x40) != 0 {
        let dl = mem.r32(G_SND_FX_CFG.wrapping_add(8)) as u8;
        let dr = mem.r32(G_SND_FX_CFG.wrapping_add(0x0c)) as u8;
        snd_spu_set_reverb_mode(mem, mode as u32, dl, dr);
    }
    if (flags & 0x20) != 0 {
        snd_fxbus_send_config(mem, cb, mode);
    }
    if (flags & 0x10) != 0 {
        let flag37 = mem.r8(G_SND.wrapping_add(0x37));
        if mode == 0 || flag37 != 0 {
            if flag37 == 0 {
                mem.w32(G_SOFTMIX.wrapping_add(0x18), 0);
                mem.w32(G_SOFTMIX.wrapping_add(0x10), 0);
                mem.w32(G_SOFTMIX.wrapping_add(0x14), 0);
            }
            cb.call(mem, FN_SOFTREVERB_FREE_BUFFERS, 0, 0, 0, 0);
        } else {
            let src = if mode == 1 {
                mem.r32(G_SND_FX_CFG.wrapping_add(8))
            } else {
                G_FXBUS_DEFAULT_CFG
            };
            let sr = mem.r16(G_SND_SAMPLE_RATE) as u32;
            cb.call(mem, FN_SOFTREVERB_SETUP, sr, src as i32, 0, 0);
            mem.w32(G_SOFTMIX.wrapping_add(0x18), FN_SOFTREVERB_PROCESS);
            mem.w32(G_SOFTMIX.wrapping_add(0x10), FN_SOFTREVERB_CLEAR);
            mem.w32(G_SOFTMIX.wrapping_add(0x14), FN_SOFTREVERB_ADD_INPUT);
        }
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
}

/// `SndFxBus_Configure` 0x2dd388
pub fn snd_fxbus_configure<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    flags: u32,
) -> i32 {
    let bus_idx = flags & 0xffff_ff07;
    mem.w8(G_SND_IOP.wrapping_add(0xacc).wrapping_add(bus_idx), flags as u8);
    mem.w32(G_SND_IOP.wrapping_add(0xac4), FN_FXBUS_APPLY);
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) != 0 {
        let mode = mem.r32(G_SND.wrapping_add(0x248).wrapping_add(bus_idx << 4)) as i32;
        snd_fxbus_apply(mem, cb, flags, mode);
    }
    0
}

/// `SndIop_SetFxLevel` 0x2dd3f0
pub fn snd_iop_set_fx_level<M: SndMem>(mem: &mut M, _bus: i32, level: u8) -> i32 {
    let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
    if shared != 0 {
        mem.w8(shared.wrapping_add(0x0b), level);
    }
    0
}
