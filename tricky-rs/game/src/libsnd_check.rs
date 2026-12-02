//! EA `lib-snd` EE-memory ports for `X3a` (18 previously `ported`/unchecked functions checked bit-for-bit):
//! - `Timer_WaitTicks` `0x2cfbb0`, `Sort_Radix16` `0x2cfc00`
//! - `SND_RunTicks` `0x2d05a0`, `SND_Tick` `0x2d0698`, `SND_Lock` `0x2d0908`, `SND_Unlock` `0x2d0938`
//! - `SndBank_Register` `0x2d0f98`, `SndBank_Unregister` `0x2d1200`, `SndBank_GetResidentSize` `0x2d1428`,
//!   `SndBank_Relocate` `0x2d1448`, `SndBank_IsPlaying` `0x2d14d0`, `SND_PlayBankSound` `0x2d1718`
//! - `SndStream_OnDataChunk` `0x2d1e88`, `SndStream_Queue` `0x2d2728`, `SndStream_GetStatus` `0x2d2b08`,
//!   `SndStream_SetVolume` `0x2d2e10`, `SndStream_FadeVolume` `0x2d2e50`, `SndStream_SetPitch` `0x2d2f10`

use crate::libsnd_dsp::SndMem;

pub const G_SND: u32 = 0x0035_0fb8;

pub const FN_STRM_QUEUE_FILE: u32 = 0x002c_73d0;
pub const FN_STRM_QUEUE_HANDLE: u32 = 0x002c_74c8;
pub const FN_STRM_RELEASE_PACKET: u32 = 0x002c_7b30;
pub const FN_STRM_GET_BUFFERED: u32 = 0x002c_7c10;
pub const FN_DELAY_THREAD: u32 = 0x002c_ed00;
pub const FN_TIMER_GET_TICKS: u32 = 0x002c_fac0;
pub const FN_SND_LAYER_RUN_CBS: u32 = 0x002d_0e98;
pub const FN_SND_BANK_UNREGISTER: u32 = 0x002d_1200;
pub const FN_SND_BANK_CHECK: u32 = 0x002d_13d8;
pub const FN_SND_BANK_FIX_LAYERS: u32 = 0x002d_1680;
pub const FN_SND_STREAM_GET: u32 = 0x002d_1928;
pub const FN_SND_HANDLE_FADE: u32 = 0x002d_3048;
pub const FN_SND_HANDLE_SET_VOL: u32 = 0x002d_3108;
pub const FN_SND_HANDLE_SET_PITCH: u32 = 0x002d_31b8;
pub const FN_SND_HANDLE_STOP: u32 = 0x002d_3260;
pub const FN_SND_HANDLE_IS_DEAD: u32 = 0x002d_3338;
pub const FN_SND_VOICE_CALC_VOL: u32 = 0x002d_5148;
pub const FN_SND_VOICE_CALC_PITCH: u32 = 0x002d_5288;
pub const FN_SND_PARSE_PT_LAYER: u32 = 0x002d_5410;
pub const FN_SND_SOUND_PLAY_LAYERS: u32 = 0x002d_5e18;
pub const FN_SND_NOOP_HOOK: u32 = 0x002d_c338;
pub const FN_SND_VOICE_UPDATE_PITCH: u32 = 0x002d_c4e8;
pub const FN_SND_VOICE_UPDATE_VOL: u32 = 0x002d_c8e8;
pub const FN_SND_SEMA_LOCK: u32 = 0x002d_d000;
pub const FN_SND_SEMA_UNLOCK: u32 = 0x002d_d060;
pub const FN_SND_UPLOAD: u32 = 0x002d_ddc8;
pub const FN_SND_IS_UPLOAD_DONE: u32 = 0x002d_dde8;
pub const FN_SPU_MEM_ALLOC: u32 = 0x002d_e640;
pub const FN_SPU_MEM_FREE: u32 = 0x002d_e848;
pub const FN_SND_MEM_COPY: u32 = 0x002d_ecac;
pub const FN_SND_BANK_FIND_FREE: u32 = 0x002d_f158;
pub const FN_SND_BANK_GET_SOUND: u32 = 0x002d_f198;
pub const FN_SND_SV_QUEUE_PACKET: u32 = 0x002d_f6f8;
pub const FN_SND_SV_GET_QUEUED_SAMPLES: u32 = 0x002d_f878;
pub const FN_SND_STREAM_FIND_REQ: u32 = 0x002d_fc70;

pub trait CheckCb<M: SndMem> {
    fn call(&mut self, mem: &mut M, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32, t0: u32) -> i32;
    fn scratch(&mut self, bytes: u32) -> u32;
}

/// `Timer_WaitTicks` 0x2cfbb0
pub fn timer_wait_ticks<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C, ticks: u32) {
    let target = (cb.call(mem, FN_TIMER_GET_TICKS, 0, 0, 0, 0, 0) as u32).wrapping_add(ticks);
    loop {
        let now = cb.call(mem, FN_TIMER_GET_TICKS, 0, 0, 0, 0, 0) as u32;
        if (now.wrapping_sub(target) as i32) < 0 {
            cb.call(mem, FN_DELAY_THREAD, 0, 0, 0, 0, 0);
        } else {
            break;
        }
    }
}

/// `Sort_Radix16` 0x2cfc00
pub fn sort_radix16<M: SndMem>(mem: &mut M, count: i32, keys: u32, scratch: u32) {
    let mut hist0 = [0u32; 256];
    let mut hist1 = [0u32; 256];

    for i in (0..count).rev() {
        let val = mem.r32(keys.wrapping_add((i as u32) << 2));
        hist0[(val & 0xff) as usize] = hist0[(val & 0xff) as usize].wrapping_add(1);
        hist1[((val >> 8) & 0xff) as usize] = hist1[((val >> 8) & 0xff) as usize].wrapping_add(1);
    }

    let mut ptrs = [0u32; 256];
    let mut cur = scratch;
    for b in (0..256usize).rev() {
        ptrs[b] = cur;
        cur = cur.wrapping_add(hist0[b] << 2);
    }
    if count > 0 {
        for i in 0..count {
            let val = mem.r32(keys.wrapping_add((i as u32) << 2));
            let b = (val & 0xff) as usize;
            let dst = ptrs[b];
            mem.w32(dst, val);
            ptrs[b] = dst.wrapping_add(4);
        }
    }

    let mut cur = keys;
    for b in (0..256usize).rev() {
        ptrs[b] = cur;
        cur = cur.wrapping_add(hist1[b] << 2);
    }
    if count > 0 {
        for i in 0..count {
            let addr = scratch.wrapping_add((i as u32) << 2);
            let b = mem.r8(addr.wrapping_add(1)) as usize;
            let val = mem.r32(addr);
            let dst = ptrs[b];
            mem.w32(dst, val);
            ptrs[b] = dst.wrapping_add(4);
        }
    }
}

/// `SND_RunTicks` 0x2d05a0
pub fn snd_run_ticks<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C, hz: u32) {
    if (mem.r8(G_SND + 0x1d8) as i8) == 0 {
        return;
    }
    if mem.r8(G_SND + 0x1da) != 0 {
        return;
    }
    if hz != (mem.r16(G_SND + 0x2b0) as i16 as i32 as u32) {
        mem.w16(G_SND + 0x2b0, hz as u16);
        mem.w32(G_SND + 0x1e4, 0);
        mem.w32(G_SND + 0x2ac, 0);
    }
    if mem.r8(G_SND + 0x1db) != 0 {
        mem.w16(G_SND + 0x2b2, mem.r16(G_SND + 0x2b2).wrapping_add(1));
        return;
    }
    mem.w8(G_SND + 0x1da, 1);
    let n = mem.r32(G_SND + 0x2ac).wrapping_add(1);
    mem.w32(G_SND + 0x2ac, n);
    let target = n.wrapping_mul(100) / hz;
    while mem.r32(G_SND + 0x1e4) <= target {
        let tick_fn = mem.r32(G_SND + 0x1e8);
        cb.call(mem, tick_fn, 0, 0, 0, 0, 0);
    }
    mem.w8(G_SND + 0x1da, 0);
}

/// `SND_Tick` 0x2d0698
pub fn snd_tick<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C) {
    mem.w32(G_SND + 0x1e4, mem.r32(G_SND + 0x1e4).wrapping_add(1));
    cb.call(mem, FN_SND_NOOP_HOOK, 0, 0, 0, 0, 0);

    let mut cb_idx = 0i32;
    while cb_idx < (mem.r8(G_SND + 0x1dc) as i8 as i32) {
        let fn_ptr = mem.r32(G_SND + 0x1ec + ((cb_idx as u32) << 2));
        cb_idx += 1;
        cb.call(mem, fn_ptr, 0, 0, 0, 0, 0);
    }

    let mut v = 0i32;
    while v < (mem.r16(G_SND + 0x1e0) as i16 as i32) {
        let vp = mem.r32(G_SND + 0x240).wrapping_add((v as u32).wrapping_mul(0x88));
        if (mem.r8(vp + 0x65) as i8) == 1 && (mem.r32(vp) as i32) >= 0 {
            if mem.r32(vp + 0x78) != 0 {
                let p = mem.r8(vp + 0x64).wrapping_add(1);
                let lim = mem.r8(vp + 0x62);
                mem.w8(vp + 0x64, if p < lim { p } else { 0 });
                mem.w16(vp + 0x82, 0);
                cb.call(mem, FN_SND_VOICE_CALC_PITCH, v as u32, 0, 0, 0, 0);
                cb.call(mem, FN_SND_VOICE_UPDATE_PITCH, v as u32, 0, 0, 0, 0);
            }

            let mut vol_dirty = false;
            if mem.r32(vp + 0x74) != 0 {
                vol_dirty = true;
                let p = mem.r8(vp + 0x63).wrapping_add(1);
                let lim = mem.r8(vp + 0x61);
                mem.w8(vp + 0x63, if p < lim { p } else { 0 });
            }

            let mut stopped = false;
            let fade_step = mem.r32(vp + 0x30) as i32;
            if fade_step != 0 {
                vol_dirty = true;
                let cur = (mem.r32(vp + 0x38) as i32).wrapping_add(fade_step);
                mem.w32(vp + 0x38, cur as u32);
                let tgt = mem.r32(vp + 0x34) as i32;
                let still_going = if fade_step < 0 { tgt < cur } else { cur < tgt };
                if !still_going {
                    mem.w32(vp + 0x38, tgt as u32);
                    mem.w32(vp + 0x30, 0);
                }
                if (mem.r32(vp + 0x38) as i32) < 0 {
                    cb.call(mem, FN_SND_HANDLE_STOP, mem.r32(vp), 0, 0, 0, 0);
                    stopped = true;
                }
            }

            if !stopped {
                let rem = (mem.r32(vp + 0x44) as i32).wrapping_sub(1);
                mem.w32(vp + 0x44, rem as u32);
                let env_step = mem.r32(vp + 0x3c) as i32;
                if env_step != 0 {
                    vol_dirty = true;
                    mem.w32(vp + 0x40, mem.r32(vp + 0x40).wrapping_add(env_step as u32));
                }
                if rem == 0 {
                    let seg = mem.r8(vp + 0x4e).wrapping_add(1) as i8;
                    mem.w8(vp + 0x4e, seg as u8);
                    if (seg as i32) >= (mem.r8(vp + 0x4d) as i8 as i32) {
                        cb.call(mem, FN_SND_HANDLE_STOP, mem.r32(vp), 0, 0, 0, 0);
                        stopped = true;
                    } else {
                        let ent = mem.r32(vp + 0x68).wrapping_add((seg as i32 as u32) << 3);
                        let dur = mem.r32(ent) as i32;
                        let eff_dur = if dur < 0 { 0x7fff_ffff } else { dur };
                        mem.w32(vp + 0x44, eff_dur as u32);
                        let tgt_vol = (mem.r32(ent + 4) << 16) as i32;
                        let cur_vol = mem.r32(vp + 0x40) as i32;
                        mem.w32(vp + 0x3c, tgt_vol.wrapping_sub(cur_vol).wrapping_div(eff_dur) as u32);
                    }
                }
            }

            if !stopped && vol_dirty {
                cb.call(mem, FN_SND_VOICE_CALC_VOL, v as u32, 0, 0, 0, 0);
                if (mem.r32(vp) as i32) >= 0 {
                    cb.call(mem, FN_SND_VOICE_UPDATE_VOL, v as u32, 0, 0, 0, 0);
                }
            }
        }
        v += 1;
    }
}

/// `SND_Lock` 0x2d0908
pub fn snd_lock<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C) {
    cb.call(mem, FN_SND_SEMA_LOCK, 0, 0, 0, 0, 0);
    mem.w8(G_SND + 0x1db, mem.r8(G_SND + 0x1db).wrapping_add(1));
}

/// `SND_Unlock` 0x2d0938
pub fn snd_unlock<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C) {
    mem.w8(G_SND + 0x1db, mem.r8(G_SND + 0x1db).wrapping_sub(1));
    cb.call(mem, FN_SND_SEMA_UNLOCK, 0, 0, 0, 0, 0);
}

/// `SndBank_Register` 0x2d0f98
pub fn snd_bank_register<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    out_handle: u32,
    bank_ptr: u32,
) -> i32 {
    mem.w32(G_SND + 0x230, FN_SND_BANK_UNREGISTER);
    let slot = cb.call(mem, FN_SND_BANK_FIND_FREE, 0, 0, 0, 0, 0) as u32;
    mem.w32(out_handle, slot);

    let ent = mem.r32(G_SND + 0x244).wrapping_add(slot << 4);
    mem.w8(ent + 0xc, 1);
    mem.w32(ent, bank_ptr);
    mem.w32(ent + 4, 0);

    let spu_sz = if mem.r8(bank_ptr + 4) == 5 { mem.r32(bank_ptr + 0x10) as i32 } else { 0 };
    if spu_sz != 0 {
        let alloc = cb.call(mem, FN_SPU_MEM_ALLOC, 0x100, (spu_sz as u32).wrapping_add(0x40), 0, 0, 0) as u32;
        mem.w32(ent + 4, alloc);
        if alloc == 0 {
            mem.w8(ent + 0xc, 0);
            mem.w32(ent, 0);
            return -6;
        }
        let mut off = 0i32;
        while off < spu_sz {
            let rem = spu_sz - off;
            let chunk = if rem < 0x1001 { rem as u32 } else { 0x1000 };
            let src = bank_ptr.wrapping_add(mem.r32(bank_ptr + 8)).wrapping_add(off as u32);
            let dst = mem.r32(ent + 4).wrapping_add(off as u32);
            let h = cb.call(mem, FN_SND_UPLOAD, 0x100, src, dst, chunk, 0) as u32;
            while cb.call(mem, FN_SND_IS_UPLOAD_DONE, h, 0, 0, 0, 0) == 0 {}
            off += 0x1000;
        }
        let n_sounds = mem.r16(bank_ptr + 6) as i32;
        if n_sounds != 0 {
            let zero_ptr = cb.scratch(4);
            mem.w32(zero_ptr, 0);
            for i in 0..n_sounds {
                let tbl_ent = bank_ptr.wrapping_add(0x14).wrapping_add((i as u32) << 2);
                let rel = mem.r32(tbl_ent);
                if rel != 0 {
                    cb.call(
                        mem,
                        FN_SND_BANK_FIX_LAYERS,
                        0x100,
                        tbl_ent.wrapping_add(rel),
                        mem.r32(ent + 4),
                        zero_ptr,
                        0,
                    );
                }
            }
        }
    }

    mem.w32(ent + 8, 0);
    let ram_sz = mem.r32(bank_ptr + 0xc) as i32;
    if ram_sz != 0 {
        let alloc = cb.call(mem, FN_SPU_MEM_ALLOC, 8, (ram_sz as u32).wrapping_add(0x30), 0, 0, 0) as u32;
        mem.w32(ent + 8, alloc);
        if alloc == 0 {
            mem.w8(ent + 0xc, 0);
            mem.w32(ent, 0);
            return -6;
        }
        let mut off = 0i32;
        while off < (mem.r32(bank_ptr + 0xc) as i32) {
            let cur_sz = mem.r32(bank_ptr + 0xc) as i32;
            let rem = cur_sz - off;
            let chunk = if rem < 0x1001 { rem as u32 } else { 0x1000 };
            let src = bank_ptr
                .wrapping_add(mem.r32(bank_ptr + 8))
                .wrapping_add(spu_sz as u32)
                .wrapping_add(off as u32);
            let dst = mem.r32(ent + 8).wrapping_add(off as u32);
            let h = cb.call(mem, FN_SND_UPLOAD, 8, src, dst, chunk, 0) as u32;
            while cb.call(mem, FN_SND_IS_UPLOAD_DONE, h, 0, 0, 0, 0) == 0 {}
            off += 0x1000;
        }
        let n_sounds = mem.r16(bank_ptr + 6) as i32;
        if n_sounds != 0 {
            let zero_ptr = cb.scratch(4);
            mem.w32(zero_ptr, 0);
            for i in 0..n_sounds {
                let tbl_ent = bank_ptr.wrapping_add(0x14).wrapping_add((i as u32) << 2);
                let rel = mem.r32(tbl_ent);
                if rel != 0 {
                    cb.call(
                        mem,
                        FN_SND_BANK_FIX_LAYERS,
                        8,
                        tbl_ent.wrapping_add(rel),
                        mem.r32(ent + 8),
                        zero_ptr,
                        0,
                    );
                }
            }
        }
    }

    mem.w8(ent + 0xc, 0);
    if mem.r32(bank_ptr + 0xc) != 0 || spu_sz != 0 {
        7
    } else {
        8
    }
}

/// `SndBank_Unregister` 0x2d1200
pub fn snd_bank_unregister<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C, bank_id: i32) -> i32 {
    if bank_id == -1 {
        let mut i = 0i32;
        while i < (mem.r16(G_SND + 0x24) as i32) {
            snd_bank_unregister(mem, cb, i);
            i += 1;
        }
        return 0;
    }
    if cb.call(mem, FN_SND_BANK_CHECK, bank_id as u32, 0, 0, 0, 0) != 0 {
        return -8;
    }
    snd_lock(mem, cb);
    let slot_off = (bank_id as u32) << 4;
    let bank_ptr = mem.r32(mem.r32(G_SND + 0x244).wrapping_add(slot_off));

    let mut v = 0i32;
    while v < (mem.r16(G_SND + 0x1e0) as i16 as i32) {
        let vp = mem.r32(G_SND + 0x240).wrapping_add((v as u32).wrapping_mul(0x88));
        if (mem.r16(vp + 0x12) as i16 as i32) == bank_id {
            cb.call(mem, FN_SND_HANDLE_STOP, mem.r32(vp), 0, 0, 0, 0);
        }
        v += 1;
    }

    let n_sounds = mem.r16(bank_ptr + 6) as i32;
    if n_sounds != 0 {
        let scratch = cb.scratch(0xa0);
        let layer_buf = scratch;
        let cursor_ptr = scratch.wrapping_add(0x90);
        for i in 0..n_sounds {
            let snd_ptr = cb.call(mem, FN_SND_BANK_GET_SOUND, bank_ptr, i as u32, 0, 0, 0) as u32;
            mem.w32(cursor_ptr, snd_ptr);
            if snd_ptr != 0 {
                mem.w32(cursor_ptr, snd_ptr.wrapping_add(4));
                loop {
                    let more = cb.call(mem, FN_SND_PARSE_PT_LAYER, cursor_ptr, layer_buf, 0, 0, 0);
                    cb.call(mem, FN_SND_LAYER_RUN_CBS, layer_buf, 2, 0, 0, 0);
                    if more == 0 {
                        break;
                    }
                }
            }
        }
    }

    let ent = mem.r32(G_SND + 0x244).wrapping_add(slot_off);
    let spu_ptr = mem.r32(ent + 4);
    if spu_ptr != 0 {
        cb.call(mem, FN_SPU_MEM_FREE, 0x100, spu_ptr, 0, 0, 0);
    }
    let ent = mem.r32(G_SND + 0x244).wrapping_add(slot_off);
    let ram_ptr = mem.r32(ent + 8);
    if ram_ptr != 0 {
        cb.call(mem, FN_SPU_MEM_FREE, 8, ram_ptr, 0, 0, 0);
    }
    let ent = mem.r32(G_SND + 0x244).wrapping_add(slot_off);
    mem.w32(ent, 0);
    let ent = mem.r32(G_SND + 0x244).wrapping_add(slot_off);
    mem.w8(ent + 0xc, 0);
    snd_unlock(mem, cb);
    0
}

/// `SndBank_GetResidentSize` 0x2d1428
pub fn snd_bank_get_resident_size<M: SndMem>(mem: &M, bank_id: i32) -> i32 {
    let bank_ptr = mem.r32(mem.r32(G_SND + 0x244).wrapping_add((bank_id as u32) << 4));
    mem.r32(bank_ptr.wrapping_add(8)) as i32
}

/// `SndBank_Relocate` 0x2d1448
pub fn snd_bank_relocate<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    new_ptr: u32,
    bank_id: i32,
) -> i32 {
    let sz = snd_bank_get_resident_size(mem, bank_id);
    if sz < 0 {
        return sz;
    }
    let slot_off = (bank_id as u32) << 4;
    let old_ptr = mem.r32(mem.r32(G_SND + 0x244).wrapping_add(slot_off));
    cb.call(mem, FN_SND_MEM_COPY, new_ptr, old_ptr, sz as u32, 0, 0);
    let ent = mem.r32(G_SND + 0x244).wrapping_add(slot_off);
    mem.w32(ent, new_ptr);
    0
}

/// `SndBank_IsPlaying` 0x2d14d0
pub fn snd_bank_is_playing<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C, bank_id: i32) -> i32 {
    if cb.call(mem, FN_SND_BANK_CHECK, bank_id as u32, 0, 0, 0, 0) != 0 {
        return -8;
    }
    snd_lock(mem, cb);
    let mut playing = 0i32;
    let mut v = 0i32;
    while v < (mem.r16(G_SND + 0x1e0) as i16 as i32) {
        let vp = mem.r32(G_SND + 0x240).wrapping_add((v as u32).wrapping_mul(0x88));
        if (mem.r16(vp + 0x12) as i16 as i32) == bank_id {
            if cb.call(mem, FN_SND_HANDLE_IS_DEAD, mem.r32(vp), 0, 0, 0, 0) == 0 {
                playing = 1;
                break;
            }
        }
        v += 1;
    }
    snd_unlock(mem, cb);
    playing
}

/// `SND_PlayBankSound` 0x2d1718
pub fn snd_play_bank_sound<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    bank_id: i32,
    sound_idx: i32,
    params: u32,
) -> i32 {
    if cb.call(mem, FN_SND_BANK_CHECK, bank_id as u32, 0, 0, 0, 0) < 0 {
        return -8;
    }
    let bank_ptr = mem.r32(mem.r32(G_SND + 0x244).wrapping_add((bank_id as u32) << 4));
    if sound_idx < 0 || sound_idx >= (mem.r16(bank_ptr + 6) as i32) {
        return -8;
    }
    let snd_ptr = cb.call(mem, FN_SND_BANK_GET_SOUND, bank_ptr, sound_idx as u32, 0, 0, 0) as u32;
    cb.call(
        mem,
        FN_SND_SOUND_PLAY_LAYERS,
        bank_ptr,
        snd_ptr,
        bank_id as u32,
        sound_idx as u32,
        params,
    )
}

/// `SndStream_OnDataChunk` 0x2d1e88
pub fn snd_stream_on_data_chunk<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    stream: u32,
    chunk: u32,
) {
    let pkt = cb.scratch(0x30);
    let mut samples = mem.r32(chunk.wrapping_add(8)) & 0x7fff_ffff;
    let nch = mem.r8(stream.wrapping_add(0x1e)) as u32;
    let base = chunk.wrapping_add(0xc).wrapping_add(nch << 2);
    for i in 0..nch {
        let rel = mem.r32(chunk.wrapping_add(0xc).wrapping_add(i << 2));
        mem.w32(pkt.wrapping_add(0xc).wrapping_add(i << 2), base.wrapping_add(rel));
    }

    let req_idx = mem.r8(stream.wrapping_add(0x17)) as i8 as i32;
    let req = mem.r32(stream).wrapping_add((req_idx as u32).wrapping_mul(0x2c));

    if samples == 0 {
        mem.w32(req + 0x20, mem.r32(req + 0x20).wrapping_add(1));
        cb.call(mem, FN_STRM_RELEASE_PACKET, mem.r32(stream + 4), chunk, 0, 0, 0);
        return;
    }

    let ch0 = mem.r32(pkt.wrapping_add(0xc));
    mem.w32(ch0.wrapping_sub(4), chunk);
    mem.w32(chunk, mem.r32(req + 4));

    if mem.r8(req + 0x2a) == 0 && mem.r8(stream + 0x1f) == 0xf && (samples as i32) % 0x480 == 0 {
        samples = samples.wrapping_sub(0x1e1) & 0x7fff_ffff;
        mem.w32(req + 0x18, mem.r32(req + 0x18).wrapping_sub(0x1e1));
    }

    mem.w32(req + 0x1c, mem.r32(req + 0x1c).wrapping_add(samples));
    mem.w32(req + 0x20, mem.r32(req + 0x20).wrapping_add(1));
    let cont_bit = (mem.r8(req + 0x2a) as u32) << 31;
    mem.w32(pkt + 4, (samples & 0x7fff_ffff) | cont_bit);

    let seq = cb.call(mem, FN_SND_SV_QUEUE_PACKET, mem.r32(stream + 0xc), pkt, 0, 0, 0) as u32;
    mem.w32(req + 0xc, seq);
    mem.w8(req + 0x2a, 1);
    if (mem.r32(req + 8) as i32) < 0 {
        mem.w32(req + 8, mem.r32(req + 0xc));
    }
}

/// `SndStream_Queue` 0x2d2728
pub fn snd_stream_queue<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_id: u32,
    prebuf_ms: i32,
    arg2: u32,
    arg3: u32,
    mode: i32,
) -> i32 {
    let s = cb.call(mem, FN_SND_STREAM_GET, stream_id, 0, 0, 0, 0) as u32;
    if s == 0 {
        return -8;
    }
    if (mem.r8(s + 0x16) as i8) >= (mem.r8(s + 0x15) as i8) {
        return -13;
    }
    let strm_req = if mode == 0 {
        cb.call(mem, FN_STRM_QUEUE_FILE, mem.r32(s + 4), arg2, arg3, 0x6c45_4353, 0) as u32
    } else if mode == 1 {
        cb.call(mem, FN_STRM_QUEUE_HANDLE, mem.r32(s + 4), arg2, 0, 0x6c45_4353, 0) as u32
    } else {
        arg3
    };
    if strm_req == 0 {
        return -1;
    }
    snd_lock(mem, cb);
    let idx = mem.r8(s + 0x16) as i8 as i32;
    let req = mem.r32(s).wrapping_add((idx as u32).wrapping_mul(0x2c));
    mem.w32(req, strm_req);
    let mut seq = mem.r32(s + 0x10).wrapping_add(0x100);
    mem.w32(s + 0x10, seq);
    if (seq as i32) < 0 {
        seq = 0;
        mem.w32(s + 0x10, 0);
    }
    let req_id = seq | stream_id;
    mem.w32(req + 4, req_id);
    mem.w16(req + 0x28, prebuf_ms as u16);
    mem.w8(s + 0x16, mem.r8(s + 0x16).wrapping_add(1));
    mem.w32(req + 0x10, 0);
    mem.w32(req + 8, 0xffff_ffff);
    mem.w32(req + 0xc, 0xffff_ffff);
    mem.w32(req + 0x14, 0);
    mem.w32(req + 0x1c, 0);
    mem.w32(req + 0x20, 0);
    mem.w32(req + 0x24, 0);
    snd_unlock(mem, cb);
    mem.r32(req + 4) as i32
}

/// `SndStream_GetStatus` 0x2d2b08
pub fn snd_stream_get_status<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_id: u32,
    out_status: u32,
) -> i32 {
    mem.w32(out_status + 8, 0);
    mem.w32(out_status + 4, 0);
    mem.w32(out_status, 0);
    let s = cb.call(mem, FN_SND_STREAM_GET, stream_id, 0, 0, 0, 0) as u32;
    if s == 0 {
        return -8;
    }
    let n_reqs = mem.r8(s + 0x16) as i8 as i32;
    mem.w32(out_status, n_reqs as u32);
    if mem.r8(s + 0x16) == 0 {
        return 0;
    }
    let cur_id = mem.r32(mem.r32(s).wrapping_add(4));
    mem.w32(out_status + 4, cur_id);
    let rate = mem.r16(s + 0x1c) as u32;
    if rate == 0 {
        return 0;
    }
    let samples = cb.call(mem, FN_SND_SV_GET_QUEUED_SAMPLES, mem.r32(s + 0xc), 0, 0, 0, 0) as u32;
    let ms = samples.wrapping_mul(1000) / rate;
    mem.w32(out_status + 8, ms);
    if ms == 0 {
        let req = cb.call(mem, FN_SND_STREAM_FIND_REQ, mem.r32(out_status + 4), 0, 0, 0, 0) as u32;
        let bps = mem.r32(req + 0x10);
        if bps != 0 {
            let buffered = cb.call(mem, FN_STRM_GET_BUFFERED, mem.r32(s + 4), 0, 0, 0, 0) as u32;
            let clamped = buffered.min(0x003d_0900);
            mem.w32(out_status + 8, clamped.wrapping_mul(1000) / bps);
        }
    }
    0
}

/// `SndStream_SetVolume` 0x2d2e10
pub fn snd_stream_set_volume<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_id: u32,
    vol: i32,
) -> i32 {
    let s = cb.call(mem, FN_SND_STREAM_GET, stream_id, 0, 0, 0, 0) as u32;
    if s == 0 {
        return -8;
    }
    mem.w8(s + 0xf4, vol as u8);
    cb.call(mem, FN_SND_HANDLE_SET_VOL, mem.r32(s + 8), vol as u32, 0, 0, 0);
    0
}

/// `SndStream_FadeVolume` 0x2d2e50
pub fn snd_stream_fade_volume<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_id: u32,
    ms: i32,
    vol: i32,
) -> i32 {
    let s = cb.call(mem, FN_SND_STREAM_GET, stream_id, 0, 0, 0, 0) as u32;
    if s == 0 {
        return -8;
    }
    mem.w8(s + 0xf4, vol as u8);
    cb.call(mem, FN_SND_HANDLE_FADE, mem.r32(s + 8), (ms / 10) as u32, vol as u32, 0, 0);
    0
}

/// `SndStream_SetPitch` 0x2d2f10
pub fn snd_stream_set_pitch<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_id: u32,
    pitch: i32,
) -> i32 {
    let s = cb.call(mem, FN_SND_STREAM_GET, stream_id, 0, 0, 0, 0) as u32;
    if s == 0 {
        return -8;
    }
    mem.w16(s + 0x100, pitch as u16);
    cb.call(mem, FN_SND_HANDLE_SET_PITCH, mem.r32(s + 8), pitch as u32, 0, 0, 0);
    0
}
