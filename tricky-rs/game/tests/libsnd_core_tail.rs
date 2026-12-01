//! Runner checks for row G10z6: 27 `lib-snd` timer, init/shutdown/config, tick callbacks, `SndMem` & `SndBank` functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_alloc::{
    AllocCall, FN_SNDHANDLE_SET_FX_SEND, FN_SNDHANDLE_STOP, FN_SND_PARSE_PT_LAYER, G_PAN_CURVE_TABLE,
};
use tricky_game::libsnd_core::{
    self, CoreCall, FN_FPU_RESTORE_REGS, FN_FPU_SAVE_REGS, FN_PRINTF, FN_SNDSOUND_PARSE_HEADER,
    FN_SYS_ADD_POLL_TASK, FN_SYS_RUN_POLL_TASKS, G_SND_CFG_INITED, G_SND_POLL_STARTED,
    G_TIMER_ALARM, G_TIMER_CALLBACKS, G_TIMER_COUNT2, G_TIMER_LAST, G_TIMER_PERIOD, G_TIMER_TICKS,
    IO_T2_COMP, IO_T2_COUNT, IO_T2_MODE,
};
use tricky_game::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use tricky_game::libsnd_iop::{
    IopCall, FN_CHANGE_THREAD_PRIORITY, FN_CREATE_THREAD, FN_MEMSET, FN_SIF_ADD_CMD_HANDLER,
    FN_SIF_BIND_RPC, FN_SIF_CALL_RPC, FN_SIF_INIT_IOP_HEAP, FN_SIF_INIT_RPC, FN_SIF_LOAD_MODULE,
    FN_SIF_SET_CMD_BUFFER, FN_SNDMEM_ALLOC, FN_SNDMEM_FREE, FN_SND_RUN_STREAM_TASKS,
    FN_SOFTMIX_INIT, FN_SOFTMIX_SET_RESAMPLE_QUALITY, FN_SOFTMIX_SHUTDOWN,
    FN_SOFTREVERB_SET_PAUSED, FN_START_THREAD, G_IOP_DRIVER_LOADED, G_SND_DEFAULT_MOD_PATH,
};
use tricky_game::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use tricky_game::libsnd_streamvoice::G_SND;
use tricky_game::libsnd_voice::{
    FN_CREATE_SEMA, FN_DELETE_SEMA, FN_FXBUS_APPLY, FN_GET_THREAD_ID, FN_SOFTREVERB_FREE_BUFFERS,
    FN_SOFTREVERB_SETUP, G_SEMA_PARAM,
};
use tricky_game::libsnd_xfer::{FN_SIF_ALLOC_IOP_HEAP, G_SND_IOP};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const RODATA_BASE: u32 = 0x003b_9000;
const RODATA_SIZE: usize = 0x4000; // covers strings (0x3b9138..0x3b91b0) + gp timer globals (0x3bba8c..0x3bbac4)
const SEMA_BASE: u32 = 0x0040_3000;
const SEMA_SIZE: usize = 0x1000;
const IO_BASE: u32 = 0x1000_0000;
const IO_SIZE: usize = 0x1000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x4_0000;
const PAN_SCRATCH: u32 = HEAP_BASE + 0x3d000;
const ALLOC_SCRATCH: u32 = HEAP_BASE + 0x3e000;

const FAKE_CB1: u32 = 0x002d_c338;
const FAKE_CB2: u32 = 0x002d_c33c;
const FAKE_TIMER_CB1: u32 = 0x002d_c340;
const FAKE_TIMER_CB2: u32 = 0x002d_c344;
const FAKE_SD_CB1: u32 = 0x002d_0540;
const FAKE_SD_CB2: u32 = 0x002d_0544;

struct FullMem {
    glob: Vec<u8>,
    rodata: Vec<u8>,
    sema: Vec<u8>,
    io: Vec<u8>,
    heap: Vec<u8>,
}

impl FullMem {
    fn new(r: &mut Runner) -> Self {
        let mut glob = vec![0u8; GLOB_SIZE];
        r.mem.read(GLOB_BASE, &mut glob).unwrap();
        let mut rodata = vec![0u8; RODATA_SIZE];
        r.mem.read(RODATA_BASE, &mut rodata).unwrap();
        let mut sema = vec![0u8; SEMA_SIZE];
        r.mem.read(SEMA_BASE, &mut sema).unwrap();
        let io = vec![0u8; IO_SIZE];
        r.mem.write(IO_BASE + 0x800, &vec![0u8; 0x30]).unwrap();
        let heap = vec![0u8; HEAP_SIZE];
        r.mem.write(HEAP_BASE, &heap).unwrap();
        Self {
            glob,
            rodata,
            sema,
            io,
            heap,
        }
    }
}

impl SndMem for FullMem {
    fn r8(&self, addr: u32) -> u8 {
        if addr >= IO_BASE && addr < IO_BASE + IO_SIZE as u32 {
            return self.io[(addr - IO_BASE) as usize];
        }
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
        if addr >= IO_BASE && addr < IO_BASE + IO_SIZE as u32 {
            self.io[(addr - IO_BASE) as usize] = val;
            return;
        }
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

fn sync_both(r: &mut Runner, m: &mut FullMem, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        m.w8(addr + i as u32, b);
    }
    r.mem.write(addr, data).unwrap();
}

fn w8_both(r: &mut Runner, m: &mut FullMem, addr: u32, val: u8) {
    sync_both(r, m, addr, &[val]);
}

fn w16_both(r: &mut Runner, m: &mut FullMem, addr: u32, val: u16) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn w32_both(r: &mut Runner, m: &mut FullMem, addr: u32, val: u32) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn assert_eq_range(r: &mut Runner, m: &FullMem, addr: u32, len: usize, label: &str) {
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
    load_mod_fail: bool,
    pt_layers: Vec<[u8; 0x90]>,
    pt_idx: usize,
    parse_header_ptrs: Vec<u32>,
}

impl EnvState {
    fn reset(&mut self) {
        self.log.clear();
        self.load_mod_fail = false;
        self.pt_idx = 0;
        self.parse_header_ptrs.clear();
    }
}

struct RustCb {
    st: EnvState,
}

impl RustCb {
    fn new() -> Self {
        Self {
            st: EnvState::default(),
        }
    }
}

impl FxCall<FullMem> for RustCb {
    fn call(&mut self, mem: &mut FullMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_FPU_SAVE_REGS | FN_FPU_RESTORE_REGS => {
                self.st.log.push(vec![target]);
                0
            }
            FN_SYS_RUN_POLL_TASKS => {
                self.st.log.push(vec![target, a0]);
                let t = mem.r32(G_TIMER_TICKS).wrapping_add(1);
                mem.w32(G_TIMER_TICKS, t);
                0
            }
            FN_PRINTF => {
                self.st.log.push(vec![target, a0]);
                7
            }
            FN_MEMSET => {
                for i in 0..a2 {
                    mem.w8(a0 + i, a1 as u8);
                }
                self.st.log.push(vec![target, a0, a1 as u32, a2]);
                a0 as i32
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
            FN_SNDMEM_ALLOC => libsnd_core::snd_mem_alloc(mem, a0) as i32,
            FN_SNDMEM_FREE => {
                libsnd_core::snd_mem_free(mem, a0);
                0
            }
            FN_FXBUS_APPLY => {
                tricky_game::libsnd_voice::snd_fxbus_apply(mem, self, a0, a1);
                0
            }
            FN_SND_RUN_STREAM_TASKS => {
                self.st.log.push(vec![target]);
                let t = mem.r32(G_SND + 0x1e4).wrapping_add(5);
                mem.w32(G_SND + 0x1e4, t);
                0
            }
            FN_CREATE_SEMA => {
                self.st
                    .log
                    .push(vec![target, a0, mem.r32(a0 + 4), mem.r32(a0 + 8)]);
                0x44
            }
            FN_SIF_ALLOC_IOP_HEAP => {
                self.st.log.push(vec![target, a0]);
                0x0009_0000
            }
            FN_CREATE_THREAD => {
                self.st.log.push(vec![target, a0, mem.r32(a0 + 4)]);
                0x22
            }
            FN_GET_THREAD_ID => {
                self.st.log.push(vec![target]);
                0x11
            }
            FN_SIF_BIND_RPC => {
                self.st.log.push(vec![target, a0, a1 as u32, a2]);
                mem.w32(G_SND_IOP + 0x38, 0x7777);
                0
            }
            FN_SND_PARSE_PT_LAYER => {
                let dst = a1 as u32;
                let idx = self.st.pt_idx;
                let layer = self.st.pt_layers[idx];
                for (i, &b) in layer.iter().enumerate() {
                    mem.w8(dst + i as u32, b);
                }
                self.st.pt_idx += 1;
                let more = if self.st.pt_idx < self.st.pt_layers.len() { 1 } else { 0 };
                self.st.log.push(vec![target, idx as u32, more as u32]);
                more
            }
            _ => {
                self.st.log.push(vec![target, a0, a1 as u32, a2, a3]);
                0
            }
        }
    }
}

impl IopCall<FullMem> for RustCb {
    fn softvoice_start(&mut self, _: &mut FullMem, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32) {}
    fn sif_call_rpc(&mut self, mem: &mut FullMem, cd: u32, fno: u32, mode: u32, send: u32, ssize: u32, recv: u32, rsize: u32, ef: u32, ep: u32) -> i32 {
        self.st.log.push(vec![FN_SIF_CALL_RPC, cd, fno, mode, send, ssize, recv, rsize, ef, ep]);
        mem.w32(recv, 0);
        0
    }
    fn softmix_init(&mut self, _: &mut FullMem, sr: u32, voices: u8, ch: u8, cb_fn: u32) {
        self.st.log.push(vec![FN_SOFTMIX_INIT, sr, voices as u32, ch as u32, cb_fn]);
    }
    fn sif_load_module(&mut self, _: &mut FullMem, path: &[u8], arg_len: u32, args: u32) -> i32 {
        self.st.log.push(vec![FN_SIF_LOAD_MODULE, arg_len, args, path.len() as u32]);
        if self.st.load_mod_fail { -1 } else { 1 }
    }
    fn dts_get_work_size(&mut self, _: &mut FullMem, _: u32, _: u32, _: u32) -> (u32, u32) {
        (0, 0)
    }
    fn pan_scratch(&self) -> u32 {
        PAN_SCRATCH
    }
}

impl AllocCall<FullMem> for RustCb {
    fn alloc_scratch(&self) -> u32 {
        ALLOC_SCRATCH
    }
}

impl CoreCall<FullMem> for RustCb {
    fn parse_header(&mut self, mem: &mut FullMem, bank: u32, snd: u32, info: u32, aux: u32, flags: u32) {
        self.st.log.push(vec![FN_SNDSOUND_PARSE_HEADER, bank, snd, info, aux, flags]);
        let n = self.st.parse_header_ptrs.len() as u8;
        mem.w8(info + 2, n);
        for (i, &p) in self.st.parse_header_ptrs.iter().enumerate() {
            mem.w32(aux + 0x18 + (i as u32) * 4, p);
            mem.w32(aux + 0x30 + (i as u32) * 4, 0x1234);
        }
    }
    fn layer_cb(&mut self, _: &mut FullMem, fn_ptr: u32, kind: u32, arg0: u32, arg1: u32) {
        self.st.log.push(vec![fn_ptr, kind, arg0, arg1]);
    }
}

fn new_runner() -> (Runner, Rc<RefCell<EnvState>>) {
    let mut r = Runner::from_env().expect("TRICKY_ELF");
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();

    for &a in &[
        0x002c_fac0, // Timer_GetTicks
        0x002c_fb80, // Timer_AlarmExpired
        0x002c_feb0, // SND_GetConfig
        0x002d_0080, // SND_SetConfig
        0x002d_0ac0, // SndMem_ClampSize
        0x002d_0af0, // SndMem_Init
        0x002d_0b60, // SndMem_UsedPercent
        0x002d_0b98, // SndMem_Alloc
        0x002d_0dd0, // SndMem_Free
        0x002d_0e98, // SndLayer_RunCallbacks
        0x002d_13d8, // SndBank_Check
        0x002d_32b8, // SND_StopAll
        0x002d_3548, // SND_SetFxBus
        0x002d_35f8, // SND_ApplyFxBusLevels
        0x002d_65f0, // Snd_PanCurve
        0x002d_6618, // SND_BuildPanTable
        0x002d_ac38, // SND_IopRpc
        0x002d_ad58, // SND_SetDefaultConfig
        0x002d_aee8, // SND_ApplyConfig
        0x002d_b6f0, // Str_Cat
        0x002d_b738, // SndIop_BuildSharedBlock
        0x002d_bc10, // SND_LoadIopDriver
        0x002d_c1f0, // SND_StopDriver
        0x002d_cf80, // SND_InitLockSema
        0x002d_cfd8, // SND_DeleteLockSema
        0x002d_d0d0, // SndFxBus_SendConfig
        0x002d_d188, // SndSpu_SetReverbMode
        0x002d_d278, // SndFxBus_Apply
        0x002d_d388, // SndFxBus_Configure
        0x002d_d3f0, // SndIop_SetFxLevel
        0x002d_d990, // SndLayer_SetSampleAddr
        0x002d_e5c8, // SpuMem_ClampRange
        0x002d_e920, // SpuMem_SetRange
        0x002d_e998, // SpuMem_GetLargestFree
        0x002d_ee88, // SND_RunStreamTasks
        0x002d_f198, // SndBank_GetSound
    ] {
        r.allow(a);
    }

    let st = Rc::new(RefCell::new(EnvState::default()));

    let generic: &[(u32, usize)] = &[
        (FN_SND_LOCK, 0),
        (FN_SND_UNLOCK, 0),
        (FN_DELETE_SEMA, 1),
        (FN_SYS_ADD_POLL_TASK, 3),
        (FN_SNDHANDLE_STOP, 1),
        (FN_SNDHANDLE_SET_FX_SEND, 3),
        (FN_SOFTMIX_SET_RESAMPLE_QUALITY, 1),
        (FN_SOFTMIX_SHUTDOWN, 0),
        (FN_SOFTREVERB_SET_PAUSED, 1),
        (FN_SOFTREVERB_SETUP, 2),
        (FN_SOFTREVERB_FREE_BUFFERS, 0),
        (FN_SIF_INIT_RPC, 0),
        (FN_SIF_INIT_IOP_HEAP, 0),
        (FN_START_THREAD, 2),
        (FN_CHANGE_THREAD_PRIORITY, 2),
        (FN_SIF_SET_CMD_BUFFER, 2),
        (FN_SIF_ADD_CMD_HANDLER, 3),
        (FAKE_SD_CB1, 0),
        (FAKE_SD_CB2, 1),
        (FAKE_TIMER_CB1, 0),
        (FAKE_TIMER_CB2, 0),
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

    for &addr in &[FAKE_CB1, FAKE_CB2] {
        let s = st.clone();
        r.stub(addr, move |c, m| {
            let p = c.gpr(4) as u32;
            let mut buf = [0u8; 12];
            m.read(p, &mut buf).unwrap();
            let k = u32::from_le_bytes(buf[0..4].try_into().unwrap());
            let a0 = u32::from_le_bytes(buf[4..8].try_into().unwrap());
            let a1 = u32::from_le_bytes(buf[8..12].try_into().unwrap());
            s.borrow_mut().log.push(vec![addr, k, a0, a1]);
            c.set_gpr(2, 0);
        });
    }

    {
        let s = st.clone();
        r.stub(FN_FPU_SAVE_REGS, move |c, _| {
            s.borrow_mut().log.push(vec![FN_FPU_SAVE_REGS]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SYS_RUN_POLL_TASKS, move |c, m| {
            let a0 = c.gpr(4) as u32;
            s.borrow_mut().log.push(vec![FN_SYS_RUN_POLL_TASKS, a0]);
            let mut b = [0u8; 4];
            m.read(G_TIMER_TICKS, &mut b).unwrap();
            let t = u32::from_le_bytes(b).wrapping_add(1);
            m.write(G_TIMER_TICKS, &t.to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_PRINTF, move |c, _| {
            s.borrow_mut().log.push(vec![FN_PRINTF, c.gpr(4) as u32]);
            c.set_gpr(2, 7);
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
            c.set_gpr(2, 0x44);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_ALLOC_IOP_HEAP, move |c, _| {
            s.borrow_mut().log.push(vec![FN_SIF_ALLOC_IOP_HEAP, c.gpr(4) as u32]);
            c.set_gpr(2, 0x0009_0000);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_CREATE_THREAD, move |c, m| {
            let a0 = c.gpr(4) as u32;
            let mut b4 = [0u8; 4];
            m.read(a0 + 4, &mut b4).unwrap();
            s.borrow_mut().log.push(vec![FN_CREATE_THREAD, a0, u32::from_le_bytes(b4)]);
            c.set_gpr(2, 0x22);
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
            s.borrow_mut().log.push(vec![FN_SIF_BIND_RPC, c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]);
            m.write(G_SND_IOP + 0x38, &0x7777u32.to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_CALL_RPC, move |c, m| {
            let sp = c.gpr(29) as u32;
            let mut b0 = [0u8; 4];
            m.read(sp, &mut b0).unwrap();
            let recv = c.gpr(9) as u32;
            s.borrow_mut().log.push(vec![
                FN_SIF_CALL_RPC,
                c.gpr(4) as u32,
                c.gpr(5) as u32,
                c.gpr(6) as u32,
                c.gpr(7) as u32,
                c.gpr(8) as u32,
                recv,
                c.gpr(10) as u32,
                c.gpr(11) as u32,
                u32::from_le_bytes(b0),
            ]);
            m.write(recv, &0u32.to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTMIX_INIT, move |c, m| {
            let p = c.gpr(4) as u32;
            let mut buf = [0u8; 12];
            m.read(p, &mut buf).unwrap();
            s.borrow_mut().log.push(vec![
                FN_SOFTMIX_INIT,
                u32::from_le_bytes(buf[0..4].try_into().unwrap()),
                buf[4] as u32,
                buf[5] as u32,
                u32::from_le_bytes(buf[8..12].try_into().unwrap()),
            ]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_LOAD_MODULE, move |c, m| {
            let p = c.gpr(4) as u32;
            let mut len = 0u32;
            loop {
                let mut b = [0u8; 1];
                m.read(p + len, &mut b).unwrap();
                if b[0] == 0 {
                    break;
                }
                len += 1;
            }
            let mut st = s.borrow_mut();
            st.log.push(vec![FN_SIF_LOAD_MODULE, c.gpr(5) as u32, c.gpr(6) as u32, len]);
            let rc: i64 = if st.load_mod_fail { -1 } else { 1 };
            c.set_gpr(2, rc as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_PARSE_PT_LAYER, move |c, m| {
            let dst = c.gpr(5) as u32;
            let mut st = s.borrow_mut();
            let idx = st.pt_idx;
            let layer = st.pt_layers[idx];
            m.write(dst, &layer).unwrap();
            st.pt_idx += 1;
            let more = if st.pt_idx < st.pt_layers.len() { 1 } else { 0 };
            st.log.push(vec![FN_SND_PARSE_PT_LAYER, idx as u32, more as u32]);
            c.set_gpr(2, more as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDSOUND_PARSE_HEADER, move |c, m| {
            let bank = c.gpr(4) as u32;
            let snd = c.gpr(5) as u32;
            let info = c.gpr(6) as u32;
            let aux = c.gpr(7) as u32;
            let flags = c.gpr(8) as u32;
            let mut st = s.borrow_mut();
            st.log.push(vec![FN_SNDSOUND_PARSE_HEADER, bank, snd, info, aux, flags]);
            let n = st.parse_header_ptrs.len() as u8;
            m.write(info + 2, &[n]).unwrap();
            for (i, &p) in st.parse_header_ptrs.iter().enumerate() {
                m.write(aux + 0x18 + (i as u32) * 4, &p.to_le_bytes()).unwrap();
                m.write(aux + 0x30 + (i as u32) * 4, &0x1234u32.to_le_bytes()).unwrap();
            }
            c.set_gpr(2, 0);
        });
    }

    (r, st)
}

#[test]
fn fpu_timer_printf_callbacks_and_spu_wrappers() {
    let (mut r, st) = new_runner();
    let mut m = FullMem::new(&mut r);
    let mut cb = RustCb::new();

    // 1. Fpu_RestoreRegs 0x2cf8e8
    let fpu_buf = HEAP_BASE + 0x100;
    for i in 0..32u32 {
        let bits = 0x3f80_0000u32.wrapping_add(i * 0x0101_0007);
        w32_both(&mut r, &mut m, fpu_buf + i * 8, bits);
        w32_both(&mut r, &mut m, fpu_buf + i * 8 + 4, 0xdead_beef);
    }
    let mut fpr = [0u32; 32];
    call_r(&mut r, FN_FPU_RESTORE_REGS, &[fpu_buf as u64]);
    libsnd_core::fpu_restore_regs(&m, fpu_buf, &mut fpr);
    assert_eq!(r.cpu.fpr, fpr, "Fpu_RestoreRegs");

    // 2. Timer_IrqHandler 0x2cf9f0 (stub Fpu_RestoreRegs for the IRQ test so both sides log identically)
    {
        let s = st.clone();
        r.stub(FN_FPU_RESTORE_REGS, move |c, _| {
            s.borrow_mut().log.push(vec![FN_FPU_RESTORE_REGS]);
            c.set_gpr(2, 0);
        });
    }
    w16_both(&mut r, &mut m, G_TIMER_PERIOD, 0x1234);
    w32_both(&mut r, &mut m, IO_T2_COMP, 0x2000);
    w32_both(&mut r, &mut m, IO_T2_COUNT, 0x0100);
    w32_both(&mut r, &mut m, IO_T2_MODE, 0x0083);
    w32_both(&mut r, &mut m, G_TIMER_TICKS, 100);
    w32_both(&mut r, &mut m, G_TIMER_COUNT2, 50);
    sync_both(&mut r, &mut m, G_TIMER_CALLBACKS, &[0u8; 32]);
    w32_both(&mut r, &mut m, G_TIMER_CALLBACKS + 4, FAKE_TIMER_CB1);
    w32_both(&mut r, &mut m, G_TIMER_CALLBACKS + 20, FAKE_TIMER_CB2);

    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(
        call_r(&mut r, 0x002c_f9f0, &[]),
        libsnd_core::timer_irq_handler(&mut m, &mut cb, fpu_buf)
    );
    assert_eq!(st.borrow().log, cb.st.log, "Timer_IrqHandler");
    assert_eq_range(&mut r, &m, IO_T2_COUNT, 0x24, "Timer_IrqHandler IO");
    assert_eq_range(&mut r, &m, G_TIMER_TICKS, 8, "Timer_IrqHandler ticks");

    // 3-7. Timer_GetTicks, Timer_Delta, Timer_SetAlarm, Timer_AlarmExpired, Timer_WaitAlarm
    assert_eq!(call_r(&mut r, 0x002c_fac0, &[]) as u32, libsnd_core::timer_get_ticks(&m));

    w32_both(&mut r, &mut m, G_TIMER_LAST, 40);
    assert_eq!(call_r(&mut r, 0x002c_fad0, &[]) as u32, libsnd_core::timer_delta(&mut m));
    assert_eq_range(&mut r, &m, G_TIMER_LAST, 4, "Timer_Delta");

    call_r(&mut r, 0x002c_fb18, &[3]);
    libsnd_core::timer_set_alarm(&mut m, 3);
    assert_eq_range(&mut r, &m, G_TIMER_ALARM, 4, "Timer_SetAlarm");

    assert_eq!(call_r(&mut r, 0x002c_fb80, &[]), libsnd_core::timer_alarm_expired(&m));

    st.borrow_mut().reset();
    cb.st.reset();
    call_r(&mut r, 0x002c_fb48, &[]);
    libsnd_core::timer_wait_alarm(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.st.log, "Timer_WaitAlarm");
    assert_eq_range(&mut r, &m, G_TIMER_TICKS, 4, "Timer_WaitAlarm ticks");
    assert_eq!(call_r(&mut r, 0x002c_fb80, &[]), libsnd_core::timer_alarm_expired(&m));

    // 8. Snd_Printf 0x2cfe90
    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(
        call_r(&mut r, 0x002c_fe90, &[1, 0x003b_91a0]),
        libsnd_core::snd_printf(&mut m, &mut cb, 1, 0x003b_91a0)
    );
    assert_eq!(st.borrow().log, cb.st.log, "Snd_Printf");

    // 9-12. SND_StreamPollTask, SND_StartStreamPoll, SND_AddTickCallback, SND_RemoveTickCallback
    w8_both(&mut r, &mut m, G_SND + 0x1d8, 1);
    w8_both(&mut r, &mut m, G_SND + 0x1dd, 1);
    w32_both(&mut r, &mut m, G_SND + 0x204, FAKE_SD_CB1);
    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(call_r(&mut r, 0x002d_0520, &[]), libsnd_core::snd_stream_poll_task(&mut m, &mut cb));
    assert_eq!(st.borrow().log, cb.st.log, "StreamPollTask");

    w32_both(&mut r, &mut m, G_SND_POLL_STARTED, 0);
    for _ in 0..2 {
        st.borrow_mut().reset();
        cb.st.reset();
        assert_eq!(call_r(&mut r, 0x002d_0548, &[]), libsnd_core::snd_start_stream_poll(&mut m, &mut cb));
        assert_eq!(st.borrow().log, cb.st.log, "StartStreamPoll");
        assert_eq_range(&mut r, &m, G_SND_POLL_STARTED, 4, "StartStreamPoll flag");
        assert_eq_range(&mut r, &m, G_SND + 0xfc, 4, "StartStreamPoll noop");
    }

    w8_both(&mut r, &mut m, G_SND + 0x1dc, 0);
    for &f in &[0x1111u32, 0x2222, 0x3333] {
        call_r(&mut r, 0x002d_0968, &[f as u64]);
        libsnd_core::snd_add_tick_callback(&mut m, f);
    }
    assert_eq_range(&mut r, &m, G_SND + 0x1dc, 0x20, "AddTickCallback");

    st.borrow_mut().reset();
    cb.st.reset();
    call_r(&mut r, 0x002d_09a0, &[0x2222]);
    libsnd_core::snd_remove_tick_callback(&mut m, &mut cb, 0x2222);
    assert_eq!(st.borrow().log, cb.st.log, "RemoveTickCallback");
    assert_eq_range(&mut r, &m, G_SND + 0x1dc, 0x20, "RemoveTickCallback mem");

    // 13-14. SND_SetSpuRange 0x2d0a80 & SND_GetLargestSpuFree 0x2d0aa0
    let spu_tbl = HEAP_BASE + 0x500;
    let spu_out = HEAP_BASE + 0x600;
    w32_both(&mut r, &mut m, G_SND_IOP + 0xac0, spu_tbl);
    w16_both(&mut r, &mut m, G_SND_IOP + 0xab8, 0);
    w16_both(&mut r, &mut m, G_SND_IOP + 0xabe, 0x7000);
    assert_eq!(
        call_r(&mut r, 0x002d_0a80, &[0x10000, 0x100000]),
        libsnd_core::snd_set_spu_range(&mut m, 0x10000, 0x100000)
    );
    assert_eq!(
        call_r(&mut r, 0x002d_0aa0, &[spu_out as u64]) as u32,
        libsnd_core::snd_get_largest_spu_free(&mut m, spu_out, PAN_SCRATCH)
    );
    assert_eq_range(&mut r, &m, spu_out, 4, "GetLargestSpuFree");
}

#[test]
fn sndmem_config_init_shutdown_and_bank_functions() {
    let (mut r, st) = new_runner();
    let mut m = FullMem::new(&mut r);
    let mut cb = RustCb::new();

    // 15-19. SndMem_Init, ClampSize, Alloc (first, tail, middle-gap reuse, OOM), Free (middle, head, tail), UsedPercent
    let pool = HEAP_BASE + 0x1000;
    let pool_sz = 0x400u32;
    sync_both(&mut r, &mut m, pool, &vec![0u8; pool_sz as usize]);
    call_r(&mut r, 0x002d_0af0, &[pool as u64, pool_sz as u64]);
    libsnd_core::snd_mem_init(&mut m, pool, pool_sz);
    assert_eq_range(&mut r, &m, pool, 0x20, "SndMem_Init hdr");

    let p_off = HEAP_BASE + 0x100;
    let p_sz = HEAP_BASE + 0x104;
    w32_both(&mut r, &mut m, p_off, 0x380);
    w32_both(&mut r, &mut m, p_sz, 0x200);
    call_r(&mut r, 0x002d_0ac0, &[p_off as u64, p_sz as u64]);
    libsnd_core::snd_mem_clamp_size(&mut m, p_off, p_sz);
    assert_eq_range(&mut r, &m, p_sz, 4, "SndMem_ClampSize");

    let a1_o = call_r(&mut r, 0x002d_0b98, &[0x44]) as u32;
    let a1_g = libsnd_core::snd_mem_alloc(&mut m, 0x44);
    assert_eq!(a1_o, a1_g);
    let a2_o = call_r(&mut r, 0x002d_0b98, &[0x60]) as u32;
    let a2_g = libsnd_core::snd_mem_alloc(&mut m, 0x60);
    assert_eq!(a2_o, a2_g);
    let a3_o = call_r(&mut r, 0x002d_0b98, &[0x80]) as u32;
    let a3_g = libsnd_core::snd_mem_alloc(&mut m, 0x80);
    assert_eq!(a3_o, a3_g);
    assert_eq_range(&mut r, &m, pool, pool_sz as usize, "SndMem_Alloc 3");

    // Free middle (a2), then alloc small (0x30) that reuses the gap and shifts descriptors!
    call_r(&mut r, 0x002d_0dd0, &[a2_o as u64]);
    libsnd_core::snd_mem_free(&mut m, a2_g);
    assert_eq_range(&mut r, &m, pool, pool_sz as usize, "SndMem_Free mid");

    let a4_o = call_r(&mut r, 0x002d_0b98, &[0x30]) as u32;
    let a4_g = libsnd_core::snd_mem_alloc(&mut m, 0x30);
    assert_eq!(a4_o, a4_g);
    // OOM check
    assert_eq!(call_r(&mut r, 0x002d_0b98, &[0x2000]) as u32, libsnd_core::snd_mem_alloc(&mut m, 0x2000));
    assert_eq!(call_r(&mut r, 0x002d_0b60, &[]), libsnd_core::snd_mem_used_percent(&m));
    assert_eq_range(&mut r, &m, pool, pool_sz as usize, "SndMem_Alloc gap+OOM");

    // 20-23. SND_GetConfig 0x2cfeb0, SND_SetConfig 0x2d0080, SND_Init 0x2d0260, SND_Shutdown 0x2d0430
    let cfg_out = HEAP_BASE + 0x200;
    let mod_prefix = HEAP_BASE + 0x400;
    sync_both(&mut r, &mut m, mod_prefix, b"cdrom0:\\\0");
    w32_both(&mut r, &mut m, G_SND_DEFAULT_MOD_PATH, mod_prefix);
    w32_both(&mut r, &mut m, G_SND_CFG_INITED, 0);
    w32_both(&mut r, &mut m, G_IOP_DRIVER_LOADED, 0);
    w8_both(&mut r, &mut m, G_SND + 0x1d8, 0);
    w16_both(&mut r, &mut m, G_SND + 0x1e0, 0);

    // SND_GetConfig cold + warm
    assert_eq!(call_r(&mut r, 0x002c_feb0, &[cfg_out as u64]), libsnd_core::snd_get_config(&mut m, cfg_out));
    assert_eq_range(&mut r, &m, cfg_out, 0x108, "GetConfig cold");
    assert_eq_range(&mut r, &m, G_SND, 0x1e0, "GetConfig gSnd");

    // SND_SetConfig
    w8_both(&mut r, &mut m, cfg_out + 0x2a, 4);
    w8_both(&mut r, &mut m, cfg_out + 0x2b, 2);
    w8_both(&mut r, &mut m, cfg_out + 0x2c, 6);
    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(call_r(&mut r, 0x002d_0080, &[cfg_out as u64]), libsnd_core::snd_set_config(&mut m, &mut cb, cfg_out));
    assert_eq!(st.borrow().log, cb.st.log, "SetConfig");
    assert_eq_range(&mut r, &m, G_SND, 0x1f0, "SetConfig gSnd");

    // SND_Init full success path (with fresh 0x8000B pool!)
    let snd_pool = HEAP_BASE + 0x10000;
    let snd_pool_sz = 0x8000u32;
    w16_both(&mut r, &mut m, G_SND + 0x1e0, 0); // force Init to call GetConfig+SetConfig
    w32_both(&mut r, &mut m, G_SND_CFG_INITED, 0);
    w32_both(&mut r, &mut m, G_SND + 0x1e8, 0);
    st.borrow_mut().reset();
    cb.st.reset();
    let o_init = call_r(&mut r, 0x002d_0260, &[snd_pool as u64, snd_pool_sz as u64]);
    let g_init = libsnd_core::snd_init(&mut m, &mut cb, snd_pool, snd_pool_sz);
    assert_eq!(o_init, g_init, "SND_Init rc");
    assert_eq!(st.borrow().log, cb.st.log, "SND_Init log");
    assert_eq_range(&mut r, &m, G_SND, 0x2b0, "SND_Init gSnd");
    assert_eq_range(&mut r, &m, G_SEMA_PARAM, 0x10, "SND_Init sema");
    assert_eq_range(&mut r, &m, G_PAN_CURVE_TABLE, 256 * 6, "SND_Init pan tbl");

    // SND_Init already active -> immediate 0
    assert_eq!(
        call_r(&mut r, 0x002d_0260, &[snd_pool as u64, snd_pool_sz as u64]),
        libsnd_core::snd_init(&mut m, &mut cb, snd_pool, snd_pool_sz)
    );

    // SND_Shutdown 0x2d0430 (with subsystem hooks populated + stream tasks advancing tick)
    w32_both(&mut r, &mut m, G_SND + 0x22c, FAKE_SD_CB1);
    w32_both(&mut r, &mut m, G_SND + 0x230, FAKE_SD_CB2);
    w32_both(&mut r, &mut m, G_SND + 0x234, FAKE_SD_CB1);
    w32_both(&mut r, &mut m, G_SND + 0x238, 0);
    w32_both(&mut r, &mut m, G_SND + 0x23c, FAKE_SD_CB1);
    // Avoid running real SND_RunStreamTasks inside StopDriver; stub 0x2dee88 to advance tick
    {
        let s = st.clone();
        r.stub(FN_SND_RUN_STREAM_TASKS, move |c, m| {
            s.borrow_mut().log.push(vec![FN_SND_RUN_STREAM_TASKS]);
            let mut b = [0u8; 4];
            m.read(G_SND + 0x1e4, &mut b).unwrap();
            let t = u32::from_le_bytes(b).wrapping_add(5);
            m.write(G_SND + 0x1e4, &t.to_le_bytes()).unwrap();
            c.set_gpr(2, 0);
        });
    }
    w32_both(&mut r, &mut m, G_SND_IOP + 0xac4, 0);
    st.borrow_mut().reset();
    cb.st.reset();
    let o_sd = call_r(&mut r, 0x002d_0430, &[]);
    let g_sd = libsnd_core::snd_shutdown(&mut m, &mut cb);
    assert_eq!(o_sd, g_sd, "SND_Shutdown pct");
    assert_eq!(st.borrow().log, cb.st.log, "SND_Shutdown log");
    assert_eq_range(&mut r, &m, G_SND + 0x1d8, 0x10, "SND_Shutdown gSnd");

    // 24-27. SndLayer_RunCallbacks 0x2d0e98, SndBank_Check 0x2d13d8, SndBank_GetSoundInfo 0x2d1570, SndBank_FixLayerAddrs 0x2d1680
    // Re-init small SndMem pool for GetSoundInfo frees
    sync_both(&mut r, &mut m, pool, &vec![0u8; pool_sz as usize]);
    call_r(&mut r, 0x002d_0af0, &[pool as u64, pool_sz as u64]);
    libsnd_core::snd_mem_init(&mut m, pool, pool_sz);
    let tmp_a = call_r(&mut r, 0x002d_0b98, &[0x20]) as u32;
    assert_eq!(tmp_a, libsnd_core::snd_mem_alloc(&mut m, 0x20));

    let banks_arr = HEAP_BASE + 0x2000;
    let fake_bank = HEAP_BASE + 0x2400;
    let info_buf = HEAP_BASE + 0x2600;
    let aux_buf = HEAP_BASE + 0x2700;
    w16_both(&mut r, &mut m, G_SND + 0x24, 4);
    w32_both(&mut r, &mut m, G_SND + 0x244, banks_arr);
    // Bank 0 valid & ready, Bank 1 loading (flag +0xc = 1), Bank 2 empty (ptr 0)
    w32_both(&mut r, &mut m, banks_arr, fake_bank);
    w8_both(&mut r, &mut m, banks_arr + 0x0c, 0);
    w32_both(&mut r, &mut m, banks_arr + 0x10, fake_bank);
    w8_both(&mut r, &mut m, banks_arr + 0x1c, 1);
    w32_both(&mut r, &mut m, banks_arr + 0x20, 0);
    // Minimal BNK header: +0x08 u16 count=2, +0x0c offset[0]=0x20, +0x10 offset[1]=0x40
    w16_both(&mut r, &mut m, fake_bank + 8, 2);
    w32_both(&mut r, &mut m, fake_bank + 0x0c, 0x20);
    w32_both(&mut r, &mut m, fake_bank + 0x10, 0x40);

    for bidx in [-1i32, 0, 1, 2, 5] {
        assert_eq!(call_r(&mut r, 0x002d_13d8, &[bidx as u64]), libsnd_core::snd_bank_check(&m, bidx));
    }

    st.borrow_mut().reset();
    st.borrow_mut().parse_header_ptrs = vec![tmp_a, 0];
    cb.st.reset();
    cb.st.parse_header_ptrs = vec![tmp_a, 0];
    assert_eq!(
        call_r(&mut r, 0x002d_1570, &[0, 1, info_buf as u64, aux_buf as u64, 3]),
        libsnd_core::snd_bank_get_sound_info(&mut m, &mut cb, 0, 1, info_buf, aux_buf, 3)
    );
    assert_eq!(st.borrow().log, cb.st.log, "GetSoundInfo");
    assert_eq_range(&mut r, &m, aux_buf, 0x50, "GetSoundInfo aux");
    assert_eq_range(&mut r, &m, pool, pool_sz as usize, "GetSoundInfo pool");

    // SndBank_FixLayerAddrs 0x2d1680 (also exercises SndLayer_RunCallbacks 0x2d0e98)
    let dst0 = HEAP_BASE + 0x2800;
    let dst1 = HEAP_BASE + 0x2804;
    let p_ref = HEAP_BASE + 0x2810;
    w32_both(&mut r, &mut m, p_ref, 0);
    w8_both(&mut r, &mut m, G_SND + 0x1de, 2);
    w32_both(&mut r, &mut m, G_SND + 0x21c, FAKE_CB1);
    w32_both(&mut r, &mut m, G_SND + 0x220, FAKE_CB2);

    let mut l0 = [0u8; 0x90];
    l0[0x17] = 2; // 2 callbacks
    l0[0x18..0x1a].copy_from_slice(&0x0008u16.to_le_bytes());
    l0[0x34..0x38].copy_from_slice(&0xaaaau32.to_le_bytes());
    l0[0x38..0x3c].copy_from_slice(&0xbbbbu32.to_le_bytes());
    l0[0x44..0x48].copy_from_slice(&0x1111u32.to_le_bytes());
    l0[0x48..0x4c].copy_from_slice(&0x2222u32.to_le_bytes());
    l0[0x64..0x68].copy_from_slice(&dst0.to_le_bytes());
    l0[0x68..0x6c].copy_from_slice(&0x4000u32.to_le_bytes());

    let mut l1 = [0u8; 0x90];
    l1[0x17] = 1;
    l1[0x18..0x1a].copy_from_slice(&0x0004u16.to_le_bytes()); // filtered out by mask 0x08
    l1[0x64..0x68].copy_from_slice(&dst1.to_le_bytes());
    l1[0x68..0x6c].copy_from_slice(&0x4500u32.to_le_bytes());

    st.borrow_mut().reset();
    st.borrow_mut().pt_layers = vec![l0, l1];
    cb.st.reset();
    cb.st.pt_layers = vec![l0, l1];
    assert_eq!(
        call_r(&mut r, 0x002d_1680, &[0x08, fake_bank as u64, 0x50000, p_ref as u64]),
        libsnd_core::snd_bank_fix_layer_addrs(&mut m, &mut cb, 0x08, fake_bank, 0x50000, p_ref)
    );
    assert_eq!(st.borrow().log, cb.st.log, "FixLayerAddrs");
    assert_eq_range(&mut r, &m, dst0, 0x18, "FixLayerAddrs dst");
    let _ = FN_FXBUS_APPLY;
}
