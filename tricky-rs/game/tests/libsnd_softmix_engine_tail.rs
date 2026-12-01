//! Runner checks for row G10z: 10 remaining `lib-snd` `SoftMix`/`SoftVoice`/`SoftReverb` engine functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use tricky_game::libsnd_codecs::FN_MEMSET;
use tricky_game::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use tricky_game::libsnd_softmix::{
    self, FN_SNDMIX_ADD_SAT32, FN_SND_LOCK, FN_SND_MEM_ALLOC, FN_SND_MEM_FREE, FN_SND_UNLOCK,
    FN_SOFTREVERB_RUN_DELAY, G_SND_RESAMPLE_ARG, G_SOFTMIX, G_SOFTMIX_MIX_FN, G_SOFTMIX_VOICES,
    G_SOFTREVERB, G_SOFTREVERB_DELAYS, G_SOFTREVERB_STAGE_COUNTS,
};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x4_0000;
const INFO_SCRATCH: u32 = HEAP_BASE + 0x3e000;
const ZERO_SCRATCH: u32 = HEAP_BASE + 0x3e100;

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

const STUB_PULL: u32 = 0x002f_fa10;
const STUB_MIX: u32 = 0x002f_fa20;
const STUB_REV_ADD: u32 = 0x002f_fa30;
const STUB_REV_PROC: u32 = 0x002f_fa40;
const STUB_NOTIFY: u32 = 0x002f_fa50;
const STUB_DTOR: u32 = 0x002f_fa60;
const STUB_CODEC_INIT: u32 = 0x002f_fa70;

struct EnvCb {
    log: Vec<(u32, u32, i32, u32, u32)>,
    alloc_ptr: u32,
    pull_rets: VecDeque<i32>,
}

impl EnvCb {
    fn new() -> Self {
        Self { log: Vec::new(), alloc_ptr: HEAP_BASE + 0x4004, pull_rets: VecDeque::new() }
    }
}

impl FxCall<DualMem> for EnvCb {
    fn call(&mut self, mem: &mut DualMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_MEMSET => {
                for i in 0..a2 {
                    mem.w8(a0.wrapping_add(i), a1 as u8);
                }
                a0 as i32
            }
            FN_SND_MEM_COPY => {
                self.log.push((target, a0, a1, a2, 0));
                let src = a1 as u32;
                for i in 0..a2 {
                    let b = mem.r8(src.wrapping_add(i));
                    mem.w8(a0.wrapping_add(i), b);
                }
                0
            }
            FN_SND_LOCK | FN_SND_UNLOCK => {
                self.log.push((target, 0, 0, 0, 0));
                0
            }
            FN_SND_MEM_ALLOC => {
                // Intentionally return non-64B aligned addresses to exercise alignment loops!
                let p = self.alloc_ptr;
                self.alloc_ptr = (self.alloc_ptr + a0 + 0x17) & !0x3;
                self.log.push((target, a0, p as i32, 0, 0));
                p as i32
            }
            FN_SND_MEM_FREE => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            STUB_PULL => {
                let rv = self.pull_rets.pop_front().unwrap_or(a1);
                self.log.push((target, a0, a1, a2, a3));
                if rv > 0 {
                    for i in 0..a1.max(0) as u32 {
                        let s = (0x0800u16).wrapping_add((i as u16).wrapping_mul(37));
                        mem.w16(a3.wrapping_add(i * 2), s);
                    }
                }
                rv
            }
            STUB_MIX => {
                self.log.push((target, a0, a1, a2, a3));
                // Accumulate sample * gain into 32-bit mix bus so ClampToPcm16 sees real data
                for i in 0..a0 {
                    let s = mem.r16(a2.wrapping_add(i * 2)) as i16 as i32;
                    let cur = mem.r32(a3.wrapping_add(i * 4)) as i32;
                    mem.w32(a3.wrapping_add(i * 4), cur.wrapping_add(s.wrapping_mul(a1) >> 8) as u32);
                }
                0
            }
            STUB_REV_ADD | STUB_REV_PROC | STUB_NOTIFY | STUB_DTOR => {
                self.log.push((target, a0, a1, a2, a3));
                0
            }
            STUB_CODEC_INIT => {
                // Copy the 32-byte info fields into log (skipping stack pointer address itself!)
                let info = a1 as u32;
                let w0 = mem.r32(info);
                let w8 = mem.r32(info + 8);
                let w10 = mem.r32(info + 0x10);
                let w14 = mem.r32(info + 0x14);
                let w18 = mem.r32(info + 0x18);
                let w1c = mem.r32(info + 0x1c);
                self.log.push((target, a0, w0 as i32, w8 ^ w10, (w14 << 16) ^ (w18 << 8) ^ w1c));
                mem.w32(info.wrapping_add(0x20), 0x002e_19e0);
                0
            }
            FN_SOFTREVERB_RUN_DELAY => {
                self.log.push((target, a0, a1, a2, a3));
                0
            }
            FN_SNDMIX_ADD_SAT32 => {
                self.log.push((target, a0, a1, a2, 0));
                0
            }
            _ => panic!("unexpected target {target:#x}"),
        }
    }
}

fn make_runner(
    r_log: Rc<RefCell<Vec<(u32, u32, i32, u32, u32)>>>,
    r_alloc: Rc<RefCell<u32>>,
    r_pulls: Rc<RefCell<VecDeque<i32>>>,
) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x2e00d8, // SoftMix_ShutdownStub
        0x2e00e0, // SoftVoice_CalcGain
        0x2e0100, // SoftVoice_Mix
        0x2e0610, // SoftMix_SetDefaultMixer
        0x2e08a8, // SoftVoice_StopAndNotify
        0x2e08e0, // SoftVoice_Stop
        0x2e0980, // SoftVoice_SetVolume
        0x2e1480, // SndFxChain_Insert
        0x2e1530, // SoftMix_RegisterPcm16
        0x2e1578, // SoftMix_RegisterXa
        0x2e15c0, // SoftMix_RegisterMicroTalk
        0x2e3b2c, // SndMix_ClampToPcm16
    ] {
        r.allow(a);
    }

    r.stub(FN_MEMSET, |cpu, mem| {
        let dst = cpu.gpr(4) as u32;
        let val = cpu.gpr(5) as u8;
        let n = cpu.gpr(6) as u32;
        mem.write(dst, &vec![val; n as usize]).unwrap();
        cpu.set_gpr(2, dst as u64);
    });
    {
        let log = r_log.clone();
        r.stub(FN_SND_MEM_COPY, move |cpu, mem| {
            let dst = cpu.gpr(4) as u32;
            let src = cpu.gpr(5) as u32;
            let n = cpu.gpr(6) as u32;
            log.borrow_mut().push((FN_SND_MEM_COPY, dst, src as i32, n, 0));
            let mut tmp = vec![0u8; n as usize];
            mem.read(src, &mut tmp).unwrap();
            mem.write(dst, &tmp).unwrap();
        });
    }
    for &fn_addr in &[FN_SND_LOCK, FN_SND_UNLOCK] {
        let log = r_log.clone();
        r.stub(fn_addr, move |_, _| {
            log.borrow_mut().push((fn_addr, 0, 0, 0, 0));
        });
    }
    {
        let log = r_log.clone();
        let alloc = r_alloc.clone();
        r.stub(FN_SND_MEM_ALLOC, move |cpu, _| {
            let sz = cpu.gpr(4) as u32;
            let p = *alloc.borrow();
            *alloc.borrow_mut() = (p + sz + 0x17) & !0x3;
            log.borrow_mut().push((FN_SND_MEM_ALLOC, sz, p as i32, 0, 0));
            cpu.set_gpr(2, p as u64);
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_SND_MEM_FREE, move |cpu, _| {
            log.borrow_mut().push((FN_SND_MEM_FREE, cpu.gpr(4) as u32, 0, 0, 0));
        });
    }
    {
        let log = r_log.clone();
        let pulls = r_pulls.clone();
        r.stub(STUB_PULL, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            let a3 = cpu.gpr(7) as u32;
            let rv = pulls.borrow_mut().pop_front().unwrap_or(a1);
            log.borrow_mut().push((STUB_PULL, a0, a1, a2, a3));
            if rv > 0 {
                for i in 0..a1.max(0) as u32 {
                    let s = (0x0800u16).wrapping_add((i as u16).wrapping_mul(37));
                    mem.write(a3.wrapping_add(i * 2), &s.to_le_bytes()).unwrap();
                }
            }
            cpu.set_gpr(2, rv as i64 as u64);
        });
    }
    {
        let log = r_log.clone();
        r.stub(STUB_MIX, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            let a3 = cpu.gpr(7) as u32;
            log.borrow_mut().push((STUB_MIX, a0, a1, a2, a3));
            for i in 0..a0 {
                let mut sb = [0u8; 2];
                mem.read(a2.wrapping_add(i * 2), &mut sb).unwrap();
                let s = i16::from_le_bytes(sb) as i32;
                let mut cb = [0u8; 4];
                mem.read(a3.wrapping_add(i * 4), &mut cb).unwrap();
                let cur = i32::from_le_bytes(cb);
                let nxt = cur.wrapping_add(s.wrapping_mul(a1) >> 8);
                mem.write(a3.wrapping_add(i * 4), &nxt.to_le_bytes()).unwrap();
            }
        });
    }
    for &fn_addr in &[STUB_REV_ADD, STUB_REV_PROC, STUB_NOTIFY, STUB_DTOR] {
        let log = r_log.clone();
        r.stub(fn_addr, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = if fn_addr == STUB_REV_ADD { cpu.gpr(5) as i32 } else { 0 };
            let a2 = if fn_addr == STUB_REV_ADD { cpu.gpr(6) as u32 } else { 0 };
            let a3 = if fn_addr == STUB_REV_ADD { cpu.gpr(7) as u32 } else { 0 };
            log.borrow_mut().push((fn_addr, a0, a1, a2, a3));
        });
    }
    {
        let log = r_log.clone();
        r.stub(STUB_CODEC_INIT, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let info = cpu.gpr(5) as u32;
            let rd = |mem: &mut r5900::Mem, off: u32| -> u32 {
                let mut b = [0u8; 4];
                mem.read(info + off, &mut b).unwrap();
                u32::from_le_bytes(b)
            };
            let w0 = rd(mem, 0);
            let w8 = rd(mem, 8);
            let w10 = rd(mem, 0x10);
            let w14 = rd(mem, 0x14);
            let w18 = rd(mem, 0x18);
            let w1c = rd(mem, 0x1c);
            log.borrow_mut().push((STUB_CODEC_INIT, a0, w0 as i32, w8 ^ w10, (w14 << 16) ^ (w18 << 8) ^ w1c));
            mem.write(info + 0x20, &0x002e_19e0u32.to_le_bytes()).unwrap();
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_SOFTREVERB_RUN_DELAY, move |cpu, _| {
            log.borrow_mut().push((
                FN_SOFTREVERB_RUN_DELAY,
                cpu.gpr(4) as u32,
                cpu.gpr(5) as i32,
                cpu.gpr(6) as u32,
                cpu.gpr(7) as u32,
            ));
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_SNDMIX_ADD_SAT32, move |cpu, _| {
            log.borrow_mut().push((
                FN_SNDMIX_ADD_SAT32,
                cpu.gpr(4) as u32,
                cpu.gpr(5) as i32,
                cpu.gpr(6) as u32,
                0,
            ));
        });
    }
    Some(r)
}

#[test]
fn softmix_init_shutdown_and_voice_start() {
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_alloc = Rc::new(RefCell::new(HEAP_BASE + 0x4004));
    let r_pulls = Rc::new(RefCell::new(VecDeque::new()));
    let Some(mut r) = make_runner(r_log.clone(), r_alloc.clone(), r_pulls.clone()) else { return };

    for &(n_voices, n_ch) in &[(4u8, 2u8), (0u8, 6u8)] {
        let mut m = DualMem::new(&mut r);
        let mut cb = EnvCb::new();
        *r_alloc.borrow_mut() = HEAP_BASE + 0x4004;
        let cfg = HEAP_BASE + 0x100;
        let mut cfg_bytes = [0u8; 12];
        cfg_bytes[0..4].copy_from_slice(&0x1122_3344u32.to_le_bytes());
        cfg_bytes[4] = n_voices;
        cfg_bytes[5] = n_ch;
        cfg_bytes[8..12].copy_from_slice(&STUB_NOTIFY.to_le_bytes());
        sync_both(&mut r, &mut m, cfg, &cfg_bytes);

        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e0348, &[cfg as u64]);
        libsnd_softmix::softmix_init(&mut m, &mut cb, cfg);
        assert_eq!(cb.log, *r_log.borrow(), "SoftMix_Init calls ({n_voices},{n_ch})");
        assert_eq_range(&mut r, &m, G_SOFTMIX, 0x1d8, "SoftMix_Init globals");

        r_log.borrow_mut().clear();
        cb.log.clear();
        call_r(&mut r, 0x2e0538, &[]);
        libsnd_softmix::softmix_shutdown(&mut m, &mut cb);
        assert_eq!(cb.log, *r_log.borrow(), "SoftMix_Shutdown calls ({n_voices},{n_ch})");
        assert_eq_range(&mut r, &m, G_SOFTMIX, 0x1d8, "SoftMix_Shutdown globals");
    }

    // SoftVoice_Start 0x2e0640 across codec IDs and modes
    let mut m = DualMem::new(&mut r);
    let mut cb = EnvCb::new();
    *r_alloc.borrow_mut() = HEAP_BASE + 0x4004;
    let voices = HEAP_BASE + 0x1000;
    sync_both(&mut r, &mut m, G_SOFTMIX_VOICES, &voices.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND_RESAMPLE_ARG, &[7]);
    // Register STUB_CODEC_INIT on a few slots (0..24) with sizes 0x40 + slot*4
    for slot in 0u32..24 {
        let fn_val = if slot % 5 == 0 { 0u32 } else { STUB_CODEC_INIT };
        sync_both(&mut r, &mut m, G_SOFTMIX + 0x20 + slot * 4, &fn_val.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTMIX + 0x8c + slot * 4, &(0x30 + slot * 4).to_le_bytes());
    }

    for &(v_idx, codec_id, mode, loop_end, flags) in &[
        (0i32, 7i32, 1i32, 0i32, 0x1234u16),
        (1, 8, 1, 500, 0x2345),
        (2, 9, 0, 0, 0x3456),
        (3, 10, 1, 100, 0x4567),
        (4, 4, 0, 0, 0x5678),
        (5, 14, 2, 0, 0x6789),
        (6, 15, 1, 0, 0x789a),
        (7, 16, 0, 0, 0x89ab),
        (8, 0x40, 1, 42, 0x9abc),
        (9, 99, 1, 0, 0xabcd),
    ] {
        r_log.borrow_mut().clear();
        cb.log.clear();
        // Set up stack args 8 (loop_end at sp+0) and 9 (flags at sp+8) for r.call (SP = 0x01ff_0000)
        const SP_TOP: u32 = 0x01ff_0000;
        r.mem.write(SP_TOP, &(loop_end as u32).to_le_bytes()).unwrap();
        r.mem.write(SP_TOP + 8, &(flags as u32).to_le_bytes()).unwrap();
        call_r(
            &mut r,
            0x2e0640,
            &[
                v_idx as u64,
                codec_id as u64,
                mode as u64,
                0x0100_2000, // data_ptr
                0,           // t0 unused
                0x1111,      // t1 arg5
                0x2222,      // t2 len
                0x3333,      // t3 loop_start
            ],
        );
        libsnd_softmix::softvoice_start(
            &mut m,
            &mut cb,
            v_idx,
            codec_id,
            mode,
            0x0100_2000,
            0x1111,
            0x2222,
            0x3333,
            loop_end,
            flags,
            INFO_SCRATCH,
        );
        assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_Start({v_idx},{codec_id},{mode}) calls");
        assert_eq_range(&mut r, &m, voices + (v_idx as u32) * 0x64, 0x64, "SoftVoice_Start voice");
    }
}

#[test]
fn softvoice_mix_stop_and_softmix_mix() {
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_alloc = Rc::new(RefCell::new(HEAP_BASE + 0x4004));
    let r_pulls = Rc::new(RefCell::new(VecDeque::new()));
    let Some(mut r) = make_runner(r_log.clone(), r_alloc.clone(), r_pulls.clone()) else { return };

    let mut m = DualMem::new(&mut r);
    let mut cb = EnvCb::new();
    *r_alloc.borrow_mut() = HEAP_BASE + 0x4004;

    // Initialize 3 voices, 2 channels via SoftMix_Init
    let cfg = HEAP_BASE + 0x100;
    let mut cfg_bytes = [0u8; 12];
    cfg_bytes[4] = 3; // num_voices
    cfg_bytes[5] = 2; // num_ch
    cfg_bytes[8..12].copy_from_slice(&STUB_NOTIFY.to_le_bytes());
    sync_both(&mut r, &mut m, cfg, &cfg_bytes);
    call_r(&mut r, 0x2e0348, &[cfg as u64]);
    libsnd_softmix::softmix_init(&mut m, &mut cb, cfg);

    // Override mix_fn, rev_add (+0x14), rev_proc (+0x18)
    sync_both(&mut r, &mut m, G_SOFTMIX_MIX_FN, &STUB_MIX.to_le_bytes());
    sync_both(&mut r, &mut m, G_SOFTMIX + 0x14, &STUB_REV_ADD.to_le_bytes());
    sync_both(&mut r, &mut m, G_SOFTMIX + 0x18, &STUB_REV_PROC.to_le_bytes());

    let voices = m.r32(G_SOFTMIX_VOICES);

    // Attach chains to voices 0, 1, 2
    let n0 = HEAP_BASE + 0x200;
    let n1a = HEAP_BASE + 0x240;
    let n1b = HEAP_BASE + 0x280;
    let n2 = HEAP_BASE + 0x2c0;
    // Voice 0: 1 node (no dtor)
    sync_both(&mut r, &mut m, n0 + 4, &STUB_PULL.to_le_bytes());
    sync_both(&mut r, &mut m, voices + 0x44, &n0.to_le_bytes());
    // Voice 1: 2 nodes (first with dtor, second without)
    sync_both(&mut r, &mut m, n1a, &n1b.to_le_bytes());
    sync_both(&mut r, &mut m, n1a + 4, &STUB_PULL.to_le_bytes());
    sync_both(&mut r, &mut m, n1a + 8, &STUB_DTOR.to_le_bytes());
    sync_both(&mut r, &mut m, n1b + 4, &STUB_PULL.to_le_bytes());
    sync_both(&mut r, &mut m, voices + 0x64 + 0x44, &n1a.to_le_bytes());
    // Voice 2: 1 node
    sync_both(&mut r, &mut m, n2 + 4, &STUB_PULL.to_le_bytes());
    sync_both(&mut r, &mut m, voices + 2 * 0x64 + 0x44, &n2.to_le_bytes());

    // SetVolume + SetPlaying on voices 0, 1, 2
    let pan = HEAP_BASE + 0x300;
    sync_both(&mut r, &mut m, pan, &[0x00, 0x40, 0xff, 0x7f]); // (0x4000, 0x7fff)
    for v in 0..3i32 {
        call_r(&mut r, 0x2e0980, &[v as u64, (0x4000 + v * 0x1000) as u64, pan as u64]);
        libsnd_softmix::softvoice_set_volume(&mut m, v, 0x4000 + v * 0x1000, pan);
        call_r(&mut r, 0x2e0828, &[v as u64]);
        libsnd_softmix::softvoice_set_playing(&mut m, v);
        // Set non-zero fx_send
        call_r(&mut r, 0x2e1000, &[v as u64, 0x3000]);
        libsnd_softmix::softvoice_set_fx_send(&mut m, v, 0x3000);
    }
    // Change volume on voice 0 so it ramps during SoftMix_Mix!
    let pan2 = HEAP_BASE + 0x310;
    sync_both(&mut r, &mut m, pan2, &[0x00, 0x60, 0x00, 0x20]);
    call_r(&mut r, 0x2e0980, &[0, 0x6000, pan2 as u64]);
    libsnd_softmix::softvoice_set_volume(&mut m, 0, 0x6000, pan2);
    assert_eq_range(&mut r, &m, voices, 3 * 0x64, "Voices before SoftMix_Mix");

    // SoftMix_Mix (48 samples):
    // - Voice 0: dirty ramp (32 samples via SoftVoice_Mix) + steady pull (16 samples)
    // - Voice 1: steady pull returns -1 -> triggers SoftVoice_StopAndNotify (which calls SoftVoice_Mix returning 0 + frees 2 nodes + STUB_NOTIFY)
    // - Voice 2: steady pull returns 48
    let out_ptrs = HEAP_BASE + 0x340;
    let out0 = HEAP_BASE + 0x1000;
    let out1 = HEAP_BASE + 0x1400;
    sync_both(&mut r, &mut m, out_ptrs, &out0.to_le_bytes());
    sync_both(&mut r, &mut m, out_ptrs + 4, &out1.to_le_bytes());

    let pull_seq = vec![32, 16, -1, 0, 48];
    *r_pulls.borrow_mut() = pull_seq.clone().into();
    cb.pull_rets = pull_seq.into();
    r_log.borrow_mut().clear();
    cb.log.clear();

    call_r(&mut r, 0x2e09e8, &[out_ptrs as u64, 48]);
    libsnd_softmix::softmix_mix(&mut m, &mut cb, out_ptrs, 48, ZERO_SCRATCH);
    assert_eq!(cb.log, *r_log.borrow(), "SoftMix_Mix calls");
    assert_eq_range(&mut r, &m, voices, 3 * 0x64, "SoftMix_Mix voices");
    assert_eq_range(&mut r, &m, out0, 128, "SoftMix_Mix out0");
    assert_eq_range(&mut r, &m, out1, 128, "SoftMix_Mix out1");
}

#[test]
fn softreverb_process_all_paths() {
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_alloc = Rc::new(RefCell::new(HEAP_BASE + 0x4004));
    let r_pulls = Rc::new(RefCell::new(VecDeque::new()));
    let Some(mut r) = make_runner(r_log.clone(), r_alloc.clone(), r_pulls.clone()) else { return };

    // 1. Capture/paused dst != 0
    {
        let mut m = DualMem::new(&mut r);
        let mut cb = EnvCb::new();
        let cap = HEAP_BASE + 0x2000;
        sync_both(&mut r, &mut m, G_SOFTMIX + 0x1c, &cap.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTREVERB, &vec![0x77; 0x100]);
        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e0c90, &[32]);
        libsnd_softmix::softreverb_process(&mut m, &mut cb, 32);
        assert_eq!(cb.log, *r_log.borrow(), "SoftReverb_Process capture calls");
        assert_eq_range(&mut r, &m, cap, 0x100, "SoftReverb_Process capture dst");
        assert_eq_range(&mut r, &m, G_SOFTREVERB, 0x100, "SoftReverb_Process capture cleared");
    }

    // 2. Idle >= 0x7d0 early return
    {
        let mut m = DualMem::new(&mut r);
        let mut cb = EnvCb::new();
        sync_both(&mut r, &mut m, G_SOFTMIX + 0x1c, &0u32.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTREVERB + 0x1800, &0x7cfu32.to_le_bytes());
        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e0c90, &[32]);
        libsnd_softmix::softreverb_process(&mut m, &mut cb, 32);
        assert_eq!(cb.log, *r_log.borrow(), "SoftReverb_Process idle calls");
        assert_eq_range(&mut r, &m, G_SOFTREVERB + 0x1800, 4, "SoftReverb_Process idle cnt");
    }

    // 3. Full active delay stages + 6-channel output routing (st1/st2 combos + has_voices true/false)
    for &(st0, st1, st2, n_voices) in &[
        (1u32, 2u32, 2u32, 4u8),
        (1, 0, 2, 0),
        (0, 2, 0, 2),
        (1, 0, 0, 0),
    ] {
        let mut m = DualMem::new(&mut r);
        let mut cb = EnvCb::new();
        sync_both(&mut r, &mut m, G_SOFTMIX + 0x1c, &0u32.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTMIX + 4, &[n_voices, 6]); // num_voices, num_ch=6 (tests LFE ch=5 skip!)
        for ch in 0u32..6 {
            let bus = HEAP_BASE + 0x1000 + ch * 0x200;
            sync_both(&mut r, &mut m, G_SOFTMIX + 0x120 + ch * 4, &bus.to_le_bytes());
        }
        sync_both(&mut r, &mut m, G_SOFTREVERB + 0x1800, &10u32.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTREVERB_STAGE_COUNTS, &st0.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTREVERB_STAGE_COUNTS + 4, &st1.to_le_bytes());
        sync_both(&mut r, &mut m, G_SOFTREVERB_STAGE_COUNTS + 8, &st2.to_le_bytes());

        // Seed delay entries with small counters to exercise wrapping around delay+8!
        for t in 0u32..6 {
            let d = G_SOFTREVERB_DELAYS + t * 0x24;
            sync_both(&mut r, &mut m, d, &(10 + t * 5).to_le_bytes());
            sync_both(&mut r, &mut m, d + 4, &(7 + t * 3).to_le_bytes());
            sync_both(&mut r, &mut m, d + 8, &(20 + t * 4).to_le_bytes());
        }
        sync_both(&mut r, &mut m, G_SOFTREVERB, &vec![0x33; 0x100]);

        r_log.borrow_mut().clear();
        cb.log.clear();
        call_r(&mut r, 0x2e0c90, &[32]);
        libsnd_softmix::softreverb_process(&mut m, &mut cb, 32);
        assert_eq!(cb.log, *r_log.borrow(), "SoftReverb_Process({st0},{st1},{st2},v={n_voices}) calls");
        assert_eq_range(&mut r, &m, G_SOFTREVERB_DELAYS, 6 * 0x24, "SoftReverb_Process delays");
        assert_eq_range(&mut r, &m, G_SOFTREVERB, 0x100, "SoftReverb_Process cleared buf");
        assert_eq_range(&mut r, &m, G_SOFTREVERB + 0x1800, 4, "SoftReverb_Process idle");
    }
}
