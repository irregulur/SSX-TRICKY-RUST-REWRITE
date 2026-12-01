//! Runner checks for row G10y: 21 `lib-snd` `SoftMix`/`SoftVoice`/`SoftReverb`/`SndFxChain` functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_codecs::FN_MEMSET;
use tricky_game::libsnd_dsp::{FxCall, SndMem};
use tricky_game::libsnd_softmix::{
    self, FN_SND_MEM_ALLOC, FN_SND_MEM_FREE, G_SND_RESAMPLE_ARG, G_SND_SAMPLE_RATE, G_SOFTMIX,
    G_SOFTMIX_MIX_FN, G_SOFTMIX_VOICES, G_SOFTREVERB,
};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x1_0000;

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

const STUB_MIX_FN: u32 = 0x002f_fa20;
const STUB_GET_POS: u32 = 0x002f_fa30;
const STUB_FX_INIT: u32 = 0x002f_fa40;
const STUB_FX_DTOR: u32 = 0x002f_fa50;

struct EnvCb {
    log: Vec<(u32, u32, i32, u32, u32)>,
    alloc_ptr: u32,
}

impl EnvCb {
    fn new() -> Self {
        Self { log: Vec::new(), alloc_ptr: HEAP_BASE + 0x4000 }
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
            FN_SND_MEM_ALLOC => {
                let p = self.alloc_ptr;
                self.alloc_ptr = (self.alloc_ptr + a0 + 0xf) & !0xf;
                self.log.push((target, a0, p as i32, 0, 0));
                p as i32
            }
            FN_SND_MEM_FREE => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            STUB_MIX_FN => {
                self.log.push((target, a0, a1, a2, a3));
                0
            }
            STUB_GET_POS => {
                self.log.push((target, a0, 0, 0, 0));
                0x12345
            }
            STUB_FX_INIT => {
                self.log.push((target, a0, a1, a2, 0));
                mem.w32(a0.wrapping_add(0x10), a2);
                0
            }
            STUB_FX_DTOR => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            _ => panic!("unexpected target {target:#x}"),
        }
    }
}

fn make_runner(
    r_log: Rc<RefCell<Vec<(u32, u32, i32, u32, u32)>>>,
    r_alloc: Rc<RefCell<u32>>,
) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x2e00e0, // SoftVoice_CalcGain
        0x2e1480, // SndFxChain_Insert
        0x2e14e0, // SndFxChain_Remove
        0x2e3c90, // SndFx_Lowpass_SetCoef
        0x2e3cc0, // SndFx_Lowpass_Init
        0x2e3e08, // SndFx_Fir_Init
        0x2e3e40, // SndMath_Sin
        0x2e3f10, // SndMath_Cos
        0x2e3fe0, // SndFx_Fir_Design
        0x2e4238, // SndFx_Fir_DesignUnity
        0x2e4480, // SndFx_Distort_SetLevel
        0x2e4500, // SndFx_Distort_Init
        0x2e46c8, // SndFx_Resample_SetStep
        0x2e4a78, // SndFx_Resample_Init
        0x2f5f88, // __muldf3
        0x2f6758, // __truncdfsf2
        0x2f7aa8, // __extendsfdf2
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
        let alloc = r_alloc.clone();
        r.stub(FN_SND_MEM_ALLOC, move |cpu, _| {
            let sz = cpu.gpr(4) as u32;
            let p = *alloc.borrow();
            *alloc.borrow_mut() = (p + sz + 0xf) & !0xf;
            log.borrow_mut().push((FN_SND_MEM_ALLOC, sz, p as i32, 0, 0));
            cpu.set_gpr(2, p as u64);
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_SND_MEM_FREE, move |cpu, _| {
            let p = cpu.gpr(4) as u32;
            log.borrow_mut().push((FN_SND_MEM_FREE, p, 0, 0, 0));
        });
    }
    {
        let log = r_log.clone();
        r.stub(STUB_MIX_FN, move |cpu, _| {
            log.borrow_mut().push((
                STUB_MIX_FN,
                cpu.gpr(4) as u32,
                cpu.gpr(5) as i32,
                cpu.gpr(6) as u32,
                cpu.gpr(7) as u32,
            ));
        });
    }
    {
        let log = r_log.clone();
        r.stub(STUB_GET_POS, move |cpu, _| {
            log.borrow_mut().push((STUB_GET_POS, cpu.gpr(4) as u32, 0, 0, 0));
            cpu.set_gpr(2, 0x12345);
        });
    }
    {
        let log = r_log.clone();
        r.stub(STUB_FX_INIT, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            log.borrow_mut().push((STUB_FX_INIT, a0, a1, a2, 0));
            mem.write(a0.wrapping_add(0x10), &a2.to_le_bytes()).unwrap();
        });
    }
    {
        let log = r_log.clone();
        r.stub(STUB_FX_DTOR, move |cpu, _| {
            log.borrow_mut().push((STUB_FX_DTOR, cpu.gpr(4) as u32, 0, 0, 0));
        });
    }
    Some(r)
}

#[test]
fn softmix_globals_reverb_and_fxchain() {
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_alloc = Rc::new(RefCell::new(HEAP_BASE + 0x4000));
    let Some(mut r) = make_runner(r_log.clone(), r_alloc.clone()) else { return };
    let mut m = DualMem::new(&mut r);
    let mut cb = EnvCb::new();

    // SoftMix_ShutdownStub & SoftVoice_SetFxA
    call_r(&mut r, 0x2e00d8, &[]);
    libsnd_softmix::softmix_shutdown_stub();
    call_r(&mut r, 0x2e1130, &[]);
    libsnd_softmix::softvoice_set_fx_a();

    // SoftMix_SetDefaultMixer, SetResampleQuality, SoftReverb_SetPaused, RegisterPcm16/Xa/MicroTalk
    call_r(&mut r, 0x2e0610, &[]);
    libsnd_softmix::softmix_set_default_mixer(&mut m);
    call_r(&mut r, 0x2e0630, &[0x20]);
    libsnd_softmix::softmix_set_resample_quality(&mut m, 0x20);
    call_r(&mut r, 0x2e0ff0, &[1]);
    libsnd_softmix::softreverb_set_paused(&mut m, 1);
    call_r(&mut r, 0x2e1530, &[]);
    libsnd_softmix::softmix_register_pcm16(&mut m);
    call_r(&mut r, 0x2e1578, &[]);
    libsnd_softmix::softmix_register_xa(&mut m);
    call_r(&mut r, 0x2e15c0, &[]);
    libsnd_softmix::softmix_register_microtalk(&mut m);
    assert_eq_range(&mut r, &m, G_SOFTMIX, 0x200, "SoftMix globals & registrations");

    // SoftReverb_Clear & SoftReverb_AddInput
    sync_both(&mut r, &mut m, G_SOFTREVERB, &vec![0x5a; 0x810]);
    call_r(&mut r, 0x2e0c10, &[]);
    libsnd_softmix::softreverb_clear(&mut m, &mut cb);
    assert_eq_range(&mut r, &m, G_SOFTREVERB, 0x810, "SoftReverb_Clear buf");
    assert_eq_range(&mut r, &m, G_SOFTREVERB + 0x1800, 4, "SoftReverb_Clear idle");

    sync_both(&mut r, &mut m, G_SOFTMIX_MIX_FN, &STUB_MIX_FN.to_le_bytes());
    let voice = HEAP_BASE + 0x100;
    // gain == 0 -> no call, idle stays 0x7d0
    sync_both(&mut r, &mut m, voice + 8, &0u32.to_le_bytes());
    r_log.borrow_mut().clear();
    cb.log.clear();
    call_r(&mut r, 0x2e0c40, &[voice as u64, 64, (HEAP_BASE + 0x500) as u64, 16]);
    libsnd_softmix::softreverb_add_input(&mut m, &mut cb, voice, 64, HEAP_BASE + 0x500, 16);
    assert_eq!(cb.log, *r_log.borrow());
    assert_eq_range(&mut r, &m, G_SOFTREVERB + 0x1800, 4, "SoftReverb_AddInput gain=0");

    // gain != 0 -> calls mix_fn, zeros idle counter
    sync_both(&mut r, &mut m, voice + 8, &0x1234u32.to_le_bytes());
    r_log.borrow_mut().clear();
    cb.log.clear();
    call_r(&mut r, 0x2e0c40, &[voice as u64, 64, (HEAP_BASE + 0x500) as u64, 16]);
    libsnd_softmix::softreverb_add_input(&mut m, &mut cb, voice, 64, HEAP_BASE + 0x500, 16);
    assert_eq!(cb.log, *r_log.borrow(), "SoftReverb_AddInput calls");
    assert_eq_range(&mut r, &m, G_SOFTREVERB + 0x1800, 4, "SoftReverb_AddInput gain!=0");

    // SndFxChain_Insert & SndFxChain_Remove
    let head = HEAP_BASE + 0x200;
    let n1 = HEAP_BASE + 0x220;
    let n2 = HEAP_BASE + 0x240;
    let n3 = HEAP_BASE + 0x260;
    let n4 = HEAP_BASE + 0x280;
    sync_both(&mut r, &mut m, n1 + 0x0c, &50i16.to_le_bytes());
    sync_both(&mut r, &mut m, n2 + 0x0c, &10i16.to_le_bytes());
    sync_both(&mut r, &mut m, n3 + 0x0c, &90i16.to_le_bytes());
    sync_both(&mut r, &mut m, n4 + 0x0c, &50i16.to_le_bytes());
    for n in [n1, n2, n3, n4] {
        call_r(&mut r, 0x2e1480, &[head as u64, n as u64]);
        libsnd_softmix::fx_chain_insert(&mut m, head, n);
        assert_eq_range(&mut r, &m, head, 0x90, "SndFxChain_Insert");
    }
    for n in [n4, n2, n3, n1] {
        call_r(&mut r, 0x2e14e0, &[head as u64, n as u64]);
        libsnd_softmix::fx_chain_remove(&mut m, head, n);
        assert_eq_range(&mut r, &m, head, 0x90, "SndFxChain_Remove");
    }
}

#[test]
fn softvoice_controls_and_fx_lifecycle() {
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_alloc = Rc::new(RefCell::new(HEAP_BASE + 0x4000));
    let Some(mut r) = make_runner(r_log.clone(), r_alloc.clone()) else { return };
    let mut m = DualMem::new(&mut r);
    let mut cb = EnvCb::new();

    let voices = HEAP_BASE + 0x1000;
    sync_both(&mut r, &mut m, G_SOFTMIX_VOICES, &voices.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND_SAMPLE_RATE, &44100u16.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND_RESAMPLE_ARG, &[1]);

    // SoftVoice_CalcGain & SoftVoice_SetFxSend
    let v2 = voices + 2 * 0x64;
    for &(vol, send) in &[(0x7fffi32, 0x4000i32), (0x1234, 0x5678), (-0x2000, 0x3000), (0, 0x7fff)] {
        sync_both(&mut r, &mut m, v2 + 0x0c, &vol.to_le_bytes());
        call_r(&mut r, 0x2e1000, &[2, send as i64 as u64]);
        libsnd_softmix::softvoice_set_fx_send(&mut m, 2, send);
        assert_eq_range(&mut r, &m, v2, 0x14, "SoftVoice_SetFxSend/CalcGain");
    }

    // SoftVoice_GetPosition (null and non-null)
    assert_eq!(
        libsnd_softmix::softvoice_get_position(&mut m, &mut cb, 2),
        call_r(&mut r, 0x2e1030, &[2])
    );
    sync_both(&mut r, &mut m, v2 + 0x48, &STUB_GET_POS.to_le_bytes());
    sync_both(&mut r, &mut m, v2 + 0x4c, &(HEAP_BASE + 0x300).to_le_bytes());
    r_log.borrow_mut().clear();
    cb.log.clear();
    assert_eq!(
        libsnd_softmix::softvoice_get_position(&mut m, &mut cb, 2),
        call_r(&mut r, 0x2e1030, &[2])
    );
    assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_GetPosition calls");

    // SoftVoice_SetPitch (allocates on quality > 0x18 and clamps > 0x40000, then updates existing)
    sync_both(&mut r, &mut m, G_SOFTMIX + 0x0e, &[0x20]);
    for &step in &[0x1_8000i32, 0x5_0000] {
        r_log.borrow_mut().clear();
        cb.log.clear();
        call_r(&mut r, 0x2e1078, &[2, step as i64 as u64]);
        libsnd_softmix::softvoice_set_pitch(&mut m, &mut cb, 2, step);
        assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_SetPitch calls");
        assert_eq_range(&mut r, &m, v2, 0x64, "SoftVoice_SetPitch voice");
        assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x200, "SoftVoice_SetPitch heap");
    }
    // Also quality <= 0x18 on voice 3
    sync_both(&mut r, &mut m, G_SOFTMIX + 0x0e, &[0x18]);
    call_r(&mut r, 0x2e1078, &[3, 0x1_0000]);
    libsnd_softmix::softvoice_set_pitch(&mut m, &mut cb, 3, 0x1_0000);
    assert_eq_range(&mut r, &m, voices + 3 * 0x64, 0x64, "SoftVoice_SetPitch lowq voice");
    assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x200, "SoftVoice_SetPitch lowq heap");

    // SoftVoice_SetDistortion (enable, update, disable, disable-when-absent)
    for &lvl in &[8000i32, 20000, 0, -5] {
        r_log.borrow_mut().clear();
        cb.log.clear();
        call_r(&mut r, 0x2e1138, &[2, lvl as i64 as u64]);
        libsnd_softmix::softvoice_set_distortion(&mut m, &mut cb, 2, lvl);
        assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_SetDistortion({lvl})");
        assert_eq_range(&mut r, &m, v2, 0x64, "SoftVoice_SetDistortion voice");
        assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x200, "SoftVoice_SetDistortion heap");
    }

    // SoftVoice_SetFirHz (enable, update, disable)
    for &hz in &[4000i32, 12000, 0] {
        r_log.borrow_mut().clear();
        cb.log.clear();
        call_r(&mut r, 0x2e11e8, &[2, hz as i64 as u64]);
        libsnd_softmix::softvoice_set_fir_hz(&mut m, &mut cb, 2, hz);
        assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_SetFirHz({hz})");
        assert_eq_range(&mut r, &m, v2, 0x64, "SoftVoice_SetFirHz voice");
        assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x300, "SoftVoice_SetFirHz heap");
    }

    // SoftVoice_SetLowpass (enable < 1.0, update, disable >= 1.0)
    for &coef in &[0.35f32, 0.8, 1.0, 1.2] {
        r_log.borrow_mut().clear();
        cb.log.clear();
        r.cpu.fpr[12] = coef.to_bits();
        call_r(&mut r, 0x2e12a0, &[2]);
        libsnd_softmix::softvoice_set_lowpass(&mut m, &mut cb, 2, coef);
        assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_SetLowpass({coef})");
        assert_eq_range(&mut r, &m, v2, 0x64, "SoftVoice_SetLowpass voice");
        assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x300, "SoftVoice_SetLowpass heap");
    }

    // SoftVoice_AddFx & SoftVoice_RemoveFx (with dtor, without dtor, and missing prio)
    let desc1 = HEAP_BASE + 0x500;
    let mut d1 = Vec::new();
    d1.extend_from_slice(&0x111u32.to_le_bytes()); // +0x00 init arg1
    d1.extend_from_slice(&0x30u32.to_le_bytes());  // +0x04 alloc size
    d1.extend_from_slice(&60u32.to_le_bytes());    // +0x08 prio (u16)
    d1.extend_from_slice(&STUB_FX_INIT.to_le_bytes()); // +0x0c init fn
    d1.extend_from_slice(&0x002e_4280u32.to_le_bytes()); // +0x10 pull fn
    d1.extend_from_slice(&STUB_FX_DTOR.to_le_bytes()); // +0x14 dtor fn
    sync_both(&mut r, &mut m, desc1, &d1);

    let desc2 = HEAP_BASE + 0x540;
    let mut d2 = d1.clone();
    d2[8..12].copy_from_slice(&30u32.to_le_bytes());
    d2[20..24].copy_from_slice(&0u32.to_le_bytes()); // no dtor
    sync_both(&mut r, &mut m, desc2, &d2);

    r_log.borrow_mut().clear();
    cb.log.clear();
    call_r(&mut r, 0x2e1360, &[2, 0xabcd, desc1 as u64]);
    libsnd_softmix::softvoice_add_fx(&mut m, &mut cb, 2, 0xabcd, desc1);
    call_r(&mut r, 0x2e1360, &[2, 0xef01, desc2 as u64]);
    libsnd_softmix::softvoice_add_fx(&mut m, &mut cb, 2, 0xef01, desc2);
    assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_AddFx calls");
    assert_eq_range(&mut r, &m, v2, 0x64, "SoftVoice_AddFx voice");
    assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x400, "SoftVoice_AddFx heap");

    for &prio in &[999i32, 60, 30] {
        r_log.borrow_mut().clear();
        cb.log.clear();
        call_r(&mut r, 0x2e13f8, &[2, prio as i64 as u64]);
        libsnd_softmix::softvoice_remove_fx(&mut m, &mut cb, 2, prio);
        assert_eq!(cb.log, *r_log.borrow(), "SoftVoice_RemoveFx({prio})");
        assert_eq_range(&mut r, &m, v2, 0x64, "SoftVoice_RemoveFx voice");
        assert_eq_range(&mut r, &m, HEAP_BASE + 0x4000, 0x400, "SoftVoice_RemoveFx heap");
    }
}
