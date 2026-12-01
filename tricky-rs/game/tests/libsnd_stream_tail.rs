//! Runner checks for row G10z7: 26 `lib-snd` `SndStream_*` & `SndFormat_BytesPerSecond` functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_alloc::{AllocCall, FN_SNDHANDLE_STOP, FN_SNDVOICE_VALIDATE};
use tricky_game::libsnd_core::{CoreCall, FN_SNDSOUND_PARSE_HEADER};
use tricky_game::libsnd_dsp::{FxCall, SndMem};
use tricky_game::libsnd_iop::{IopCall, FN_MEMSET, FN_SNDMEM_FREE};
use tricky_game::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use tricky_game::libsnd_stream::{
    self, StreamCall, FN_SNDHANDLE_SET_PAN, FN_SNDSTREAM_ON_DATA_CHUNK, FN_SNDSTREAM_QUEUE,
    FN_STREAMVOICE_PLAY, FN_STRM_CALC_MEM_SIZE, FN_STRM_CREATE, FN_STRM_GET_BUFFERED_BYTES,
    FN_STRM_GET_BUFFER_SIZE, FN_STRM_GET_PACKET, FN_STRM_GET_STATE, FN_STRM_RELEASE_PACKET,
    FN_STRM_SET_LOW_WATER, FN_STRM_STOP, FN_VIDEO_STREAM_CLOSE, G_STREAMS,
};
use tricky_game::libsnd_streamvoice::{
    FN_SND_STREAM_GET, FN_SV_NO_CREATE_HOOK, FN_SV_NO_DESTROY_HOOK, FN_SV_NO_EXTRA_MEM, G_SND,
    G_STREAM_VOICES,
};
use tricky_game::libsnd_xfer::FN_SOFTVOICE_ADD_FX;

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x4_0000;
const PAN_SCRATCH: u32 = HEAP_BASE + 0x3d000;
const ALLOC_SCRATCH: u32 = HEAP_BASE + 0x3e000;

const FAKE_HDR_CB: u32 = 0x002d_c338;

struct DualMem {
    glob: Vec<u8>,
    heap: Vec<u8>,
}

impl DualMem {
    fn new(r: &mut Runner) -> Self {
        let mut glob = vec![0u8; GLOB_SIZE];
        r.mem.read(GLOB_BASE, &mut glob).unwrap();
        let heap = vec![0u8; HEAP_SIZE];
        r.mem.write(HEAP_BASE, &heap).unwrap();
        Self { glob, heap }
    }
}

impl SndMem for DualMem {
    fn r8(&self, addr: u32) -> u8 {
        if addr >= GLOB_BASE && addr < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(addr - GLOB_BASE) as usize]
        } else {
            self.heap[(addr - HEAP_BASE) as usize]
        }
    }
    fn w8(&mut self, addr: u32, val: u8) {
        if addr >= GLOB_BASE && addr < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(addr - GLOB_BASE) as usize] = val;
        } else {
            self.heap[(addr - HEAP_BASE) as usize] = val;
        }
    }
}

fn sync_both(r: &mut Runner, m: &mut DualMem, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        m.w8(addr + i as u32, b);
    }
    r.mem.write(addr, data).unwrap();
}

fn w8_both(r: &mut Runner, m: &mut DualMem, addr: u32, val: u8) {
    sync_both(r, m, addr, &[val]);
}

fn w16_both(r: &mut Runner, m: &mut DualMem, addr: u32, val: u16) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn w32_both(r: &mut Runner, m: &mut DualMem, addr: u32, val: u32) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn assert_eq_range(r: &mut Runner, m: &DualMem, addr: u32, len: usize, label: &str) {
    let mut got = vec![0u8; len];
    r.mem.read(addr, &mut got).unwrap();
    let mut exp = vec![0u8; len];
    for (i, slot) in exp.iter_mut().enumerate() {
        *slot = m.r8(addr + i as u32);
    }
    assert_eq!(got, exp, "memory mismatch: {label}");
}

fn call_r(r: &mut Runner, addr: u32, args: &[u64]) -> i32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as i32
}

#[derive(Default)]
struct EnvState {
    log: Vec<Vec<u32>>,
    buffered_bytes: u32,
    strm_state: i32,
    packets: Vec<u32>,
    pkt_idx: usize,
    parse_fmt: [u8; 4],
    parse_total_len: u32,
    parse_cb_a0: u32,
    parse_cb_a1: u32,
}

impl EnvState {
    fn reset(&mut self) {
        self.log.clear();
        self.buffered_bytes = 0;
        self.strm_state = 1;
        self.packets.clear();
        self.pkt_idx = 0;
        self.parse_fmt = [0x44, 0xac, 2, 5]; // 44100 Hz, 2ch, codec 5
        self.parse_total_len = 88200;
        self.parse_cb_a0 = 0;
        self.parse_cb_a1 = 0;
    }
}

struct RustCb {
    st: EnvState,
}

impl RustCb {
    fn new() -> Self {
        let mut st = EnvState::default();
        st.reset();
        Self { st }
    }
}

impl FxCall<DualMem> for RustCb {
    fn call(&mut self, mem: &mut DualMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_SND_STREAM_GET => libsnd_stream::snd_stream_get(mem, a0 as i32) as i32,
            FN_SV_NO_EXTRA_MEM | FN_SV_NO_CREATE_HOOK | FN_SV_NO_DESTROY_HOOK => 0,
            FN_MEMSET => {
                for i in 0..a2 {
                    mem.w8(a0 + i, a1 as u8);
                }
                self.st.log.push(vec![target, a0, a1 as u32, a2]);
                a0 as i32
            }
            FN_SNDMEM_FREE => {
                libsnd_core_free_noop(&mut self.st.log, a0);
                0
            }
            FN_STREAMVOICE_PLAY => {
                self.st.log.push(vec![target, a0, a1 as u32, a2, a3]);
                0x0200
            }
            FN_SNDVOICE_VALIDATE => {
                self.st.log.push(vec![target, a0]);
                if (a0 as i32) >= 0 { (a0 & 0xff) as i32 } else { -7 }
            }
            FN_STRM_CALC_MEM_SIZE => {
                self.st.log.push(vec![target, a0, a1 as u32, a2]);
                0x2000
            }
            FN_STRM_GET_BUFFER_SIZE => {
                self.st.log.push(vec![target, a0]);
                0x1800
            }
            FN_STRM_GET_BUFFERED_BYTES => {
                self.st.log.push(vec![target, a0]);
                self.st.buffered_bytes as i32
            }
            FN_STRM_GET_STATE => {
                self.st.log.push(vec![target, a0]);
                self.st.strm_state
            }
            FN_STRM_GET_PACKET => {
                let p = self.st.packets.get(self.st.pkt_idx).copied().unwrap_or(0);
                self.st.pkt_idx += 1;
                self.st.log.push(vec![target, a0, p]);
                p as i32
            }
            _ => {
                self.st.log.push(vec![target, a0, a1 as u32, a2, a3]);
                0
            }
        }
    }
}

fn libsnd_core_free_noop(log: &mut Vec<Vec<u32>>, ptr: u32) {
    log.push(vec![FN_SNDMEM_FREE, ptr]);
}

impl IopCall<DualMem> for RustCb {
    fn softvoice_start(&mut self, _: &mut DualMem, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32) {}
    fn sif_call_rpc(&mut self, _: &mut DualMem, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32) -> i32 { 0 }
    fn softmix_init(&mut self, _: &mut DualMem, _: u32, _: u8, _: u8, _: u32) {}
    fn sif_load_module(&mut self, _: &mut DualMem, _: &[u8], _: u32, _: u32) -> i32 { 0 }
    fn dts_get_work_size(&mut self, _: &mut DualMem, _: u32, _: u32, _: u32) -> (u32, u32) { (0, 0) }
    fn pan_scratch(&self) -> u32 { PAN_SCRATCH }
}

impl AllocCall<DualMem> for RustCb {
    fn alloc_scratch(&self) -> u32 { ALLOC_SCRATCH }
}

impl CoreCall<DualMem> for RustCb {
    fn parse_header(&mut self, mem: &mut DualMem, bank: u32, snd: u32, info: u32, aux: u32, out_len: u32) {
        self.st.log.push(vec![FN_SNDSOUND_PARSE_HEADER, bank, snd, info, aux]);
        for (i, &b) in self.st.parse_fmt.iter().enumerate() {
            mem.w8(info + i as u32, b);
        }
        mem.w32(out_len, self.st.parse_total_len);
        if self.st.parse_cb_a0 != 0 {
            // Stream + 0xd4 = aux + 0x48, Stream + 0xe4 = aux + 0x58
            mem.w32(aux + 0x48, self.st.parse_cb_a0);
            mem.w32(aux + 0x58, self.st.parse_cb_a1);
        }
    }
    fn layer_cb(&mut self, _: &mut DualMem, _: u32, _: u32, _: u32, _: u32) {}
}

impl StreamCall<DualMem> for RustCb {
    fn strm_create(&mut self, _: &mut DualMem, slots: i32, a1: i32, a2: i32, buf: u32, buf_sz: i32) -> u32 {
        self.st.log.push(vec![FN_STRM_CREATE, slots as u32, a1 as u32, a2 as u32, buf, buf_sz as u32]);
        0x7777
    }
    fn stream_queue(&mut self, _: &mut DualMem, idx: i32, src: u32, off: u32, len: u32, mode: i32) -> i32 {
        self.st.log.push(vec![FN_SNDSTREAM_QUEUE, idx as u32, src, off, len, mode as u32]);
        (0x1000 | (idx as u32)) as i32
    }
    fn header_cb(&mut self, _: &mut DualMem, fn_ptr: u32, a0: u32, a1: u32, req_h: u32) {
        self.st.log.push(vec![fn_ptr, 3, a0, a1, req_h]);
    }
}

fn new_runner() -> (Runner, Rc<RefCell<EnvState>>) {
    let mut r = Runner::from_env().expect("TRICKY_ELF");
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();

    for &a in &[
        0x002d_17b0, // SndStream_StartVoice
        0x002d_1840, // SndFormat_BytesPerSecond
        0x002d_1928, // SndStream_Get
        0x002d_1960, // SndStream_RemoveQueued
        0x002d_1b70, // SndStream_OnHeaderChunk
        0x002d_1e30, // SndStream_OnCountChunk
        0x002d_2090, // SndStream_OnEndChunk
        0x002d_20c8, // SndStream_ParseChunk
        0x002d_2178, // SndStream_IsPrebuffering
        0x002d_24a8, // SndStream_CountOpen
        0x002d_24e0, // SndStream_Create
        0x002d_28a8, // SndStream_Close
        0x002d_2968, // SndStream_Stop
        0x002d_2a88, // SndStream_CalcSize
        0x002d_2f50, // SndStream_SetLowWater
        0x002d_3718, // SndHandle_AddFx
        0x002d_5350, // SndVoice_NextInGroup
        0x002d_eb38, // SndVoice_AddFx
        0x002d_edc0, // SND_AddStreamTask
        0x002d_ede8, // SND_RemoveStreamTask
        0x002d_f238, // SndStreamVoice_CalcBaseSize
        0x002d_f248, // SndStreamVoice_CalcMemSize
        0x002d_f278, // SndStreamVoice_Create
        0x002d_f840, // SndStreamVoice_GetFreeBlocks
        0x002d_f878, // SndStreamVoice_GetQueuedBytes
        0x002d_f8c0, // SndStreamVoice_StopUnsupported
        0x002d_f8c8, // SndStreamVoice_Stop
        0x002d_f978, // SndStreamVoice_Destroy
        0x002d_fc70, // SndStream_FindRequest
        0x002e_52d0, // SV_NoExtraMem
        0x002e_52d8, // SV_NoCreateHook
        0x002e_52e0, // SV_NoDestroyHook
        0x002f_b220, // memcmp
    ] {
        r.allow(a);
    }

    let st = Rc::new(RefCell::new(EnvState::default()));
    st.borrow_mut().reset();

    let generic: &[(u32, usize)] = &[
        (FN_SND_LOCK, 0),
        (FN_SND_UNLOCK, 0),
        (FN_SNDHANDLE_STOP, 1),
        (FN_SNDHANDLE_SET_PAN, 3),
        (FN_SOFTVOICE_ADD_FX, 3),
        (FN_VIDEO_STREAM_CLOSE, 1),
        (FN_STRM_SET_LOW_WATER, 2),
        (FN_STRM_STOP, 1),
        (FN_STRM_RELEASE_PACKET, 2),
        (FN_SNDSTREAM_ON_DATA_CHUNK, 2),
    ];
    for &(addr, nargs) in generic {
        let s = st.clone();
        r.stub(addr, move |c, _| {
            let a0 = if nargs > 0 { c.gpr(4) as u32 } else { 0 };
            let a1 = if nargs > 1 { c.gpr(5) as u32 } else { 0 };
            let a2 = if nargs > 2 { c.gpr(6) as u32 } else { 0 };
            let a3 = if nargs > 3 { c.gpr(7) as u32 } else { 0 };
            s.borrow_mut().log.push(vec![addr, a0, a1, a2, a3]);
            c.set_gpr(2, 0);
        });
    }

    {
        let s = st.clone();
        r.stub(FN_MEMSET, move |c, m| {
            let dst = c.gpr(4) as u32;
            let val = c.gpr(5) as u8;
            let n = c.gpr(6) as u32;
            m.write(dst, &vec![val; n as usize]).unwrap();
            s.borrow_mut().log.push(vec![FN_MEMSET, dst, val as u32, n]);
            c.set_gpr(2, dst as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDMEM_FREE, move |c, _| {
            s.borrow_mut().log.push(vec![FN_SNDMEM_FREE, c.gpr(4) as u32]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STREAMVOICE_PLAY, move |c, _| {
            s.borrow_mut().log.push(vec![
                FN_STREAMVOICE_PLAY,
                c.gpr(4) as u32,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
                c.gpr(7) as u32,
            ]);
            c.set_gpr(2, 0x0200);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDVOICE_VALIDATE, move |c, _| {
            let h = c.gpr(4) as u32;
            s.borrow_mut().log.push(vec![FN_SNDVOICE_VALIDATE, h]);
            let rc: i64 = if (h as i32) >= 0 { (h & 0xff) as i64 } else { -7 };
            c.set_gpr(2, rc as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STRM_CALC_MEM_SIZE, move |c, _| {
            s.borrow_mut().log.push(vec![
                FN_STRM_CALC_MEM_SIZE,
                c.gpr(4) as u32,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
            ]);
            c.set_gpr(2, 0x2000);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STRM_CREATE, move |c, _| {
            s.borrow_mut().log.push(vec![
                FN_STRM_CREATE,
                c.gpr(4) as u32,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
                c.gpr(7) as u32,
                c.gpr(8) as u32,
            ]);
            c.set_gpr(2, 0x7777);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STRM_GET_BUFFER_SIZE, move |c, _| {
            s.borrow_mut().log.push(vec![FN_STRM_GET_BUFFER_SIZE, c.gpr(4) as u32]);
            c.set_gpr(2, 0x1800);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STRM_GET_BUFFERED_BYTES, move |c, _| {
            let mut st = s.borrow_mut();
            st.log.push(vec![FN_STRM_GET_BUFFERED_BYTES, c.gpr(4) as u32]);
            let v = st.buffered_bytes;
            c.set_gpr(2, v as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STRM_GET_STATE, move |c, _| {
            let mut st = s.borrow_mut();
            st.log.push(vec![FN_STRM_GET_STATE, c.gpr(4) as u32]);
            let v = st.strm_state;
            c.set_gpr(2, v as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_STRM_GET_PACKET, move |c, _| {
            let mut st = s.borrow_mut();
            let p = st.packets.get(st.pkt_idx).copied().unwrap_or(0);
            st.pkt_idx += 1;
            st.log.push(vec![FN_STRM_GET_PACKET, c.gpr(4) as u32, p]);
            c.set_gpr(2, p as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDSTREAM_QUEUE, move |c, _| {
            let idx = c.gpr(4) as u32;
            s.borrow_mut().log.push(vec![
                FN_SNDSTREAM_QUEUE,
                idx,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
                c.gpr(7) as u32,
                c.gpr(8) as u32,
            ]);
            c.set_gpr(2, (0x1000 | idx) as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDSOUND_PARSE_HEADER, move |c, m| {
            let bank = c.gpr(4) as u32;
            let snd = c.gpr(5) as u32;
            let info = c.gpr(6) as u32;
            let aux = c.gpr(7) as u32;
            let out_len = c.gpr(8) as u32;
            let mut st = s.borrow_mut();
            st.log.push(vec![FN_SNDSOUND_PARSE_HEADER, bank, snd, info, aux]);
            let fmt = st.parse_fmt;
            m.write(info, &fmt).unwrap();
            m.write(out_len, &st.parse_total_len.to_le_bytes()).unwrap();
            if st.parse_cb_a0 != 0 {
                m.write(aux + 0x48, &st.parse_cb_a0.to_le_bytes()).unwrap();
                m.write(aux + 0x58, &st.parse_cb_a1.to_le_bytes()).unwrap();
            }
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FAKE_HDR_CB, move |c, m| {
            let ev = c.gpr(4) as u32;
            let mut b = [0u8; 20];
            m.read(ev, &mut b).unwrap();
            s.borrow_mut().log.push(vec![
                FAKE_HDR_CB,
                u32::from_le_bytes(b[0..4].try_into().unwrap()),
                u32::from_le_bytes(b[4..8].try_into().unwrap()),
                u32::from_le_bytes(b[8..12].try_into().unwrap()),
                u32::from_le_bytes(b[16..20].try_into().unwrap()),
            ]);
            c.set_gpr(2, 0);
        });
    }

    (r, st)
}

#[test]
fn stream_format_calc_create_open_close_pan_queue_and_lowwater() {
    let (mut r, st) = new_runner();
    let mut m = DualMem::new(&mut r);
    let mut cb = RustCb::new();

    // 1. SndFormat_BytesPerSecond 0x2d1840 across all codec cases
    let fmt = HEAP_BASE + 0x100;
    for codec in [0u8, 4, 5, 8, 10, 14, 15, 99] {
        w16_both(&mut r, &mut m, fmt, 44100);
        w8_both(&mut r, &mut m, fmt + 2, 2);
        w8_both(&mut r, &mut m, fmt + 3, codec);
        assert_eq!(
            call_r(&mut r, 0x002d_1840, &[fmt as u64]),
            libsnd_stream::snd_format_bytes_per_second(&m, fmt),
            "BytesPerSecond codec={codec}"
        );
    }

    // 2 & 3. SndStream_CalcSize 0x2d2a88 & SndStream_CalcMemSize 0x2d2ac0
    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(
        call_r(&mut r, 0x002d_2a88, &[4, 8]),
        libsnd_stream::snd_stream_calc_size(&mut m, &mut cb, 4, 8)
    );
    assert_eq!(
        call_r(&mut r, 0x002d_2ac0, &[4, 8]),
        libsnd_stream::snd_stream_calc_mem_size(&mut m, &mut cb, 4, 8)
    );
    assert_eq!(st.borrow().log, cb.st.log, "CalcMemSize");

    // Setup gSnd for stream open/close/queue/pan/lowwater/closeall
    let voices_ptr = HEAP_BASE + 0x1000;
    let opts_ptr = HEAP_BASE + 0x2000;
    let buf0 = HEAP_BASE + 0x4000;
    let buf1 = HEAP_BASE + 0x9000;
    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w8_both(&mut r, &mut m, G_SND + 0x3a, 4); // max 4 streams
    w8_both(&mut r, &mut m, G_SND + 0x1dd, 0);
    w32_both(&mut r, &mut m, G_SND + 0x23c, 0);
    sync_both(&mut r, &mut m, G_STREAMS, &[0u8; 16]);
    sync_both(&mut r, &mut m, G_STREAM_VOICES, &[0u8; 16]);
    sync_both(&mut r, &mut m, opts_ptr, &(0..24u8).collect::<Vec<u8>>());

    // 4 & 5. SndStream_Open 0x2d2888 (creates slot 0, adds stream task) & SndStream_OpenEx 0x2d2dd8 (creates slot 1, ext)
    st.borrow_mut().reset();
    cb.st.reset();
    let s0_o = call_r(&mut r, 0x002d_2888, &[opts_ptr as u64, 4, 8, buf0 as u64, 0x4000]);
    let s0_g = libsnd_stream::snd_stream_open(&mut m, &mut cb, opts_ptr, 4, 8, buf0, 0x4000);
    assert_eq!(s0_o, s0_g);
    assert_eq!(st.borrow().log, cb.st.log, "SndStream_Open");
    assert_eq_range(&mut r, &m, G_STREAMS, 16, "Open G_STREAMS");
    assert_eq_range(&mut r, &m, buf0, 0x200, "Open buf0");

    st.borrow_mut().reset();
    cb.st.reset();
    let s1_o = call_r(&mut r, 0x002d_2dd8, &[0x8888, opts_ptr as u64, 3, 6, buf1 as u64, 0x3000]);
    let s1_g = libsnd_stream::snd_stream_open_ex(&mut m, &mut cb, 0x8888, opts_ptr, 3, 6, buf1, 0x3000);
    assert_eq!(s1_o, s1_g);
    assert_eq!(st.borrow().log, cb.st.log, "SndStream_OpenEx");
    assert_eq!(call_r(&mut r, 0x002d_24a8, &[]), libsnd_stream::snd_stream_count_open(&m));

    // 6-11. Get, QueueFile, QueueHandle, SetPan, SetLowWater, CloseAll (calls Close + Stop)
    for idx in [-1i32, 0, 1, 5] {
        assert_eq!(call_r(&mut r, 0x002d_1928, &[idx as u64]) as u32, libsnd_stream::snd_stream_get(&m, idx));
    }

    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(
        call_r(&mut r, 0x002d_2948, &[0, 0x0100_0200, 0x100, 0x800]),
        libsnd_stream::snd_stream_queue_file(&mut m, &mut cb, 0, 0x0100_0200, 0x100, 0x800)
    );
    assert_eq!(
        call_r(&mut r, 0x002d_2db0, &[1, 0x5555, 0x900]),
        libsnd_stream::snd_stream_queue_handle(&mut m, &mut cb, 1, 0x5555, 0x900)
    );
    assert_eq!(
        call_r(&mut r, 0x002d_2eb8, &[0, 0x4000, 0x100]),
        libsnd_stream::snd_stream_set_pan(&mut m, &mut cb, 0, 0x4000, 0x100)
    );
    assert_eq!(
        call_r(&mut r, 0x002d_2f50, &[0, 0x500]),
        libsnd_stream::snd_stream_set_low_water(&mut m, &mut cb, 0, 0x500)
    );
    assert_eq!(st.borrow().log, cb.st.log, "Queue/Pan/LowWater");

    // CloseAll 0x2d18c8 (exercises Stop with allocated +0xa4 pointers on slot 0 and ext Close on slot 1!)
    w8_both(&mut r, &mut m, buf0 + 0x22, 2);
    w32_both(&mut r, &mut m, buf0 + 0xa4, 0x0102_0010);
    w32_both(&mut r, &mut m, buf0 + 0xa8, 0x0102_0020);
    w32_both(&mut r, &mut m, buf0 + 8, 0x0200); // active handle -> calls stream_voice_stop
    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(call_r(&mut r, 0x002d_18c8, &[]), libsnd_stream::snd_stream_close_all(&mut m, &mut cb));
    assert_eq!(st.borrow().log, cb.st.log, "CloseAll");
    assert_eq_range(&mut r, &m, G_STREAMS, 16, "CloseAll G_STREAMS");
    assert_eq_range(&mut r, &m, G_SND + 0x1dc, 0x64, "CloseAll tasks+hook");
}

#[test]
fn stream_chunks_consume_prebuffer_and_update_all() {
    let (mut r, st) = new_runner();
    let mut m = DualMem::new(&mut r);
    let mut cb = RustCb::new();

    let voices_ptr = HEAP_BASE + 0x1000;
    let opts_ptr = HEAP_BASE + 0x2000;
    let buf0 = HEAP_BASE + 0x4000;
    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 0);
    w8_both(&mut r, &mut m, G_SND + 0x2c, 0);
    w8_both(&mut r, &mut m, G_SND + 0x3a, 2);
    w8_both(&mut r, &mut m, G_SND + 0x1de, 1);
    w32_both(&mut r, &mut m, G_SND + 0x21c, FAKE_HDR_CB);
    // Voice 0 is a soft voice so SndStream_StartVoice -> SndHandle_AddFx invokes SoftVoice_AddFx
    w16_both(&mut r, &mut m, voices_ptr + 0x24, 0x0004);
    w8_both(&mut r, &mut m, voices_ptr + 0x23, 1);
    w16_both(&mut r, &mut m, voices_ptr + 4, 0);
    w8_both(&mut r, &mut m, voices_ptr + 0x2a, 0);
    sync_both(&mut r, &mut m, G_STREAMS, &[0u8; 8]);
    sync_both(&mut r, &mut m, G_STREAM_VOICES, &[0u8; 8]);
    sync_both(&mut r, &mut m, opts_ptr, &[0x11u8; 24]);

    // Open stream 0
    call_r(&mut r, 0x002d_2888, &[opts_ptr as u64, 4, 8, buf0 as u64, 0x4000]);
    libsnd_stream::snd_stream_open(&mut m, &mut cb, opts_ptr, 4, 8, buf0, 0x4000);

    // Populate 2 queued requests at req_arr = buf0 + 0x124 (stride 0x2c)
    let req0 = buf0 + 0x124;
    let req1 = req0 + 0x2c;
    w8_both(&mut r, &mut m, buf0 + 0x16, 2); // queued count
    w8_both(&mut r, &mut m, buf0 + 0x17, 0); // current req idx
    w32_both(&mut r, &mut m, req0 + 4, 0x0100); // handle (low byte 0 = stream 0)
    w32_both(&mut r, &mut m, req0 + 0x14, 0); // played
    w32_both(&mut r, &mut m, req0 + 0x18, 1000); // total
    w32_both(&mut r, &mut m, req0 + 0x1c, 600); // rem
    w32_both(&mut r, &mut m, req1 + 4, 0x0200);
    w32_both(&mut r, &mut m, req1 + 0x14, 0);
    w32_both(&mut r, &mut m, req1 + 0x18, 2000);
    w32_both(&mut r, &mut m, req1 + 0x1c, 2000);

    // SndStream_SetPrebufferMs 0x2d2d50 (valid + invalid)
    for h in [0x0100u32, 0x9900] {
        st.borrow_mut().reset();
        cb.st.reset();
        assert_eq!(
            call_r(&mut r, 0x002d_2d50, &[h as u64, 250]),
            libsnd_stream::snd_stream_set_prebuffer_ms(&mut m, &mut cb, h, 250)
        );
        assert_eq!(st.borrow().log, cb.st.log, "SetPrebufferMs h={h:#x}");
    }
    assert_eq_range(&mut r, &m, req0, 0x2c, "SetPrebufferMs req0");

    // SndStream_ReleasePacketCb 0x2d1a80
    let pkt_box = HEAP_BASE + 0x300;
    let pkt_hdr = HEAP_BASE + 0x320;
    w8_both(&mut r, &mut m, pkt_hdr, 0); // stream idx 0
    w32_both(&mut r, &mut m, pkt_box, pkt_hdr);
    st.borrow_mut().reset();
    cb.st.reset();
    call_r(&mut r, 0x002d_1a80, &[(pkt_box + 4) as u64]);
    libsnd_stream::snd_stream_release_packet_cb(&mut m, &mut cb, pkt_box + 4);
    assert_eq!(st.borrow().log, cb.st.log, "ReleasePacketCb");

    // SndStream_UpdateAll 0x2d2270:
    // Feed SCHl (triggers OnHeaderChunk -> StartVoice + AddFx + header_cb), then SCCl, SCDl, SCEl, unknown 4CC!
    let p_schl = HEAP_BASE + 0x400;
    let p_sccl = HEAP_BASE + 0x440;
    let p_scdl = HEAP_BASE + 0x480;
    let p_scel = HEAP_BASE + 0x4c0;
    let p_unk = HEAP_BASE + 0x500;
    w32_both(&mut r, &mut m, p_schl, 0x6c48_4353); // SCHl
    w32_both(&mut r, &mut m, p_sccl, 0x6c43_4353); // SCCl
    w32_both(&mut r, &mut m, p_sccl + 8, 12345);
    w32_both(&mut r, &mut m, p_scdl, 0x6c44_4353); // SCDl
    w32_both(&mut r, &mut m, p_scel, 0x6c45_4353); // SCEl
    w32_both(&mut r, &mut m, p_unk, 0x1234_5678);

    // Enable optional FX entry at buf0+0x11c so StartVoice calls SndHandle_AddFx
    w32_both(&mut r, &mut m, buf0 + 0x11c, 1);

    // Pass 1: UpdateAll parses SCHl (returns 0, stops loop, sets state=1, bps>0, prebuffer=250ms)
    for s_ref in [true, false] {
        if s_ref {
            let mut s = st.borrow_mut();
            s.reset();
            s.packets = vec![p_schl];
            s.parse_cb_a0 = 0xaaaa;
            s.parse_cb_a1 = 0xbbbb;
        } else {
            cb.st.reset();
            cb.st.packets = vec![p_schl];
            cb.st.parse_cb_a0 = 0xaaaa;
            cb.st.parse_cb_a1 = 0xbbbb;
        }
    }
    call_r(&mut r, 0x002d_2270, &[]);
    libsnd_stream::snd_stream_update_all(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.st.log, "UpdateAll SCHl");
    assert_eq_range(&mut r, &m, buf0, 0x180, "UpdateAll SCHl mem");

    // Pass 2: IsPrebuffering = 1 (buffered=100 bytes < 250ms), then = 0 (strm_state == 2 clears prebuffer)
    st.borrow_mut().reset();
    st.borrow_mut().buffered_bytes = 100;
    st.borrow_mut().strm_state = 1;
    cb.st.reset();
    cb.st.buffered_bytes = 100;
    cb.st.strm_state = 1;
    assert_eq!(
        call_r(&mut r, 0x002d_2178, &[buf0 as u64]),
        libsnd_stream::snd_stream_is_prebuffering(&mut m, &mut cb, buf0)
    );
    assert_eq!(st.borrow().log, cb.st.log, "IsPrebuffering waiting");

    // Pass 3: UpdateAll with strm_state=2 clears prebuffer, parses SCCl, SCDl, unk, SCEl, and a second SCHl with different format (-> state=2!)
    let pkts2 = vec![p_sccl, p_scdl, p_unk, p_scel, p_schl];
    {
        let mut s = st.borrow_mut();
        s.reset();
        s.buffered_bytes = 100;
        s.strm_state = 2;
        s.packets = pkts2.clone();
        s.parse_fmt = [0x80, 0xbb, 1, 8]; // 48000 Hz, 1ch, codec 8 -> differs from 44100 -> state=2
    }
    cb.st.reset();
    cb.st.buffered_bytes = 100;
    cb.st.strm_state = 2;
    cb.st.packets = pkts2;
    cb.st.parse_fmt = [0x80, 0xbb, 1, 8];
    call_r(&mut r, 0x002d_2270, &[]);
    libsnd_stream::snd_stream_update_all(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.st.log, "UpdateAll SCCl/SCDl/SCEl/SCHl2");
    assert_eq_range(&mut r, &m, buf0, 0x180, "UpdateAll pass3 mem");

    // Pass 4: state == 2 with 0 queued bytes -> switches format, stops & restarts voice!
    st.borrow_mut().reset();
    cb.st.reset();
    call_r(&mut r, 0x002d_2270, &[]);
    libsnd_stream::snd_stream_update_all(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.st.log, "UpdateAll format switch");
    assert_eq_range(&mut r, &m, buf0, 0x180, "UpdateAll switch mem");

    // SndStream_ConsumeBytes 0x2d1ab8 (spills across req0 -> RemoveQueued -> consumes remainder from req1!)
    w32_both(&mut r, &mut m, req0 + 0x14, 400);
    w32_both(&mut r, &mut m, req0 + 0x18, 1000);
    w32_both(&mut r, &mut m, req0 + 0x1c, 600);
    let p_req = HEAP_BASE + 0x600;
    w32_both(&mut r, &mut m, p_req, req0);
    call_r(&mut r, 0x002d_1ab8, &[0, 850, p_req as u64]);
    libsnd_stream::snd_stream_consume_bytes(&mut m, 0, 850, p_req);
    assert_eq_range(&mut r, &m, buf0, 0x1a0, "ConsumeBytes cross-req");
}
