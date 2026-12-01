//! EA `lib-snd` IOP driver, config, voice reaper & remaining voice pan/start/pos functions (`SLUS_203.26`, row G10z4):
//! - `SND_IopRpc` `0x2dac38`, `SoftVoice_OnEnd` `0x2dacb0`, `SND_GetVoiceRange` `0x2dace0`
//! - `SND_SetDefaultConfig` `0x2dad58`, `SND_ApplyConfig` `0x2daee8`
//! - `SndVoice_ReapFinished` `0x2db3b8`, `SND_OnIopReply` `0x2db690`, `Str_Cat` `0x2db6f0`
//! - `SndIop_BuildSharedBlock` `0x2db738`, `SND_MixThread` `0x2dbab8`
//! - `SND_LoadIopDriver` `0x2dbc10`, `SND_StopDriver` `0x2dc1f0`
//! - `SndPan_ApplyQuadrantSigns` `0x2dd408`, `SndVoice_UpdatePan` `0x2dd560`,
//!   `SndLayer_SetSampleAddr` `0x2dd990`, `SndVoice_Start` `0x2dd9c8`, `SndVoice_GetPosition` `0x2dde08`

use crate::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use crate::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use crate::libsnd_streamvoice::{FN_SND_VOICE_RELEASE, G_SND};
use crate::libsnd_voice::{
    snd_voice_set_distortion, snd_voice_set_fir_hz, snd_voice_set_fx_a, snd_voice_set_lowpass_hz,
    snd_voice_update_fx_send, snd_voice_update_pitch, snd_voice_update_volume, FN_CREATE_SEMA,
    FN_FXBUS_APPLY, FN_GET_THREAD_ID, FN_WAIT_SEMA, G_SND_PAN_TABLE,
};
use crate::libsnd_xfer::{FN_FLUSH_CACHE, FN_SIF_ALLOC_IOP_HEAP, FN_SIF_SET_DMA, G_SND_IOP};

pub const G_SND_DEFAULT_MOD_PATH: u32 = 0x0035_3180;
pub const G_IOP_DRIVER_LOADED: u32 = 0x0035_3184;
pub const G_DTS_GET_WORK_SIZE_FN: u32 = 0x0035_3d40;
pub const G_DTS_INIT_FN: u32 = 0x0035_3d44;
pub const G_DTS_ENCODE_FN: u32 = 0x0035_3d48;
pub const G_VU0_SAVE_BUF: u32 = 0x0035_3d50;
pub const G_MIX_THREAD_STACK: u32 = 0x0035_3f60;
pub const G_MIX_THREAD_ID: u32 = 0x0035_5f60;
pub const G_IOP_SHARED_BUF: u32 = 0x0035_5f80;
pub const G_IOP_SHARED_BUF_UNCACHED: u32 = 0x2035_5f80;

pub const G_PAN_TBL_DEFAULT: u32 = 0x0035_8bc8;
pub const G_PAN_TBL_6CH: u32 = 0x0035_8be0;
pub const G_PAN_TBL_6CH_SURR: u32 = 0x0035_8bf8;
pub const G_PAN_TBL_4CH: u32 = 0x0035_8c10;
pub const G_PAN_TBL_4CH_SURR: u32 = 0x0035_8c20;

pub const G_MIX_THREAD_PARAM: u32 = 0x0040_3b10;
pub const G_MIX_SEMA_PARAM: u32 = 0x0040_3b40;
pub const G_IOP_INIT_BUF: u32 = 0x0040_3b58;
pub const G_SIF_CMD_BUF: u32 = 0x0040_3b90;
pub const G_SIF_CMD_DATA: u32 = 0x0040_3c10;
pub const G_EE_GP: u32 = 0x003c_38f0;

pub const STR_LIBSD_IRX: u32 = 0x003b_9138;
pub const STR_HOST_LIBSD_IRX: u32 = 0x003b_9148;
pub const STR_SNDDRV_IRX: u32 = 0x003b_9178;
pub const STR_HOST_SNDDRV_IRX: u32 = 0x003b_9188;

pub const FN_SND_RUN_TICKS: u32 = 0x002d_05a0;
pub const FN_SNDMEM_ALLOC: u32 = 0x002d_0b98;
pub const FN_SNDMEM_FREE: u32 = 0x002d_0dd0;
pub const FN_SND_GET_PAN_LEVELS: u32 = 0x002d_68a8;
pub const FN_VU0_SAVE_REGS: u32 = 0x002d_a980;
pub const FN_VU0_RESTORE_REGS: u32 = 0x002d_aa20;
pub const FN_SND_SAVE_SCRATCHPAD: u32 = 0x002d_aae0;
pub const FN_SND_RESTORE_SCRATCHPAD: u32 = 0x002d_ab88;
pub const FN_SOFTVOICE_ON_END: u32 = 0x002d_acb0;
pub const FN_SND_ON_IOP_REPLY: u32 = 0x002d_b690;
pub const FN_SND_MIX_THREAD: u32 = 0x002d_bab8;
pub const FN_SND_SEMA_LOCK: u32 = 0x002d_d000;
pub const FN_SND_SEMA_UNLOCK: u32 = 0x002d_d060;
pub const FN_SNDXFER_ON_DONE: u32 = 0x002d_e3b8;
pub const FN_SND_RUN_STREAM_TASKS: u32 = 0x002d_ee88;
pub const FN_SOFTMIX_INIT: u32 = 0x002e_0348;
pub const FN_SOFTMIX_SHUTDOWN: u32 = 0x002e_0538;
pub const FN_SOFTMIX_SET_RESAMPLE_QUALITY: u32 = 0x002e_0630;
pub const FN_SOFTVOICE_START: u32 = 0x002e_0640;
pub const FN_SOFTVOICE_SET_PLAYING: u32 = 0x002e_0828;
pub const FN_SOFTMIX_MIX: u32 = 0x002e_09e8;
pub const FN_SOFTREVERB_SET_PAUSED: u32 = 0x002e_0ff0;
pub const FN_SOFTVOICE_GET_POSITION: u32 = 0x002e_1030;
pub const FN_MEMSET: u32 = 0x002f_b468;

pub const FN_CREATE_THREAD: u32 = 0x0030_65e0;
pub const FN_START_THREAD: u32 = 0x0030_6600;
pub const FN_CHANGE_THREAD_PRIORITY: u32 = 0x0030_6670;
pub const FN_ISIGNAL_SEMA: u32 = 0x0030_6810;
pub const FN_SIF_SET_CMD_BUFFER: u32 = 0x0030_8c70;
pub const FN_SIF_ADD_CMD_HANDLER: u32 = 0x0030_8ca0;
pub const FN_SIF_INIT_RPC: u32 = 0x0030_9088;
pub const FN_SIF_BIND_RPC: u32 = 0x0030_96f8;
pub const FN_SIF_CALL_RPC: u32 = 0x0030_98c8;
pub const FN_SIF_INIT_IOP_HEAP: u32 = 0x0030_d558;
pub const FN_SIF_LOAD_MODULE: u32 = 0x0030_ddf0;

const VOICE_REC_STRIDE: u32 = 0x88;

/// Extra host/callback hooks needed by G10z4 functions beyond 4-arg `FxCall`.
pub trait IopCall<M: SndMem>: FxCall<M> {
    /// `SoftVoice_Start` `0x2e0640` (10 logical args).
    #[allow(clippy::too_many_arguments)]
    fn softvoice_start(
        &mut self,
        mem: &mut M,
        voice: u32,
        fmt: u32,
        mode: u32,
        addr: u32,
        a4: u32,
        nch: u32,
        len: u32,
        loop_start: u32,
        loop_len: u32,
        ch: u32,
    );

    /// `sceSifCallRpc` `0x3098c8`.
    #[allow(clippy::too_many_arguments)]
    fn sif_call_rpc(
        &mut self,
        mem: &mut M,
        cd: u32,
        fno: u32,
        mode: u32,
        send: u32,
        ssize: u32,
        recv: u32,
        rsize: u32,
        end_func: u32,
        end_para: u32,
    ) -> i32;

    /// `SoftMix_Init` `0x2e0348` with the 12-byte stack descriptor (`sr`, `voices`, `ch`, `0`, `on_end_cb`).
    fn softmix_init(&mut self, mem: &mut M, sr: u32, voices: u8, ch: u8, cb_fn: u32);

    /// `sceSifLoadModule` `0x30ddf0` receiving the NUL-terminated path bytes assembled on the stack.
    fn sif_load_module(&mut self, mem: &mut M, path: &[u8], arg_len: u32, args: u32) -> i32;

    /// `Dts_GetWorkSize` indirect call (`*(gDtsGetWorkSizeFn)`), returning `(work_sz, spr_sz)`.
    fn dts_get_work_size(&mut self, mem: &mut M, fn_ptr: u32, mode: u32, opt: u32) -> (u32, u32);

    /// Scratch buffer address in test memory for `SndVoice_UpdatePan`'s 5.1 stack temp (`16B`).
    fn pan_scratch(&self) -> u32;
}

/// `SND_IopRpc` 0x2dac38
pub fn snd_iop_rpc<M: SndMem, C: IopCall<M>>(
    mem: &mut M,
    cb: &mut C,
    cmd: u32,
    buf: u32,
    size: u32,
) -> i32 {
    if size != 0 {
        cb.call(mem, FN_SND_MEM_COPY, G_SND_IOP, buf as i32, size, 0);
    }
    cb.sif_call_rpc(
        mem,
        G_SND_IOP.wrapping_add(0x14),
        cmd,
        0,
        G_SND_IOP,
        size,
        G_SND_IOP,
        4,
        0,
        0,
    );
    mem.r32(G_SND_IOP) as i32
}

/// `SoftVoice_OnEnd` 0x2dacb0
pub fn softvoice_on_end<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    soft_idx: i32,
) -> i32 {
    let spu = mem.r8(G_SND.wrapping_add(0x2c)) as i32;
    let iop = mem.r8(G_SND.wrapping_add(0x2b)) as i32;
    let hw = soft_idx.wrapping_add(spu).wrapping_add(iop);
    cb.call(mem, FN_SND_VOICE_RELEASE, hw as u32, 0, 0, 0)
}

/// `SND_GetVoiceRange` 0x2dace0
pub fn snd_get_voice_range<M: SndMem>(
    mem: &mut M,
    mask: u32,
    out_start: u32,
    out_end: u32,
) {
    if (mask & 8) != 0 {
        mem.w32(out_start, 0);
        mem.w32(out_end, mem.r8(G_SND.wrapping_add(0x2c)) as u32);
    } else if (mask & 0x100) != 0 {
        let spu = mem.r8(G_SND.wrapping_add(0x2c)) as u32;
        mem.w32(out_start, spu);
        let iop = mem.r8(G_SND.wrapping_add(0x2b)) as u32;
        let spu2 = mem.r8(G_SND.wrapping_add(0x2c)) as u32;
        mem.w32(out_end, spu2.wrapping_add(iop));
    } else if (mask & 4) != 0 {
        let iop = mem.r8(G_SND.wrapping_add(0x2b)) as u32;
        let spu = mem.r8(G_SND.wrapping_add(0x2c)) as u32;
        mem.w32(out_start, spu.wrapping_add(iop));
        let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32 as u32;
        mem.w32(out_end, total);
    }
}

/// `SND_SetDefaultConfig` 0x2dad58
pub fn snd_set_default_config<M: SndMem>(mem: &mut M) -> i32 {
    let mod_path = mem.r32(G_SND_DEFAULT_MOD_PATH);
    mem.w16(G_SND.wrapping_add(0x00), 0x5dc0);
    mem.w16(G_SND.wrapping_add(0x02), 0xbb80);
    mem.w8(G_SND.wrapping_add(0x04), 1);
    mem.w8(G_SND.wrapping_add(0x05), 5);
    mem.w8(G_SND.wrapping_add(0x06), 0x20);
    mem.w8(G_SND.wrapping_add(0x07), 0x10);
    mem.w8(G_SND.wrapping_add(0x08), 0x30);
    mem.w8(G_SND.wrapping_add(0x0c), 0);
    mem.w8(G_SND.wrapping_add(0x13), 6);
    mem.w16(G_SND.wrapping_add(0x14), 0x28);
    mem.w16(G_SND.wrapping_add(0x16), 0x24);
    mem.w16(G_SND.wrapping_add(0x18), 0x120);
    mem.w16(G_SND.wrapping_add(0x1a), 0x48);
    mem.w16(G_SND.wrapping_add(0x1c), 0x44);
    mem.w16(G_SND.wrapping_add(0x1e), 0x140);
    mem.w16(G_SND.wrapping_add(0x26), 0xbb80);
    mem.w16(G_SND.wrapping_add(0x28), 0xbb80);
    mem.w8(G_SND.wrapping_add(0x2a), 8);
    mem.w8(G_SND.wrapping_add(0x2b), 8);
    mem.w8(G_SND.wrapping_add(0x2c), 0x30);
    mem.w8(G_SND.wrapping_add(0x32), 0);
    mem.w8(G_SND.wrapping_add(0x33), 1);
    mem.w8(G_SND.wrapping_add(0x34), 0);
    mem.w8(G_SND.wrapping_add(0x35), 0x19);
    mem.w8(G_SND.wrapping_add(0x36), 0x19);
    mem.w8(G_SND.wrapping_add(0x37), 0);
    mem.w8(G_SND.wrapping_add(0x3a), 8);
    mem.w8(G_SND.wrapping_add(0x3b), 2);
    mem.w8(G_SND.wrapping_add(0x3d), 1);
    mem.w8(G_SND.wrapping_add(0x3f), 3);
    mem.w16(G_SND.wrapping_add(0x40), 0x28);
    mem.w16(G_SND.wrapping_add(0x42), 0x24);
    mem.w16(G_SND.wrapping_add(0x44), 0x120);
    mem.w32(G_SND.wrapping_add(0x5c), mod_path);
    mem.w16(G_SND.wrapping_add(0x60), 0);
    mem.w16(G_SND.wrapping_add(0x6c), 0x4000);
    mem.w16(G_SND.wrapping_add(0x6e), 0xc000);
    mem.w16(G_SND.wrapping_add(0x78), 0x2aaa);
    mem.w16(G_SND.wrapping_add(0x7a), 0x8000);
    mem.w16(G_SND.wrapping_add(0x7c), 0xd555);
    mem.w16(G_SND.wrapping_add(0x84), 0x2000);
    mem.w16(G_SND.wrapping_add(0x86), 0x6000);
    mem.w16(G_SND.wrapping_add(0x88), 0xa000);
    mem.w16(G_SND.wrapping_add(0x8a), 0xe000);
    mem.w16(G_SND.wrapping_add(0x90), 0);
    mem.w16(G_SND.wrapping_add(0x92), 0x2000);
    mem.w16(G_SND.wrapping_add(0x94), 0x6000);
    mem.w16(G_SND.wrapping_add(0x96), 0xa000);
    mem.w16(G_SND.wrapping_add(0x98), 0xe000);
    0
}

fn clamp_sample_rate(v: u16) -> u16 {
    if v <= 0x5dc0 {
        0x5dc0
    } else if v <= 0x8ca0 {
        0x8ca0
    } else {
        0xbb80
    }
}

/// `SND_ApplyConfig` 0x2daee8
pub fn snd_apply_config<M: SndMem, C: IopCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    let mut cfg = [0u8; 0xd0];
    for i in 0..0xd0u32 {
        cfg[i as usize] = mem.r8(G_SND.wrapping_add(0x20).wrapping_add(i));
    }
    let active = (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) != 0;
    if active {
        for i in 0..0xd0u32 {
            let b = mem.r8(G_SND.wrapping_add(0x108).wrapping_add(i));
            mem.w8(G_SND.wrapping_add(0x20).wrapping_add(i), b);
        }
        if mem.r8(G_SND.wrapping_add(0x125)) != cfg[0x1d] {
            return 0;
        }
    }

    let sr_soft = u16::from_le_bytes([cfg[6], cfg[7]]);
    let sr_soft = clamp_sample_rate(sr_soft);
    cfg[6..8].copy_from_slice(&sr_soft.to_le_bytes());

    let sr_iop = u16::from_le_bytes([cfg[8], cfg[9]]);
    let sr_iop = clamp_sample_rate(sr_iop);
    cfg[8..10].copy_from_slice(&sr_iop.to_le_bytes());

    if (cfg[0x1d] & 2) != 0 && cfg[0x1b] < 4 {
        cfg[0x0c] = 0x18;
        cfg[0x1b] = 4;
    }
    if (cfg[0x1d] & 1) != 0 {
        if cfg[0x1b] >= 3 {
            cfg[0x1b] = 2;
        }
        cfg[0x1c] = 0;
    }
    if cfg[0x1e] > 100 {
        cfg[0x1e] = 100;
    }
    let min_ch = mem.r8(G_SND.wrapping_add(4));
    let max_ch = mem.r8(G_SND.wrapping_add(5));
    if cfg[0x1b] < min_ch {
        cfg[0x1b] = min_ch;
    } else if cfg[0x1b] > max_ch {
        cfg[0x1b] = max_ch;
    }
    cfg[0x1c] = if cfg[0x1b] == 5 { 1 } else { 0 };

    let max_soft = mem.r8(G_SND.wrapping_add(6));
    if cfg[0x0a] > max_soft {
        cfg[0x0a] = max_soft;
    }
    let max_iop = mem.r8(G_SND.wrapping_add(7));
    if cfg[0x0b] > max_iop {
        cfg[0x0b] = max_iop;
    }
    let max_spu = mem.r8(G_SND.wrapping_add(8));
    if cfg[0x0c] > max_spu {
        cfg[0x0c] = max_spu;
    }
    if cfg[0x1a] > 0x20 {
        cfg[0x1a] = 0x20;
    }

    cb.call(
        mem,
        FN_SOFTMIX_SET_RESAMPLE_QUALITY,
        cfg[0x15] as u32,
        0,
        0,
        0,
    );

    if mem.r32(G_SND.wrapping_add(0x54)) != 0 {
        let p = u32::from_le_bytes([cfg[0x34], cfg[0x35], cfg[0x36], cfg[0x37]]);
        if (p & 0xf) != 0 {
            let aligned = (p.wrapping_add(0xf) >> 4) << 4;
            let sz = u32::from_le_bytes([cfg[0x38], cfg[0x39], cfg[0x3a], cfg[0x3b]])
                .wrapping_sub(0x10);
            cfg[0x34..0x38].copy_from_slice(&aligned.to_le_bytes());
            cfg[0x38..0x3c].copy_from_slice(&sz.to_le_bytes());
        }
    }

    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) != 0 {
        mem.w8(G_SND.wrapping_add(0x35), cfg[0x15]);
        mem.w8(G_SND.wrapping_add(0x36), cfg[0x16]);
        let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
        mem.w8(shared.wrapping_add(0x0c), cfg[0x16]);
        if mem.r8(G_SND.wrapping_add(0x123)) != cfg[0x1b] {
            mem.w8(G_SND.wrapping_add(0x3b), cfg[0x1b]);
            let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
            let mut i = 0i32;
            while i < total {
                let voices = mem.r32(G_SND.wrapping_add(0x240));
                let vrec = voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
                if (mem.r8(vrec.wrapping_add(0x65)) as i8) == 1
                    && (mem.r16(vrec.wrapping_add(0x28)) as i16) < 0
                {
                    snd_voice_update_pan(mem, cb, i);
                }
                i += 1;
            }
        }
    } else {
        let total = (cfg[0x0a] as u16)
            .wrapping_add(cfg[0x0b] as u16)
            .wrapping_add(cfg[0x0c] as u16);
        mem.w16(G_SND.wrapping_add(0x1e0), total);
        for i in 0..0xd0u32 {
            mem.w8(G_SND.wrapping_add(0x20).wrapping_add(i), cfg[i as usize]);
        }
    }
    0
}

/// `SndVoice_ReapFinished` 0x2db3b8
pub fn snd_voice_reap_finished<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    let spu_cnt = mem.r8(G_SND.wrapping_add(0x2c)) as i32;
    let mut i = 0i32;
    while i < spu_cnt {
        let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
        if mem.r32(shared.wrapping_add((i << 3) as u32).wrapping_add(0x10)) != 0 {
            let voices = mem.r32(G_SND.wrapping_add(0x240));
            let vrec = voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
            if (mem.r16(vrec.wrapping_add(0x28)) as i16) == -1
                && mem.r32(G_SND_IOP.wrapping_add(0x50).wrapping_add((i << 2) as u32)) == 0
                && mem.r32(vrec.wrapping_add(0x2c)).wrapping_add(5)
                    < mem.r32(G_SND.wrapping_add(0x1e4))
            {
                let mut ch = 0i32;
                while ch < mem.r8(vrec.wrapping_add(0x23)) as i32 {
                    let voices_now = mem.r32(G_SND.wrapping_add(0x240));
                    let vrec_now =
                        voices_now.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
                    let hw = mem.r16(vrec_now.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
                    let shared_now = mem.r32(G_SND_IOP.wrapping_add(0x154));
                    mem.w32(
                        shared_now.wrapping_add((hw << 3) as u32).wrapping_add(0x10),
                        0,
                    );
                    cb.call(mem, FN_SND_VOICE_RELEASE, hw as u32, 0, 0, 0);
                    if mem.r8(G_SND.wrapping_add(0x3d)) == 2 {
                        let shared2 = mem.r32(G_SND_IOP.wrapping_add(0x154));
                        mem.w32(
                            shared2
                                .wrapping_add(((hw + 0x18) << 3) as u32)
                                .wrapping_add(0x10),
                            0,
                        );
                    }
                    ch += 1;
                }
            }
        }
        i += 1;
    }

    let iop_cnt = mem.r8(G_SND.wrapping_add(0x2b)) as i32;
    let mut j = 0i32;
    while j < iop_cnt {
        let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
        if mem.r32(
            shared
                .wrapping_add((j.wrapping_mul(0x0c)) as u32)
                .wrapping_add(0x190),
        ) != 0
        {
            let spu = mem.r8(G_SND.wrapping_add(0x2c)) as i32;
            let voices = mem.r32(G_SND.wrapping_add(0x240));
            let vidx = j.wrapping_add(spu);
            let vrec = voices.wrapping_add((vidx as u32).wrapping_mul(VOICE_REC_STRIDE));
            if (mem.r16(vrec.wrapping_add(0x28)) as i16) == -1
                && (mem.r32(G_SND_IOP.wrapping_add(0x110).wrapping_add((j << 2) as u32)) as i32)
                    == -1
                && mem.r32(vrec.wrapping_add(0x2c)).wrapping_add(5)
                    < mem.r32(G_SND.wrapping_add(0x1e4))
            {
                let mut ch = 0i32;
                while ch < mem.r8(vrec.wrapping_add(0x23)) as i32 {
                    let spu_now = mem.r8(G_SND.wrapping_add(0x2c)) as i32;
                    let voices_now = mem.r32(G_SND.wrapping_add(0x240));
                    let vrec_now = voices_now
                        .wrapping_add(((j.wrapping_add(spu_now)) as u32).wrapping_mul(VOICE_REC_STRIDE));
                    let hw = mem.r16(vrec_now.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
                    let shared_now = mem.r32(G_SND_IOP.wrapping_add(0x154));
                    let off = hw.wrapping_sub(spu_now);
                    mem.w32(
                        shared_now
                            .wrapping_add((off.wrapping_mul(0x0c)) as u32)
                            .wrapping_add(0x190),
                        0,
                    );
                    cb.call(mem, FN_SND_VOICE_RELEASE, hw as u32, 0, 0, 0);
                    ch += 1;
                }
            }
        }
        j += 1;
    }
}

/// `SND_OnIopReply` 0x2db690
pub fn snd_on_iop_reply<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, pkt: u32) {
    let kind = mem.r32(pkt.wrapping_add(0x10)) as i32;
    if kind == 2 {
        let arg = mem.r32(pkt.wrapping_add(0x0c));
        cb.call(mem, FN_SNDXFER_ON_DONE, arg, 0, 0, 0);
    } else if kind == 0 {
        let val = mem.r32(pkt.wrapping_add(0x0c));
        mem.w32(G_SND_IOP.wrapping_add(0xb24), val);
        let sema = mem.r32(G_SND_IOP.wrapping_add(0xac8));
        cb.call(mem, FN_ISIGNAL_SEMA, sema, 0, 0, 0);
    }
}

/// `Str_Cat` 0x2db6f0
pub fn str_cat<M: SndMem>(mem: &mut M, mut dst: u32, mut src: u32) {
    while mem.r8(dst) != 0 {
        dst = dst.wrapping_add(1);
    }
    loop {
        let b = mem.r8(src);
        if b == 0 {
            break;
        }
        mem.w8(dst, b);
        src = src.wrapping_add(1);
        dst = dst.wrapping_add(1);
    }
    mem.w8(dst, 0);
}

/// `SndIop_BuildSharedBlock` 0x2db738
pub fn snd_iop_build_shared_block<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    let base = G_IOP_SHARED_BUF_UNCACHED;
    mem.w32(G_SND_IOP.wrapping_add(0xad4), base);
    cb.call(mem, FN_MEMSET, base, 0, 0x2c00, 0);

    let soft_sr = mem.r16(G_SND.wrapping_add(0x26)) as i32;
    let samples = (soft_sr << 9) / 0xbb80i32;

    mem.w16(G_SND_IOP.wrapping_add(0xad2), 0);
    mem.w32(base, 0);

    // Header section (type 0): 4B type + 0xc payload (ptr stored at gSndIop+0x158)
    let mut off = 4u16;
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    mem.w32(G_SND_IOP.wrapping_add(0x158), base.wrapping_add(off as u32));
    off = off.wrapping_add(0x0c);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);

    // Section 3: shared voice/reverb block (0x250 bytes, padded to 16B)
    mem.w32(base.wrapping_add(off as u32), 3);
    off = off.wrapping_add(4);
    let sec3_len_addr = base.wrapping_add(off as u32);
    off = off.wrapping_add(4);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    mem.w32(G_SND_IOP.wrapping_add(0x154), base.wrapping_add(off as u32));
    mem.w32(sec3_len_addr, 0x250);
    off = off.wrapping_add(0x250);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    while (off & 0xf) != 0 {
        off = off.wrapping_add(1);
        mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
        let cur = mem.r32(sec3_len_addr).wrapping_add(1);
        mem.w32(sec3_len_addr, cur);
    }

    // Optional section 2: soft reverb pause/input buffer when gSnd+0x37 != 0
    if mem.r8(G_SND.wrapping_add(0x37)) != 0 {
        mem.w32(base.wrapping_add(off as u32), 2);
        off = off.wrapping_add(0x10);
        mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
        cb.call(
            mem,
            FN_SOFTREVERB_SET_PAUSED,
            base.wrapping_add(off as u32),
            0,
            0,
            0,
        );
        off = off.wrapping_add((samples << 2) as u16);
        mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    }

    // Section 1: PCM mix output channels
    mem.w32(base.wrapping_add(off as u32), 1);
    off = off.wrapping_add(4);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    let sec1_len_addr = base.wrapping_add(off as u32);
    off = off.wrapping_add(0x0c);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    let ch_cnt = (mem.r8(G_SND.wrapping_add(0x3b)) as u32)
        .wrapping_add(mem.r8(G_SND.wrapping_add(0x3c)) as u32);
    let ch_bytes = (samples << 1) as u32;
    for k in 0..ch_cnt {
        let ptr = base.wrapping_add((off as u32).wrapping_add(k.wrapping_mul(ch_bytes)));
        mem.w32(G_SND_IOP.wrapping_add(0xadc).wrapping_add(k << 2), ptr);
    }
    let mut pcm_bytes = (samples as u32).wrapping_mul(ch_cnt << 1) as u16;
    mem.w16(sec1_len_addr, pcm_bytes);
    if mem.r8(G_SND.wrapping_add(0x3b)) == 1 {
        let ptr1 = base.wrapping_add((off as u32).wrapping_add(ch_bytes));
        mem.w32(G_SND_IOP.wrapping_add(0xae0), ptr1);
        pcm_bytes = pcm_bytes.wrapping_add(ch_bytes as u16);
        mem.w16(sec1_len_addr, pcm_bytes);
    }
    off = off.wrapping_add(pcm_bytes);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);

    // Section 4: FX bus config block (0x2c bytes)
    mem.w32(base.wrapping_add(off as u32), 4);
    off = off.wrapping_add(4);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    mem.w32(G_SND_IOP.wrapping_add(0xb1c), base.wrapping_add(off as u32));
    off = off.wrapping_add(0x2c);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);

    // Optional section 5: DTS output buffer (0x800 bytes) when gSnd+0x3d & 2 != 0
    if (mem.r8(G_SND.wrapping_add(0x3d)) & 2) != 0 {
        mem.w32(base.wrapping_add(off as u32), 5);
        off = off.wrapping_add(4);
        let dts_ptr = base.wrapping_add((off.wrapping_add(0x0c)) as u32);
        off = off.wrapping_add(0x80c);
        mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
        mem.w32(G_SND_IOP.wrapping_add(0xb10), dts_ptr);
    }

    // Section 6 (tail tag) + Section 7 (end marker)
    mem.w32(base.wrapping_add(off as u32), 6);
    off = off.wrapping_add(4);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    mem.w32(G_SND_IOP.wrapping_add(0x15c), base.wrapping_add(off as u32));
    off = off.wrapping_add(0x0c);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);
    mem.w32(base.wrapping_add(off as u32), 7);
    off = off.wrapping_add(0x10);
    mem.w16(G_SND_IOP.wrapping_add(0xad2), off);

    let hdr_ptr = mem.r32(G_SND_IOP.wrapping_add(0x158));
    mem.w32(hdr_ptr.wrapping_add(4), off as u32);
    mem.w32(G_SND_IOP.wrapping_add(0xb20), G_IOP_SHARED_BUF);
    mem.w32(G_SND_IOP.wrapping_add(0xb2c), 0);
    mem.w32(G_SND_IOP.wrapping_add(0xb28), off as u32);
}

/// One iteration of `SND_MixThread` 0x2dbab8 (an infinite `WaitSema` loop on the EE).
pub fn snd_mix_thread_step<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    let sema = mem.r32(G_SND_IOP.wrapping_add(0xac8));
    cb.call(mem, FN_WAIT_SEMA, sema, 0, 0, 0);
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) == 0 {
        return;
    }
    cb.call(mem, FN_SND_SEMA_LOCK, 0, 0, 0, 0);
    let pre_cb = mem.r32(G_SND.wrapping_add(0x2a4));
    if pre_cb != 0 {
        cb.call(mem, pre_cb, 0, 0, 0, 0);
    }
    cb.call(mem, FN_SND_RUN_TICKS, 0x5e, 0, 0, 0);
    snd_voice_reap_finished(mem, cb);
    let mix_samples = mem.r16(G_SND_IOP.wrapping_add(0xad0)) as i16 as i32;
    cb.call(
        mem,
        FN_SOFTMIX_MIX,
        G_SND_IOP.wrapping_add(0xadc),
        mix_samples,
        0,
        0,
    );
    if (mem.r8(G_SND.wrapping_add(0x3d)) & 2) != 0 {
        if mem.r16(G_SND_IOP.wrapping_add(0xace)) != 0 {
            cb.call(mem, FN_SND_SAVE_SCRATCHPAD, 0, 0, 0, 0);
        }
        cb.call(mem, FN_VU0_SAVE_REGS, G_VU0_SAVE_BUF, 0, 0, 0);
        let dts_fn = mem.r32(G_DTS_ENCODE_FN);
        let dts_out = mem.r32(G_SND_IOP.wrapping_add(0xb10));
        let dts_spr = mem.r32(G_SND_IOP.wrapping_add(0xb18));
        cb.call(
            mem,
            dts_fn,
            G_SND_IOP.wrapping_add(0xaf8),
            dts_out as i32,
            dts_spr,
            0,
        );
        cb.call(mem, FN_VU0_RESTORE_REGS, G_VU0_SAVE_BUF, 0, 0, 0);
        if mem.r16(G_SND_IOP.wrapping_add(0xace)) != 0 {
            cb.call(mem, FN_SND_RESTORE_SCRATCHPAD, 0, 0, 0, 0);
        }
    } else if mem.r8(G_SND.wrapping_add(0x3b)) == 1 {
        let dst = mem.r32(G_SND_IOP.wrapping_add(0xae0));
        let src = mem.r32(G_SND_IOP.wrapping_add(0xadc));
        let bytes = ((mem.r16(G_SND_IOP.wrapping_add(0xad0)) as i16 as i32) << 1) as u32;
        cb.call(mem, FN_SND_MEM_COPY, dst, src as i32, bytes, 0);
    }

    let frame = mem.r32(G_SND.wrapping_add(0x2ac));
    let hdr_ptr = mem.r32(G_SND_IOP.wrapping_add(0x158));
    mem.w32(hdr_ptr, frame);
    let tail_ptr = mem.r32(G_SND_IOP.wrapping_add(0x15c));
    let frame2 = mem.r32(G_SND.wrapping_add(0x2ac));
    mem.w32(tail_ptr, frame2);
    cb.call(mem, FN_FLUSH_CACHE, 0, 0, 0, 0);
    cb.call(mem, FN_SIF_SET_DMA, G_SND_IOP.wrapping_add(0xb20), 1, 0, 0);

    let post_cb = mem.r32(G_SND.wrapping_add(0x2a8));
    if post_cb != 0 {
        cb.call(mem, post_cb, 0, 0, 0, 0);
    }
    cb.call(mem, FN_SND_SEMA_UNLOCK, 0, 0, 0, 0);
}

fn read_cstr<M: SndMem>(mem: &M, mut addr: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = mem.r8(addr);
        if b == 0 {
            break;
        }
        out.push(b);
        addr = addr.wrapping_add(1);
    }
    out
}

/// `SND_LoadIopDriver` 0x2dbc10
pub fn snd_load_iop_driver<M: SndMem, C: IopCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    mem.w16(G_SND_IOP.wrapping_add(0xace), 0);
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);

    let spu_blocks = (mem.r16(G_SND.wrapping_add(0x24)) as u32) << 2;
    let tbl_ptr = cb.call(mem, FN_SNDMEM_ALLOC, spu_blocks, 0, 0, 0) as u32;
    mem.w32(G_SND_IOP.wrapping_add(0xac0), tbl_ptr);

    let soft_sr = mem.r16(G_SND.wrapping_add(0x26));
    let mix_samples = if soft_sr == 0x5dc0 {
        0x100u16
    } else if soft_sr == 0x8ca0 {
        0x180u16
    } else {
        0x200u16
    };
    mem.w16(G_SND_IOP.wrapping_add(0xad0), mix_samples);
    snd_iop_build_shared_block(mem, cb);

    if (mem.r8(G_SND.wrapping_add(0x3d)) & 2) != 0 {
        let dts_mode = if mem.r8(G_SND.wrapping_add(0x3b)) == 5 {
            2u32
        } else {
            1u32
        };
        let opt = mem.r8(G_SND.wrapping_add(0x3e)) as u32;
        let get_sz_fn = mem.r32(G_DTS_GET_WORK_SIZE_FN);
        let (work_sz, spr_sz) = cb.dts_get_work_size(mem, get_sz_fn, dts_mode, opt);

        let user_spr = mem.r32(G_SND.wrapping_add(0x54));
        let user_spr_sz = mem.r32(G_SND.wrapping_add(0x58));
        if user_spr != 0 && (spr_sz as i32) < (user_spr_sz as i32) {
            let work_ptr = cb.call(mem, FN_SNDMEM_ALLOC, work_sz, 0, 0, 0) as u32;
            mem.w32(G_SND_IOP.wrapping_add(0xb14), work_ptr);
            mem.w16(G_SND_IOP.wrapping_add(0xace), spr_sz as u16);
            mem.w32(
                G_SND_IOP.wrapping_add(0xb18),
                mem.r32(G_SND.wrapping_add(0x54)),
            );
        } else {
            let work_ptr =
                cb.call(mem, FN_SNDMEM_ALLOC, work_sz.wrapping_add(spr_sz), 0, 0, 0) as u32;
            mem.w32(G_SND_IOP.wrapping_add(0xb14), work_ptr);
            mem.w32(
                G_SND_IOP.wrapping_add(0xb18),
                work_ptr.wrapping_add(work_sz),
            );
        }

        let dts_mode2 = if mem.r8(G_SND.wrapping_add(0x3b)) == 5 {
            2u32
        } else {
            1u32
        };
        let opt2 = mem.r8(G_SND.wrapping_add(0x3e)) as u32;
        let init_fn = mem.r32(G_DTS_INIT_FN);
        let work_ptr = mem.r32(G_SND_IOP.wrapping_add(0xb14));
        cb.call(mem, init_fn, dts_mode2, opt2 as i32, work_ptr, 0);

        let total_ch = (mem.r8(G_SND.wrapping_add(0x3b)) as u32)
            .wrapping_add(mem.r8(G_SND.wrapping_add(0x3c)) as u32);
        let ring_sz = total_ch << 10;
        let ring_ptr = cb.call(mem, FN_SNDMEM_ALLOC, ring_sz, 0, 0, 0) as u32;
        mem.w32(G_SND_IOP.wrapping_add(0xaf4), ring_ptr);
        cb.call(mem, FN_MEMSET, ring_ptr, 0, ring_sz, 0);

        let rp = mem.r32(G_SND_IOP.wrapping_add(0xaf4));
        if mem.r8(G_SND.wrapping_add(0x3b)) == 4 {
            mem.w32(G_SND_IOP.wrapping_add(0xafc), rp);
            mem.w32(G_SND_IOP.wrapping_add(0xb04), rp.wrapping_add(0x400));
            mem.w32(G_SND_IOP.wrapping_add(0xb00), rp.wrapping_add(0x800));
            mem.w32(G_SND_IOP.wrapping_add(0xaf8), rp.wrapping_add(0xc00));
        } else {
            mem.w32(G_SND_IOP.wrapping_add(0xaf8), rp);
            mem.w32(G_SND_IOP.wrapping_add(0xb00), rp.wrapping_add(0x400));
            mem.w32(G_SND_IOP.wrapping_add(0xb08), rp.wrapping_add(0x800));
            mem.w32(G_SND_IOP.wrapping_add(0xb04), rp.wrapping_add(0xc00));
            mem.w32(G_SND_IOP.wrapping_add(0xafc), rp.wrapping_add(0x1000));
            mem.w32(G_SND_IOP.wrapping_add(0xb0c), rp.wrapping_add(0x1400));
        }
    }

    let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
    mem.w8(shared.wrapping_add(0x0b), mem.r8(G_SND.wrapping_add(0x24c)));
    let shared2 = mem.r32(G_SND_IOP.wrapping_add(0x154));
    mem.w8(shared2.wrapping_add(0x0c), mem.r8(G_SND.wrapping_add(0x36)));
    mem.w16(G_SND_IOP.wrapping_add(0xaba), 0x141);
    mem.w16(G_SND_IOP.wrapping_add(0xabc), 0x8000);
    let spr_save_sz = mem.r16(G_SND_IOP.wrapping_add(0xace)) as u32;
    if spr_save_sz != 0 {
        let save_ptr = cb.call(mem, FN_SNDMEM_ALLOC, spr_save_sz.wrapping_add(0x10), 0, 0, 0) as u32;
        mem.w32(G_SND_IOP.wrapping_add(0xb58), save_ptr);
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);

    if mem.r32(G_IOP_DRIVER_LOADED) == 0 {
        mem.w32(G_MIX_SEMA_PARAM.wrapping_add(4), 1);
        mem.w32(G_MIX_SEMA_PARAM.wrapping_add(8), 0);
        let sema_id = cb.call(mem, FN_CREATE_SEMA, G_MIX_SEMA_PARAM, 0, 0, 0) as u32;
        mem.w32(G_SND_IOP.wrapping_add(0xac8), sema_id);
        cb.call(mem, FN_SIF_INIT_RPC, 0, 0, 0, 0);
        cb.call(mem, FN_SIF_INIT_IOP_HEAP, 0, 0, 0, 0);
    }

    if mem.r8(G_SND.wrapping_add(0x33)) != 0 {
        if mem.r32(G_IOP_DRIVER_LOADED) == 0 {
            let mut p1 = read_cstr(mem, mem.r32(G_SND.wrapping_add(0x5c)));
            p1.extend_from_slice(&read_cstr(mem, STR_LIBSD_IRX));
            let r1 = cb.sif_load_module(mem, &p1, 0, 0);
            if r1 < 0 {
                let p1_fb = read_cstr(mem, STR_HOST_LIBSD_IRX);
                if cb.sif_load_module(mem, &p1_fb, 0, 0) < 0 {
                    return -1;
                }
            }
            let mut p2 = read_cstr(mem, mem.r32(G_SND.wrapping_add(0x5c)));
            p2.extend_from_slice(&read_cstr(mem, STR_SNDDRV_IRX));
            let r2 = cb.sif_load_module(mem, &p2, 0, 0);
            if r2 < 0 {
                let p2_fb = read_cstr(mem, STR_HOST_SNDDRV_IRX);
                if cb.sif_load_module(mem, &p2_fb, 0, 0) < 0 {
                    return -1;
                }
            }
        }
    }

    // Only runs when gIopDriverLoaded == 0 (the branch at 0x2dbeb8 skips directly to 0x2dc064 if already loaded)
    if mem.r32(G_IOP_DRIVER_LOADED) == 0 {
        let iop_buf = cb.call(mem, FN_SIF_ALLOC_IOP_HEAP, 0x1000, 0, 0, 0) as u32;
        mem.w32(G_SND_IOP.wrapping_add(0x32c), iop_buf);
        mem.w32(G_SND_IOP.wrapping_add(0x334), 0);

        if mem.r32(G_IOP_DRIVER_LOADED) == 0 {
            mem.w32(G_MIX_THREAD_PARAM.wrapping_add(0x04), FN_SND_MIX_THREAD);
            mem.w32(G_MIX_THREAD_PARAM.wrapping_add(0x08), G_MIX_THREAD_STACK);
            mem.w32(G_MIX_THREAD_PARAM.wrapping_add(0x0c), 0x2000);
            mem.w32(G_MIX_THREAD_PARAM.wrapping_add(0x10), G_EE_GP);
            mem.w32(G_MIX_THREAD_PARAM.wrapping_add(0x14), 6);
            mem.w32(G_MIX_THREAD_PARAM.wrapping_add(0x20), 0);
            let tid = cb.call(mem, FN_CREATE_THREAD, G_MIX_THREAD_PARAM, 0, 0, 0) as u32;
            mem.w32(G_MIX_THREAD_ID, tid);
            cb.call(mem, FN_START_THREAD, tid, 0, 0, 0);
            let cur_tid = cb.call(mem, FN_GET_THREAD_ID, 0, 0, 0, 0) as u32;
            cb.call(mem, FN_CHANGE_THREAD_PRIORITY, cur_tid, 0x64, 0, 0);
        }
    }

    let fx_flags = ((mem.r8(G_SND_IOP.wrapping_add(0xacc)) | 0x40) as i8) as i32;
    let fx_mode = mem.r32(G_SND.wrapping_add(0x248)) as i32;
    cb.call(mem, FN_FXBUS_APPLY, fx_flags as u32, fx_mode, 0, 0);

    let n_masks = mem.r8(G_SND.wrapping_add(0x3f)) as i32;
    let mut need_softmix = false;
    for k in 0..n_masks {
        if (mem.r16(G_SND.wrapping_add(0x40).wrapping_add((k as u32) << 1)) & 4) != 0 {
            need_softmix = true;
            break;
        }
    }
    if need_softmix {
        let sr = mem.r16(G_SND.wrapping_add(0x26)) as u32;
        let voices = mem.r8(G_SND.wrapping_add(0x2a));
        let ch = mem
            .r8(G_SND.wrapping_add(0x3b))
            .wrapping_add(mem.r8(G_SND.wrapping_add(0x3c)));
        cb.softmix_init(mem, sr, voices, ch, FN_SOFTVOICE_ON_END);
    }

    if mem.r32(G_IOP_DRIVER_LOADED) == 0 {
        cb.call(mem, FN_SIF_SET_CMD_BUFFER, G_SIF_CMD_BUF, 0x10, 0, 0);
        cb.call(
            mem,
            FN_SIF_ADD_CMD_HANDLER,
            1,
            FN_SND_ON_IOP_REPLY as i32,
            G_SIF_CMD_DATA,
            0,
        );
        loop {
            let rc = cb.call(
                mem,
                FN_SIF_BIND_RPC,
                G_SND_IOP.wrapping_add(0x14),
                0x0053_4e44,
                0,
                0,
            );
            if rc < 0 {
                return -1;
            }
            if mem.r32(G_SND_IOP.wrapping_add(0x38)) != 0 {
                break;
            }
        }
    }

    mem.w32(G_IOP_INIT_BUF, 0x0007_2300);
    mem.w32(G_IOP_INIT_BUF.wrapping_add(4), G_SND_IOP.wrapping_add(0x40));
    mem.w32(
        G_IOP_INIT_BUF.wrapping_add(8),
        mem.r32(G_SND_IOP.wrapping_add(0xaf4)),
    );
    mem.w16(
        G_IOP_INIT_BUF.wrapping_add(0x0c),
        mem.r16(G_SND.wrapping_add(0x26)),
    );
    mem.w16(
        G_IOP_INIT_BUF.wrapping_add(0x0e),
        mem.r16(G_SND.wrapping_add(0x28)),
    );
    let ch_mode = mem.r8(G_SND.wrapping_add(0x3b));
    mem.w8(
        G_IOP_INIT_BUF.wrapping_add(0x10),
        if ch_mode < 4 { 0 } else { ch_mode },
    );
    mem.w8(
        G_IOP_INIT_BUF.wrapping_add(0x11),
        mem.r8(G_SND.wrapping_add(0x3c)),
    );
    mem.w8(
        G_IOP_INIT_BUF.wrapping_add(0x12),
        mem.r8(G_SND.wrapping_add(0x2b)),
    );
    snd_iop_rpc(mem, cb, 0, G_IOP_INIT_BUF, 0x14);
    mem.w32(G_IOP_DRIVER_LOADED, 1);
    0
}

/// `SND_StopDriver` 0x2dc1f0
pub fn snd_stop_driver<M: SndMem, C: IopCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    while mem.r8(G_SND.wrapping_add(0x1db)) != 0 {
        cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    }
    let apply_fn = mem.r32(G_SND_IOP.wrapping_add(0xac4));
    if apply_fn != 0 {
        cb.call(mem, apply_fn, 0x50, 0, 0, 0);
    }
    let target_tick = mem.r32(G_SND.wrapping_add(0x1e4)).wrapping_add(10);
    while mem.r32(G_SND.wrapping_add(0x1e4)) < target_tick {
        cb.call(mem, FN_SND_RUN_STREAM_TASKS, 0, 0, 0, 0);
    }
    snd_iop_rpc(mem, cb, 1, 0, 0);
    cb.call(mem, FN_SOFTREVERB_SET_PAUSED, 0, 0, 0, 0);
    mem.w8(G_SND.wrapping_add(0x1d8), 0);
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);

    let p_ring = mem.r32(G_SND_IOP.wrapping_add(0xaf4));
    if p_ring != 0 {
        cb.call(mem, FN_SNDMEM_FREE, p_ring, 0, 0, 0);
        mem.w32(G_SND_IOP.wrapping_add(0xaf4), 0);
    }
    let p_dts = mem.r32(G_SND_IOP.wrapping_add(0xb14));
    if p_dts != 0 {
        cb.call(mem, FN_SNDMEM_FREE, p_dts, 0, 0, 0);
        mem.w32(G_SND_IOP.wrapping_add(0xb14), 0);
    }
    let p_spr = mem.r32(G_SND_IOP.wrapping_add(0xb58));
    if p_spr != 0 {
        cb.call(mem, FN_SNDMEM_FREE, p_spr, 0, 0, 0);
        mem.w32(G_SND_IOP.wrapping_add(0xb58), 0);
    }
    cb.call(mem, FN_SOFTMIX_SHUTDOWN, 0, 0, 0, 0);
    let p_spu = mem.r32(G_SND_IOP.wrapping_add(0xac0));
    cb.call(mem, FN_SNDMEM_FREE, p_spu, 0, 0, 0);
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    0
}

/// `SndPan_ApplyQuadrantSigns` 0x2dd408
pub fn snd_pan_apply_quadrant_signs<M: SndMem>(
    mem: &mut M,
    angle: u32,
    p_right: u32,
    p_left: u32,
    prev_right: i32,
    prev_left: i32,
) {
    let t2: i32 = if prev_right < 0 {
        if prev_left < 0 {
            if prev_right < prev_left { 1 } else { 2 }
        } else {
            let abs_r = prev_right.wrapping_neg();
            if prev_left < abs_r { 4 } else { 3 }
        }
    } else if prev_left >= 0 {
        if prev_right < prev_left { 2 } else { 1 }
    } else {
        let abs_l = prev_left.wrapping_neg();
        if abs_l < prev_right { 4 } else { 3 }
    };

    let t5 = mem.r16(p_right);
    let mut t3 = 0i32;
    if angle.wrapping_sub(0x4000) <= 0x7fff {
        let vr = mem.r16(p_right) as i16 as i32;
        let vl = mem.r16(p_left) as i16 as i32;
        let t1 = if vr < vl { 3 } else { 4 };
        if t2 < 3 {
            t3 = 2;
            if t1 == 3 && (t2 ^ 2) == 0 {
                t3 = 1;
            }
        }
    } else {
        let vr = mem.r16(p_right) as i16 as i32;
        let vl = mem.r16(p_left) as i16 as i32;
        let t1 = if vr < vl { 2 } else { 1 };
        if t2 >= 3 {
            t3 = 2;
            if t1 == 2 && (t2 ^ 3) == 0 {
                t3 = 1;
            }
        }
    }

    if prev_right < 0 {
        mem.w16(p_right, (-(t5 as i16 as i32)) as u16);
    }
    if prev_left < 0 {
        let vl = mem.r16(p_left) as i16 as i32;
        mem.w16(p_left, vl.wrapping_neg() as u16);
    }
    if t3 == 1 {
        let vr = mem.r16(p_right) as i16 as i32;
        mem.w16(p_right, vr.wrapping_neg() as u16);
    } else if t3 == 2 {
        let vl = mem.r16(p_left) as i16 as i32;
        mem.w16(p_left, vl.wrapping_neg() as u16);
    }
}

/// `SndVoice_UpdatePan` 0x2dd560
pub fn snd_voice_update_pan<M: SndMem, C: IopCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let pan_row = G_SND_PAN_TABLE.wrapping_add((voice_idx as u32).wrapping_mul(0x14));
    let ch_mode = mem.r8(G_SND.wrapping_add(0x3b));

    if ch_mode == 1 {
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for i in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (i as u32) * 2)) as i16 as i32;
            let row = G_SND_PAN_TABLE.wrapping_add((hw.wrapping_mul(0x14)) as u32);
            mem.w16(row, 0x6000);
            mem.w16(row.wrapping_add(2), 0x6000);
        }
        if mem.r8(vrec.wrapping_add(0x23)) == 6 {
            let hw5 = mem.r16(vrec.wrapping_add(0x0e)) as i16 as i32;
            let row5 = G_SND_PAN_TABLE.wrapping_add((hw5.wrapping_mul(0x14)) as u32);
            mem.w16(row5, 0);
            mem.w16(row5.wrapping_add(2), 0);
        }
        snd_voice_update_volume(mem, cb, voice_idx);
        return;
    }

    let nch = mem.r8(vrec.wrapping_add(0x23));
    if nch == 1 {
        if mem.r8(G_SND.wrapping_add(0x3c)) != 0 {
            let off = (mem.r8(G_SND.wrapping_add(0x3b)) as u32) << 1;
            mem.w16(pan_row.wrapping_add(off), 0);
        }
        let ang = mem.r16(vrec.wrapping_add(0x1c)) as u32;
        cb.call(mem, FN_SND_GET_PAN_LEVELS, ang, pan_row as i32, 0, 0);
        let mask = mem.r16(vrec.wrapping_add(0x24));
        if (mask & 0x40) != 0 {
            let ang2 = mem.r16(vrec.wrapping_add(0x1c)) as u32;
            let prev_r = mem.r16(pan_row.wrapping_add(0x10)) as i16 as i32;
            let prev_l = mem.r16(pan_row.wrapping_add(0x12)) as i16 as i32;
            snd_pan_apply_quadrant_signs(mem, ang2, pan_row.wrapping_add(2), pan_row, prev_r, prev_l);
            let nr = mem.r16(pan_row.wrapping_add(2));
            let nl = mem.r16(pan_row);
            mem.w16(pan_row.wrapping_add(0x10), nr);
            mem.w16(pan_row.wrapping_add(0x12), nl);
        } else if mem.r8(G_SND.wrapping_add(0x3b)) == 5 && (mask & 8) != 0 {
            let tmp = cb.pan_scratch();
            let ang2 = (mem.r16(vrec.wrapping_add(0x1c)) as u32).wrapping_sub(0x8000) & 0xffff;
            cb.call(mem, FN_SND_GET_PAN_LEVELS, ang2, tmp as i32, 0, 0);
            let v4 = mem.r16(tmp.wrapping_add(4));
            let v6 = mem.r16(tmp.wrapping_add(6));
            mem.w16(pan_row.wrapping_add(8), v4);
            mem.w16(pan_row.wrapping_add(2), v6);
        }
        snd_voice_update_volume(mem, cb, voice_idx);
        return;
    }

    let mut tbl = G_PAN_TBL_DEFAULT;
    if ch_mode == 2 {
        if (mem.r16(vrec.wrapping_add(0x24)) & 0x40) != 0 {
            if nch == 6 {
                tbl = G_PAN_TBL_6CH_SURR;
            } else if nch == 4 {
                tbl = G_PAN_TBL_4CH_SURR;
            }
        } else if nch == 6 {
            tbl = G_PAN_TBL_6CH;
        } else if nch == 4 {
            tbl = G_PAN_TBL_4CH;
        }
    }

    let nch_i = mem.r8(vrec.wrapping_add(0x23)) as i32;
    for i in 0..nch_i {
        if i == 5 && mem.r8(G_SND.wrapping_add(0x3c)) != 0 {
            let out_ch = mem.r8(G_SND.wrapping_add(0x3b)) as u32;
            let hw5 = mem.r16(vrec.wrapping_add(0x0e)) as i16 as i32;
            let row5 = G_SND_PAN_TABLE.wrapping_add((hw5.wrapping_mul(0x14)) as u32);
            for k in 0..out_ch {
                mem.w16(row5.wrapping_add(k << 1), 0);
            }
            mem.w16(row5.wrapping_add(out_ch << 1), 0x7fff);
        } else {
            let hw = mem.r16(vrec.wrapping_add(4 + (i as u32) * 2)) as i16 as i32;
            let base_ang = mem.r16(vrec.wrapping_add(0x50 + (i as u32) * 2)) as u32;
            let off_ang = mem.r16(tbl.wrapping_add((i as u32) << 2)) as i16 as i32 as u32;
            let row = G_SND_PAN_TABLE.wrapping_add((hw.wrapping_mul(0x14)) as u32);
            cb.call(
                mem,
                FN_SND_GET_PAN_LEVELS,
                base_ang.wrapping_add(off_ang),
                row as i32,
                0,
                0,
            );
        }

        let total_ch = (mem.r8(G_SND.wrapping_add(0x3b)) as u32)
            .wrapping_add(mem.r8(G_SND.wrapping_add(0x3c)) as u32);
        let scale = mem.r16(tbl.wrapping_add(((i as u32) << 2) + 2)) as i16 as i32;
        for k in 0..total_ch {
            let hw = mem.r16(vrec.wrapping_add(4 + (i as u32) * 2)) as i16 as i32;
            let cell = G_SND_PAN_TABLE
                .wrapping_add((hw.wrapping_mul(0x14)) as u32)
                .wrapping_add(k << 1);
            let v = mem.r16(cell) as i16 as i32;
            mem.w16(cell, ((v.wrapping_mul(scale)) >> 15) as u16);
        }

        if (mem.r16(vrec.wrapping_add(0x24)) & 0x40) != 0 {
            let base_ang = mem.r16(vrec.wrapping_add(0x50 + (i as u32) * 2)) as u32;
            let off_ang = mem.r16(tbl.wrapping_add((i as u32) << 2)) as i16 as i32 as u32;
            let ang = base_ang.wrapping_add(off_ang);
            if ang.wrapping_sub(0x4001) < 0x7fff {
                let hw = mem.r16(vrec.wrapping_add(4 + (i as u32) * 2)) as i16 as i32;
                let cell = G_SND_PAN_TABLE.wrapping_add((hw.wrapping_mul(0x14)) as u32);
                let v = mem.r16(cell) as i16 as i32;
                mem.w16(cell, v.wrapping_neg() as u16);
            }
        }
    }

    snd_voice_update_volume(mem, cb, voice_idx);
}

/// `SndLayer_SetSampleAddr` 0x2dd990
pub fn snd_layer_set_sample_addr<M: SndMem>(
    mem: &mut M,
    layer: u32,
    base: u32,
    p_ref: u32,
) -> i32 {
    if mem.r32(p_ref) == 0 {
        let s0 = mem.r32(layer.wrapping_add(0x68));
        mem.w32(p_ref, s0);
    }
    let s0 = mem.r32(layer.wrapping_add(0x68));
    let ref_val = mem.r32(p_ref);
    let dst = mem.r32(layer.wrapping_add(0x64));
    mem.w32(dst, base.wrapping_add(s0.wrapping_sub(ref_val)));
    0
}

/// `SndVoice_Start` 0x2dd9c8
#[allow(clippy::too_many_arguments)]
pub fn snd_voice_start<M: SndMem, C: IopCall<M>>(
    mem: &mut M,
    cb: &mut C,
    layer: u32,
    sample_base: u32,
    voice_idx: i32,
    fx_a: i32,
    distort: i32,
    lp_hz: i32,
    fir_hz: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let mask = mem.r16(vrec.wrapping_add(0x24));

    if (mask & 8) != 0 {
        snd_voice_update_pitch(mem, cb, voice_idx);
        snd_voice_update_pan(mem, cb, voice_idx);
        snd_voice_update_fx_send(mem, cb, voice_idx, 0);
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let slot = G_SND_IOP
                .wrapping_add(0x344)
                .wrapping_add((hw.wrapping_mul(0x14)) as u32);
            let saddr = mem.r32(mem.r32(layer.wrapping_add(0x64)));
            mem.w32(slot, saddr);
            if ch == 1 {
                let adj = (mem.r32(vrec.wrapping_add(0x14)) << 4) / 0x1c;
                let hw1 = mem.r16(vrec.wrapping_add(6)) as i16 as i32;
                let slot1 = G_SND_IOP
                    .wrapping_add(0x344)
                    .wrapping_add((hw1.wrapping_mul(0x14)) as u32);
                let cur = mem.r32(slot1).wrapping_add(adj);
                mem.w32(slot1, cur);
            }
            let seq = mem.r32(G_SND_IOP.wrapping_add(0xad8)).wrapping_add(0x0080_0000);
            mem.w32(G_SND_IOP.wrapping_add(0xad8), seq);

            let hw_now = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let slot_val = mem.r32(
                G_SND_IOP
                    .wrapping_add(0x344)
                    .wrapping_add((hw_now.wrapping_mul(0x14)) as u32),
            );
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            mem.w32(
                shared.wrapping_add((hw_now << 3) as u32).wrapping_add(0x10),
                slot_val | seq,
            );
            mem.w32(
                G_SND_IOP.wrapping_add(0x50).wrapping_add((hw_now << 2) as u32),
                slot_val,
            );
            if mem.r8(G_SND.wrapping_add(0x3d)) == 2 {
                let seq2 = mem.r32(G_SND_IOP.wrapping_add(0xad8));
                let shared2 = mem.r32(G_SND_IOP.wrapping_add(0x154));
                mem.w32(
                    shared2
                        .wrapping_add(((hw_now + 0x18) << 3) as u32)
                        .wrapping_add(0x10),
                    slot_val | seq2,
                );
                mem.w32(
                    G_SND_IOP
                        .wrapping_add(0x50)
                        .wrapping_add(((hw_now + 0x18) << 2) as u32),
                    slot_val,
                );
            }
        }
    } else if (mask & 0x100) != 0 {
        snd_voice_update_pitch(mem, cb, voice_idx);
        snd_voice_update_pan(mem, cb, voice_idx);
        snd_voice_update_fx_send(mem, cb, voice_idx, 0);
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let s0 = mem.r32(layer.wrapping_add(0x68));
            let sch = mem.r32(layer.wrapping_add(0x68 + (ch as u32) * 4));
            let base = mem.r32(mem.r32(layer.wrapping_add(0x64)));
            let slot_val = base.wrapping_add(sch.wrapping_sub(s0));
            let slot = G_SND_IOP
                .wrapping_add(0x344)
                .wrapping_add((hw.wrapping_mul(0x14)) as u32);
            mem.w32(slot, slot_val);

            let seq = mem.r32(G_SND_IOP.wrapping_add(0xad8)).wrapping_add(0x0080_0000);
            mem.w32(G_SND_IOP.wrapping_add(0xad8), seq);

            let spu_cnt = mem.r8(G_SND.wrapping_add(0x2c)) as i32;
            let off = hw.wrapping_sub(spu_cnt);
            let shared = mem.r32(G_SND_IOP.wrapping_add(0x154));
            mem.w32(
                shared
                    .wrapping_add((off.wrapping_mul(0x0c)) as u32)
                    .wrapping_add(0x190),
                slot_val | seq,
            );
            mem.w32(G_SND_IOP.wrapping_add(0x110).wrapping_add((off << 2) as u32), 0);
        }
    } else {
        let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base_idx = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            let fmt = mem.r8(layer.wrapping_add(0x13)) as u32;
            let addr = sample_base.wrapping_add(mem.r32(layer.wrapping_add(0x68 + (ch as u32) * 4)));
            let cur_nch = mem.r8(vrec.wrapping_add(0x23)) as u32;
            let len = mem.r32(vrec.wrapping_add(0x14));
            let loop_start = mem.r32(layer.wrapping_add(0x5c));
            let loop_len = mem.r32(layer.wrapping_add(0x60));
            cb.softvoice_start(
                mem,
                hw.wrapping_sub(base_idx) as u32,
                fmt,
                1,
                addr,
                0,
                cur_nch,
                len,
                loop_start,
                loop_len,
                ch as u32,
            );
        }
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_update_pitch(mem, cb, first_hw);
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_update_pan(mem, cb, first_hw);
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_update_fx_send(mem, cb, first_hw, 0);
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_set_fx_a(mem, cb, first_hw, fx_a);
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_set_distortion(mem, cb, first_hw, distort);
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_set_lowpass_hz(mem, cb, first_hw, lp_hz);
        let first_hw = mem.r16(vrec.wrapping_add(4)) as i16 as i32;
        snd_voice_set_fir_hz(mem, cb, first_hw, fir_hz);

        let nch2 = mem.r8(vrec.wrapping_add(0x23)) as i32;
        for ch in 0..nch2 {
            let hw = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
            let base_idx = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
                .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
            cb.call(
                mem,
                FN_SOFTVOICE_SET_PLAYING,
                hw.wrapping_sub(base_idx) as u32,
                0,
                0,
                0,
            );
        }
    }
    0
}

/// `SndVoice_GetPosition` 0x2dde08
pub fn snd_voice_get_position<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
) -> u32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let mask = mem.r16(vrec.wrapping_add(0x24));
    if (mask & 8) != 0 {
        let start = mem.r32(
            G_SND_IOP
                .wrapping_add(0x344)
                .wrapping_add((voice_idx.wrapping_mul(0x14)) as u32),
        );
        let cur = mem.r32(G_SND_IOP.wrapping_add(0x50).wrapping_add((voice_idx << 2) as u32));
        cur.wrapping_sub(start).wrapping_mul(0x1c) >> 4
    } else if (mask & 0x100) != 0 {
        let off = voice_idx.wrapping_sub(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
        mem.r32(G_SND_IOP.wrapping_add(0x110).wrapping_add((off << 2) as u32))
    } else {
        let base = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
            .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
        cb.call(
            mem,
            FN_SOFTVOICE_GET_POSITION,
            voice_idx.wrapping_sub(base) as u32,
            0,
            0,
            0,
        ) as u32
    }
}
