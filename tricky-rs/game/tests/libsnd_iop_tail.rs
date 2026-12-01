//! Runner checks for row G10z4: 17 `lib-snd` IOP driver, config, reaper & voice pan/start/pos functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::{Runner, RETURN_SENTINEL};
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use tricky_game::libsnd_iop::{
    self, IopCall, FN_CHANGE_THREAD_PRIORITY, FN_CREATE_THREAD, FN_ISIGNAL_SEMA, FN_MEMSET,
    FN_SIF_ADD_CMD_HANDLER, FN_SIF_BIND_RPC, FN_SIF_CALL_RPC, FN_SIF_INIT_IOP_HEAP,
    FN_SIF_INIT_RPC, FN_SIF_LOAD_MODULE, FN_SIF_SET_CMD_BUFFER, FN_SNDMEM_ALLOC, FN_SNDMEM_FREE,
    FN_SNDXFER_ON_DONE, FN_SND_GET_PAN_LEVELS, FN_SND_MIX_THREAD, FN_SND_RESTORE_SCRATCHPAD,
    FN_SND_RUN_STREAM_TASKS, FN_SND_RUN_TICKS, FN_SND_SAVE_SCRATCHPAD, FN_SND_SEMA_LOCK,
    FN_SND_SEMA_UNLOCK, FN_SOFTMIX_INIT, FN_SOFTMIX_MIX, FN_SOFTMIX_SET_RESAMPLE_QUALITY,
    FN_SOFTMIX_SHUTDOWN, FN_SOFTREVERB_SET_PAUSED, FN_SOFTVOICE_GET_POSITION,
    FN_SOFTVOICE_SET_PLAYING, FN_SOFTVOICE_START, FN_START_THREAD, FN_VU0_RESTORE_REGS,
    FN_VU0_SAVE_REGS, G_DTS_ENCODE_FN, G_DTS_GET_WORK_SIZE_FN, G_DTS_INIT_FN, G_IOP_DRIVER_LOADED,
    G_IOP_INIT_BUF, G_IOP_SHARED_BUF, G_MIX_SEMA_PARAM, G_MIX_THREAD_ID, G_MIX_THREAD_PARAM,
    G_SND_DEFAULT_MOD_PATH,
};
use tricky_game::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use tricky_game::libsnd_streamvoice::{FN_SND_VOICE_RELEASE, G_SND};
use tricky_game::libsnd_voice::{
    FN_CREATE_SEMA, FN_FXBUS_APPLY, FN_GET_THREAD_ID, FN_SOFTVOICE_SET_DISTORTION,
    FN_SOFTVOICE_SET_FIR_HZ, FN_SOFTVOICE_SET_FX_A, FN_SOFTVOICE_SET_FX_SEND,
    FN_SOFTVOICE_SET_LOWPASS, FN_SOFTVOICE_SET_PITCH, FN_SOFTVOICE_SET_VOLUME, FN_WAIT_SEMA,
    G_SND_PAN_TABLE,
};
use tricky_game::libsnd_xfer::{FN_FLUSH_CACHE, FN_SIF_ALLOC_IOP_HEAP, FN_SIF_SET_DMA, G_SND_IOP};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const RODATA_BASE: u32 = 0x003b_9000;
const RODATA_SIZE: usize = 0x1000;
const SEMA_BASE: u32 = 0x0040_3000;
const SEMA_SIZE: usize = 0x1000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x3_0000;
const PAN_SCRATCH: u32 = HEAP_BASE + 0x2f000;

const FAKE_PRE_CB: u32 = 0x002d_c338; // valid code address inside ELF, stubbed
const FAKE_POST_CB: u32 = 0x002d_c33c;
const FAKE_DTS_GET_SZ: u32 = 0x002d_8de8;
const FAKE_DTS_INIT: u32 = 0x002d_8e78;
const FAKE_DTS_ENCODE: u32 = 0x002d_9220;

struct QuadMem {
    glob: Vec<u8>,
    rodata: Vec<u8>,
    sema: Vec<u8>,
    heap: Vec<u8>,
}

impl QuadMem {
    fn new(r: &mut Runner) -> Self {
        let mut glob = vec![0u8; GLOB_SIZE];
        r.mem.read(GLOB_BASE, &mut glob).unwrap();
        let mut rodata = vec![0u8; RODATA_SIZE];
        r.mem.read(RODATA_BASE, &mut rodata).unwrap();
        let mut sema = vec![0u8; SEMA_SIZE];
        r.mem.read(SEMA_BASE, &mut sema).unwrap();
        let heap = vec![0u8; HEAP_SIZE];
        r.mem.write(HEAP_BASE, &heap).unwrap();
        Self {
            glob,
            rodata,
            sema,
            heap,
        }
    }
}

impl SndMem for QuadMem {
    fn r8(&self, addr: u32) -> u8 {
        let a = addr & 0x0fff_ffff;
        if a >= GLOB_BASE && a < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(a - GLOB_BASE) as usize]
        } else if a >= RODATA_BASE && a < RODATA_BASE + RODATA_SIZE as u32 {
            self.rodata[(a - RODATA_BASE) as usize]
        } else if a >= SEMA_BASE && a < SEMA_BASE + SEMA_SIZE as u32 {
            self.sema[(a - SEMA_BASE) as usize]
        } else {
            self.heap[(a - HEAP_BASE) as usize]
        }
    }
    fn w8(&mut self, addr: u32, val: u8) {
        let a = addr & 0x0fff_ffff;
        if a >= GLOB_BASE && a < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(a - GLOB_BASE) as usize] = val;
        } else if a >= RODATA_BASE && a < RODATA_BASE + RODATA_SIZE as u32 {
            self.rodata[(a - RODATA_BASE) as usize] = val;
        } else if a >= SEMA_BASE && a < SEMA_BASE + SEMA_SIZE as u32 {
            self.sema[(a - SEMA_BASE) as usize] = val;
        } else {
            self.heap[(a - HEAP_BASE) as usize] = val;
        }
    }
}

fn sync_both(r: &mut Runner, m: &mut QuadMem, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        m.w8(addr + i as u32, b);
    }
    r.mem.write(addr, data).unwrap();
}

fn w8_both(r: &mut Runner, m: &mut QuadMem, addr: u32, val: u8) {
    sync_both(r, m, addr, &[val]);
}

fn w16_both(r: &mut Runner, m: &mut QuadMem, addr: u32, val: u16) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn w32_both(r: &mut Runner, m: &mut QuadMem, addr: u32, val: u32) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn assert_eq_range(r: &mut Runner, m: &QuadMem, addr: u32, len: usize, label: &str) {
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
    next_alloc: u32,
    load_mod_results: Vec<i32>,
    load_mod_idx: usize,
    bind_rpc_results: Vec<(i32, u32)>,
    bind_rpc_idx: usize,
    dts_work_sz: u32,
    dts_spr_sz: u32,
    wait_sema_stop_after: u32,
    wait_sema_calls: u32,
}

impl EnvState {
    fn reset(&mut self) {
        self.log.clear();
        self.next_alloc = HEAP_BASE + 0x10000;
        self.load_mod_results.clear();
        self.load_mod_idx = 0;
        self.bind_rpc_results.clear();
        self.bind_rpc_idx = 0;
        self.dts_work_sz = 0x1200;
        self.dts_spr_sz = 0x400;
        self.wait_sema_stop_after = 0;
        self.wait_sema_calls = 0;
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

fn synthetic_pan_levels(angle: u32) -> [u16; 6] {
    let a = (angle & 0xffff) as u16;
    [
        0x2000u16.wrapping_add(a >> 2) & 0x7fff,
        0x5000u16.wrapping_sub(a >> 3) & 0x7fff,
        0x3000u16.wrapping_add(a >> 4) & 0x7fff,
        0x4000u16.wrapping_sub(a >> 4) & 0x7fff,
        0x1800u16.wrapping_add(a >> 3) & 0x7fff,
        0x0800u16,
    ]
}

impl FxCall<QuadMem> for RustCb {
    fn call(&mut self, mem: &mut QuadMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_SND_GET_PAN_LEVELS => {
                let dst = a1 as u32;
                let lv = synthetic_pan_levels(a0);
                for (k, &v) in lv.iter().enumerate() {
                    mem.w16(dst + (k as u32) * 2, v);
                }
                self.st.log.push(vec![target, a0]);
                0
            }
            FN_SND_MEM_COPY => {
                let src = a1 as u32;
                for i in 0..a2 {
                    let b = mem.r8(src + i);
                    mem.w8(a0 + i, b);
                }
                self.st.log.push(vec![target, a0, src, a2]);
                0
            }
            FN_MEMSET => {
                for i in 0..a2 {
                    mem.w8(a0 + i, a1 as u8);
                }
                self.st.log.push(vec![target, a0, a1 as u32, a2]);
                a0 as i32
            }
            FN_SNDMEM_ALLOC => {
                let p = self.st.next_alloc;
                self.st.next_alloc = (p + a0 + 0x10) & !0xf;
                self.st.log.push(vec![target, a0, p]);
                p as i32
            }
            FN_SND_UNLOCK => {
                self.st.log.push(vec![target]);
                let cur = mem.r8(G_SND + 0x1db);
                if cur > 0 {
                    mem.w8(G_SND + 0x1db, cur - 1);
                }
                0
            }
            FN_SND_RUN_STREAM_TASKS => {
                self.st.log.push(vec![target]);
                let t = mem.r32(G_SND + 0x1e4).wrapping_add(3);
                mem.w32(G_SND + 0x1e4, t);
                0
            }
            FN_CREATE_SEMA => {
                let p4 = mem.r32(a0 + 4);
                let p8 = mem.r32(a0 + 8);
                self.st.log.push(vec![target, a0, p4, p8]);
                0x55
            }
            FN_SIF_ALLOC_IOP_HEAP => {
                self.st.log.push(vec![target, a0]);
                0x0008_4000
            }
            FN_CREATE_THREAD => {
                self.st.log.push(vec![
                    target,
                    a0,
                    mem.r32(a0 + 4),
                    mem.r32(a0 + 8),
                    mem.r32(a0 + 0xc),
                    mem.r32(a0 + 0x10),
                    mem.r32(a0 + 0x14),
                    mem.r32(a0 + 0x20),
                ]);
                0x33
            }
            FN_GET_THREAD_ID => {
                self.st.log.push(vec![target]);
                0x11
            }
            FN_SIF_BIND_RPC => {
                self.st.log.push(vec![target, a0, a1 as u32, a2]);
                let (rc, server) = self
                    .st
                    .bind_rpc_results
                    .get(self.st.bind_rpc_idx)
                    .copied()
                    .unwrap_or((0, 0x1234));
                self.st.bind_rpc_idx += 1;
                mem.w32(G_SND_IOP + 0x38, server);
                rc
            }
            FN_SOFTVOICE_GET_POSITION => {
                self.st.log.push(vec![target, a0]);
                (0x1000 + a0 * 7) as i32
            }
            FN_WAIT_SEMA => {
                self.st.log.push(vec![target, a0]);
                0
            }
            _ => {
                self.st.log.push(vec![target, a0, a1 as u32, a2, a3]);
                0
            }
        }
    }
}

impl IopCall<QuadMem> for RustCb {
    fn softvoice_start(
        &mut self,
        _mem: &mut QuadMem,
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
    ) {
        self.st.log.push(vec![
            FN_SOFTVOICE_START,
            voice,
            fmt,
            mode,
            addr,
            a4,
            nch,
            len,
            loop_start,
            loop_len,
            ch,
        ]);
    }

    fn sif_call_rpc(
        &mut self,
        mem: &mut QuadMem,
        cd: u32,
        fno: u32,
        mode: u32,
        send: u32,
        ssize: u32,
        recv: u32,
        rsize: u32,
        end_func: u32,
        end_para: u32,
    ) -> i32 {
        self.st.log.push(vec![
            FN_SIF_CALL_RPC,
            cd,
            fno,
            mode,
            send,
            ssize,
            recv,
            rsize,
            end_func,
            end_para,
        ]);
        mem.w32(recv, 0x2a00 + fno);
        0
    }

    fn softmix_init(&mut self, _mem: &mut QuadMem, sr: u32, voices: u8, ch: u8, cb_fn: u32) {
        self.st
            .log
            .push(vec![FN_SOFTMIX_INIT, sr, voices as u32, ch as u32, cb_fn]);
    }

    fn sif_load_module(&mut self, _mem: &mut QuadMem, path: &[u8], arg_len: u32, args: u32) -> i32 {
        let mut entry = vec![FN_SIF_LOAD_MODULE, arg_len, args, path.len() as u32];
        for &b in path {
            entry.push(b as u32);
        }
        self.st.log.push(entry);
        let rc = self
            .st
            .load_mod_results
            .get(self.st.load_mod_idx)
            .copied()
            .unwrap_or(1);
        self.st.load_mod_idx += 1;
        rc
    }

    fn dts_get_work_size(
        &mut self,
        _mem: &mut QuadMem,
        fn_ptr: u32,
        mode: u32,
        opt: u32,
    ) -> (u32, u32) {
        self.st.log.push(vec![fn_ptr, mode, opt]);
        (self.st.dts_work_sz, self.st.dts_spr_sz)
    }

    fn pan_scratch(&self) -> u32 {
        PAN_SCRATCH
    }
}

fn new_runner() -> (Runner, Rc<RefCell<EnvState>>) {
    let mut r = Runner::from_env().expect("TRICKY_ELF");
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();

    // Allow internal calls within G10z3/G10z4
    for &a in &[
        0x002d_ac38, // SND_IopRpc
        0x002d_b3b8, // SndVoice_ReapFinished
        0x002d_b6f0, // Str_Cat
        0x002d_b738, // SndIop_BuildSharedBlock
        0x002d_c4e8, // SndVoice_UpdatePitch
        0x002d_c6f0, // SndVoice_UpdateFxSend
        0x002d_c8e8, // SndVoice_UpdateVolume
        0x002d_cc88, // SndVoice_SetFxA
        0x002d_cd40, // SndVoice_SetDistortion
        0x002d_cdf0, // SndVoice_SetLowpassHz
        0x002d_ced0, // SndVoice_SetFirHz
        0x002d_d408, // SndPan_ApplyQuadrantSigns
        0x002d_d560, // SndVoice_UpdatePan
        0x002f_5480, // __muldi3
        0x002f_54e8, // __udivdi3
    ] {
        r.allow(a);
    }

    let st = Rc::new(RefCell::new(EnvState::default()));
    st.borrow_mut().reset();

    // Generic 4-arg logged stubs
    let generic: &[(u32, usize)] = &[
        (FN_SND_VOICE_RELEASE, 1),
        (FN_SOFTVOICE_SET_PITCH, 2),
        (FN_SOFTVOICE_SET_FX_SEND, 2),
        (FN_SOFTVOICE_SET_VOLUME, 3),
        (FN_SOFTVOICE_SET_FX_A, 2),
        (FN_SOFTVOICE_SET_DISTORTION, 2),
        (FN_SOFTVOICE_SET_FIR_HZ, 2),
        (FN_SOFTVOICE_SET_PLAYING, 1),
        (FN_SOFTMIX_SET_RESAMPLE_QUALITY, 1),
        (FN_SOFTMIX_SHUTDOWN, 0),
        (FN_SOFTMIX_MIX, 2),
        (FN_SOFTREVERB_SET_PAUSED, 1),
        (FN_SND_LOCK, 0),
        (FN_SNDMEM_FREE, 1),
        (FN_SNDXFER_ON_DONE, 1),
        (FN_ISIGNAL_SEMA, 1),
        (FN_SND_SEMA_LOCK, 0),
        (FN_SND_SEMA_UNLOCK, 0),
        (FN_SND_RUN_TICKS, 1),
        (FN_VU0_SAVE_REGS, 1),
        (FN_VU0_RESTORE_REGS, 1),
        (FN_SND_SAVE_SCRATCHPAD, 0),
        (FN_SND_RESTORE_SCRATCHPAD, 0),
        (FN_FLUSH_CACHE, 1),
        (FN_SIF_SET_DMA, 2),
        (FN_SIF_INIT_RPC, 0),
        (FN_SIF_INIT_IOP_HEAP, 0),
        (FN_START_THREAD, 2),
        (FN_CHANGE_THREAD_PRIORITY, 2),
        (FN_FXBUS_APPLY, 2),
        (FN_SIF_SET_CMD_BUFFER, 2),
        (FN_SIF_ADD_CMD_HANDLER, 3),
        (FAKE_PRE_CB, 0),
        (FAKE_POST_CB, 0),
        (FAKE_DTS_INIT, 3),
        (FAKE_DTS_ENCODE, 3),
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
        r.stub(FN_SOFTVOICE_SET_LOWPASS, move |c, _| {
            s.borrow_mut()
                .log
                .push(vec![FN_SOFTVOICE_SET_LOWPASS, c.gpr(4) as u32, c.fpr[12], 0, 0]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_GET_PAN_LEVELS, move |c, m| {
            let angle = c.gpr(4) as u32;
            let dst = c.gpr(5) as u32;
            let lv = synthetic_pan_levels(angle);
            for (k, &v) in lv.iter().enumerate() {
                m.write(dst + (k as u32) * 2, &v.to_le_bytes()).unwrap();
            }
            s.borrow_mut().log.push(vec![FN_SND_GET_PAN_LEVELS, angle]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_MEM_COPY, move |c, m| {
            let dst = c.gpr(4) as u32;
            let src = c.gpr(5) as u32;
            let n = c.gpr(6) as u32;
            let mut buf = vec![0u8; n as usize];
            m.read(src, &mut buf).unwrap();
            m.write(dst, &buf).unwrap();
            s.borrow_mut().log.push(vec![FN_SND_MEM_COPY, dst, src, n]);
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
        r.stub(FN_SNDMEM_ALLOC, move |c, _| {
            let sz = c.gpr(4) as u32;
            let mut st = s.borrow_mut();
            let p = st.next_alloc;
            st.next_alloc = (p + sz + 0x10) & !0xf;
            st.log.push(vec![FN_SNDMEM_ALLOC, sz, p]);
            c.set_gpr(2, p as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_UNLOCK, move |c, m| {
            s.borrow_mut().log.push(vec![FN_SND_UNLOCK]);
            let mut b = [0u8; 1];
            m.read(G_SND + 0x1db, &mut b).unwrap();
            if b[0] > 0 {
                m.write(G_SND + 0x1db, &[b[0] - 1]).unwrap();
            }
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_RUN_STREAM_TASKS, move |c, m| {
            s.borrow_mut().log.push(vec![FN_SND_RUN_STREAM_TASKS]);
            let mut b = [0u8; 4];
            m.read(G_SND + 0x1e4, &mut b).unwrap();
            let t = u32::from_le_bytes(b).wrapping_add(3);
            m.write(G_SND + 0x1e4, &t.to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_CREATE_SEMA, move |c, m| {
            let a0 = c.gpr(4) as u32;
            let mut b4 = [0u8; 4];
            let mut b8 = [0u8; 4];
            m.read(a0 + 4, &mut b4).unwrap();
            m.read(a0 + 8, &mut b8).unwrap();
            s.borrow_mut().log.push(vec![
                FN_CREATE_SEMA,
                a0,
                u32::from_le_bytes(b4),
                u32::from_le_bytes(b8),
            ]);
            c.set_gpr(2, 0x55);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_ALLOC_IOP_HEAP, move |c, _| {
            s.borrow_mut()
                .log
                .push(vec![FN_SIF_ALLOC_IOP_HEAP, c.gpr(4) as u32]);
            c.set_gpr(2, 0x0008_4000);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_CREATE_THREAD, move |c, m| {
            let a0 = c.gpr(4) as u32;
            let rd = |m: &mut r5900::Mem, off: u32| -> u32 {
                let mut b = [0u8; 4];
                m.read(a0 + off, &mut b).unwrap();
                u32::from_le_bytes(b)
            };
            s.borrow_mut().log.push(vec![
                FN_CREATE_THREAD,
                a0,
                rd(m, 4),
                rd(m, 8),
                rd(m, 0xc),
                rd(m, 0x10),
                rd(m, 0x14),
                rd(m, 0x20),
            ]);
            c.set_gpr(2, 0x33);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_GET_THREAD_ID, move |c, _| {
            s.borrow_mut().log.push(vec![FN_GET_THREAD_ID]);
            c.set_gpr(2, 0x11);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_BIND_RPC, move |c, m| {
            let mut st = s.borrow_mut();
            st.log.push(vec![
                FN_SIF_BIND_RPC,
                c.gpr(4) as u32,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
            ]);
            let (rc, server) = st
                .bind_rpc_results
                .get(st.bind_rpc_idx)
                .copied()
                .unwrap_or((0, 0x1234));
            st.bind_rpc_idx += 1;
            m.write(G_SND_IOP + 0x38, &server.to_le_bytes()).unwrap();
            c.set_gpr(2, rc as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_CALL_RPC, move |c, m| {
            let sp = c.gpr(29) as u32;
            let mut b0 = [0u8; 4];
            m.read(sp, &mut b0).unwrap();
            let recv = c.gpr(9) as u32;
            let fno = c.gpr(5) as u32;
            s.borrow_mut().log.push(vec![
                FN_SIF_CALL_RPC,
                c.gpr(4) as u32,
                fno,
                c.gpr(6) as u32,
                c.gpr(7) as u32,
                c.gpr(8) as u32,
                recv,
                c.gpr(10) as u32,
                c.gpr(11) as u32,
                u32::from_le_bytes(b0),
            ]);
            m.write(recv, &(0x2a00 + fno).to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTMIX_INIT, move |c, m| {
            let p = c.gpr(4) as u32;
            let mut buf = [0u8; 12];
            m.read(p, &mut buf).unwrap();
            let sr = u32::from_le_bytes(buf[0..4].try_into().unwrap());
            let voices = buf[4] as u32;
            let ch = buf[5] as u32;
            let cb_fn = u32::from_le_bytes(buf[8..12].try_into().unwrap());
            s.borrow_mut()
                .log
                .push(vec![FN_SOFTMIX_INIT, sr, voices, ch, cb_fn]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_LOAD_MODULE, move |c, m| {
            let p = c.gpr(4) as u32;
            let mut path = Vec::new();
            let mut off = 0u32;
            loop {
                let mut b = [0u8; 1];
                m.read(p + off, &mut b).unwrap();
                if b[0] == 0 {
                    break;
                }
                path.push(b[0]);
                off += 1;
            }
            let mut entry = vec![
                FN_SIF_LOAD_MODULE,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
                path.len() as u32,
            ];
            for b in path {
                entry.push(b as u32);
            }
            let mut st = s.borrow_mut();
            st.log.push(entry);
            let rc = st
                .load_mod_results
                .get(st.load_mod_idx)
                .copied()
                .unwrap_or(1);
            st.load_mod_idx += 1;
            c.set_gpr(2, rc as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FAKE_DTS_GET_SZ, move |c, m| {
            let mode = c.gpr(4) as u32;
            let opt = c.gpr(5) as u32;
            let p_work = c.gpr(6) as u32;
            let p_spr = c.gpr(7) as u32;
            let mut st = s.borrow_mut();
            st.log.push(vec![FAKE_DTS_GET_SZ, mode, opt]);
            m.write(p_work, &st.dts_work_sz.to_le_bytes()).unwrap();
            m.write(p_spr, &st.dts_spr_sz.to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_START, move |c, m| {
            let sp = c.gpr(29) as u32;
            let mut b0 = [0u8; 4];
            let mut b8 = [0u8; 4];
            m.read(sp, &mut b0).unwrap();
            m.read(sp + 8, &mut b8).unwrap();
            s.borrow_mut().log.push(vec![
                FN_SOFTVOICE_START,
                c.gpr(4) as u32,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
                c.gpr(7) as u32,
                c.gpr(8) as u32,
                c.gpr(9) as u32,
                c.gpr(10) as u32,
                c.gpr(11) as u32,
                u32::from_le_bytes(b0),
                u32::from_le_bytes(b8),
            ]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_GET_POSITION, move |c, _| {
            let a0 = c.gpr(4) as u32;
            s.borrow_mut().log.push(vec![FN_SOFTVOICE_GET_POSITION, a0]);
            c.set_gpr(2, (0x1000 + a0 * 7) as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_WAIT_SEMA, move |c, _| {
            let a0 = c.gpr(4) as u32;
            let mut st = s.borrow_mut();
            if st.wait_sema_stop_after > 0 && st.wait_sema_calls >= st.wait_sema_stop_after {
                c.set_gpr(31, RETURN_SENTINEL as u64);
                return;
            }
            st.wait_sema_calls += 1;
            st.log.push(vec![FN_WAIT_SEMA, a0]);
            c.set_gpr(2, 0);
        });
    }

    (r, st)
}

#[test]
fn voice_pan_quadrant_layer_start_and_position() {
    let (mut r, st) = new_runner();
    let mut m = QuadMem::new(&mut r);
    let mut cb = RustCb::new();

    // 1. SndPan_ApplyQuadrantSigns 0x2dd408 across all sign/quadrant combinations
    let pr = HEAP_BASE + 0x100;
    let pl = HEAP_BASE + 0x104;
    for &angle in &[0x0000u32, 0x3fff, 0x4000, 0x8000, 0xbfff, 0xc000] {
        for &(vr, vl) in &[(1000i16, 3000i16), (4000, 1500)] {
            for &(prev_r, prev_l) in &[
                (100i32, 200i32),
                (300, 100),
                (-300, -100),
                (-100, -300),
                (-300, 100),
                (-100, 300),
                (300, -100),
                (100, -300),
                (0, -100),
            ] {
                w16_both(&mut r, &mut m, pr, vr as u16);
                w16_both(&mut r, &mut m, pl, vl as u16);
                call_r(
                    &mut r,
                    0x002d_d408,
                    &[
                        angle as u64,
                        pr as u64,
                        pl as u64,
                        prev_r as i64 as u64,
                        prev_l as i64 as u64,
                    ],
                );
                libsnd_iop::snd_pan_apply_quadrant_signs(&mut m, angle, pr, pl, prev_r, prev_l);
                assert_eq_range(&mut r, &m, pr, 8, "ApplyQuadrantSigns");
            }
        }
    }

    // 2. SndLayer_SetSampleAddr 0x2dd990 (p_ref == 0 and p_ref != 0)
    let layer = HEAP_BASE + 0x200;
    let dst_slot = HEAP_BASE + 0x300;
    let p_ref = HEAP_BASE + 0x310;
    w32_both(&mut r, &mut m, layer + 0x64, dst_slot);
    w32_both(&mut r, &mut m, layer + 0x68, 0x5000);
    w32_both(&mut r, &mut m, p_ref, 0);
    let o1 = call_r(&mut r, 0x002d_d990, &[layer as u64, 0x20000, p_ref as u64]);
    let g1 = libsnd_iop::snd_layer_set_sample_addr(&mut m, layer, 0x20000, p_ref);
    assert_eq!(o1, g1);
    assert_eq_range(&mut r, &m, dst_slot, 0x18, "SetSampleAddr first");

    w32_both(&mut r, &mut m, layer + 0x68, 0x5800);
    let o2 = call_r(&mut r, 0x002d_d990, &[layer as u64, 0x20000, p_ref as u64]);
    let g2 = libsnd_iop::snd_layer_set_sample_addr(&mut m, layer, 0x20000, p_ref);
    assert_eq!(o2, g2);
    assert_eq_range(&mut r, &m, dst_slot, 0x18, "SetSampleAddr second");

    // 3. SndVoice_UpdatePan 0x2dd560 (mono, 1ch normal/surr/5.1-SPU, multi-ch 2/4/6ch stereo & surround + LFE)
    let voices_ptr = HEAP_BASE + 0x1000;
    let shared_ptr = HEAP_BASE + 0x4000;
    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, shared_ptr);
    w16_both(&mut r, &mut m, G_SND + 0x26, 48000);
    w16_both(&mut r, &mut m, G_SND + 0x28, 32000);
    w8_both(&mut r, &mut m, G_SND + 0x2c, 24);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 16);

    for (ch_mode, lfe, nch, mask, angle) in [
        (1u8, 0u8, 6u8, 0x0008u16, 0x1200u16),
        (2, 0, 1, 0x0008, 0x6000),
        (2, 0, 1, 0x0048, 0x6000),
        (5, 1, 1, 0x0008, 0x9000),
        (2, 0, 4, 0x0008, 0x2000),
        (2, 0, 4, 0x0048, 0x5000),
        (2, 0, 6, 0x0008, 0x3000),
        (2, 0, 6, 0x0048, 0x7000),
        (5, 1, 6, 0x0100, 0x2000),
    ] {
        w8_both(&mut r, &mut m, G_SND + 0x3b, ch_mode);
        w8_both(&mut r, &mut m, G_SND + 0x3c, lfe);
        w8_both(&mut r, &mut m, G_SND + 0x3d, 0);
        let v0 = voices_ptr;
        for c in 0..6u32 {
            w16_both(&mut r, &mut m, v0 + 4 + c * 2, (c + 1) as u16);
            w16_both(&mut r, &mut m, v0 + 0x50 + c * 2, angle.wrapping_add((c * 0x1800) as u16));
        }
        w16_both(&mut r, &mut m, v0 + 0x1c, angle);
        w8_both(&mut r, &mut m, v0 + 0x23, nch);
        w16_both(&mut r, &mut m, v0 + 0x24, mask);
        w8_both(&mut r, &mut m, v0 + 0x49, 100);
        // Set prev quadrant history for surround 1ch
        w16_both(&mut r, &mut m, G_SND_PAN_TABLE + 0x10, (-200i16) as u16);
        w16_both(&mut r, &mut m, G_SND_PAN_TABLE + 0x12, 300u16);

        st.borrow_mut().log.clear();
        cb.st.log.clear();
        call_r(&mut r, 0x002d_d560, &[0]);
        libsnd_iop::snd_voice_update_pan(&mut m, &mut cb, 0);
        assert_eq!(st.borrow().log, cb.st.log, "UpdatePan cm={ch_mode} nch={nch} mask={mask:#x}");
        assert_eq_range(&mut r, &m, G_SND_PAN_TABLE, 10 * 0x14, "UpdatePan pan table");
        assert_eq_range(&mut r, &m, shared_ptr, 0x300, "UpdatePan shared");
    }

    // 4. SndVoice_Start 0x2dd9c8 (SPU normal & mode 2, IOP, Soft) + 5. SndVoice_GetPosition 0x2dde08
    w8_both(&mut r, &mut m, G_SND + 0x3b, 2);
    w8_both(&mut r, &mut m, G_SND + 0x3c, 0);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xad8, 0x0100_0000);
    w8_both(&mut r, &mut m, layer + 0x13, 3);
    w32_both(&mut r, &mut m, layer + 0x5c, 0x200);
    w32_both(&mut r, &mut m, layer + 0x60, 0x800);
    w32_both(&mut r, &mut m, layer + 0x64, dst_slot);
    w32_both(&mut r, &mut m, dst_slot, 0x0001_2000);
    w32_both(&mut r, &mut m, layer + 0x68, 0x1000);
    w32_both(&mut r, &mut m, layer + 0x6c, 0x1400);

    // Voice 0: SPU (hw 2, 5)
    let v0 = voices_ptr;
    w16_both(&mut r, &mut m, v0 + 0x04, 2);
    w16_both(&mut r, &mut m, v0 + 0x06, 5);
    w32_both(&mut r, &mut m, v0 + 0x14, 0x700);
    w16_both(&mut r, &mut m, v0 + 0x20, 44100);
    w8_both(&mut r, &mut m, v0 + 0x23, 2);
    w16_both(&mut r, &mut m, v0 + 0x24, 0x0008);
    w8_both(&mut r, &mut m, v0 + 0x49, 110);
    w8_both(&mut r, &mut m, v0 + 0x5e, 1);
    w16_both(&mut r, &mut m, v0 + 0x86, 0x1000);

    // Voice 25: IOP (hw 25, 27)
    let v25 = voices_ptr + 25 * 0x88;
    w16_both(&mut r, &mut m, v25 + 0x04, 25);
    w16_both(&mut r, &mut m, v25 + 0x06, 27);
    w32_both(&mut r, &mut m, v25 + 0x14, 0x500);
    w16_both(&mut r, &mut m, v25 + 0x20, 22050);
    w8_both(&mut r, &mut m, v25 + 0x23, 2);
    w16_both(&mut r, &mut m, v25 + 0x24, 0x0100);
    w8_both(&mut r, &mut m, v25 + 0x49, 95);
    w8_both(&mut r, &mut m, v25 + 0x60, 0x40);
    w16_both(&mut r, &mut m, v25 + 0x86, 0x1200);

    // Voice 42: Soft (hw 42, 43) — note soft path passes first_hw (42) to Update*!
    let v42 = voices_ptr + 42 * 0x88;
    w16_both(&mut r, &mut m, v42 + 0x04, 42);
    w16_both(&mut r, &mut m, v42 + 0x06, 43);
    w32_both(&mut r, &mut m, v42 + 0x14, 0x900);
    w16_both(&mut r, &mut m, v42 + 0x20, 32000);
    w8_both(&mut r, &mut m, v42 + 0x23, 2);
    w16_both(&mut r, &mut m, v42 + 0x24, 0x0004);
    w8_both(&mut r, &mut m, v42 + 0x49, 80);
    w8_both(&mut r, &mut m, v42 + 0x5f, 32);
    w16_both(&mut r, &mut m, v42 + 0x86, 0x1000);

    for (spu_mode, vidx) in [(0u8, 0i32), (2, 0), (0, 25), (0, 42)] {
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        st.borrow_mut().log.clear();
        cb.st.log.clear();
        let o = call_r(
            &mut r,
            0x002d_d9c8,
            &[layer as u64, 0x0105_0000, vidx as u64, 11, 22, 4000, 2500],
        );
        let g = libsnd_iop::snd_voice_start(
            &mut m,
            &mut cb,
            layer,
            0x0105_0000,
            vidx,
            11,
            22,
            4000,
            2500,
        );
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.st.log, "VoiceStart spu={spu_mode} v={vidx}");
        assert_eq_range(&mut r, &m, shared_ptr, 0x300, "VoiceStart shared");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0x50, 0x100, "VoiceStart pos arrays");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xad8, 4, "VoiceStart seq");
    }

    // SndVoice_GetPosition 0x2dde08 (SPU voice 0, IOP voice 25, Soft voice 42)
    w32_both(&mut r, &mut m, G_SND_IOP + 0x344, 0x0001_2000);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x50, 0x0001_2180);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x110 + 4, 0x0000_7777); // off = 25 - 24 = 1
    for vidx in [0i32, 25, 42] {
        st.borrow_mut().log.clear();
        cb.st.log.clear();
        let o = call_r(&mut r, 0x002d_de08, &[vidx as u64]) as u32;
        let g = libsnd_iop::snd_voice_get_position(&mut m, &mut cb, vidx);
        assert_eq!(o, g, "GetPosition v={vidx}");
        assert_eq!(st.borrow().log, cb.st.log, "GetPosition log v={vidx}");
    }
}

#[test]
fn iop_rpc_config_reaper_shared_block_and_driver_lifecycle() {
    let (mut r, st) = new_runner();
    let mut m = QuadMem::new(&mut r);
    let mut cb = RustCb::new();

    // 6. SND_IopRpc 0x2dac38 (size == 0 and size == 16)
    let rpc_buf = HEAP_BASE + 0x400;
    sync_both(&mut r, &mut m, rpc_buf, &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 1, 2, 3, 4, 5, 6, 7, 8]);
    for (cmd, sz) in [(1u32, 0u32), (3, 16)] {
        st.borrow_mut().log.clear();
        cb.st.log.clear();
        let o = call_r(&mut r, 0x002d_ac38, &[cmd as u64, rpc_buf as u64, sz as u64]);
        let g = libsnd_iop::snd_iop_rpc(&mut m, &mut cb, cmd, rpc_buf, sz);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.st.log, "IopRpc cmd={cmd} sz={sz}");
        assert_eq_range(&mut r, &m, G_SND_IOP, 0x20, "IopRpc buf");
    }

    // 7. SoftVoice_OnEnd 0x2dacb0
    w8_both(&mut r, &mut m, G_SND + 0x2c, 24);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 8);
    st.borrow_mut().log.clear();
    cb.st.log.clear();
    call_r(&mut r, 0x002d_acb0, &[5]);
    libsnd_iop::softvoice_on_end(&mut m, &mut cb, 5);
    assert_eq!(st.borrow().log, cb.st.log, "SoftVoice_OnEnd");

    // 8. SND_GetVoiceRange 0x2dace0 (mask 8, 0x100, 4, 0)
    let p_s = HEAP_BASE + 0x500;
    let p_e = HEAP_BASE + 0x504;
    w16_both(&mut r, &mut m, G_SND + 0x1e0, 40);
    for mask in [8u32, 0x100, 4, 0] {
        w32_both(&mut r, &mut m, p_s, 0xaaaa);
        w32_both(&mut r, &mut m, p_e, 0xbbbb);
        call_r(&mut r, 0x002d_ace0, &[mask as u64, p_s as u64, p_e as u64]);
        libsnd_iop::snd_get_voice_range(&mut m, mask, p_s, p_e);
        assert_eq_range(&mut r, &m, p_s, 8, "GetVoiceRange");
    }

    // 9. SND_SetDefaultConfig 0x2dad58
    w32_both(&mut r, &mut m, G_SND_DEFAULT_MOD_PATH, 0x003b_9200);
    let o = call_r(&mut r, 0x002d_ad58, &[]);
    let g = libsnd_iop::snd_set_default_config(&mut m);
    assert_eq!(o, g);
    assert_eq_range(&mut r, &m, G_SND, 0xa0, "SetDefaultConfig");

    // 10. SND_ApplyConfig 0x2daee8 (inactive clamping/align, active early return on 0x1d mismatch, active pan update)
    let voices_ptr = HEAP_BASE + 0x1000;
    let shared_ptr = HEAP_BASE + 0x4000;
    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, shared_ptr);

    // Case A: inactive (gSnd+0x1d8 == 0), exercises rate clamping, DTS flag 2, mono/stereo flag 1, 16B alignment
    w8_both(&mut r, &mut m, G_SND + 0x1d8, 0);
    w16_both(&mut r, &mut m, G_SND + 0x26, 20000); // -> 0x5dc0
    w16_both(&mut r, &mut m, G_SND + 0x28, 30000); // -> 0x8ca0
    w8_both(&mut r, &mut m, G_SND + 0x3d, 2); // DTS bit -> forces spu=0x18, ch=4
    w8_both(&mut r, &mut m, G_SND + 0x3b, 2);
    w8_both(&mut r, &mut m, G_SND + 0x3e, 150); // -> 100
    w8_both(&mut r, &mut m, G_SND + 0x2a, 99); // clamped to +6 (0x20)
    w8_both(&mut r, &mut m, G_SND + 0x2b, 99); // clamped to +7 (0x10)
    w8_both(&mut r, &mut m, G_SND + 0x3a, 99); // clamped to 0x20
    w32_both(&mut r, &mut m, G_SND + 0x54, 0x0102_0004); // unaligned -> aligned +0x10, size -0x10
    w32_both(&mut r, &mut m, G_SND + 0x58, 0x1000);
    st.borrow_mut().log.clear();
    cb.st.log.clear();
    assert_eq!(call_r(&mut r, 0x002d_aee8, &[]), libsnd_iop::snd_apply_config(&mut m, &mut cb));
    assert_eq!(st.borrow().log, cb.st.log, "ApplyConfig inactive");
    assert_eq_range(&mut r, &m, G_SND, 0x200, "ApplyConfig inactive mem");

    // Case B: active (gSnd+0x1d8 == 1), 0x1d mismatch -> early return
    w8_both(&mut r, &mut m, G_SND + 0x1d8, 1);
    w8_both(&mut r, &mut m, G_SND + 0x3d, 1);
    w8_both(&mut r, &mut m, G_SND + 0x125, 2);
    assert_eq!(call_r(&mut r, 0x002d_aee8, &[]), libsnd_iop::snd_apply_config(&mut m, &mut cb));
    assert_eq_range(&mut r, &m, G_SND, 0x200, "ApplyConfig active early");

    // Case C: active, 0x1d matches, ch_mode changed -> updates active voices' pan
    w8_both(&mut r, &mut m, G_SND + 0x3d, 0);
    w8_both(&mut r, &mut m, G_SND + 0x125, 0);
    w8_both(&mut r, &mut m, G_SND + 0x3b, 5); // -> 5.1 (lfe = 1)
    w8_both(&mut r, &mut m, G_SND + 0x123, 2); // differs from 5
    w16_both(&mut r, &mut m, G_SND + 0x1e0, 2);
    // Voice 0 active (0x65 == 1, 0x28 < 0), Voice 1 inactive
    w8_both(&mut r, &mut m, voices_ptr + 0x65, 1);
    w16_both(&mut r, &mut m, voices_ptr + 0x28, 0xffff);
    w8_both(&mut r, &mut m, voices_ptr + 0x23, 1);
    w16_both(&mut r, &mut m, voices_ptr + 0x24, 0x0008);
    w16_both(&mut r, &mut m, voices_ptr + 0x04, 0);
    w8_both(&mut r, &mut m, voices_ptr + 0x88 + 0x65, 0);
    st.borrow_mut().log.clear();
    cb.st.log.clear();
    assert_eq!(call_r(&mut r, 0x002d_aee8, &[]), libsnd_iop::snd_apply_config(&mut m, &mut cb));
    assert_eq!(st.borrow().log, cb.st.log, "ApplyConfig active pan");
    assert_eq_range(&mut r, &m, G_SND, 0x200, "ApplyConfig active pan mem");
    assert_eq_range(&mut r, &m, shared_ptr, 0x100, "ApplyConfig active shared");

    // 11. SndVoice_ReapFinished 0x2db3b8 (SPU mode 2 + IOP finished + non-finished)
    w8_both(&mut r, &mut m, G_SND + 0x2c, 4);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 3);
    w8_both(&mut r, &mut m, G_SND + 0x3d, 2);
    w32_both(&mut r, &mut m, G_SND + 0x1e4, 100);
    // SPU voice 1 finished: shared+0x18 != 0, +0x28 == -1, pos[1] == 0, start_tick(90)+5 < 100
    w32_both(&mut r, &mut m, shared_ptr + 8 + 0x10, 0x8001_0000);
    w32_both(&mut r, &mut m, shared_ptr + (1 + 0x18) * 8 + 0x10, 0x8001_0000);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x50 + 4, 0);
    let vr1 = voices_ptr + 0x88;
    w16_both(&mut r, &mut m, vr1 + 0x28, 0xffff);
    w32_both(&mut r, &mut m, vr1 + 0x2c, 90);
    w8_both(&mut r, &mut m, vr1 + 0x23, 1);
    w16_both(&mut r, &mut m, vr1 + 0x04, 1);
    // IOP voice j=2 (vidx=6) finished: shared+0x190+2*0xc != 0, +0x28 == -1, iop_pos[2] == -1, start_tick(80)+5 < 100
    w32_both(&mut r, &mut m, shared_ptr + 0x190 + 2 * 0xc, 0x8002_0000);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x110 + 2 * 4, 0xffff_ffff);
    let vr6 = voices_ptr + 6 * 0x88;
    w16_both(&mut r, &mut m, vr6 + 0x28, 0xffff);
    w32_both(&mut r, &mut m, vr6 + 0x2c, 80);
    w8_both(&mut r, &mut m, vr6 + 0x23, 1);
    w16_both(&mut r, &mut m, vr6 + 0x04, 6);
    st.borrow_mut().log.clear();
    cb.st.log.clear();
    call_r(&mut r, 0x002d_b3b8, &[]);
    libsnd_iop::snd_voice_reap_finished(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.st.log, "ReapFinished");
    assert_eq_range(&mut r, &m, shared_ptr, 0x220, "ReapFinished shared");

    // 12. SND_OnIopReply 0x2db690 (kind = 0, 1, 2, 3)
    let pkt = HEAP_BASE + 0x600;
    w32_both(&mut r, &mut m, G_SND_IOP + 0xac8, 0x77);
    for kind in [0u32, 1, 2, 3] {
        w32_both(&mut r, &mut m, pkt + 0x0c, 0xdead_0000 + kind);
        w32_both(&mut r, &mut m, pkt + 0x10, kind);
        st.borrow_mut().log.clear();
        cb.st.log.clear();
        call_r(&mut r, 0x002d_b690, &[pkt as u64]);
        libsnd_iop::snd_on_iop_reply(&mut m, &mut cb, pkt);
        assert_eq!(st.borrow().log, cb.st.log, "OnIopReply kind={kind}");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xb20, 8, "OnIopReply val");
    }

    // 13. Str_Cat 0x2db6f0
    let sdst = HEAP_BASE + 0x700;
    let ssrc = HEAP_BASE + 0x740;
    sync_both(&mut r, &mut m, sdst, b"cdrom0:\\\0xxxxxxxx");
    sync_both(&mut r, &mut m, ssrc, b"SNDDRV.IRX\0");
    call_r(&mut r, 0x002d_b6f0, &[sdst as u64, ssrc as u64]);
    libsnd_iop::str_cat(&mut m, sdst, ssrc);
    assert_eq_range(&mut r, &m, sdst, 32, "Str_Cat");

    // 14. SndIop_BuildSharedBlock 0x2db738 (stereo, mono, reverb+DTS 5.1)
    for (sr, f37, ch_mode, lfe, spu_mode) in [
        (48000u16, 0u8, 2u8, 0u8, 1u8),
        (24000, 1, 1, 0, 1),
        (48000, 1, 5, 1, 2),
    ] {
        w16_both(&mut r, &mut m, G_SND + 0x26, sr);
        w8_both(&mut r, &mut m, G_SND + 0x37, f37);
        w8_both(&mut r, &mut m, G_SND + 0x3b, ch_mode);
        w8_both(&mut r, &mut m, G_SND + 0x3c, lfe);
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        st.borrow_mut().log.clear();
        cb.st.log.clear();
        call_r(&mut r, 0x002d_b738, &[]);
        libsnd_iop::snd_iop_build_shared_block(&mut m, &mut cb);
        assert_eq!(st.borrow().log, cb.st.log, "BuildSharedBlock sr={sr} cm={ch_mode}");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0x150, 0x10, "BuildSharedBlock ptrs");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xad0, 0x60, "BuildSharedBlock tail");
        assert_eq_range(&mut r, &m, G_IOP_SHARED_BUF, 0x2c00, "BuildSharedBlock buf");
    }

    // 15. SND_MixThread 0x2dbab8 (inactive skip, mono copy, DTS encode w/ scratchpad save/restore)
    let hdr_box = HEAP_BASE + 0x800;
    let tail_box = HEAP_BASE + 0x810;
    let mix_l = HEAP_BASE + 0x900;
    let mix_r = HEAP_BASE + 0xb00;
    w32_both(&mut r, &mut m, G_SND_IOP + 0xac8, 0x55);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x158, hdr_box);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x15c, tail_box);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xadc, mix_l);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xae0, mix_r);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xb10, HEAP_BASE + 0xd00);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xb18, HEAP_BASE + 0xe00);
    w16_both(&mut r, &mut m, G_SND_IOP + 0xad0, 0x10);
    w32_both(&mut r, &mut m, G_DTS_ENCODE_FN, FAKE_DTS_ENCODE);
    w32_both(&mut r, &mut m, G_SND + 0x2ac, 0x1234_5678);
    w8_both(&mut r, &mut m, G_SND + 0x2c, 0);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 0);
    sync_both(&mut r, &mut m, mix_l, &[0x5au8; 0x20]);

    for (active, spu_mode, ch_mode, spr_sz, pre, post) in [
        (0u8, 0u8, 2u8, 0u16, 0u32, 0u32),
        (1, 0, 1, 0, FAKE_PRE_CB, FAKE_POST_CB),
        (1, 2, 5, 0x400, 0, 0),
    ] {
        w8_both(&mut r, &mut m, G_SND + 0x1d8, active);
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        w8_both(&mut r, &mut m, G_SND + 0x3b, ch_mode);
        w16_both(&mut r, &mut m, G_SND_IOP + 0xace, spr_sz);
        w32_both(&mut r, &mut m, G_SND + 0x2a4, pre);
        w32_both(&mut r, &mut m, G_SND + 0x2a8, post);

        st.borrow_mut().reset();
        st.borrow_mut().wait_sema_stop_after = 1;
        cb.st.reset();
        call_r(&mut r, FN_SND_MIX_THREAD, &[]);
        libsnd_iop::snd_mix_thread_step(&mut m, &mut cb);
        assert_eq!(st.borrow().log, cb.st.log, "MixThread act={active} spu={spu_mode} ch={ch_mode}");
        assert_eq_range(&mut r, &m, hdr_box, 0x20, "MixThread hdr/tail");
        assert_eq_range(&mut r, &m, mix_r, 0x20, "MixThread mono copy");
    }

    // 16. SND_LoadIopDriver 0x2dbc10 (cold load w/ DTS 5.1 + fallback module + softmix; warm reload w/ DTS quad + user spr)
    let mod_prefix = HEAP_BASE + 0x880;
    sync_both(&mut r, &mut m, mod_prefix, b"cdrom0:\\MOD\\\0");
    w32_both(&mut r, &mut m, G_SND + 0x5c, mod_prefix);
    w32_both(&mut r, &mut m, G_DTS_GET_WORK_SIZE_FN, FAKE_DTS_GET_SZ);
    w32_both(&mut r, &mut m, G_DTS_INIT_FN, FAKE_DTS_INIT);

    // Cold load: DTS 5.1, first libsd fails (falls back to host0), bind RPC retries once then succeeds
    w32_both(&mut r, &mut m, G_IOP_DRIVER_LOADED, 0);
    w16_both(&mut r, &mut m, G_SND + 0x24, 0x10);
    w16_both(&mut r, &mut m, G_SND + 0x26, 48000);
    w16_both(&mut r, &mut m, G_SND + 0x28, 32000);
    w8_both(&mut r, &mut m, G_SND + 0x2a, 8);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 6);
    w8_both(&mut r, &mut m, G_SND + 0x33, 1);
    w8_both(&mut r, &mut m, G_SND + 0x36, 0x19);
    w8_both(&mut r, &mut m, G_SND + 0x37, 0);
    w8_both(&mut r, &mut m, G_SND + 0x3b, 5);
    w8_both(&mut r, &mut m, G_SND + 0x3c, 1);
    w8_both(&mut r, &mut m, G_SND + 0x3d, 2);
    w8_both(&mut r, &mut m, G_SND + 0x3e, 50);
    w8_both(&mut r, &mut m, G_SND + 0x3f, 2);
    w16_both(&mut r, &mut m, G_SND + 0x40, 0x28);
    w16_both(&mut r, &mut m, G_SND + 0x42, 0x24); // has & 4 -> SoftMix_Init
    w32_both(&mut r, &mut m, G_SND + 0x54, 0);
    w8_both(&mut r, &mut m, G_SND + 0x24c, 0x33);
    w32_both(&mut r, &mut m, G_SND + 0x248, 2);
    w8_both(&mut r, &mut m, G_SND_IOP + 0xacc, 0x10);
    {
        let mut s = st.borrow_mut();
        s.reset();
        s.load_mod_results = vec![-1, 1, 1];
        s.bind_rpc_results = vec![(0, 0), (0, 0x9999)];
    }
    cb.st.reset();
    cb.st.load_mod_results = vec![-1, 1, 1];
    cb.st.bind_rpc_results = vec![(0, 0), (0, 0x9999)];

    let o = call_r(&mut r, 0x002d_bc10, &[]);
    let g = libsnd_iop::snd_load_iop_driver(&mut m, &mut cb);
    assert_eq!(o, g);
    assert_eq!(st.borrow().log, cb.st.log, "LoadIopDriver cold");
    assert_eq_range(&mut r, &m, G_IOP_DRIVER_LOADED, 4, "LoadIopDriver loaded flag");
    assert_eq_range(&mut r, &m, G_MIX_THREAD_PARAM, 0x70, "LoadIopDriver params");
    assert_eq_range(&mut r, &m, G_MIX_SEMA_PARAM, 0x10, "LoadIopDriver sema param");
    assert_eq_range(&mut r, &m, G_IOP_INIT_BUF, 0x18, "LoadIopDriver init buf");
    assert_eq_range(&mut r, &m, G_MIX_THREAD_ID, 4, "LoadIopDriver tid");
    assert_eq_range(&mut r, &m, G_SND_IOP + 0xab8, 0xa8, "LoadIopDriver iop tail");

    // Warm reload: DTS quad (ch_mode=4) + user scratchpad fits (spr_sz 0x400 < user_spr_sz 0x800) + sr=36000
    w16_both(&mut r, &mut m, G_SND + 0x26, 0x8ca0);
    w8_both(&mut r, &mut m, G_SND + 0x3b, 4);
    w8_both(&mut r, &mut m, G_SND + 0x3c, 0);
    w32_both(&mut r, &mut m, G_SND + 0x54, 0x7000_0100);
    w32_both(&mut r, &mut m, G_SND + 0x58, 0x800);
    st.borrow_mut().reset();
    cb.st.reset();
    let o2 = call_r(&mut r, 0x002d_bc10, &[]);
    let g2 = libsnd_iop::snd_load_iop_driver(&mut m, &mut cb);
    assert_eq!(o2, g2);
    assert_eq!(st.borrow().log, cb.st.log, "LoadIopDriver warm");
    assert_eq_range(&mut r, &m, G_SND_IOP + 0xab8, 0xa8, "LoadIopDriver warm tail");

    // 17. SND_StopDriver 0x2dc1f0
    w8_both(&mut r, &mut m, G_SND + 0x1db, 2);
    w8_both(&mut r, &mut m, G_SND + 0x1d8, 1);
    w32_both(&mut r, &mut m, G_SND + 0x1e4, 50);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xac4, FN_FXBUS_APPLY);
    st.borrow_mut().reset();
    cb.st.reset();
    let o3 = call_r(&mut r, 0x002d_c1f0, &[]);
    let g3 = libsnd_iop::snd_stop_driver(&mut m, &mut cb);
    assert_eq!(o3, g3);
    assert_eq!(st.borrow().log, cb.st.log, "StopDriver");
    assert_eq_range(&mut r, &m, G_SND + 0x1d8, 0x10, "StopDriver gSnd");
    assert_eq_range(&mut r, &m, G_SND_IOP + 0xaf0, 0x70, "StopDriver iop");
}
