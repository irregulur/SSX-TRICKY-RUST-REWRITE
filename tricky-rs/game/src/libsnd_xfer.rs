//! EA `lib-snd` SPU/IOP transfer queue, SIF/scratchpad DMA, SPU heap allocator, and voice-FX
//! dispatch functions (`SLUS_203.26`, row G10z2):
//! - `SND_Upload` `0x2dddc8`, `SND_IsUploadDone` `0x2ddde8`
//! - `SndXfer_StartNext` `0x2ddeb8`, `SndXfer_Kick` `0x2de088`, `SndXfer_Queue` `0x2de108`,
//!   `SndXfer_Upload` `0x2de258`, `SndXfer_IsDone` `0x2de368`, `SndXfer_OnDone` `0x2de3b8`
//! - `Sif_SendDma` `0x2de418`, `SndDma_ToScratchpad` `0x2de4c8`, `SndDma_FromScratchpad` `0x2de548`
//! - `SpuMem_ClampRange` `0x2de5c8`, `SpuMem_Alloc` `0x2de640`, `SpuMem_Free` `0x2de848`,
//!   `SpuMem_SetRange` `0x2de920`, `SpuMem_GetLargestFree` `0x2de998`
//! - `SndVoice_AddFx` `0x2deb38`, `SndVoice_RemoveFx` `0x2debf8`

use crate::libsnd_dsp::{FxCall, SndMem};
use crate::libsnd_streamvoice::G_SND;

pub const G_SND_IOP: u32 = 0x0035_31c0;
pub const G_SIF_DMA_ID: u32 = 0x0035_8c30; // 0x360000 - 0x73d0
pub const G_SND_MAX_SPU_BLOCKS: u32 = 0x0035_0fdc;

pub const FN_FLUSH_CACHE: u32 = 0x0030_6a60;
pub const FN_IFLUSH_CACHE: u32 = 0x0030_6a90;
pub const FN_SIF_DMA_STAT: u32 = 0x0030_6b80;
pub const FN_ISIF_DMA_STAT: u32 = 0x0030_6b90;
pub const FN_SIF_SET_DMA: u32 = 0x0030_6ba0;
pub const FN_ISIF_SET_DMA: u32 = 0x0030_6bb0;
pub const FN_SIF_SEND_CMD: u32 = 0x0030_8e30;
pub const FN_ISIF_SEND_CMD: u32 = 0x0030_8e70;
pub const FN_SIF_ALLOC_IOP_HEAP: u32 = 0x0030_d5e0;
pub const FN_SIF_FREE_IOP_HEAP: u32 = 0x0030_d650;
pub const FN_SOFTVOICE_ADD_FX: u32 = 0x002e_1360;
pub const FN_SOFTVOICE_REMOVE_FX: u32 = 0x002e_13f8;

const VOICE_REC_STRIDE: u32 = 0x88;

/// `SND_Upload` 0x2dddc8
pub fn snd_upload<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    kind: i32,
    src: u32,
    dst: u32,
    size: i32,
    scratch: u32,
) -> u32 {
    xfer_upload(mem, cb, kind, src, dst, size, 10, scratch)
}

/// `SND_IsUploadDone` 0x2ddde8
pub fn snd_is_upload_done<M: SndMem>(mem: &M, xfer_id: u32) -> i32 {
    xfer_is_done(mem, xfer_id)
}

/// `SndXfer_StartNext` 0x2ddeb8
///
/// `scratch` is a `0x40`-byte scratch region representing the stack SIF command (`+0x00..+0x24`)
/// and SIF DMA descriptor (`+0x30..+0x40`).
pub fn xfer_start_next<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    in_intr: i32,
    scratch: u32,
) {
    let mut best_id = u32::MAX;
    let mut best_prio = 0u32;
    let mut seen = 0i32;
    for i in 0..28i32 {
        let ent = G_SND_IOP.wrapping_add(0x168 + (i as u32) * 0x10);
        let id = mem.r32(ent);
        if id == 0 {
            continue;
        }
        let prio = mem.r8(ent.wrapping_add(0x0e)) as u32;
        seen += 1;
        if prio > best_prio {
            mem.w8(G_SND_IOP.wrapping_add(0x165), i as u8);
            best_id = id;
            best_prio = prio;
        } else if prio == best_prio && id < best_id {
            mem.w8(G_SND_IOP.wrapping_add(0x165), i as u8);
            best_id = id;
        }
        let total = mem.r8(G_SND_IOP.wrapping_add(0x164)) as i8 as i32;
        if seen >= total {
            break;
        }
    }

    let slot = mem.r8(G_SND_IOP.wrapping_add(0x165)) as i8 as i32;
    let ent = G_SND_IOP.wrapping_add(0x168).wrapping_add((slot << 4) as u32);
    let iop_buf = mem.r32(G_SND_IOP.wrapping_add(0x32c));
    let src = mem.r32(ent.wrapping_add(4));
    let sz = mem.r16(ent.wrapping_add(0x0c)) as u32;

    let dma_desc = scratch.wrapping_add(0x30);
    mem.w32(dma_desc, src);
    mem.w32(dma_desc.wrapping_add(4), iop_buf);
    mem.w32(dma_desc.wrapping_add(8), sz);
    mem.w32(dma_desc.wrapping_add(0x0c), 0);

    if in_intr != 0 {
        cb.call(mem, FN_IFLUSH_CACHE, 0, 0, 0, 0);
        while cb.call(mem, FN_ISIF_DMA_STAT, mem.r32(G_SIF_DMA_ID), 0, 0, 0) >= 0 {}
        let dma_id = cb.call(mem, FN_ISIF_SET_DMA, dma_desc, 1, 0, 0) as u32;
        mem.w32(G_SIF_DMA_ID, dma_id);
    } else {
        cb.call(mem, FN_FLUSH_CACHE, 0, 0, 0, 0);
        while cb.call(mem, FN_SIF_DMA_STAT, mem.r32(G_SIF_DMA_ID), 0, 0, 0) >= 0 {}
        let dma_id = cb.call(mem, FN_SIF_SET_DMA, dma_desc, 1, 0, 0) as u32;
        mem.w32(G_SIF_DMA_ID, dma_id);
    }

    mem.w8(G_SND_IOP.wrapping_add(0x166), 1);
    mem.w8(scratch, 0x24);
    mem.w32(scratch.wrapping_add(0x10), 1);
    mem.w32(scratch.wrapping_add(0x14), mem.r32(ent));
    mem.w32(scratch.wrapping_add(0x18), mem.r32(G_SND_IOP.wrapping_add(0x32c)));
    mem.w32(scratch.wrapping_add(0x1c), mem.r32(ent.wrapping_add(8)));
    mem.w16(scratch.wrapping_add(0x20), mem.r16(ent.wrapping_add(0x0c)));

    let send_fn = if in_intr != 0 { FN_ISIF_SEND_CMD } else { FN_SIF_SEND_CMD };
    cb.call(mem, send_fn, 0, scratch as i32, 0x24, 0);
}

/// `SndXfer_Kick` 0x2de088
pub fn xfer_kick<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    in_intr: i32,
    scratch: u32,
) {
    if mem.r8(G_SND_IOP.wrapping_add(0x166)) == 0
        && (mem.r8(G_SND_IOP.wrapping_add(0x164)) as i8) > 0
    {
        xfer_start_next(mem, cb, in_intr, scratch);
    }
}

/// `SndXfer_Queue` 0x2de108
#[allow(clippy::too_many_arguments)]
pub fn xfer_queue<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    kind: i32,
    src: u32,
    dst: u32,
    mut size: u32,
    prio: u8,
    scratch: u32,
) -> u32 {
    if (size & 0x3f) != 0 {
        size = size.wrapping_add(0x40) & !0x3f;
    }
    let mut seq = mem.r32(G_SND_IOP.wrapping_add(0x160)).wrapping_add(1);
    if seq == 0 {
        seq = 1;
    }
    mem.w32(G_SND_IOP.wrapping_add(0x160), seq);

    if kind == 0x100 {
        mem.w32(scratch, src);
        mem.w32(scratch.wrapping_add(4), dst);
        mem.w32(scratch.wrapping_add(8), size);
        mem.w32(scratch.wrapping_add(0x0c), 0);
        cb.call(mem, FN_FLUSH_CACHE, 0, 0, 0, 0);
        while cb.call(mem, FN_SIF_DMA_STAT, mem.r32(G_SIF_DMA_ID), 0, 0, 0) >= 0 {}
        let dma_id = cb.call(mem, FN_SIF_SET_DMA, scratch, 1, 0, 0) as u32;
        mem.w32(G_SIF_DMA_ID, dma_id);
        return mem.r32(G_SND_IOP.wrapping_add(0x160));
    }

    for i in 0u32..28 {
        let ent = G_SND_IOP.wrapping_add(0x168 + i * 0x10);
        if mem.r32(ent) == 0 {
            let cnt = mem.r8(G_SND_IOP.wrapping_add(0x164)).wrapping_add(1);
            mem.w8(G_SND_IOP.wrapping_add(0x164), cnt);
            let id = mem.r32(G_SND_IOP.wrapping_add(0x160));
            mem.w8(ent.wrapping_add(0x0e), prio);
            mem.w32(ent, id);
            mem.w32(ent.wrapping_add(4), src);
            mem.w32(ent.wrapping_add(8), dst);
            mem.w16(ent.wrapping_add(0x0c), size as u16);
            xfer_kick(mem, cb, 0, scratch);
            return mem.r32(G_SND_IOP.wrapping_add(0x160));
        }
    }
    0
}

/// `SndXfer_Upload` 0x2de258
#[allow(clippy::too_many_arguments)]
pub fn xfer_upload<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    kind: i32,
    mut src: u32,
    mut dst: u32,
    mut size: i32,
    prio: u8,
    scratch: u32,
) -> u32 {
    let mut last_id = 0u32;
    while size > 0 {
        let chunk = if size > 0xfff { 0x1000 } else { size };
        while 28 - (mem.r8(G_SND_IOP.wrapping_add(0x164)) as i8 as i32) < 5 {
            xfer_kick(mem, cb, 0, scratch);
        }
        last_id = xfer_queue(mem, cb, kind, src, dst, chunk as u32, prio, scratch);
        size = size.wrapping_sub(chunk);
        src = src.wrapping_add(chunk as u32);
        dst = dst.wrapping_add(chunk as u32);
    }
    last_id
}

/// `SndXfer_IsDone` 0x2de368
pub fn xfer_is_done<M: SndMem>(mem: &M, xfer_id: u32) -> i32 {
    if (mem.r8(G_SND_IOP.wrapping_add(0x164)) as i8) <= 0 {
        return 1;
    }
    for i in 0u32..28 {
        if mem.r32(G_SND_IOP.wrapping_add(0x168 + i * 0x10)) == xfer_id {
            return 0;
        }
    }
    1
}

/// `SndXfer_OnDone` 0x2de3b8
pub fn xfer_on_done<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    xfer_id: u32,
    scratch: u32,
) {
    for i in 0u32..28 {
        let ent = G_SND_IOP.wrapping_add(0x168 + i * 0x10);
        if mem.r32(ent) == xfer_id {
            mem.w8(G_SND_IOP.wrapping_add(0x166), 0);
            let cnt = mem.r8(G_SND_IOP.wrapping_add(0x164)).wrapping_sub(1);
            mem.w8(G_SND_IOP.wrapping_add(0x164), cnt);
            mem.w32(ent, 0);
            xfer_kick(mem, cb, 1, scratch);
            return;
        }
    }
}

/// `Sif_SendDma` 0x2de418
pub fn sif_send_dma<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    src: u32,
    dst: u32,
    size: u32,
    in_intr: i32,
    scratch: u32,
) {
    mem.w32(scratch, src);
    mem.w32(scratch.wrapping_add(4), dst);
    mem.w32(scratch.wrapping_add(8), size);
    mem.w32(scratch.wrapping_add(0x0c), 0);
    if in_intr != 0 {
        cb.call(mem, FN_IFLUSH_CACHE, 0, 0, 0, 0);
        while cb.call(mem, FN_ISIF_DMA_STAT, mem.r32(G_SIF_DMA_ID), 0, 0, 0) >= 0 {}
        let dma_id = cb.call(mem, FN_ISIF_SET_DMA, scratch, 1, 0, 0) as u32;
        mem.w32(G_SIF_DMA_ID, dma_id);
    } else {
        cb.call(mem, FN_FLUSH_CACHE, 0, 0, 0, 0);
        while cb.call(mem, FN_SIF_DMA_STAT, mem.r32(G_SIF_DMA_ID), 0, 0, 0) >= 0 {}
        let dma_id = cb.call(mem, FN_SIF_SET_DMA, scratch, 1, 0, 0) as u32;
        mem.w32(G_SIF_DMA_ID, dma_id);
    }
}

/// `SndDma_ToScratchpad` 0x2de4c8
pub fn snd_dma_to_scratchpad<M: SndMem>(
    mem: &mut M,
    madr: u32,
    sadr: u32,
    qwc: u32,
    flags: u32,
) {
    while (mem.r32(0x1000_d400) & 0x100) != 0 {}
    mem.w32(0x1000_d410, madr);
    mem.w32(0x1000_d480, sadr);
    mem.w32(0x1000_d420, qwc);
    mem.w32(0x1000_d400, 0x100);
    if (flags & 0x1_0000) != 0 {
        while (mem.r32(0x1000_d400) & 0x100) != 0 {}
    }
}

/// `SndDma_FromScratchpad` 0x2de548
pub fn snd_dma_from_scratchpad<M: SndMem>(
    mem: &mut M,
    sadr: u32,
    madr: u32,
    qwc: u32,
    flags: u32,
) {
    while (mem.r32(0x1000_d000) & 0x100) != 0 {}
    mem.w32(0x1000_d010, madr);
    mem.w32(0x1000_d080, sadr);
    mem.w32(0x1000_d020, qwc);
    mem.w32(0x1000_d000, 0x100);
    if (flags & 0x1_0000) != 0 {
        while (mem.r32(0x1000_d000) & 0x100) != 0 {}
    }
}

/// `SpuMem_ClampRange` 0x2de5c8
pub fn spumem_clamp_range<M: SndMem>(mem: &mut M, start_ptr: u32, len_ptr: u32) {
    let mut start = mem.r32(start_ptr) as i32;
    let min_blk = mem.r16(G_SND_IOP.wrapping_add(0xaba)) as i32;
    if start < min_blk {
        mem.w32(start_ptr, min_blk as u32);
        let len = (mem.r32(len_ptr) as i32).wrapping_sub(min_blk.wrapping_sub(start));
        mem.w32(len_ptr, len as u32);
        start = mem.r32(start_ptr) as i32;
    }
    let len = mem.r32(len_ptr) as i32;
    let max_blk = mem.r16(G_SND_IOP.wrapping_add(0xabc)) as i32;
    if start.wrapping_add(len) > max_blk {
        mem.w32(len_ptr, max_blk.wrapping_sub(start) as u32);
    }
    let start = mem.r32(start_ptr) as i32;
    let len = mem.r32(len_ptr) as i32;
    let hard_lim = mem.r16(G_SND_IOP.wrapping_add(0xabe)) as i32;
    if start.wrapping_add(len) > hard_lim {
        mem.w32(len_ptr, hard_lim.wrapping_sub(start) as u32);
    }
}

/// `SpuMem_Alloc` 0x2de640
pub fn spumem_alloc<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    kind: i32,
    bytes: i32,
    scratch: u32,
) -> u32 {
    if kind == 0x100 {
        return cb.call(mem, FN_SIF_ALLOC_IOP_HEAP, bytes.wrapping_add(0x40) as u32, 0, 0, 0) as u32;
    }
    let count = mem.r16(G_SND_IOP.wrapping_add(0xab8)) as u32;
    let max_blocks = mem.r16(G_SND_MAX_SPU_BLOCKS) as u32;
    if count >= max_blocks {
        return 0;
    }
    let need = bytes.wrapping_add(0x3f) >> 6;
    let mut insert_idx = 0i32;

    if count == 0 {
        let min_b = mem.r16(G_SND_IOP.wrapping_add(0xaba)) as u32;
        let max_b = mem.r16(G_SND_IOP.wrapping_add(0xabc)) as u32;
        mem.w32(scratch, min_b);
        mem.w32(scratch.wrapping_add(4), max_b.wrapping_sub(min_b));
        spumem_clamp_range(mem, scratch, scratch.wrapping_add(4));
        if (mem.r32(scratch.wrapping_add(4)) as i32) < need {
            return 0;
        }
    } else {
        let mut found = false;
        let count_i = count as i32;
        while insert_idx < count_i {
            let tbl = mem.r32(G_SND_IOP.wrapping_add(0xac0));
            let gap_start = if insert_idx == 0 {
                mem.r16(G_SND_IOP.wrapping_add(0xaba)) as u32
            } else {
                let prev = tbl.wrapping_add(((insert_idx - 1) << 2) as u32);
                (mem.r16(prev) as u32).wrapping_add(mem.r16(prev.wrapping_add(2)) as u32)
            };
            let cur = tbl.wrapping_add((insert_idx << 2) as u32);
            let gap_len = (mem.r16(cur) as u32).wrapping_sub(gap_start);
            mem.w32(scratch, gap_start);
            mem.w32(scratch.wrapping_add(4), gap_len);
            spumem_clamp_range(mem, scratch, scratch.wrapping_add(4));
            if (mem.r32(scratch.wrapping_add(4)) as i32) >= need {
                // Shift [insert_idx..count] up by 1
                let mut k = mem.r16(G_SND_IOP.wrapping_add(0xab8)) as i32;
                while k > insert_idx {
                    let tbl_now = mem.r32(G_SND_IOP.wrapping_add(0xac0));
                    let dst = tbl_now.wrapping_add((k << 2) as u32);
                    let w = mem.r32(dst.wrapping_sub(4));
                    mem.w32(dst, w);
                    k -= 1;
                }
                found = true;
                break;
            }
            insert_idx += 1;
        }
        if !found {
            let tbl = mem.r32(G_SND_IOP.wrapping_add(0xac0));
            let last = tbl.wrapping_add(((insert_idx - 1) << 2) as u32);
            let gap_start = (mem.r16(last) as u32).wrapping_add(mem.r16(last.wrapping_add(2)) as u32);
            let max_b = mem.r16(G_SND_IOP.wrapping_add(0xabc)) as u32;
            mem.w32(scratch, gap_start);
            mem.w32(scratch.wrapping_add(4), max_b.wrapping_sub(gap_start));
            spumem_clamp_range(mem, scratch, scratch.wrapping_add(4));
            if (mem.r32(scratch.wrapping_add(4)) as i32) < need {
                return 0;
            }
        }
    }

    let tbl = mem.r32(G_SND_IOP.wrapping_add(0xac0));
    let slot = tbl.wrapping_add((insert_idx << 2) as u32);
    let blk_start = mem.r16(scratch);
    mem.w16(slot.wrapping_add(2), need as u16);
    mem.w16(slot, blk_start);
    let new_cnt = mem.r16(G_SND_IOP.wrapping_add(0xab8)).wrapping_add(1);
    mem.w16(G_SND_IOP.wrapping_add(0xab8), new_cnt);
    mem.r32(scratch) << 6
}

/// `SpuMem_Free` 0x2de848
pub fn spumem_free<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    kind: i32,
    addr: u32,
) -> i32 {
    if kind == 0x100 {
        return cb.call(mem, FN_SIF_FREE_IOP_HEAP, addr, 0, 0, 0);
    }
    let target = addr >> 6;
    let count = mem.r16(G_SND_IOP.wrapping_add(0xab8)) as i32;
    for i in 0..count {
        let tbl = mem.r32(G_SND_IOP.wrapping_add(0xac0));
        if (mem.r16(tbl.wrapping_add((i << 2) as u32)) as u32) == target {
            let new_cnt = mem.r16(G_SND_IOP.wrapping_add(0xab8)).wrapping_sub(1);
            mem.w16(G_SND_IOP.wrapping_add(0xab8), new_cnt);
            let mut j = i;
            while j < (new_cnt as i32) {
                let tbl_now = mem.r32(G_SND_IOP.wrapping_add(0xac0));
                let cur = tbl_now.wrapping_add((j << 2) as u32);
                let nxt = mem.r32(cur.wrapping_add(4));
                mem.w32(cur, nxt);
                j += 1;
            }
            return 0;
        }
    }
    -8
}

/// `SpuMem_SetRange` 0x2de920
pub fn spumem_set_range<M: SndMem>(mem: &mut M, start_bytes: i32, end_bytes: i32) -> i32 {
    let min_b = if start_bytes == -1 {
        0x141i32
    } else {
        let b = start_bytes.wrapping_add(0x3f) >> 6;
        if b < 0x141 {
            return -8;
        }
        b
    };
    mem.w16(G_SND_IOP.wrapping_add(0xaba), min_b as u16);
    if end_bytes == -1 {
        mem.w16(G_SND_IOP.wrapping_add(0xabc), 0x8000);
        return 0;
    }
    let max_b = end_bytes.wrapping_add(0x3f) >> 6;
    if max_b > 0x8000 {
        return -8;
    }
    mem.w16(G_SND_IOP.wrapping_add(0xabc), max_b as u16);
    0
}

/// `SpuMem_GetLargestFree` 0x2de998
pub fn spumem_get_largest_free<M: SndMem>(mem: &mut M, out_addr: u32, scratch: u32) -> u32 {
    let count = mem.r16(G_SND_IOP.wrapping_add(0xab8)) as i32;
    let mut best_len = 0i32;

    if count == 0 {
        let min_b = mem.r16(G_SND_IOP.wrapping_add(0xaba)) as u32;
        let max_b = mem.r16(G_SND_IOP.wrapping_add(0xabc)) as u32;
        mem.w32(scratch, min_b);
        mem.w32(scratch.wrapping_add(4), max_b.wrapping_sub(min_b));
        spumem_clamp_range(mem, scratch, scratch.wrapping_add(4));
        mem.w32(out_addr, mem.r32(scratch));
        best_len = mem.r32(scratch.wrapping_add(4)) as i32;
    } else {
        let mut i = 0i32;
        while i < (mem.r16(G_SND_IOP.wrapping_add(0xab8)) as i32) {
            let tbl = mem.r32(G_SND_IOP.wrapping_add(0xac0));
            let cur = tbl.wrapping_add((i << 2) as u32);
            if i == 0 {
                let s0 = mem.r16(cur) as u32;
                mem.w32(scratch, s0);
                mem.w32(scratch.wrapping_add(4), s0.wrapping_sub(0x141));
            } else {
                let prev = tbl.wrapping_add(((i - 1) << 2) as u32);
                let gap_start = (mem.r16(prev) as u32).wrapping_add(mem.r16(prev.wrapping_add(2)) as u32);
                let gap_len = (mem.r16(cur) as u32).wrapping_sub(gap_start);
                mem.w32(scratch, gap_start);
                mem.w32(scratch.wrapping_add(4), gap_len);
            }
            spumem_clamp_range(mem, scratch, scratch.wrapping_add(4));
            let len = mem.r32(scratch.wrapping_add(4)) as i32;
            if len > best_len {
                best_len = len;
                mem.w32(out_addr, mem.r32(scratch));
            }
            i += 1;
        }
        let tbl = mem.r32(G_SND_IOP.wrapping_add(0xac0));
        let last = tbl.wrapping_add(((i - 1) << 2) as u32);
        let gap_start = (mem.r16(last) as u32).wrapping_add(mem.r16(last.wrapping_add(2)) as u32);
        let hard_lim = mem.r16(G_SND_IOP.wrapping_add(0xabe)) as u32;
        mem.w32(scratch, gap_start);
        mem.w32(scratch.wrapping_add(4), hard_lim.wrapping_sub(gap_start));
        spumem_clamp_range(mem, scratch, scratch.wrapping_add(4));
        let len = mem.r32(scratch.wrapping_add(4)) as i32;
        if len > best_len {
            best_len = len;
            mem.w32(out_addr, mem.r32(scratch));
        }
    }

    let addr = mem.r32(out_addr) << 6;
    mem.w32(out_addr, addr);
    (best_len as u32) << 6
}

/// `SndVoice_AddFx` 0x2deb38
pub fn snd_voice_add_fx<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    desc: u32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    if (mem.r16(vrec.wrapping_add(0x24)) & 4) == 0 {
        return -7;
    }
    let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
    for ch in 0..nch {
        let base_off = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
            .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
        let hw_v = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
        let soft_idx = hw_v.wrapping_sub(base_off);
        cb.call(mem, FN_SOFTVOICE_ADD_FX, soft_idx as u32, ch, desc, 0);
    }
    0
}

/// `SndVoice_RemoveFx` 0x2debf8
pub fn snd_voice_remove_fx<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    voice_idx: i32,
    prio: i32,
) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    if (mem.r16(vrec.wrapping_add(0x24)) & 4) == 0 {
        return 0;
    }
    let nch = mem.r8(vrec.wrapping_add(0x23)) as i32;
    for ch in 0..nch {
        let base_off = (mem.r8(G_SND.wrapping_add(0x2b)) as i32)
            .wrapping_add(mem.r8(G_SND.wrapping_add(0x2c)) as i32);
        let hw_v = mem.r16(vrec.wrapping_add(4 + (ch as u32) * 2)) as i16 as i32;
        let soft_idx = hw_v.wrapping_sub(base_off);
        cb.call(mem, FN_SOFTVOICE_REMOVE_FX, soft_idx as u32, prio, 0, 0);
    }
    0
}
