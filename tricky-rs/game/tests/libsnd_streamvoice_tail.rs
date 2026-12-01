//! Runner checks for row G10z1: 26 `lib-snd` `SndStreamVoice`, stream-task, math, bank & FX-send functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use tricky_game::libsnd_dsp::{FxCall, SndMem};
use tricky_game::libsnd_softmix::{FN_SND_LOCK, FN_SND_MEM_FREE, FN_SND_UNLOCK};
use tricky_game::libsnd_streamvoice::{
    self, StreamPlayCall, FN_SND_GET_VOICE_RANGE, FN_SND_HANDLE_STOP, FN_SND_STREAM_GET,
    FN_SND_VOICE_ALLOC, FN_SND_VOICE_CALC_PITCH, FN_SND_VOICE_CALC_VOLUME,
    FN_SND_VOICE_NEXT_IN_GROUP, FN_SND_VOICE_RELEASE, FN_SND_VOICE_UPDATE_FX_SEND,
    FN_SND_VOICE_VALIDATE, FN_SOFTVOICE_START_CHANNELS, FN_SV_NO_CREATE_HOOK,
    FN_SV_NO_DESTROY_HOOK, FN_SV_NO_EXTRA_MEM, G_MAX_STREAM_VOICES, G_SND, G_STREAM_VOICES,
};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x2_0000;
const PLAY_SCRATCH: u32 = HEAP_BASE + 0x1e000;
const ITER_SCRATCH: u32 = HEAP_BASE + 0x1e200;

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

const STUB_TASK1: u32 = 0x002f_fa10;
const STUB_TASK2: u32 = 0x002f_fa20;
const STUB_TASK3: u32 = 0x002f_fa30;
const STUB_REL_CB: u32 = 0x002f_fa40;
const STUB_CONSUME_CB: u32 = 0x002f_fa50;

#[derive(Default)]
struct EnvCb {
    log: Vec<(u32, u32, i32, u32, u32)>,
    extra_mem: i32,
    create_ret: i32,
    alloc_rets: VecDeque<(i32, u32)>, // (v_idx, handle)
    start_rets: VecDeque<i32>,
    stream_ptr: u32,
    validate_ret: i32,
    group_voices: VecDeque<i32>,
}

impl FxCall<DualMem> for EnvCb {
    fn call(&mut self, mem: &mut DualMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_SND_LOCK | FN_SND_UNLOCK => {
                self.log.push((target, 0, 0, 0, 0));
                0
            }
            FN_SND_MEM_FREE | FN_SND_HANDLE_STOP | FN_SND_VOICE_RELEASE | FN_SV_NO_DESTROY_HOOK => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            FN_SV_NO_EXTRA_MEM => {
                self.log.push((target, 0, 0, 0, 0));
                self.extra_mem
            }
            FN_SV_NO_CREATE_HOOK => {
                self.log.push((target, a0, a1, 0, 0));
                self.create_ret
            }
            STUB_TASK1 | STUB_TASK2 | STUB_TASK3 => {
                self.log.push((target, 0, 0, 0, 0));
                0
            }
            STUB_REL_CB => {
                self.log.push((target, a0, a1, 0, 0));
                0
            }
            STUB_CONSUME_CB => {
                self.log.push((target, a0, a1, a2, 0));
                0
            }
            FN_SND_GET_VOICE_RANGE => {
                self.log.push((target, a0, 0, 0, 0));
                mem.w32(a1 as u32, 0);
                mem.w32(a2, 8);
                0
            }
            FN_SND_VOICE_CALC_PITCH | FN_SND_VOICE_CALC_VOLUME => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            FN_SND_STREAM_GET => {
                self.log.push((target, a0, 0, 0, 0));
                self.stream_ptr as i32
            }
            FN_SND_VOICE_VALIDATE => {
                self.log.push((target, a0, 0, 0, 0));
                self.validate_ret
            }
            FN_SND_VOICE_NEXT_IN_GROUP => {
                if let Some(v) = self.group_voices.pop_front() {
                    mem.w32(a1 as u32, v as u32);
                    1
                } else {
                    0
                }
            }
            FN_SND_VOICE_UPDATE_FX_SEND => {
                self.log.push((target, a0, a1, 0, 0));
                0
            }
            _ => panic!("unexpected target {target:#x} ({a0:#x},{a1},{a2:#x},{a3:#x})"),
        }
    }
}

impl StreamPlayCall<DualMem> for EnvCb {
    fn voice_alloc(
        &mut self,
        mem: &mut DualMem,
        num_ch: i32,
        prio: i32,
        out_handle: u32,
        lo: u32,
        hi: u32,
    ) -> i32 {
        let (v_idx, handle) = self.alloc_rets.pop_front().unwrap_or((-1, 0));
        self.log.push((FN_SND_VOICE_ALLOC, num_ch as u32, prio, lo, hi));
        if v_idx >= 0 {
            mem.w32(out_handle, handle);
        }
        v_idx
    }
    fn start_channels(
        &mut self,
        _mem: &mut DualMem,
        slot: i32,
        voice_idx: i32,
        p0: u32,
        p1: u32,
        p2: u32,
        p3: u32,
        fmt: u32,
        ch_ptrs: u32,
    ) -> i32 {
        self.log.push((
            FN_SOFTVOICE_START_CHANNELS,
            ((slot as u32) << 16) | (voice_idx as u32 & 0xffff),
            ((p0 << 16) | p1) as i32,
            (p2 << 16) | p3,
            fmt ^ ch_ptrs,
        ));
        self.start_rets.pop_front().unwrap_or(0)
    }
}

#[derive(Default)]
struct RunnerState {
    log: Vec<(u32, u32, i32, u32, u32)>,
    extra_mem: i32,
    create_ret: i32,
    alloc_rets: VecDeque<(i32, u32)>,
    start_rets: VecDeque<i32>,
    stream_ptr: u32,
    validate_ret: i32,
    group_voices: VecDeque<i32>,
}

fn make_runner(st: Rc<RefCell<RunnerState>>) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x2def00, // SndSpeaker_NextMask
        0x2df1d8, // SndVoice_HighestChannel
        0x2df238, // SndStreamVoice_CalcBaseSize
        0x2df8c0, // SndStreamVoice_StopUnsupported
        0x2dfef0, // SndVoice_CalcFxSend
        0x2f5480, // __muldi3
    ] {
        r.allow(a);
    }

    for &f in &[FN_SND_LOCK, FN_SND_UNLOCK, STUB_TASK1, STUB_TASK2, STUB_TASK3] {
        let s = st.clone();
        r.stub(f, move |_, _| {
            s.borrow_mut().log.push((f, 0, 0, 0, 0));
        });
    }
    for &f in &[
        FN_SND_MEM_FREE,
        FN_SND_HANDLE_STOP,
        FN_SND_VOICE_RELEASE,
        FN_SV_NO_DESTROY_HOOK,
        FN_SND_VOICE_CALC_PITCH,
        FN_SND_VOICE_CALC_VOLUME,
    ] {
        let s = st.clone();
        r.stub(f, move |cpu, _| {
            s.borrow_mut().log.push((f, cpu.gpr(4) as u32, 0, 0, 0));
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SV_NO_EXTRA_MEM, move |cpu, _| {
            let v = s.borrow().extra_mem;
            s.borrow_mut().log.push((FN_SV_NO_EXTRA_MEM, 0, 0, 0, 0));
            cpu.set_gpr(2, v as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SV_NO_CREATE_HOOK, move |cpu, _| {
            let v = s.borrow().create_ret;
            s.borrow_mut().log.push((FN_SV_NO_CREATE_HOOK, cpu.gpr(4) as u32, cpu.gpr(5) as i32, 0, 0));
            cpu.set_gpr(2, v as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(STUB_REL_CB, move |cpu, _| {
            s.borrow_mut().log.push((STUB_REL_CB, cpu.gpr(4) as u32, cpu.gpr(5) as i32, 0, 0));
        });
    }
    {
        let s = st.clone();
        r.stub(STUB_CONSUME_CB, move |cpu, _| {
            s.borrow_mut().log.push((STUB_CONSUME_CB, cpu.gpr(4) as u32, cpu.gpr(5) as i32, cpu.gpr(6) as u32, 0));
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_GET_VOICE_RANGE, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as u32;
            let a2 = cpu.gpr(6) as u32;
            s.borrow_mut().log.push((FN_SND_GET_VOICE_RANGE, a0, 0, 0, 0));
            mem.write(a1, &0u32.to_le_bytes()).unwrap();
            mem.write(a2, &8u32.to_le_bytes()).unwrap();
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_VOICE_ALLOC, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            let a3 = cpu.gpr(7) as u32;
            let t0 = cpu.gpr(8) as u32;
            let mut b = s.borrow_mut();
            let (v_idx, handle) = b.alloc_rets.pop_front().unwrap_or((-1, 0));
            b.log.push((FN_SND_VOICE_ALLOC, a0, a1, a3, t0));
            if v_idx >= 0 {
                mem.write(a2, &handle.to_le_bytes()).unwrap();
            }
            cpu.set_gpr(2, v_idx as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_START_CHANNELS, move |cpu, _| {
            let slot = cpu.gpr(4) as u32;
            let v_idx = cpu.gpr(5) as u32;
            let p0 = cpu.gpr(6) as u32;
            let p1 = cpu.gpr(7) as u32;
            let p2 = cpu.gpr(8) as u32;
            let p3 = cpu.gpr(9) as u32;
            let fmt = cpu.gpr(10) as u32;
            let ch_ptrs = cpu.gpr(11) as u32;
            let mut b = s.borrow_mut();
            b.log.push((
                FN_SOFTVOICE_START_CHANNELS,
                (slot << 16) | (v_idx & 0xffff),
                ((p0 << 16) | p1) as i32,
                (p2 << 16) | p3,
                fmt ^ ch_ptrs,
            ));
            let rv = b.start_rets.pop_front().unwrap_or(0);
            cpu.set_gpr(2, rv as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_STREAM_GET, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            let mut b = s.borrow_mut();
            b.log.push((FN_SND_STREAM_GET, a0, 0, 0, 0));
            let rv = b.stream_ptr;
            cpu.set_gpr(2, rv as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_VOICE_VALIDATE, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            let mut b = s.borrow_mut();
            b.log.push((FN_SND_VOICE_VALIDATE, a0, 0, 0, 0));
            let rv = b.validate_ret;
            cpu.set_gpr(2, rv as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_VOICE_NEXT_IN_GROUP, move |cpu, mem| {
            let slot = cpu.gpr(5) as u32;
            let mut b = s.borrow_mut();
            if let Some(v) = b.group_voices.pop_front() {
                mem.write(slot, &(v as u32).to_le_bytes()).unwrap();
                cpu.set_gpr(2, 1);
            } else {
                cpu.set_gpr(2, 0);
            }
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_VOICE_UPDATE_FX_SEND, move |cpu, _| {
            s.borrow_mut().log.push((FN_SND_VOICE_UPDATE_FX_SEND, cpu.gpr(4) as u32, cpu.gpr(5) as i32, 0, 0));
        });
    }
    Some(r)
}

#[test]
fn snd_memcopy_tasks_math_speaker_bank_and_fxsend() {
    let st = Rc::new(RefCell::new(RunnerState::default()));
    let Some(mut r) = make_runner(st.clone()) else { return };

    // 1. Snd_MemCopy 0x2decac across aligned, unaligned, small, medium, and >128B lengths
    for &(src_off, dst_off, len) in &[
        (0u32, 0u32, 0i32),
        (0, 0, -5),
        (0, 0, 17),
        (0, 0, 18),
        (3, 5, 33),
        (0, 0, 128),
        (0, 0, 267),
        (1, 0, 145),
        (0, 7, 150),
        (11, 13, 200),
    ] {
        let mut m = DualMem::new(&mut r);
        let src = HEAP_BASE + 0x1000 + src_off;
        let dst = HEAP_BASE + 0x2000 + dst_off;
        let pat: Vec<u8> = (0..300u32).map(|i| ((i * 37 + 11) & 0xff) as u8).collect();
        sync_both(&mut r, &mut m, src, &pat);
        sync_both(&mut r, &mut m, HEAP_BASE + 0x2000, &vec![0xaa; 320]);
        call_r(&mut r, 0x2decac, &[dst as u64, src as u64, len as i64 as u64]);
        libsnd_streamvoice::snd_mem_copy(&mut m, dst, src, len);
        assert_eq_range(&mut r, &m, HEAP_BASE + 0x2000, 320, &format!("Snd_MemCopy({src_off},{dst_off},{len})"));
    }

    // 2. SND_AddStreamTask / RemoveStreamTask / RunStreamTasks
    {
        let mut m = DualMem::new(&mut r);
        let mut cb = EnvCb::default();
        sync_both(&mut r, &mut m, G_SND + 0x1d8, &[0]);
        sync_both(&mut r, &mut m, G_SND + 0x1dd, &[0]);
        for t in [STUB_TASK1, STUB_TASK2, STUB_TASK3] {
            call_r(&mut r, 0x2dedc0, &[t as u64]);
            libsnd_streamvoice::snd_add_stream_task(&mut m, t);
        }
        assert_eq_range(&mut r, &m, G_SND + 0x1d0, 0x50, "SND_AddStreamTask");

        // Disabled -> runs nothing
        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x2dee88, &[]);
        libsnd_streamvoice::snd_run_stream_tasks(&mut m, &mut cb);
        assert_eq!(cb.log, st.borrow().log);

        // Enabled -> runs all 3
        sync_both(&mut r, &mut m, G_SND + 0x1d8, &[1]);
        call_r(&mut r, 0x2dee88, &[]);
        libsnd_streamvoice::snd_run_stream_tasks(&mut m, &mut cb);
        assert_eq!(cb.log, st.borrow().log, "SND_RunStreamTasks calls");

        // Remove middle, missing, last, first
        for rem in [STUB_TASK2, 0x1234, STUB_TASK3, STUB_TASK1] {
            call_r(&mut r, 0x2dede8, &[rem as u64]);
            libsnd_streamvoice::snd_remove_stream_task(&mut m, rem);
            assert_eq_range(&mut r, &m, G_SND + 0x1d0, 0x50, "SND_RemoveStreamTask");
        }
    }

    // 3. Math_UMul64 0x2defe8 & Math_UDiv64by32 0x2df100
    for &(a, b) in &[
        (0u32, 0u32),
        (1, 0xffff_ffff),
        (0x1234_5678, 0x9abc_def0),
        (0xffff_ffff, 0xffff_ffff),
        (0x0001_0000, 0x0001_0000),
    ] {
        r.cpu.set_gpr(4, a as u64);
        r.cpu.set_gpr(5, b as u64);
        r.call(0x2defe8).unwrap();
        let orig = r.cpu.gpr(2);
        assert_eq!(libsnd_streamvoice::math_umul64(a, b), orig, "Math_UMul64({a:#x},{b:#x})");
    }
    for &(num, den) in &[
        (0u64, 1u32),
        (100, 7),
        (0x0000_0005_1234_5678, 10),
        (0x0000_00ff_ffff_ffff, 0x100),
        (0xffff_ffff_ffff_ffff, 0xffff_ffff), // overflow edge case!
    ] {
        r.cpu.set_gpr(4, num);
        r.cpu.set_gpr(5, den as u64);
        r.call(0x2df100).unwrap();
        let orig = r.cpu.gpr(2) as u32;
        assert_eq!(libsnd_streamvoice::math_udiv64by32(num, den), orig, "Math_UDiv64by32({num:#x},{den:#x})");
    }

    // 4. SndSpeaker_NextMask 0x2def00
    {
        let mut m = DualMem::new(&mut r);
        sync_both(&mut r, &mut m, G_SND + 0x3f, &[4]);
        let spks: [u16; 4] = [0x0084, 0x0028, 0x0140, 0x001c];
        for (i, &s) in spks.iter().enumerate() {
            sync_both(&mut r, &mut m, G_SND + 0x40 + (i as u32) * 2, &s.to_le_bytes());
        }
        let idx_ptr = HEAP_BASE + 0x100;
        let req = HEAP_BASE + 0x120;
        for &(req_mask, req_ch) in &[(0u16, 1u8), (0, 2), (0x000c, 1), (0x0028, 2), (0x0080, 1), (0x0080, 2)] {
            sync_both(&mut r, &mut m, idx_ptr, &0u32.to_le_bytes());
            sync_both(&mut r, &mut m, req + 3, &[req_ch]);
            sync_both(&mut r, &mut m, req + 0x18, &req_mask.to_le_bytes());
            for _ in 0..5 {
                let orig = call_r(&mut r, 0x2def00, &[idx_ptr as u64, req as u64]) as u32;
                let port = libsnd_streamvoice::snd_speaker_next_mask(&mut m, idx_ptr, req);
                assert_eq!(port, orig, "SndSpeaker_NextMask({req_mask:#x},{req_ch})");
                assert_eq_range(&mut r, &m, idx_ptr, 4, "SndSpeaker_NextMask idx");
            }
        }
    }

    // 5. SndBank_FindFreeSlot 0x2df158 & SndBank_GetSound 0x2df198 & SndVoice_HighestChannel 0x2df1d8
    {
        let mut m = DualMem::new(&mut r);
        let banks = HEAP_BASE + 0x200;
        sync_both(&mut r, &mut m, G_SND + 0x24, &3u16.to_le_bytes());
        sync_both(&mut r, &mut m, G_SND + 0x244, &banks.to_le_bytes());
        sync_both(&mut r, &mut m, banks, &1u32.to_le_bytes());
        sync_both(&mut r, &mut m, banks + 0x10, &0u32.to_le_bytes());
        assert_eq!(libsnd_streamvoice::snd_bank_find_free_slot(&m), call_r(&mut r, 0x2df158, &[]));
        sync_both(&mut r, &mut m, banks + 0x10, &2u32.to_le_bytes());
        sync_both(&mut r, &mut m, banks + 0x20, &3u32.to_le_bytes());
        assert_eq!(libsnd_streamvoice::snd_bank_find_free_slot(&m), call_r(&mut r, 0x2df158, &[]));

        let bank = HEAP_BASE + 0x300;
        sync_both(&mut r, &mut m, bank + 6, &3u16.to_le_bytes());
        sync_both(&mut r, &mut m, bank + 0x14, &0x100u32.to_le_bytes());
        sync_both(&mut r, &mut m, bank + 0x18, &0u32.to_le_bytes());
        sync_both(&mut r, &mut m, bank + 0x1c, &0x240u32.to_le_bytes());
        for idx in [0i32, 1, 2, 3] {
            assert_eq!(
                libsnd_streamvoice::snd_bank_get_sound(&m, bank, idx),
                call_r(&mut r, 0x2df198, &[bank as u64, idx as u64]) as u32
            );
        }

        let voices = HEAP_BASE + 0x400;
        sync_both(&mut r, &mut m, G_SND + 0x240, &voices.to_le_bytes());
        let v1 = voices + 0x88;
        for (ch, &val) in [5i16, 12, 9, 12].iter().enumerate() {
            sync_both(&mut r, &mut m, v1 + 4 + (ch as u32) * 2, &val.to_le_bytes());
        }
        for nch in [0i32, 1, 2, 4] {
            assert_eq!(
                libsnd_streamvoice::snd_voice_highest_channel(&m, 1, nch),
                call_r(&mut r, 0x2df1d8, &[1, nch as u64])
            );
        }
    }

    // 6. SndPlayParams_SetDefaults, SndVoice_CalcFxSend, SndHandle_SetFxSend, SndStream_FindRequest
    {
        let mut m = DualMem::new(&mut r);
        let mut cb = EnvCb::default();
        let pp = HEAP_BASE + 0x500;
        sync_both(&mut r, &mut m, pp, &vec![0xcc; 0x70]);
        assert_eq!(libsnd_streamvoice::snd_play_params_set_defaults(&mut m, pp), call_r(&mut r, 0x2dfe78, &[pp as u64]));
        assert_eq_range(&mut r, &m, pp, 0x70, "SndPlayParams_SetDefaults");

        let voices = HEAP_BASE + 0x600;
        sync_both(&mut r, &mut m, G_SND + 0x240, &voices.to_le_bytes());
        for &flag37 in &[0u8, 1u8] {
            sync_both(&mut r, &mut m, G_SND + 0x37, &[flag37]);
            sync_both(&mut r, &mut m, G_SND + 0x24c, &[0x60, 0x40, 0x20]);
            sync_both(&mut r, &mut m, G_SND + 0x25c, &[0x7f, 0x30, 0x10]);
            sync_both(&mut r, &mut m, voices + 0x5c, &[0x70, 0x50]);
            sync_both(&mut r, &mut m, voices + 0x88 + 0x5c, &[0x40, 0x60]);
            call_r(&mut r, 0x2dfef0, &[0, 0]);
            libsnd_streamvoice::snd_voice_calc_fx_send(&mut m, 0, 0);
            assert_eq_range(&mut r, &m, voices, 0x88, "SndVoice_CalcFxSend");

            // SndHandle_SetFxSend (valid group with 2 voices, and invalid group < 0)
            st.borrow_mut().validate_ret = 4;
            st.borrow_mut().group_voices = vec![0, 1].into();
            cb.validate_ret = 4;
            cb.group_voices = vec![0, 1].into();
            st.borrow_mut().log.clear();
            cb.log.clear();
            let orig = call_r(&mut r, 0x2dfcf0, &[0x1234, 0, 0x55]);
            let port = libsnd_streamvoice::snd_handle_set_fx_send(&mut m, &mut cb, 0x1234, 0, 0x55, ITER_SCRATCH);
            assert_eq!(port, orig);
            assert_eq!(cb.log, st.borrow().log);
            assert_eq_range(&mut r, &m, voices, 2 * 0x88, "SndHandle_SetFxSend voices");
        }

        // SndStream_FindRequest
        let stream = HEAP_BASE + 0x900;
        let entries = HEAP_BASE + 0x940;
        sync_both(&mut r, &mut m, stream, &entries.to_le_bytes());
        sync_both(&mut r, &mut m, stream + 0x16, &[3]);
        sync_both(&mut r, &mut m, entries + 4, &0x0101u32.to_le_bytes());
        sync_both(&mut r, &mut m, entries + 0x2c + 4, &0x0201u32.to_le_bytes());
        sync_both(&mut r, &mut m, entries + 0x58 + 4, &0x0301u32.to_le_bytes());
        for &(req_h, s_ptr) in &[(-1i32, stream), (0x0201, 0u32), (0x0201, stream), (0x0901, stream)] {
            st.borrow_mut().stream_ptr = s_ptr;
            cb.stream_ptr = s_ptr;
            let orig = call_r(&mut r, 0x2dfc70, &[req_h as i64 as u64]) as u32;
            let port = libsnd_streamvoice::snd_stream_find_request(&mut m, &mut cb, req_h);
            assert_eq!(port, orig, "SndStream_FindRequest({req_h:#x},{s_ptr:#x})");
        }
    }
}

#[test]
fn snd_stream_voice_full_lifecycle() {
    let st = Rc::new(RefCell::new(RunnerState::default()));
    let Some(mut r) = make_runner(st.clone()) else { return };
    let mut m = DualMem::new(&mut r);
    let mut cb = EnvCb::default();

    // CalcBaseSize, CalcMemSize, StopUnsupported
    assert_eq!(libsnd_streamvoice::stream_voice_calc_base_size(4), call_r(&mut r, 0x2df238, &[4]));
    st.borrow_mut().extra_mem = 0x20;
    cb.extra_mem = 0x20;
    assert_eq!(
        libsnd_streamvoice::stream_voice_calc_mem_size(&mut m, &mut cb, 4),
        call_r(&mut r, 0x2df248, &[4])
    );
    assert_eq!(libsnd_streamvoice::stream_voice_stop_unsupported(), call_r(&mut r, 0x2df8c0, &[]));

    // Create: full table (-9), hook fail (-6), success (slot 0)
    sync_both(&mut r, &mut m, G_MAX_STREAM_VOICES, &[2]);
    sync_both(&mut r, &mut m, G_STREAM_VOICES, &0u32.to_le_bytes());
    sync_both(&mut r, &mut m, G_STREAM_VOICES + 4, &0u32.to_le_bytes());

    let sv_mem = HEAP_BASE + 0x1000;
    let sv_size = 0x20 + 0x7c + 4 * 0x20; // 4 blocks!
    st.borrow_mut().create_ret = -1;
    cb.create_ret = -1;
    assert_eq!(
        libsnd_streamvoice::stream_voice_create(&mut m, &mut cb, STUB_REL_CB, STUB_CONSUME_CB, 0x777, sv_mem, sv_size),
        call_r(&mut r, 0x2df278, &[STUB_REL_CB as u64, STUB_CONSUME_CB as u64, 0x777, sv_mem as u64, sv_size as u64])
    );

    st.borrow_mut().create_ret = 0;
    cb.create_ret = 0;
    st.borrow_mut().log.clear();
    cb.log.clear();
    let slot = libsnd_streamvoice::stream_voice_create(
        &mut m, &mut cb, STUB_REL_CB, STUB_CONSUME_CB, 0x777, sv_mem, sv_size,
    );
    let orig_slot = call_r(
        &mut r, 0x2df278,
        &[STUB_REL_CB as u64, STUB_CONSUME_CB as u64, 0x777, sv_mem as u64, sv_size as u64],
    );
    assert_eq!(slot, orig_slot);
    assert_eq!(cb.log, st.borrow().log, "SndStreamVoice_Create calls");
    assert_eq_range(&mut r, &m, G_STREAM_VOICES, 8, "G_STREAM_VOICES");
    assert_eq_range(&mut r, &m, sv_mem, sv_size as usize, "SndStreamVoice_Create mem");

    // Play (2 channels, 2 speakers: first start_channels fails -> releases voices -> second succeeds!)
    let voices = HEAP_BASE + 0x3000;
    sync_both(&mut r, &mut m, G_SND + 0x240, &voices.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND + 0x3f, &[2]);
    sync_both(&mut r, &mut m, G_SND + 0x40, &[0x04, 0x00, 0x08, 0x00]); // 2 speakers
    sync_both(&mut r, &mut m, G_SND + 0x24c, &[0x40, 0x40, 0x40]);
    // Voice 0 channels [2, 5] -> highest channel = 1
    sync_both(&mut r, &mut m, voices + 4, &[2, 0, 5, 0]);
    sync_both(&mut r, &mut m, voices + 0x88 + 4, &[7, 0, 3, 0]); // Voice 1 -> highest = 0

    let fmt = HEAP_BASE + 0x2000;
    sync_both(&mut r, &mut m, fmt, &[0x44, 0xac, 2, 10]); // rate, ch=2, codec=10
    let params = HEAP_BASE + 0x2020;
    sync_both(&mut r, &mut m, params, &0x0000u16.to_le_bytes());
    sync_both(&mut r, &mut m, params + 3, &[0x7f, 0x40, 0x50, 2]);
    sync_both(&mut r, &mut m, params + 8, &0x000cu16.to_le_bytes());
    sync_both(&mut r, &mut m, params + 0x0c, &[0x01, 0x02, 0x03, 0x04]);
    let ch_buf0 = HEAP_BASE + 0x5000;
    let ch_buf1 = HEAP_BASE + 0x5100;
    sync_both(&mut r, &mut m, params + 0x18, &ch_buf0.to_le_bytes());
    sync_both(&mut r, &mut m, params + 0x1c, &ch_buf1.to_le_bytes());
    let opts = HEAP_BASE + 0x2060;
    sync_both(&mut r, &mut m, opts, &[0x60, 0x40, 0x30, 0]);
    sync_both(&mut r, &mut m, opts + 8, &0x100u16.to_le_bytes());
    sync_both(&mut r, &mut m, opts + 0x0c, &0x1000u16.to_le_bytes());
    sync_both(&mut r, &mut m, opts + 0x0e, &0x0011u16.to_le_bytes());
    sync_both(&mut r, &mut m, opts + 0x12, &0x0022u16.to_le_bytes());
    sync_both(&mut r, &mut m, opts + 0x14, &0x0033u16.to_le_bytes());
    sync_both(&mut r, &mut m, opts + 0x16, &0x0044u16.to_le_bytes());

    let allocs = vec![(0, 0x1001), (1, 0x1002)];
    let starts = vec![-2, 0];
    st.borrow_mut().alloc_rets = allocs.clone().into();
    st.borrow_mut().start_rets = starts.clone().into();
    cb.alloc_rets = allocs.into();
    cb.start_rets = starts.into();
    st.borrow_mut().log.clear();
    cb.log.clear();

    let orig_play = call_r(&mut r, 0x2df3b0, &[slot as u64, fmt as u64, params as u64, opts as u64]);
    let port_play = libsnd_streamvoice::stream_voice_play(&mut m, &mut cb, slot, fmt, params, opts, PLAY_SCRATCH);
    assert_eq!(port_play, orig_play, "SndStreamVoice_Play ret");
    assert_eq!(cb.log, st.borrow().log, "SndStreamVoice_Play calls");
    assert_eq_range(&mut r, &m, sv_mem, sv_size as usize, "SndStreamVoice_Play sv");
    assert_eq_range(&mut r, &m, voices, 2 * 0x88, "SndStreamVoice_Play voices");

    // AddBlock (fill all 3 usable slots + 4th returns -13) + GetFreeBlocks + GetQueuedBytes
    let req = HEAP_BASE + 0x2100;
    for blk_i in 0u32..4 {
        let len_flags = (0x200 + blk_i * 0x40) | if blk_i == 2 { 0x8000_0000 } else { 0 };
        let p0 = if blk_i == 1 { 0 } else { HEAP_BASE + 0x6000 + blk_i * 0x100 };
        let p1 = HEAP_BASE + 0x7000 + blk_i * 0x100;
        sync_both(&mut r, &mut m, req + 4, &len_flags.to_le_bytes());
        sync_both(&mut r, &mut m, req + 0x0c, &p0.to_le_bytes());
        sync_both(&mut r, &mut m, req + 0x10, &p1.to_le_bytes());

        let orig = call_r(&mut r, 0x2df6f8, &[slot as u64, req as u64]);
        let port = libsnd_streamvoice::stream_voice_add_block(&mut m, slot, req);
        assert_eq!(port, orig, "AddBlock #{blk_i}");
        assert_eq!(libsnd_streamvoice::stream_voice_get_free_blocks(&m, slot), call_r(&mut r, 0x2df840, &[slot as u64]));
        assert_eq!(libsnd_streamvoice::stream_voice_get_queued_bytes(&m, slot), call_r(&mut r, 0x2df878, &[slot as u64]) as u32);
    }

    // GetBuffer & Consume across both channels, including null ptr -> u32::MAX, release_cb, wrap-around, and underrun release!
    let out_len = HEAP_BASE + 0x2200;
    let out_flags = HEAP_BASE + 0x2204;
    for &(ch, do_consume) in &[(0i32, 0x100u32), (1, 0x50), (0, 0x200), (1, 0), (0, 0x100), (0, 0), (0, 0)] {
        st.borrow_mut().log.clear();
        cb.log.clear();
        let orig = call_r(&mut r, 0x2df9b8, &[slot as u64, ch as u64, out_len as u64, out_flags as u64]) as u32;
        let port = libsnd_streamvoice::stream_voice_get_buffer(&mut m, &mut cb, slot, ch, out_len, out_flags);
        assert_eq!(port, orig, "GetBuffer(ch={ch})");
        assert_eq!(cb.log, st.borrow().log, "GetBuffer(ch={ch}) calls");
        assert_eq_range(&mut r, &m, out_len, 8, "GetBuffer outs");
        assert_eq_range(&mut r, &m, sv_mem, sv_size as usize, "GetBuffer sv");

        if do_consume > 0 {
            st.borrow_mut().log.clear();
            cb.log.clear();
            call_r(&mut r, 0x2dfc08, &[slot as u64, ch as u64, do_consume as u64]);
            libsnd_streamvoice::stream_voice_consume(&mut m, &mut cb, slot, ch, do_consume);
            assert_eq!(cb.log, st.borrow().log, "Consume(ch={ch}) calls");
            assert_eq_range(&mut r, &m, sv_mem, sv_size as usize, "Consume sv");
        }
    }

    // Stop & Destroy
    st.borrow_mut().log.clear();
    cb.log.clear();
    assert_eq!(libsnd_streamvoice::stream_voice_stop(&mut m, &mut cb, slot), call_r(&mut r, 0x2df8c8, &[slot as u64]));
    assert_eq!(cb.log, st.borrow().log, "SndStreamVoice_Stop calls");
    assert_eq_range(&mut r, &m, sv_mem, sv_size as usize, "SndStreamVoice_Stop sv");

    st.borrow_mut().log.clear();
    cb.log.clear();
    assert_eq!(libsnd_streamvoice::stream_voice_destroy(&mut m, &mut cb, slot), call_r(&mut r, 0x2df978, &[slot as u64]));
    assert_eq!(cb.log, st.borrow().log, "SndStreamVoice_Destroy calls");
    assert_eq_range(&mut r, &m, G_STREAM_VOICES, 8, "SndStreamVoice_Destroy table");
}
