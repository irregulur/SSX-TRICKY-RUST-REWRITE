//! EA `lib-snd` high-level stream manager & format helpers (`SLUS_203.26`, row G10z7):
//! - `SndStream_StartVoice` `0x2d17b0`, `SndFormat_BytesPerSecond` `0x2d1840`,
//!   `SndStream_CloseAll` `0x2d18c8`, `SndStream_Get` `0x2d1928`,
//!   `SndStream_RemoveQueued` `0x2d1960`, `SndStream_ReleasePacketCb` `0x2d1a80`,
//!   `SndStream_ConsumeBytes` `0x2d1ab8`, `SndStream_OnHeaderChunk` `0x2d1b70`,
//!   `SndStream_OnCountChunk` `0x2d1e30`, `SndStream_OnEndChunk` `0x2d2090`,
//!   `SndStream_ParseChunk` `0x2d20c8`, `SndStream_IsPrebuffering` `0x2d2178`,
//!   `SndStream_UpdateAll` `0x2d2270`, `SndStream_CountOpen` `0x2d24a8`,
//!   `SndStream_Create` `0x2d24e0`, `SndStream_Open` `0x2d2888`, `SndStream_Close` `0x2d28a8`,
//!   `SndStream_QueueFile` `0x2d2948`, `SndStream_Stop` `0x2d2968`,
//!   `SndStream_CalcSize` `0x2d2a88`, `SndStream_CalcMemSize` `0x2d2ac0`,
//!   `SndStream_SetPrebufferMs` `0x2d2d50`, `SndStream_QueueHandle` `0x2d2db0`,
//!   `SndStream_OpenEx` `0x2d2dd8`, `SndStream_SetPan` `0x2d2eb8`, `SndStream_SetLowWater` `0x2d2f50`

use crate::libsnd_alloc::snd_handle_add_fx;
use crate::libsnd_core::CoreCall;
use crate::libsnd_dsp::{FxCall, SndMem};
use crate::libsnd_iop::{FN_MEMSET, FN_SNDMEM_FREE};
use crate::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use crate::libsnd_streamvoice::{
    snd_add_stream_task, snd_remove_stream_task, snd_stream_find_request,
    stream_voice_calc_mem_size, stream_voice_create, stream_voice_destroy,
    stream_voice_get_free_blocks, stream_voice_get_queued_bytes, stream_voice_stop, G_SND,
};

pub const G_STREAMS: u32 = 0x0035_0768; // 32 pointers to stream objects

pub const FN_STRM_CALC_MEM_SIZE: u32 = 0x002c_6e48;
pub const FN_STRM_CREATE: u32 = 0x002c_6e70;
pub const FN_VIDEO_STREAM_CLOSE: u32 = 0x002c_7178;
pub const FN_STRM_SET_LOW_WATER: u32 = 0x002c_7270;
pub const FN_STRM_STOP: u32 = 0x002c_7858;
pub const FN_STRM_GET_PACKET: u32 = 0x002c_7a28;
pub const FN_STRM_RELEASE_PACKET: u32 = 0x002c_7b30;
pub const FN_STRM_GET_BUFFERED_BYTES: u32 = 0x002c_7c10;
pub const FN_STRM_GET_STATE: u32 = 0x002c_7c40;
pub const FN_STRM_GET_BUFFER_SIZE: u32 = 0x002c_7cb8;

pub const FN_SNDSTREAM_CLOSE_ALL: u32 = 0x002d_18c8;
pub const FN_SNDSTREAM_RELEASE_PKT_CB: u32 = 0x002d_1a80;
pub const FN_SNDSTREAM_CONSUME_BYTES: u32 = 0x002d_1ab8;
pub const FN_SNDSTREAM_ON_DATA_CHUNK: u32 = 0x002d_1e88;
pub const FN_SNDSTREAM_UPDATE_ALL: u32 = 0x002d_2270;
pub const FN_SNDSTREAM_QUEUE: u32 = 0x002d_2728;
pub const FN_SNDHANDLE_SET_PAN: u32 = 0x002d_3480;
pub const FN_STREAMVOICE_PLAY: u32 = 0x002d_f3b0;

const FOURCC_SCDL: u32 = 0x6c44_4353;
const FOURCC_SCHL: u32 = 0x6c48_4353;
const FOURCC_SCEL: u32 = 0x6c45_4353;
const FOURCC_SCCL: u32 = 0x6c43_4353;

/// Extra host hooks needed by `SndStream_*` beyond `CoreCall`.
pub trait StreamCall<M: SndMem>: CoreCall<M> {
    /// `Strm_Create` `0x2c6e70` (5 args).
    fn strm_create(
        &mut self,
        mem: &mut M,
        slots: i32,
        a1: i32,
        a2: i32,
        buf: u32,
        buf_sz: i32,
    ) -> u32;

    /// `SndStream_Queue` `0x2d2728` (5 args).
    fn stream_queue(
        &mut self,
        mem: &mut M,
        stream_idx: i32,
        src: u32,
        offset: u32,
        len: u32,
        mode: i32,
    ) -> i32;

    /// Header-chunk callback `cb(ev)` where `ev` holds `[3, a0, a1, 0, req_handle]`.
    fn header_cb(&mut self, mem: &mut M, fn_ptr: u32, a0: u32, a1: u32, req_handle: u32);
}

fn memcmp_mem<M: SndMem>(mem: &M, a: u32, b: u32, len: u32) -> bool {
    for i in 0..len {
        if mem.r8(a.wrapping_add(i)) != mem.r8(b.wrapping_add(i)) {
            return true;
        }
    }
    false
}

/// `SndStream_StartVoice` 0x2d17b0
pub fn snd_stream_start_voice<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream: u32,
) {
    let sv_idx = mem.r32(stream.wrapping_add(0x0c));
    let h = cb.call(
        mem,
        FN_STREAMVOICE_PLAY,
        sv_idx,
        stream.wrapping_add(0x1c) as i32,
        stream.wrapping_add(0x24),
        stream.wrapping_add(0xf4),
    );
    mem.w32(stream.wrapping_add(8), h as u32);
    if mem.r32(stream.wrapping_add(0x11c)) != 0 {
        let cur_h = mem.r32(stream.wrapping_add(8));
        snd_handle_add_fx(mem, cb, cur_h, stream.wrapping_add(0x10c));
    }
    mem.w8(stream.wrapping_add(0x14), 1);
}

/// `SndFormat_BytesPerSecond` 0x2d1840
pub fn snd_format_bytes_per_second<M: SndMem>(mem: &M, fmt: u32) -> i32 {
    let rate = mem.r16(fmt) as i32;
    let nch = mem.r8(fmt.wrapping_add(2)) as i32;
    let codec = mem.r8(fmt.wrapping_add(3));
    let prod = rate.wrapping_mul(nch);
    match codec {
        5 => prod.wrapping_mul(0x92) >> 8,
        10 => prod.wrapping_mul(0x88) >> 8,
        4 => prod.wrapping_mul(0x33) >> 8,
        8 => prod.wrapping_mul(0x200) >> 8,
        14 => nch.wrapping_mul(12),
        15 => nch << 3,
        _ => 0,
    }
}

/// `SndStream_CloseAll` 0x2d18c8
pub fn snd_stream_close_all<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) -> i32 {
    let max_streams = mem.r8(G_SND.wrapping_add(0x3a)) as i32;
    for i in 0..max_streams {
        snd_stream_close(mem, cb, i);
    }
    0
}

/// `SndStream_Get` 0x2d1928
pub fn snd_stream_get<M: SndMem>(mem: &M, idx: i32) -> u32 {
    if idx < 0 || idx >= mem.r8(G_SND.wrapping_add(0x3a)) as i32 {
        return 0;
    }
    mem.r32(G_STREAMS.wrapping_add((idx << 2) as u32))
}

/// `SndStream_RemoveQueued` 0x2d1960
pub fn snd_stream_remove_queued<M: SndMem>(mem: &mut M, handle: u32) {
    let idx = handle & 0xff;
    let stream = mem.r32(G_STREAMS.wrapping_add(idx << 2));
    let cnt = mem.r8(stream.wrapping_add(0x16)) as i8 as i32;
    let mut dst_i = 0i32;
    for src_i in 0..cnt {
        let arr = mem.r32(stream);
        let src = arr.wrapping_add((src_i.wrapping_mul(0x2c)) as u32);
        if mem.r32(src.wrapping_add(4)) == handle {
            continue;
        }
        if (mem.r8(stream.wrapping_add(0x17)) as i8 as i32) == src_i {
            mem.w8(stream.wrapping_add(0x17), dst_i as u8);
        }
        let dst = arr.wrapping_add((dst_i.wrapping_mul(0x2c)) as u32);
        for k in 0..0x2cu32 {
            let b = mem.r8(src.wrapping_add(k));
            mem.w8(dst.wrapping_add(k), b);
        }
        dst_i += 1;
    }
    let new_cnt = mem.r8(stream.wrapping_add(0x16)).wrapping_sub(1);
    mem.w8(stream.wrapping_add(0x16), new_cnt);
    if (new_cnt as i8) < (mem.r8(stream.wrapping_add(0x17)) as i8) {
        let cur = mem.r8(stream.wrapping_add(0x17)).wrapping_sub(1);
        mem.w8(stream.wrapping_add(0x17), cur);
    }
}

/// `SndStream_ReleasePacketCb` 0x2d1a80
pub fn snd_stream_release_packet_cb<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    pkt_ptr: u32,
) {
    let pkt = mem.r32(pkt_ptr.wrapping_sub(4));
    let idx = mem.r8(pkt) as u32;
    let stream = mem.r32(G_STREAMS.wrapping_add(idx << 2));
    let strm_h = mem.r32(stream.wrapping_add(4));
    cb.call(mem, FN_STRM_RELEASE_PACKET, strm_h, pkt as i32, 0, 0);
}

/// `SndStream_ConsumeBytes` 0x2d1ab8
pub fn snd_stream_consume_bytes<M: SndMem>(
    mem: &mut M,
    _a0: u32,
    mut bytes: u32,
    p_req_ptr: u32,
) {
    let mut iter = 0i32;
    loop {
        let mut leftover = 0u32;
        iter += 1;
        let req = mem.r32(p_req_ptr);
        if iter >= 201 {
            let h = mem.r32(req.wrapping_add(4));
            snd_stream_remove_queued(mem, h);
            return;
        }
        let rem = mem.r32(req.wrapping_add(0x1c));
        if rem < bytes {
            leftover = bytes.wrapping_sub(rem);
            bytes = rem;
        }
        let played = mem.r32(req.wrapping_add(0x14)).wrapping_add(bytes);
        mem.w32(req.wrapping_add(0x14), played);
        let new_rem = mem.r32(req.wrapping_add(0x1c)).wrapping_sub(bytes);
        mem.w32(req.wrapping_add(0x1c), new_rem);
        if played >= mem.r32(req.wrapping_add(0x18)) {
            let h = mem.r32(req.wrapping_add(4));
            snd_stream_remove_queued(mem, h);
        }
        if leftover == 0 {
            return;
        }
        bytes = leftover;
    }
}

/// `SndStream_OnHeaderChunk` 0x2d1b70
pub fn snd_stream_on_header_chunk<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
    pkt: u32,
) -> i32 {
    let stream = mem.r32(G_STREAMS.wrapping_add((stream_idx << 2) as u32));
    let cur_req_idx = mem.r8(stream.wrapping_add(0x17)) as i8 as i32;
    let req = mem
        .r32(stream)
        .wrapping_add((cur_req_idx.wrapping_mul(0x2c)) as u32);
    let out_len_addr = cb.alloc_scratch();
    cb.parse_header(
        mem,
        0,
        pkt.wrapping_add(8),
        stream.wrapping_add(0x20),
        stream.wrapping_add(0x8c),
        out_len_addr,
    );
    mem.w8(req.wrapping_add(0x2a), 0);
    let total_len = mem.r32(out_len_addr);
    mem.w32(req.wrapping_add(0x18), total_len);

    let mut off = 0u32;
    while mem.r32(stream.wrapping_add(0xd4).wrapping_add(off)) != 0 {
        let a0 = mem.r32(stream.wrapping_add(0xd4).wrapping_add(off));
        let a1 = mem.r32(stream.wrapping_add(0xe4).wrapping_add(off));
        let req_h = mem.r32(req.wrapping_add(4));
        mem.w32(stream.wrapping_add(0xd4).wrapping_add(off), 0);
        mem.w32(stream.wrapping_add(0xe4).wrapping_add(off), 0);
        let n_cbs = mem.r8(G_SND.wrapping_add(0x1de)) as i8 as i32;
        for k in 0..n_cbs {
            let f = mem.r32(G_SND.wrapping_add(0x21c).wrapping_add((k << 2) as u32));
            cb.header_cb(mem, f, a0, a1, req_h);
        }
        off = off.wrapping_add(4);
    }

    let strm_h = mem.r32(stream.wrapping_add(4));
    cb.call(mem, FN_STRM_RELEASE_PACKET, strm_h, pkt as i32, 0, 0);
    let bps = snd_format_bytes_per_second(mem, stream.wrapping_add(0x20));
    mem.w32(req.wrapping_add(0x10), bps as u32);

    let diff = memcmp_mem(mem, stream.wrapping_add(0x1c), stream.wrapping_add(0x20), 4)
        || memcmp_mem(mem, stream.wrapping_add(0x24), stream.wrapping_add(0x8c), 0x68)
        || mem.r32(stream.wrapping_add(0xa4)) != 0;

    if diff {
        if mem.r16(stream.wrapping_add(0x1c)) != 0 {
            mem.w8(stream.wrapping_add(0x14), 2);
            return 0;
        }
        for i in 0..4u32 {
            let b = mem.r8(stream.wrapping_add(0x20).wrapping_add(i));
            mem.w8(stream.wrapping_add(0x1c).wrapping_add(i), b);
        }
        for i in 0..0x68u32 {
            let b = mem.r8(stream.wrapping_add(0x8c).wrapping_add(i));
            mem.w8(stream.wrapping_add(0x24).wrapping_add(i), b);
        }
        mem.w32(stream.wrapping_add(0xa4), 0);
    }

    if (mem.r8(stream.wrapping_add(0x14)) as i8) != 1 {
        snd_stream_start_voice(mem, cb, stream);
        mem.w8(stream.wrapping_add(0x14), 1);
    }
    0
}

/// `SndStream_OnCountChunk` 0x2d1e30
pub fn snd_stream_on_count_chunk<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream: u32,
    pkt: u32,
) {
    let strm_h = mem.r32(stream.wrapping_add(4));
    cb.call(mem, FN_STRM_RELEASE_PACKET, strm_h, pkt as i32, 0, 0);
    let cur = mem.r8(stream.wrapping_add(0x17)) as i8 as i32;
    let req = mem.r32(stream).wrapping_add((cur.wrapping_mul(0x2c)) as u32);
    let cnt = mem.r32(pkt.wrapping_add(8));
    mem.w32(req.wrapping_add(0x24), cnt);
}

/// `SndStream_OnEndChunk` 0x2d2090
pub fn snd_stream_on_end_chunk<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream: u32,
    pkt: u32,
) {
    let strm_h = mem.r32(stream.wrapping_add(4));
    cb.call(mem, FN_STRM_RELEASE_PACKET, strm_h, pkt as i32, 0, 0);
    let next = mem.r8(stream.wrapping_add(0x17)).wrapping_add(1);
    mem.w8(stream.wrapping_add(0x17), next);
}

/// `SndStream_ParseChunk` 0x2d20c8
pub fn snd_stream_parse_chunk<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
    pkt: u32,
) -> i32 {
    let stream = mem.r32(G_STREAMS.wrapping_add((stream_idx << 2) as u32));
    match mem.r32(pkt) {
        FOURCC_SCDL => {
            cb.call(mem, FN_SNDSTREAM_ON_DATA_CHUNK, stream, pkt as i32, 0, 0);
            1
        }
        FOURCC_SCHL => {
            snd_stream_on_header_chunk(mem, cb, stream_idx, pkt);
            0
        }
        FOURCC_SCEL => {
            snd_stream_on_end_chunk(mem, cb, stream, pkt);
            1
        }
        FOURCC_SCCL => {
            snd_stream_on_count_chunk(mem, cb, stream, pkt);
            1
        }
        _ => {
            let strm_h = mem.r32(stream.wrapping_add(4));
            cb.call(mem, FN_STRM_RELEASE_PACKET, strm_h, pkt as i32, 0, 0);
            1
        }
    }
}

/// `SndStream_IsPrebuffering` 0x2d2178
pub fn snd_stream_is_prebuffering<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream: u32,
) -> i32 {
    let cur = mem.r8(stream.wrapping_add(0x17)) as i8;
    let cap = mem.r8(stream.wrapping_add(0x15)) as i8;
    if cur >= cap {
        return 0;
    }
    let req = mem
        .r32(stream)
        .wrapping_add(((cur as i32).wrapping_mul(0x2c)) as u32);
    let bps = mem.r32(req.wrapping_add(0x10));
    if bps == 0 {
        return 0;
    }
    let pre_ms = mem.r16(req.wrapping_add(0x28)) as i16 as i32;
    if pre_ms < 0 {
        return 1;
    }
    if pre_ms == 0 {
        return 0;
    }
    let strm_h = mem.r32(stream.wrapping_add(4));
    let mut buf_bytes = cb.call(mem, FN_STRM_GET_BUFFERED_BYTES, strm_h, 0, 0, 0) as u32;
    if buf_bytes > 0x003d_0900 {
        buf_bytes = 0x003d_0900;
    }
    let have_ms = buf_bytes.wrapping_mul(1000) / bps;
    if have_ms >= (pre_ms as u32) {
        mem.w16(req.wrapping_add(0x28), 0);
        return 0;
    }
    let strm_h2 = mem.r32(stream.wrapping_add(4));
    if cb.call(mem, FN_STRM_GET_STATE, strm_h2, 0, 0, 0) == 2 {
        mem.w16(req.wrapping_add(0x28), 0);
        return 0;
    }
    1
}

/// `SndStream_UpdateAll` 0x2d2270
pub fn snd_stream_update_all<M: SndMem, C: StreamCall<M>>(mem: &mut M, cb: &mut C) {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let max_streams = mem.r8(G_SND.wrapping_add(0x3a)) as i32;
    for i in 0..max_streams {
        let stream = mem.r32(G_STREAMS.wrapping_add((i << 2) as u32));
        if stream == 0 {
            continue;
        }
        if mem.r8(stream.wrapping_add(0x16)) == 0 {
            continue;
        }
        if (mem.r8(stream.wrapping_add(0x14)) as i8) == 2 {
            let sv_idx = mem.r32(stream.wrapping_add(0x0c)) as i32;
            if (stream_voice_get_queued_bytes(mem, sv_idx) as i32) > 0 {
                continue;
            }
            for k in 0..4u32 {
                let b = mem.r8(stream.wrapping_add(0x20).wrapping_add(k));
                mem.w8(stream.wrapping_add(0x1c).wrapping_add(k), b);
            }
            for k in 0..0x68u32 {
                let b = mem.r8(stream.wrapping_add(0x8c).wrapping_add(k));
                mem.w8(stream.wrapping_add(0x24).wrapping_add(k), b);
            }
            mem.w32(stream.wrapping_add(0xa4), 0);
            let sv_idx2 = mem.r32(stream.wrapping_add(0x0c)) as i32;
            stream_voice_stop(mem, cb, sv_idx2);
            snd_stream_start_voice(mem, cb, stream);
        }
        if snd_stream_is_prebuffering(mem, cb, stream) != 0 {
            continue;
        }
        let mut budget = if (mem.r8(stream.wrapping_add(0x14)) as i8) == 1 {
            let sv_idx = mem.r32(stream.wrapping_add(0x0c)) as i32;
            stream_voice_get_free_blocks(mem, sv_idx)
        } else {
            10
        };
        if budget == 0 {
            continue;
        }
        while budget > 0 {
            let strm_h = mem.r32(stream.wrapping_add(4));
            let pkt = cb.call(mem, FN_STRM_GET_PACKET, strm_h, 0, 0, 0) as u32;
            budget -= 1;
            let cont = if pkt != 0 {
                snd_stream_parse_chunk(mem, cb, i, pkt)
            } else {
                0
            };
            if cont == 0 {
                break;
            }
        }
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
}

/// `SndStream_CountOpen` 0x2d24a8
pub fn snd_stream_count_open<M: SndMem>(mem: &M) -> i32 {
    let max_streams = mem.r8(G_SND.wrapping_add(0x3a)) as i32;
    let mut cnt = 0i32;
    for i in 0..max_streams {
        if mem.r32(G_STREAMS.wrapping_add((i << 2) as u32)) != 0 {
            cnt += 1;
        }
    }
    cnt
}

/// `SndStream_Create` 0x2d24e0
#[allow(clippy::too_many_arguments)]
pub fn snd_stream_create<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    play_opts: u32,
    max_reqs: i32,
    max_blocks: i32,
    mem_buf: u32,
    mem_sz: i32,
    ext_strm: u32,
    is_ext: i32,
) -> i32 {
    let max_streams = mem.r8(G_SND.wrapping_add(0x3a)) as i32;
    let mut slot = -1i32;
    for i in 0..max_streams {
        if mem.r32(G_STREAMS.wrapping_add((i << 2) as u32)) == 0 {
            slot = i;
            break;
        }
    }
    if slot < 0 {
        return -9;
    }

    let s = mem_buf;
    cb.call(mem, FN_MEMSET, s, 0, 0x124, 0);
    let req_arr = s.wrapping_add(0x124);
    mem.w32(s, req_arr);
    let req_bytes = max_reqs.wrapping_mul(0x2c);
    let sv_mem = req_arr.wrapping_add(req_bytes as u32);
    let rem_after_reqs = mem_sz.wrapping_sub(0x124).wrapping_sub(req_bytes);
    let sv_sz = stream_voice_calc_mem_size(mem, cb, max_blocks);
    let strm_mem = sv_mem.wrapping_add(sv_sz as u32);
    let strm_sz = rem_after_reqs.wrapping_sub(sv_sz);

    let sv_sz2 = stream_voice_calc_mem_size(mem, cb, max_blocks);
    let sv_idx = stream_voice_create(
        mem,
        cb,
        FN_SNDSTREAM_RELEASE_PKT_CB,
        FN_SNDSTREAM_CONSUME_BYTES,
        s,
        sv_mem,
        sv_sz2 as u32,
    );
    mem.w32(s.wrapping_add(0x0c), sv_idx as u32);
    if sv_idx < 0 {
        return sv_idx;
    }

    if is_ext != 0 {
        mem.w8(s.wrapping_add(0x18), 1);
        mem.w32(s.wrapping_add(4), ext_strm);
    } else {
        let strm_h = cb.strm_create(mem, max_reqs.wrapping_add(2), 1, 1, strm_mem, strm_sz);
        mem.w8(s.wrapping_add(0x18), 0);
        mem.w32(s.wrapping_add(4), strm_h);
        let buf_sz = cb.call(mem, FN_STRM_GET_BUFFER_SIZE, strm_h, 0, 0, 0);
        let low = buf_sz / 3;
        let strm_h2 = mem.r32(s.wrapping_add(4));
        snd_stream_set_low_water(mem, cb, strm_h2 as i32, low);
    }

    mem.w32(s.wrapping_add(0x10), 0);
    mem.w32(s.wrapping_add(8), u32::MAX);
    mem.w8(s.wrapping_add(0x15), max_reqs as u8);
    for i in 0..0x18u32 {
        let b = mem.r8(play_opts.wrapping_add(i));
        mem.w8(s.wrapping_add(0xf4).wrapping_add(i), b);
    }

    if snd_stream_count_open(mem) == 0 {
        snd_add_stream_task(mem, FN_SNDSTREAM_UPDATE_ALL);
        mem.w32(G_SND.wrapping_add(0x23c), FN_SNDSTREAM_CLOSE_ALL);
    }
    mem.w32(G_STREAMS.wrapping_add((slot << 2) as u32), s);
    mem.w32(s.wrapping_add(0xa4), 0);
    snd_stream_stop(mem, cb, slot);
    slot
}

/// `SndStream_Open` 0x2d2888
pub fn snd_stream_open<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    play_opts: u32,
    max_reqs: i32,
    max_blocks: i32,
    mem_buf: u32,
    mem_sz: i32,
) -> i32 {
    snd_stream_create(mem, cb, play_opts, max_reqs, max_blocks, mem_buf, mem_sz, 0, 0)
}

/// `SndStream_Close` 0x2d28a8
pub fn snd_stream_close<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
) -> i32 {
    let stream = snd_stream_get(mem, stream_idx);
    if stream == 0 {
        return -8;
    }
    snd_stream_stop(mem, cb, stream_idx);
    if snd_stream_count_open(mem) == 1 {
        snd_remove_stream_task(mem, FN_SNDSTREAM_UPDATE_ALL);
        mem.w32(G_SND.wrapping_add(0x23c), 0);
    }
    let sv_idx = mem.r32(stream.wrapping_add(0x0c)) as i32;
    stream_voice_destroy(mem, cb, sv_idx);
    let is_ext = mem.r8(stream.wrapping_add(0x18)) as i8;
    let strm_h = mem.r32(stream.wrapping_add(4));
    mem.w32(G_STREAMS.wrapping_add((stream_idx << 2) as u32), 0);
    if is_ext == 0 {
        cb.call(mem, FN_VIDEO_STREAM_CLOSE, strm_h, 0, 0, 0);
    }
    0
}

/// `SndStream_QueueFile` 0x2d2948
pub fn snd_stream_queue_file<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
    path: u32,
    offset: u32,
    len: u32,
) -> i32 {
    cb.stream_queue(mem, stream_idx, path, offset, len, 0)
}

/// `SndStream_Stop` 0x2d2968
pub fn snd_stream_stop<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
) -> i32 {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let stream = snd_stream_get(mem, stream_idx);
    if stream == 0 {
        cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
        return -8;
    }
    if (mem.r32(stream.wrapping_add(8)) as i32) >= 0 {
        let sv_idx = mem.r32(stream.wrapping_add(0x0c)) as i32;
        stream_voice_stop(mem, cb, sv_idx);
    }
    mem.w32(stream.wrapping_add(8), u32::MAX);
    if mem.r8(stream.wrapping_add(0x18)) == 0 {
        let strm_h = mem.r32(stream.wrapping_add(4));
        cb.call(mem, FN_STRM_STOP, strm_h, 0, 0, 0);
    }
    if mem.r32(stream.wrapping_add(0xa4)) != 0 {
        let nch = mem.r8(stream.wrapping_add(0x22)) as i32;
        for c in 0..nch {
            let p = mem.r32(stream.wrapping_add(0xa4).wrapping_add((c << 2) as u32));
            cb.call(mem, FN_SNDMEM_FREE, p, 0, 0, 0);
        }
    }
    mem.w8(stream.wrapping_add(0x16), 0);
    mem.w8(stream.wrapping_add(0x17), 0);
    mem.w32(stream.wrapping_add(0x20), 0);
    mem.w8(stream.wrapping_add(0x14), 0);
    mem.w32(stream.wrapping_add(0x1c), 0);
    cb.call(mem, FN_MEMSET, stream.wrapping_add(0x24), 0, 0x68, 0);
    cb.call(mem, FN_MEMSET, stream.wrapping_add(0x8c), 0, 0x68, 0);
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    0
}

/// `SndStream_CalcSize` 0x2d2a88
pub fn snd_stream_calc_size<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    max_reqs: i32,
    max_blocks: i32,
) -> i32 {
    max_reqs
        .wrapping_mul(0x2c)
        .wrapping_add(0x124)
        .wrapping_add(stream_voice_calc_mem_size(mem, cb, max_blocks))
}

/// `SndStream_CalcMemSize` 0x2d2ac0
pub fn snd_stream_calc_mem_size<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    max_reqs: i32,
    max_blocks: i32,
) -> i32 {
    let base = snd_stream_calc_size(mem, cb, max_reqs, max_blocks);
    let strm_sz = cb.call(
        mem,
        FN_STRM_CALC_MEM_SIZE,
        max_reqs.wrapping_add(1) as u32,
        1,
        1,
        0,
    );
    base.wrapping_add(strm_sz)
}

/// `SndStream_SetPrebufferMs` 0x2d2d50
pub fn snd_stream_set_prebuffer_ms<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    req_handle: u32,
    ms: u16,
) -> i32 {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let mut rc = -8i32;
    let req = snd_stream_find_request(mem, cb, req_handle as i32);
    if req != 0 {
        mem.w16(req.wrapping_add(0x28), ms);
        rc = 0;
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    rc
}

/// `SndStream_QueueHandle` 0x2d2db0
pub fn snd_stream_queue_handle<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
    handle: u32,
    len: u32,
) -> i32 {
    cb.stream_queue(mem, stream_idx, handle, 0, len, 2)
}

/// `SndStream_OpenEx` 0x2d2dd8
pub fn snd_stream_open_ex<M: SndMem, C: StreamCall<M>>(
    mem: &mut M,
    cb: &mut C,
    ext_strm: u32,
    play_opts: u32,
    max_reqs: i32,
    max_blocks: i32,
    mem_buf: u32,
    mem_sz: i32,
) -> i32 {
    snd_stream_create(
        mem, cb, play_opts, max_reqs, max_blocks, mem_buf, mem_sz, ext_strm, 1,
    )
}

/// `SndStream_SetPan` 0x2d2eb8
pub fn snd_stream_set_pan<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
    pan: u16,
    dist: u16,
) -> i32 {
    let stream = snd_stream_get(mem, stream_idx);
    if stream == 0 {
        return -8;
    }
    mem.w16(stream.wrapping_add(0xfc), pan);
    mem.w16(stream.wrapping_add(0xfe), dist);
    let h = mem.r32(stream.wrapping_add(8));
    cb.call(mem, FN_SNDHANDLE_SET_PAN, h, pan as i32, dist as u32, 0);
    0
}

/// `SndStream_SetLowWater` 0x2d2f50
pub fn snd_stream_set_low_water<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    stream_idx: i32,
    low: i32,
) -> i32 {
    let stream = snd_stream_get(mem, stream_idx);
    if stream == 0 {
        return -8;
    }
    let strm_h = mem.r32(stream.wrapping_add(4));
    cb.call(mem, FN_STRM_SET_LOW_WATER, strm_h, low, 0, 0);
    0
}
