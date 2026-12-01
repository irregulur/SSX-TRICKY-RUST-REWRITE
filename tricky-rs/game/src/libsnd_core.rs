//! EA `lib-snd` timer, init/shutdown/config, tick callbacks, `SndMem` heap & `SndBank` functions (`SLUS_203.26`, row G10z6):
//! - `Fpu_RestoreRegs` `0x2cf8e8`
//! - `Timer_IrqHandler` `0x2cf9f0`, `Timer_GetTicks` `0x2cfac0`, `Timer_Delta` `0x2cfad0`,
//!   `Timer_SetAlarm` `0x2cfb18`, `Timer_WaitAlarm` `0x2cfb48`, `Timer_AlarmExpired` `0x2cfb80`
//! - `Snd_Printf` `0x2cfe90`, `SND_GetConfig` `0x2cfeb0`, `SND_SetConfig` `0x2d0080`,
//!   `SND_Init` `0x2d0260`, `SND_Shutdown` `0x2d0430`,
//!   `SND_StreamPollTask` `0x2d0520`, `SND_StartStreamPoll` `0x2d0548`,
//!   `SND_AddTickCallback` `0x2d0968`, `SND_RemoveTickCallback` `0x2d09a0`,
//!   `SND_SetSpuRange` `0x2d0a80`, `SND_GetLargestSpuFree` `0x2d0aa0`
//! - `SndMem_ClampSize` `0x2d0ac0`, `SndMem_Init` `0x2d0af0`, `SndMem_UsedPercent` `0x2d0b60`,
//!   `SndMem_Alloc` `0x2d0b98`, `SndMem_Free` `0x2d0dd0`
//! - `SndLayer_RunCallbacks` `0x2d0e98`, `SndBank_Check` `0x2d13d8`,
//!   `SndBank_GetSoundInfo` `0x2d1570`, `SndBank_FixLayerAddrs` `0x2d1680`

use crate::libsnd_alloc::{
    snd_build_pan_table, snd_set_fx_bus, snd_stop_all, AllocCall, FN_SND_PARSE_PT_LAYER,
};
use crate::libsnd_dsp::{FxCall, SndMem};
use crate::libsnd_iop::{
    snd_apply_config, snd_layer_set_sample_addr, snd_load_iop_driver, snd_set_default_config,
    snd_stop_driver, IopCall, FN_MEMSET,
};
use crate::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use crate::libsnd_streamvoice::{snd_bank_get_sound, snd_run_stream_tasks, G_SND};
use crate::libsnd_voice::{snd_delete_lock_sema, snd_init_lock_sema};
use crate::libsnd_xfer::{spumem_get_largest_free, spumem_set_range};

pub const G_TIMER_TICKS: u32 = 0x003b_ba8c; // gp - 0x7e64
pub const G_TIMER_COUNT2: u32 = 0x003b_ba90; // gp - 0x7e60
pub const G_TIMER_PERIOD: u32 = 0x003b_bab8; // gp - 0x7e38 (u16)
pub const G_TIMER_ALARM: u32 = 0x003b_babc; // gp - 0x7e34
pub const G_TIMER_LAST: u32 = 0x003b_bac0; // gp - 0x7e30

pub const G_TIMER_CALLBACKS: u32 = 0x0035_0688; // 8 fn ptrs
pub const G_SND_CFG_INITED: u32 = 0x0035_0760;
pub const G_SND_POLL_STARTED: u32 = 0x0035_0764;
pub const G_SND_AUTHOR_PTR: u32 = 0x0035_8c34; // 0x360000 - 0x73cc

pub const IO_T2_COUNT: u32 = 0x1000_0800;
pub const IO_T2_MODE: u32 = 0x1000_0810;
pub const IO_T2_COMP: u32 = 0x1000_0820;

pub const FN_SYS_ADD_POLL_TASK: u32 = 0x002c_ebe8;
pub const FN_SYS_RUN_POLL_TASKS: u32 = 0x002c_ed00;
pub const FN_FPU_SAVE_REGS: u32 = 0x002c_f7e0;
pub const FN_FPU_RESTORE_REGS: u32 = 0x002c_f8e8;
pub const FN_SND_STREAM_POLL_TASK: u32 = 0x002d_0520;
pub const FN_SND_NOOP_540: u32 = 0x002d_0540;
pub const FN_SND_TICK: u32 = 0x002d_0698;
pub const FN_SNDSOUND_PARSE_HEADER: u32 = 0x002d_60b0;
pub const FN_PRINTF: u32 = 0x002f_b578;

/// Extra host hook for 5-arg `SndSound_ParseHeader` and 3-word layer callback dispatch.
pub trait CoreCall<M: SndMem>: AllocCall<M> {
    /// `SndSound_ParseHeader` `0x2d60b0` (5 args).
    fn parse_header(&mut self, mem: &mut M, bank: u32, snd: u32, info: u32, aux: u32, flags: u32);

    /// Layer callback `cb(ev_ptr)` where `ev_ptr` holds `[kind, arg0, arg1]`.
    fn layer_cb(&mut self, mem: &mut M, fn_ptr: u32, kind: u32, arg0: u32, arg1: u32);
}

/// `Fpu_RestoreRegs` 0x2cf8e8
pub fn fpu_restore_regs<M: SndMem>(mem: &M, buf: u32, fpr: &mut [u32; 32]) {
    for (i, slot) in fpr.iter_mut().enumerate() {
        *slot = mem.r32(buf.wrapping_add((i as u32) << 3));
    }
}

/// `Timer_IrqHandler` 0x2cf9f0
pub fn timer_irq_handler<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, fpu_buf: u32) -> i32 {
    cb.call(mem, FN_FPU_SAVE_REGS, fpu_buf, 0, 0, 0);
    let period = mem.r16(G_TIMER_PERIOD) as u32;
    let comp = mem.r32(IO_T2_COMP);
    let cnt = mem.r32(IO_T2_COUNT);
    mem.w32(IO_T2_COMP, period.wrapping_add(comp).wrapping_sub(cnt));
    mem.w32(IO_T2_COUNT, 0);
    let mode = mem.r32(IO_T2_MODE) | 0x400;
    mem.w32(IO_T2_MODE, mode);
    mem.w32(G_TIMER_TICKS, mem.r32(G_TIMER_TICKS).wrapping_add(1));
    mem.w32(G_TIMER_COUNT2, mem.r32(G_TIMER_COUNT2).wrapping_add(1));
    for i in 0..8u32 {
        let f = mem.r32(G_TIMER_CALLBACKS.wrapping_add(i << 2));
        if f != 0 {
            cb.call(mem, f, 0, 0, 0, 0);
        }
    }
    cb.call(mem, FN_FPU_RESTORE_REGS, fpu_buf, 0, 0, 0);
    0
}

/// `Timer_GetTicks` 0x2cfac0
pub fn timer_get_ticks<M: SndMem>(mem: &M) -> u32 {
    mem.r32(G_TIMER_TICKS)
}

/// `Timer_Delta` 0x2cfad0
pub fn timer_delta<M: SndMem>(mem: &mut M) -> u32 {
    let prev = mem.r32(G_TIMER_LAST);
    let now = timer_get_ticks(mem);
    mem.w32(G_TIMER_LAST, now);
    now.wrapping_sub(prev)
}

/// `Timer_SetAlarm` 0x2cfb18
pub fn timer_set_alarm<M: SndMem>(mem: &mut M, ticks: u32) {
    let now = timer_get_ticks(mem);
    mem.w32(G_TIMER_ALARM, now.wrapping_add(ticks));
}

/// `Timer_AlarmExpired` 0x2cfb80
pub fn timer_alarm_expired<M: SndMem>(mem: &M) -> i32 {
    let now = timer_get_ticks(mem);
    let alarm = mem.r32(G_TIMER_ALARM);
    if (now.wrapping_sub(alarm) as i32) >= 0 {
        1
    } else {
        0
    }
}

/// `Timer_WaitAlarm` 0x2cfb48
pub fn timer_wait_alarm<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    while timer_alarm_expired(mem) == 0 {
        cb.call(mem, FN_SYS_RUN_POLL_TASKS, 0, 0, 0, 0);
    }
}

/// `Snd_Printf` 0x2cfe90
pub fn snd_printf<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    _level: u32,
    msg: u32,
) -> i32 {
    cb.call(mem, FN_PRINTF, msg, 0, 0, 0)
}

/// `SND_GetConfig` 0x2cfeb0
pub fn snd_get_config<M: SndMem>(mem: &mut M, out: u32) -> i32 {
    let mut rc = 0i32;
    if mem.r32(G_SND_CFG_INITED) == 0 {
        rc = snd_set_default_config(mem);
        mem.w32(G_SND_CFG_INITED, 1);
        mem.w16(G_SND.wrapping_add(0x24), 0x10);
        for i in 0..0xd0u32 {
            let b = mem.r8(G_SND.wrapping_add(0x20).wrapping_add(i));
            mem.w8(G_SND.wrapping_add(0x108).wrapping_add(i), b);
        }
    }
    for i in 0..0x108u32 {
        let b = mem.r8(G_SND.wrapping_add(i));
        mem.w8(out.wrapping_add(i), b);
    }
    rc
}

/// `SND_SetConfig` 0x2d0080
pub fn snd_set_config<M: SndMem, C: IopCall<M>>(mem: &mut M, cb: &mut C, cfg: u32) -> i32 {
    for i in 0..0xd0u32 {
        let b = mem.r8(cfg.wrapping_add(0x20).wrapping_add(i));
        mem.w8(G_SND.wrapping_add(0x20).wrapping_add(i), b);
    }
    for i in 0..0x18u32 {
        let b = mem.r8(cfg.wrapping_add(0xf0).wrapping_add(i));
        mem.w8(G_SND.wrapping_add(0xf0).wrapping_add(i), b);
    }
    snd_apply_config(mem, cb);
    for i in 0..0xd0u32 {
        let b = mem.r8(G_SND.wrapping_add(0x20).wrapping_add(i));
        mem.w8(G_SND.wrapping_add(0x108).wrapping_add(i), b);
    }
    0
}

/// `SND_Init` 0x2d0260
pub fn snd_init<M: SndMem, C: IopCall<M>>(
    mem: &mut M,
    cb: &mut C,
    pool: u32,
    pool_size: u32,
) -> i32 {
    let author_ptr = mem.r32(G_SND_AUTHOR_PTR);
    mem.w8(author_ptr, b'S');
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) != 0 {
        return 0;
    }
    cb.call(mem, FN_MEMSET, pool, 0, pool_size, 0);
    snd_mem_init(mem, pool, pool_size);
    if (mem.r16(G_SND.wrapping_add(0x1e0)) as i16) == 0 {
        let rc = snd_get_config(mem, G_SND);
        if rc < 0 {
            return rc;
        }
        snd_set_config(mem, cb, G_SND);
    }
    snd_init_lock_sema(mem, cb);
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let voice_cnt = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
    let voices = snd_mem_alloc(mem, (voice_cnt.wrapping_mul(0x88)) as u32);
    mem.w32(G_SND.wrapping_add(0x240), voices);
    let bank_cnt = mem.r16(G_SND.wrapping_add(0x24)) as u32;
    let banks = snd_mem_alloc(mem, bank_cnt << 4);
    mem.w32(G_SND.wrapping_add(0x244), banks);
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);

    if mem.r32(G_SND.wrapping_add(0x1e8)) == 0 {
        mem.w32(G_SND.wrapping_add(0x1e8), FN_SND_TICK);
    }
    mem.w32(G_SND.wrapping_add(0x2ac), 0);
    mem.w8(G_SND.wrapping_add(0x1d9), 0x7f);
    mem.w32(G_SND.wrapping_add(0x1e4), 0);
    mem.w8(G_SND.wrapping_add(0x1de), 0);
    mem.w8(G_SND.wrapping_add(0x1dc), 0);
    mem.w8(G_SND.wrapping_add(0x1dd), 0);

    let rc = snd_load_iop_driver(mem, cb);
    if rc < 0 {
        snd_stop_driver(mem, cb);
        snd_delete_lock_sema(mem, cb);
        return rc;
    }

    mem.w8(G_SND.wrapping_add(0x1d8), 1);
    let (a0, a1) = if mem.r8(G_SND.wrapping_add(0x3b)) == 2 {
        (0xc000u16, 0x4000u16)
    } else {
        (0xe000u16, 0x2000u16)
    };
    mem.w16(G_SND.wrapping_add(0x268), a0);
    mem.w16(G_SND.wrapping_add(0x26a), a1);
    mem.w16(G_SND.wrapping_add(0x274), 0xd555);
    mem.w16(G_SND.wrapping_add(0x276), 0x2aaa);
    mem.w16(G_SND.wrapping_add(0x278), 0x8000);
    mem.w16(G_SND.wrapping_add(0x280), 0xe000);
    mem.w16(G_SND.wrapping_add(0x282), 0x2000);
    mem.w16(G_SND.wrapping_add(0x284), 0xa000);
    mem.w16(G_SND.wrapping_add(0x286), 0x6000);
    mem.w16(G_SND.wrapping_add(0x28c), 0xe000);
    mem.w16(G_SND.wrapping_add(0x28e), 0x0000);
    mem.w16(G_SND.wrapping_add(0x290), 0x2000);
    mem.w16(G_SND.wrapping_add(0x292), 0xa000);
    mem.w16(G_SND.wrapping_add(0x294), 0x6000);
    mem.w16(G_SND.wrapping_add(0x298), 0xe000);
    mem.w16(G_SND.wrapping_add(0x29a), 0x0000);
    mem.w16(G_SND.wrapping_add(0x29c), 0x2000);
    mem.w16(G_SND.wrapping_add(0x29e), 0xa000);
    mem.w16(G_SND.wrapping_add(0x2a0), 0x6000);
    mem.w16(G_SND.wrapping_add(0x2a2), 0x0000);
    snd_build_pan_table(mem);
    0
}

/// `SND_Shutdown` 0x2d0430
pub fn snd_shutdown<M: SndMem, C: IopCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    snd_set_fx_bus(mem, cb, 0, 0, 0, u32::MAX, u32::MAX);
    for off in [0x22cu32, 0x238, 0x23c, 0x234] {
        let f = mem.r32(G_SND.wrapping_add(off));
        if f != 0 {
            cb.call(mem, f, 0, 0, 0, 0);
        }
    }
    snd_stop_all(mem, cb);
    let f_bank = mem.r32(G_SND.wrapping_add(0x230));
    if f_bank != 0 {
        cb.call(mem, f_bank, u32::MAX, 0, 0, 0);
    }
    snd_stop_driver(mem, cb);
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    snd_mem_free(mem, voices);
    let banks = mem.r32(G_SND.wrapping_add(0x244));
    snd_mem_free(mem, banks);
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    mem.w8(G_SND.wrapping_add(0x1d8), 0);
    snd_delete_lock_sema(mem, cb);
    snd_mem_used_percent(mem)
}

/// `SND_StreamPollTask` 0x2d0520
pub fn snd_stream_poll_task<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    snd_run_stream_tasks(mem, cb);
    0
}

/// `SND_StartStreamPoll` 0x2d0548
pub fn snd_start_stream_poll<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    mem.w32(G_SND.wrapping_add(0xfc), FN_SND_NOOP_540);
    if mem.r32(G_SND_POLL_STARTED) == 0 {
        cb.call(mem, FN_SYS_ADD_POLL_TASK, FN_SND_STREAM_POLL_TASK, 0, 1, 0);
        mem.w32(G_SND_POLL_STARTED, 1);
    }
    0
}

/// `SND_AddTickCallback` 0x2d0968
pub fn snd_add_tick_callback<M: SndMem>(mem: &mut M, func: u32) {
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) == 0 {
        return;
    }
    let idx = mem.r8(G_SND.wrapping_add(0x1dc)) as i8 as i32;
    mem.w32(G_SND.wrapping_add(0x1ec).wrapping_add((idx << 2) as u32), func);
    let next = mem.r8(G_SND.wrapping_add(0x1dc)).wrapping_add(1);
    mem.w8(G_SND.wrapping_add(0x1dc), next);
}

/// `SND_RemoveTickCallback` 0x2d09a0
pub fn snd_remove_tick_callback<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, func: u32) {
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) == 0 {
        return;
    }
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let cnt = mem.r8(G_SND.wrapping_add(0x1dc)) as i8 as i32;
    let mut i = 0i32;
    while i < cnt {
        let slot = G_SND.wrapping_add(0x1ec).wrapping_add((i << 2) as u32);
        if mem.r32(slot) == func {
            let new_cnt = mem.r8(G_SND.wrapping_add(0x1dc)).wrapping_sub(1);
            mem.w8(G_SND.wrapping_add(0x1dc), new_cnt);
            let mut j = i;
            while j < (new_cnt as i8 as i32) {
                let cur = G_SND.wrapping_add(0x1ec).wrapping_add((j << 2) as u32);
                let next_v = mem.r32(cur.wrapping_add(4));
                mem.w32(cur, next_v);
                j += 1;
            }
            break;
        }
        i += 1;
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
}

/// `SND_SetSpuRange` 0x2d0a80
pub fn snd_set_spu_range<M: SndMem>(mem: &mut M, start: u32, end: u32) -> i32 {
    spumem_set_range(mem, start as i32, end as i32)
}

/// `SND_GetLargestSpuFree` 0x2d0aa0
pub fn snd_get_largest_spu_free<M: SndMem>(mem: &mut M, out_start: u32, scratch: u32) -> u32 {
    spumem_get_largest_free(mem, out_start, scratch)
}

/// `SndMem_ClampSize` 0x2d0ac0
pub fn snd_mem_clamp_size<M: SndMem>(mem: &mut M, p_off: u32, p_sz: u32) {
    let off = mem.r32(p_off);
    let hdr = mem.r32(G_SND.wrapping_add(0x258));
    let avail = mem.r32(hdr.wrapping_add(0x0c));
    let sz = mem.r32(p_sz);
    if off.wrapping_add(sz) > avail {
        mem.w32(p_sz, avail.wrapping_sub(off));
    }
}

/// `SndMem_Init` 0x2d0af0
pub fn snd_mem_init<M: SndMem>(mem: &mut M, pool: u32, size: u32) {
    mem.w32(G_SND.wrapping_add(0x258), pool);
    mem.w32(pool.wrapping_add(8), size);
    mem.w32(pool.wrapping_add(4), pool.wrapping_add(size).wrapping_sub(8));
    let aligned = pool.wrapping_add(0x18).wrapping_add(0x0f) & 0xffff_fff0;
    mem.w32(pool, aligned);
    let wm = size.wrapping_sub(0x0f);
    mem.w32(pool.wrapping_add(0x0c), wm.wrapping_sub(0x20));
    mem.w32(pool.wrapping_add(0x10), wm);
}

/// `SndMem_UsedPercent` 0x2d0b60
pub fn snd_mem_used_percent<M: SndMem>(mem: &M) -> i32 {
    let hdr = mem.r32(G_SND.wrapping_add(0x258));
    let size = mem.r32(hdr.wrapping_add(8)) as i32;
    let wm = mem.r32(hdr.wrapping_add(0x10)) as i32;
    size.wrapping_sub(wm).wrapping_mul(100) / size
}

fn clamp_pair<M: SndMem>(mem: &M, off: u32, sz: u32) -> u32 {
    let hdr = mem.r32(G_SND.wrapping_add(0x258));
    let avail = mem.r32(hdr.wrapping_add(0x0c));
    if off.wrapping_add(sz) > avail {
        avail.wrapping_sub(off)
    } else {
        sz
    }
}

/// `SndMem_Alloc` 0x2d0b98
pub fn snd_mem_alloc<M: SndMem>(mem: &mut M, req: u32) -> u32 {
    let sz = req.wrapping_add(0x0f) & 0xffff_fff0;
    let hdr = mem.r32(G_SND.wrapping_add(0x258));
    let cnt = mem.r32(hdr.wrapping_add(0x14)) as i32;

    let mut slot = 0i32;
    let off: u32;

    if cnt == 0 {
        let gap = clamp_pair(mem, 0, mem.r32(hdr.wrapping_add(0x0c)));
        if (gap as i32) < (sz as i32) {
            return 0;
        }
        off = 0;
    } else {
        let mut found = None;
        if cnt < 0 {
            let mut s0 = 0i32;
            while s0 > cnt {
                let desc = mem.r32(hdr.wrapping_add(4));
                let cur_addr = desc.wrapping_add((s0 << 3) as u32);
                let (cand_off, cand_gap) = if s0 == 0 {
                    (0u32, mem.r32(cur_addr))
                } else {
                    let prev_addr = desc.wrapping_add(((s0 + 1) << 3) as u32);
                    let prev_end = mem.r32(prev_addr).wrapping_add(mem.r32(prev_addr.wrapping_add(4)));
                    (prev_end, mem.r32(cur_addr).wrapping_sub(prev_end))
                };
                let clamped = clamp_pair(mem, cand_off, cand_gap);
                if (clamped as i32) >= (sz as i32) {
                    let mut k = cnt;
                    while k < s0 {
                        let d = mem.r32(hdr.wrapping_add(4));
                        let dst = d.wrapping_add((k << 3) as u32);
                        let w0 = mem.r32(dst.wrapping_add(8));
                        let w1 = mem.r32(dst.wrapping_add(12));
                        mem.w32(dst, w0);
                        mem.w32(dst.wrapping_add(4), w1);
                        k += 1;
                    }
                    slot = s0;
                    found = Some(cand_off);
                    break;
                }
                s0 -= 1;
            }
            if found.is_none() {
                slot = s0;
            }
        }
        if let Some(o) = found {
            off = o;
        } else {
            let desc = mem.r32(hdr.wrapping_add(4));
            let prev_addr = desc.wrapping_add(((slot + 1) << 3) as u32);
            let cand_off = mem.r32(prev_addr).wrapping_add(mem.r32(prev_addr.wrapping_add(4)));
            let cand_gap = mem.r32(hdr.wrapping_add(0x0c)).wrapping_sub(cand_off);
            let clamped = clamp_pair(mem, cand_off, cand_gap);
            if (clamped as i32) < (sz as i32) {
                return 0;
            }
            off = cand_off;
        }
    }

    let desc = mem.r32(hdr.wrapping_add(4));
    let entry = desc.wrapping_add((slot << 3) as u32);
    mem.w32(entry, off);
    mem.w32(entry.wrapping_add(4), sz);

    let new_cnt = (mem.r32(hdr.wrapping_add(0x14)) as i32).wrapping_sub(1);
    mem.w32(hdr.wrapping_add(0x14), new_cnt as u32);
    let new_avail = mem.r32(hdr.wrapping_add(0x0c)).wrapping_sub(8);
    mem.w32(hdr.wrapping_add(0x0c), new_avail);

    let rem = new_avail.wrapping_sub(off.wrapping_add(sz)) as i32;
    let wm = mem.r32(hdr.wrapping_add(0x10)) as i32;
    if rem < wm {
        mem.w32(hdr.wrapping_add(0x10), rem as u32);
    }
    mem.r32(hdr).wrapping_add(off)
}

/// `SndMem_Free` 0x2d0dd0
pub fn snd_mem_free<M: SndMem>(mem: &mut M, ptr: u32) {
    let hdr = mem.r32(G_SND.wrapping_add(0x258));
    let base = mem.r32(hdr);
    let cnt = mem.r32(hdr.wrapping_add(0x14)) as i32;
    if cnt >= 0 {
        return;
    }
    let rel = ptr.wrapping_sub(base);
    let mut idx = 0i32;
    while idx > cnt {
        let desc = mem.r32(hdr.wrapping_add(4));
        let entry = desc.wrapping_add((idx << 3) as u32);
        if mem.r32(entry) == rel {
            let new_cnt = (mem.r32(hdr.wrapping_add(0x14)) as i32).wrapping_add(1);
            mem.w32(hdr.wrapping_add(0x14), new_cnt as u32);
            let new_avail = mem.r32(hdr.wrapping_add(0x0c)).wrapping_add(8);
            mem.w32(hdr.wrapping_add(0x0c), new_avail);
            while idx > new_cnt {
                let d = mem.r32(hdr.wrapping_add(4));
                let dst = d.wrapping_add((idx << 3) as u32);
                let w0 = mem.r32(dst.wrapping_sub(8));
                let w1 = mem.r32(dst.wrapping_sub(4));
                mem.w32(dst, w0);
                mem.w32(dst.wrapping_add(4), w1);
                idx -= 1;
            }
            return;
        }
        idx -= 1;
    }
}

/// `SndLayer_RunCallbacks` 0x2d0e98
pub fn snd_layer_run_callbacks<M: SndMem, C: CoreCall<M>>(
    mem: &mut M,
    cb: &mut C,
    layer: u32,
    kind: u32,
) {
    while (mem.r8(layer.wrapping_add(0x17)) as i8) > 0 {
        let idx = mem.r8(layer.wrapping_add(0x17)).wrapping_sub(1);
        mem.w8(layer.wrapping_add(0x17), idx);
        let off = ((idx as i8 as i32) << 2) as u32;
        let a0 = mem.r32(layer.wrapping_add(0x34).wrapping_add(off));
        let a1 = mem.r32(layer.wrapping_add(0x44).wrapping_add(off));
        let n_cbs = mem.r8(G_SND.wrapping_add(0x1de)) as i8 as i32;
        for k in 0..n_cbs {
            let f = mem.r32(G_SND.wrapping_add(0x21c).wrapping_add((k << 2) as u32));
            cb.layer_cb(mem, f, kind, a0, a1);
        }
    }
}

/// `SndBank_Check` 0x2d13d8
pub fn snd_bank_check<M: SndMem>(mem: &M, bank_idx: i32) -> i32 {
    if bank_idx < 0 || bank_idx >= mem.r16(G_SND.wrapping_add(0x24)) as i32 {
        return -8;
    }
    let banks = mem.r32(G_SND.wrapping_add(0x244));
    let slot = banks.wrapping_add((bank_idx << 4) as u32);
    if mem.r32(slot) == 0 {
        return -8;
    }
    if (mem.r8(slot.wrapping_add(0x0c)) as i8) == 0 {
        0
    } else {
        -0x12
    }
}

/// `SndBank_GetSoundInfo` 0x2d1570
pub fn snd_bank_get_sound_info<M: SndMem, C: CoreCall<M>>(
    mem: &mut M,
    cb: &mut C,
    bank_idx: i32,
    snd_idx: i32,
    info: u32,
    aux: u32,
    flags: u32,
) -> i32 {
    if snd_bank_check(mem, bank_idx) < 0 {
        return -8;
    }
    let banks = mem.r32(G_SND.wrapping_add(0x244));
    let bank_ptr = mem.r32(banks.wrapping_add((bank_idx << 4) as u32));
    let snd_ptr = snd_bank_get_sound(mem, bank_ptr, snd_idx);
    if snd_ptr == 0 {
        return -8;
    }
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let bank_ptr2 = mem.r32(mem.r32(G_SND.wrapping_add(0x244)).wrapping_add((bank_idx << 4) as u32));
    cb.parse_header(mem, bank_ptr2, snd_ptr, info, aux, flags);
    let n = mem.r8(info.wrapping_add(2)) as i32;
    for i in 0..n {
        let p_slot = aux.wrapping_add(0x18).wrapping_add((i << 2) as u32);
        let p = mem.r32(p_slot);
        if p != 0 {
            snd_mem_free(mem, p);
            mem.w32(p_slot, 0);
            mem.w32(p_slot.wrapping_add(0x18), 0);
        }
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    0
}

/// `SndBank_FixLayerAddrs` 0x2d1680
pub fn snd_bank_fix_layer_addrs<M: SndMem, C: CoreCall<M>>(
    mem: &mut M,
    cb: &mut C,
    mask: u32,
    bank_snd: u32,
    base: u32,
    p_ref: u32,
) -> i32 {
    let scratch = cb.alloc_scratch();
    let layer_buf = scratch;
    let pt_cur = scratch.wrapping_add(0x90);
    mem.w32(pt_cur, bank_snd.wrapping_add(4));
    loop {
        let more = cb.call(mem, FN_SND_PARSE_PT_LAYER, pt_cur, layer_buf as i32, 0, 0);
        if ((mem.r16(layer_buf.wrapping_add(0x18)) as u32) & mask) != 0 {
            snd_layer_set_sample_addr(mem, layer_buf, base, p_ref);
            snd_layer_run_callbacks(mem, cb, layer_buf, 0);
        }
        if more == 0 {
            break;
        }
    }
    0
}
