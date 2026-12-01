//! Runner checks for row G10z3: 18 `lib-snd` voice control, lock semaphore & FX-bus functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use tricky_game::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK, G_SND_SAMPLE_RATE, G_SOFTMIX};
use tricky_game::libsnd_streamvoice::{FN_SND_VOICE_RELEASE, G_SND};
use tricky_game::libsnd_voice::{
    self, FN_CREATE_SEMA, FN_DELETE_SEMA, FN_FXBUS_APPLY, FN_GET_THREAD_ID, FN_SIGNAL_SEMA,
    FN_SOFTREVERB_FREE_BUFFERS, FN_SOFTREVERB_SETUP, FN_SOFTVOICE_SET_DISTORTION,
    FN_SOFTVOICE_SET_FIR_HZ, FN_SOFTVOICE_SET_FX_A, FN_SOFTVOICE_SET_FX_SEND,
    FN_SOFTVOICE_SET_LOWPASS, FN_SOFTVOICE_SET_PITCH, FN_SOFTVOICE_SET_VOLUME, FN_SOFTVOICE_STOP,
    FN_WAIT_SEMA, G_FXBUS_DEFAULT_CFG, G_FXBUS_SEQ, G_SEMA_PARAM, G_SND_FX_CFG, G_SND_PAN_TABLE,
    G_SPU_REV_SIZES,
};
use tricky_game::libsnd_xfer::G_SND_IOP;

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const SEMA_BASE: u32 = 0x0040_3000;
const SEMA_SIZE: usize = 0x1000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x2_0000;

struct TriMem {
    glob: Vec<u8>,
    sema: Vec<u8>,
    heap: Vec<u8>,
}

impl TriMem {
    fn new(r: &mut Runner) -> Self {
        let mut glob = vec![0u8; GLOB_SIZE];
        r.mem.read(GLOB_BASE, &mut glob).unwrap();
        let mut sema = vec![0u8; SEMA_SIZE];
        r.mem.read(SEMA_BASE, &mut sema).unwrap();
        let heap = vec![0u8; HEAP_SIZE];
        r.mem.write(HEAP_BASE, &heap).unwrap();
        Self { glob, sema, heap }
    }
}

impl SndMem for TriMem {
    fn r8(&self, addr: u32) -> u8 {
        if addr >= GLOB_BASE && addr < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(addr - GLOB_BASE) as usize]
        } else if addr >= SEMA_BASE && addr < SEMA_BASE + SEMA_SIZE as u32 {
            self.sema[(addr - SEMA_BASE) as usize]
        } else {
            self.heap[(addr - HEAP_BASE) as usize]
        }
    }
    fn w8(&mut self, addr: u32, val: u8) {
        if addr >= GLOB_BASE && addr < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(addr - GLOB_BASE) as usize] = val;
        } else if addr >= SEMA_BASE && addr < SEMA_BASE + SEMA_SIZE as u32 {
            self.sema[(addr - SEMA_BASE) as usize] = val;
        } else {
            self.heap[(addr - HEAP_BASE) as usize] = val;
        }
    }
}

fn sync_both(r: &mut Runner, m: &mut TriMem, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        m.w8(addr + i as u32, b);
    }
    r.mem.write(addr, data).unwrap();
}

fn w8_both(r: &mut Runner, m: &mut TriMem, addr: u32, val: u8) {
    sync_both(r, m, addr, &[val]);
}

fn w16_both(r: &mut Runner, m: &mut TriMem, addr: u32, val: u16) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn w32_both(r: &mut Runner, m: &mut TriMem, addr: u32, val: u32) {
    sync_both(r, m, addr, &val.to_le_bytes());
}

fn assert_eq_range(r: &mut Runner, m: &TriMem, addr: u32, len: usize, label: &str) {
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
struct EnvCb {
    log: Vec<(u32, u32, u32, u32)>,
    thread_id: u32,
    next_sema_id: u32,
}

impl FxCall<TriMem> for EnvCb {
    fn call(&mut self, mem: &mut TriMem, target: u32, a0: u32, a1: i32, a2: u32, _a3: u32) -> i32 {
        match target {
            FN_SND_VOICE_RELEASE
            | FN_SOFTVOICE_STOP
            | FN_SOFTVOICE_SET_PITCH
            | FN_SOFTVOICE_SET_FX_SEND
            | FN_SOFTVOICE_SET_VOLUME
            | FN_SOFTVOICE_SET_FX_A
            | FN_SOFTVOICE_SET_DISTORTION
            | FN_SOFTVOICE_SET_LOWPASS
            | FN_SOFTVOICE_SET_FIR_HZ
            | FN_SND_LOCK
            | FN_SND_UNLOCK
            | FN_SOFTREVERB_SETUP
            | FN_SOFTREVERB_FREE_BUFFERS
            | FN_DELETE_SEMA
            | FN_WAIT_SEMA
            | FN_SIGNAL_SEMA => {
                self.log.push((target, a0, a1 as u32, a2));
                0
            }
            FN_GET_THREAD_ID => {
                self.log.push((target, 0, 0, 0));
                self.thread_id as i32
            }
            FN_CREATE_SEMA => {
                let p4 = mem.r32(a0 + 4);
                let p8 = mem.r32(a0 + 8);
                self.log.push((target, a0, p4, p8));
                self.next_sema_id += 1;
                (0x100 + self.next_sema_id) as i32
            }
            FN_SND_MEM_COPY => {
                self.log.push((target, a0, a1 as u32, a2));
                let src = a1 as u32;
                for i in 0..a2 {
                    let b = mem.r8(src + i);
                    mem.w8(a0 + i, b);
                }
                0
            }
            _ => panic!("unexpected target {target:#x}"),
        }
    }
}

#[derive(Default)]
struct RState {
    log: Vec<(u32, u32, u32, u32)>,
    thread_id: u32,
    next_sema_id: u32,
}

fn new_runner() -> (Runner, Rc<RefCell<RState>>) {
    let mut r = Runner::from_env().expect("TRICKY_ELF");
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    r.allow(0x002d_d0d0); // SndFxBus_SendConfig
    r.allow(0x002d_d188); // SndSpu_SetReverbMode
    r.allow(FN_FXBUS_APPLY); // SndFxBus_Apply
    r.allow(0x002f_5480); // __muldi3
    r.allow(0x002f_54e8); // __udivdi3

    let st = Rc::new(RefCell::new(RState::default()));

    let simple_fns = [
        FN_SND_VOICE_RELEASE,
        FN_SOFTVOICE_STOP,
        FN_SOFTVOICE_SET_PITCH,
        FN_SOFTVOICE_SET_FX_SEND,
        FN_SOFTVOICE_SET_VOLUME,
        FN_SOFTVOICE_SET_FX_A,
        FN_SOFTVOICE_SET_DISTORTION,
        FN_SOFTVOICE_SET_FIR_HZ,
        FN_SND_LOCK,
        FN_SND_UNLOCK,
        FN_SOFTREVERB_SETUP,
        FN_SOFTREVERB_FREE_BUFFERS,
        FN_DELETE_SEMA,
        FN_WAIT_SEMA,
        FN_SIGNAL_SEMA,
    ];
    for addr in simple_fns {
        let s = st.clone();
        r.stub(addr, move |c, _| {
            let a0 = c.gpr(4) as u32;
            let a1 = c.gpr(5) as u32;
            let a2 = c.gpr(6) as u32;
            let (l0, l1, l2) = match addr {
                FN_SND_LOCK | FN_SND_UNLOCK | FN_SOFTREVERB_FREE_BUFFERS => (0, 0, 0),
                FN_SND_VOICE_RELEASE | FN_SOFTVOICE_STOP | FN_DELETE_SEMA | FN_WAIT_SEMA
                | FN_SIGNAL_SEMA => (a0, 0, 0),
                FN_SOFTVOICE_SET_VOLUME => (a0, a1, a2),
                _ => (a0, a1, 0),
            };
            s.borrow_mut().log.push((addr, l0, l1, l2));
            c.set_gpr(2, 0);
        });
    }

    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_SET_LOWPASS, move |c, _| {
            s.borrow_mut()
                .log
                .push((FN_SOFTVOICE_SET_LOWPASS, c.gpr(4) as u32, c.fpr[12], 0));
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_GET_THREAD_ID, move |c, _| {
            let mut st = s.borrow_mut();
            st.log.push((FN_GET_THREAD_ID, 0, 0, 0));
            let tid = st.thread_id;
            c.set_gpr(2, tid as u64);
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
            let mut st = s.borrow_mut();
            st.log
                .push((FN_CREATE_SEMA, a0, u32::from_le_bytes(b4), u32::from_le_bytes(b8)));
            st.next_sema_id += 1;
            let id = 0x100 + st.next_sema_id;
            c.set_gpr(2, id as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_MEM_COPY, move |c, m| {
            let dst = c.gpr(4) as u32;
            let src = c.gpr(5) as u32;
            let n = c.gpr(6) as u32;
            s.borrow_mut().log.push((FN_SND_MEM_COPY, dst, src, n));
            let mut buf = vec![0u8; n as usize];
            m.read(src, &mut buf).unwrap();
            m.write(dst, &buf).unwrap();
            c.set_gpr(2, 0);
        });
    }

    (r, st)
}

#[test]
fn voice_stop_pitch_fxsend_volume_and_fx_controls() {
    let (mut r, st) = new_runner();
    let mut m = TriMem::new(&mut r);
    let mut cb = EnvCb::default();

    let voices_ptr = HEAP_BASE + 0x1000;
    let shared_ptr = HEAP_BASE + 0x4000;

    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, shared_ptr);
    w16_both(&mut r, &mut m, G_SND + 0x26, 48000); // soft SR
    w16_both(&mut r, &mut m, G_SND + 0x28, 32000); // IOP SR
    w8_both(&mut r, &mut m, G_SND + 0x2c, 24); // SPU voice count
    w8_both(&mut r, &mut m, G_SND + 0x2b, 16); // IOP voice count

    // Populate pan table for hw indices 0..64
    for hw in 0..64u32 {
        let base = G_SND_PAN_TABLE + hw * 0x14;
        for k in 0..10u32 {
            let val = ((hw * 131 + k * 4177) % 32767) as u16;
            w16_both(&mut r, &mut m, base + k * 2, val);
        }
    }

    // Voice 0: SPU voice (mask & 8), 2 channels (hw 3, 7)
    let v0 = voices_ptr;
    w16_both(&mut r, &mut m, v0 + 0x04, 3);
    w16_both(&mut r, &mut m, v0 + 0x06, 7);
    w16_both(&mut r, &mut m, v0 + 0x20, 44100);
    w8_both(&mut r, &mut m, v0 + 0x23, 2);
    w16_both(&mut r, &mut m, v0 + 0x24, 0x0008);
    w8_both(&mut r, &mut m, v0 + 0x49, 100);
    w8_both(&mut r, &mut m, v0 + 0x5e, 1);
    w16_both(&mut r, &mut m, v0 + 0x86, 0x1400);

    // Voice 1: IOP voice (mask & 0x100), 2 channels (hw 26, 29)
    let v1 = voices_ptr + 0x88;
    w16_both(&mut r, &mut m, v1 + 0x04, 26);
    w16_both(&mut r, &mut m, v1 + 0x06, 29);
    w16_both(&mut r, &mut m, v1 + 0x20, 22050);
    w8_both(&mut r, &mut m, v1 + 0x23, 2);
    w16_both(&mut r, &mut m, v1 + 0x24, 0x0100);
    w8_both(&mut r, &mut m, v1 + 0x49, 115);
    w8_both(&mut r, &mut m, v1 + 0x60, 0x5a);
    w16_both(&mut r, &mut m, v1 + 0x86, 0x1000);

    // Voice 2: Soft voice (mask & 4), 2 channels (hw 41, 45)
    let v2 = voices_ptr + 2 * 0x88;
    w16_both(&mut r, &mut m, v2 + 0x04, 41);
    w16_both(&mut r, &mut m, v2 + 0x06, 45);
    w16_both(&mut r, &mut m, v2 + 0x20, 32000);
    w8_both(&mut r, &mut m, v2 + 0x23, 2);
    w16_both(&mut r, &mut m, v2 + 0x24, 0x0004);
    w8_both(&mut r, &mut m, v2 + 0x49, 90);
    w8_both(&mut r, &mut m, v2 + 0x5f, 64);
    w16_both(&mut r, &mut m, v2 + 0x86, 0x1800);

    // 1. SND_NoOpHook 0x2dc338
    call_r(&mut r, 0x002d_c338, &[]);
    libsnd_voice::snd_noop_hook();

    // 2. SndVoice_StopChannels 0x2dc340 (SPU mode 0, SPU mode 2, IOP, Soft)
    for (spu_mode, vidx) in [(0u8, 0i32), (2, 0), (0, 1), (0, 2)] {
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        // Pre-fill shared block non-zero so zeroing is checked
        sync_both(&mut r, &mut m, shared_ptr, &vec![0x77u8; 0x300]);
        st.borrow_mut().log.clear();
        cb.log.clear();
        let o = call_r(&mut r, 0x002d_c340, &[vidx as u64]);
        let g = libsnd_voice::snd_voice_stop_channels(&mut m, &mut cb, vidx);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.log, "StopChannels spu_mode={spu_mode} v={vidx}");
        assert_eq_range(&mut r, &m, shared_ptr, 0x300, "StopChannels shared");
    }

    // 3. SndVoice_UpdatePitch 0x2dc4e8 (normal + SPU clamp >= 0x4000 + SPU mode 2 + IOP + Soft)
    for (spu_mode, vidx, rate, mult) in [
        (0u8, 0i32, 44100u16, 0x1400u16),
        (2, 0, 48000, 0x5000), // hits >= 0x4000 clamp
        (0, 1, 22050, 0x1333),
        (0, 2, 32000, 0x1800),
    ] {
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        let vrec = voices_ptr + (vidx as u32) * 0x88;
        w16_both(&mut r, &mut m, vrec + 0x20, rate);
        w16_both(&mut r, &mut m, vrec + 0x86, mult);
        st.borrow_mut().log.clear();
        cb.log.clear();
        let o = call_r(&mut r, 0x002d_c4e8, &[vidx as u64]);
        let g = libsnd_voice::snd_voice_update_pitch(&mut m, &mut cb, vidx);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.log, "UpdatePitch v={vidx}");
        assert_eq_range(&mut r, &m, shared_ptr, 0x300, "UpdatePitch shared");
    }

    // 4. SndVoice_UpdateFxSend 0x2dc6f0 (SPU on/off, SPU mode 2 on/off, IOP, Soft)
    for (spu_mode, vidx, fx_on) in [(0u8, 0i32, 1u8), (0, 0, 0), (2, 0, 1), (2, 0, 0), (0, 1, 1), (0, 2, 1)] {
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        w8_both(&mut r, &mut m, v0 + 0x5e, fx_on);
        st.borrow_mut().log.clear();
        cb.log.clear();
        let o = call_r(&mut r, 0x002d_c6f0, &[vidx as u64, 0]);
        let g = libsnd_voice::snd_voice_update_fx_send(&mut m, &mut cb, vidx, 0);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.log, "UpdateFxSend v={vidx} on={fx_on}");
        assert_eq_range(&mut r, &m, shared_ptr, 0x300, "UpdateFxSend shared");
    }

    // 5. SndVoice_UpdateVolume 0x2dc8e8 (SPU stereo, SPU mode 2 quad & 5.1, IOP mono & quad, Soft)
    for (spu_mode, ch_mode, vidx) in [
        (0u8, 2u8, 0i32),
        (2, 4, 0),
        (2, 6, 0),
        (0, 1, 1),
        (0, 4, 1),
        (0, 2, 2),
    ] {
        w8_both(&mut r, &mut m, G_SND + 0x3d, spu_mode);
        w8_both(&mut r, &mut m, G_SND + 0x3b, ch_mode);
        st.borrow_mut().log.clear();
        cb.log.clear();
        let o = call_r(&mut r, 0x002d_c8e8, &[vidx as u64]);
        let g = libsnd_voice::snd_voice_update_volume(&mut m, &mut cb, vidx);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.log, "UpdateVolume spu={spu_mode} ch={ch_mode} v={vidx}");
        assert_eq_range(&mut r, &m, shared_ptr, 0x300, "UpdateVolume shared");
    }

    // 6-9. SndVoice_SetFxA, SetDistortion, SetLowpassHz, SetFirHz (non-soft voice 0 + soft voice 2)
    for vidx in [0i32, 2] {
        st.borrow_mut().log.clear();
        cb.log.clear();
        let o = call_r(&mut r, 0x002d_cc88, &[vidx as u64, 77]);
        let g = libsnd_voice::snd_voice_set_fx_a(&mut m, &mut cb, vidx, 77);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.log, "SetFxA v={vidx}");

        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x002d_cd40, &[vidx as u64, 0x1234]);
        libsnd_voice::snd_voice_set_distortion(&mut m, &mut cb, vidx, 0x1234);
        assert_eq!(st.borrow().log, cb.log, "SetDistortion v={vidx}");

        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x002d_cdf0, &[vidx as u64, 6000]);
        libsnd_voice::snd_voice_set_lowpass_hz(&mut m, &mut cb, vidx, 6000);
        assert_eq!(st.borrow().log, cb.log, "SetLowpassHz v={vidx}");

        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x002d_ced0, &[vidx as u64, 3500]);
        libsnd_voice::snd_voice_set_fir_hz(&mut m, &mut cb, vidx, 3500);
        assert_eq!(st.borrow().log, cb.log, "SetFirHz v={vidx}");
    }
}

#[test]
fn sema_lock_and_fxbus_functions() {
    let (mut r, st) = new_runner();
    let mut m = TriMem::new(&mut r);
    let mut cb = EnvCb::default();

    // 10-13. SND_InitLockSema, SndSema_Lock, SndSema_Unlock, SND_DeleteLockSema
    st.borrow_mut().thread_id = 42;
    cb.thread_id = 42;

    st.borrow_mut().log.clear();
    cb.log.clear();
    call_r(&mut r, 0x002d_cf80, &[]);
    libsnd_voice::snd_init_lock_sema(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.log, "InitLockSema");
    assert_eq_range(&mut r, &m, G_SEMA_PARAM, 0x10, "InitLockSema param");
    assert_eq_range(&mut r, &m, G_SND_IOP + 0xb30, 0x10, "InitLockSema globals");

    // First lock (owner != tid -> calls WaitSema, owner=42, cnt=1)
    // Second lock (reentrant same tid -> no WaitSema, cnt=2)
    // First unlock (cnt=1, no SignalSema)
    // Second unlock (cnt=0, owner=-1, calls SignalSema)
    // Third unlock (owner=-1 != tid, cnt=0 <= 0 -> calls SignalSema)
    for step in 0..5 {
        st.borrow_mut().log.clear();
        cb.log.clear();
        if step < 2 {
            call_r(&mut r, 0x002d_d000, &[]);
            libsnd_voice::snd_sema_lock(&mut m, &mut cb);
        } else {
            call_r(&mut r, 0x002d_d060, &[]);
            libsnd_voice::snd_sema_unlock(&mut m, &mut cb);
        }
        assert_eq!(st.borrow().log, cb.log, "Sema step={step}");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xb30, 0x10, "Sema globals");
    }

    st.borrow_mut().log.clear();
    cb.log.clear();
    call_r(&mut r, 0x002d_cfd8, &[]);
    libsnd_voice::snd_delete_lock_sema(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.log, "DeleteLockSema");

    // 14-18. SndFxBus_SendConfig, SndSpu_SetReverbMode, SndFxBus_Apply, SndFxBus_Configure, SndIop_SetFxLevel
    let shared_ptr = HEAP_BASE + 0x5000;
    let fx_dst = HEAP_BASE + 0x6000;
    let fx_custom = HEAP_BASE + 0x7000;

    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, shared_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xb1c, fx_dst);
    w32_both(&mut r, &mut m, G_SND_FX_CFG + 8, fx_custom);
    w32_both(&mut r, &mut m, G_SND_FX_CFG + 0x0c, 0x66);
    w16_both(&mut r, &mut m, G_SND_SAMPLE_RATE, 48000);
    w32_both(&mut r, &mut m, G_FXBUS_SEQ, 10);

    // Custom FX config buffer: bytes [4..7] = counts (2, 3, 1 -> n=6 -> 32 bytes)
    let mut cfg_bytes = vec![0xabu8; 0x40];
    cfg_bytes[4] = 2;
    cfg_bytes[5] = 3;
    cfg_bytes[6] = 1;
    sync_both(&mut r, &mut m, fx_custom, &cfg_bytes);

    // Also make sure default FX config header has valid small counts
    let mut def_hdr = vec![0u8; 0x20];
    r.mem.read(G_FXBUS_DEFAULT_CFG, &mut def_hdr).unwrap();
    // Keep original ROM values in G_FXBUS_DEFAULT_CFG & G_SPU_REV_SIZES (already mirrored in TriMem::new)

    // SndFxBus_SendConfig for mode = 0, 1, 2
    for mode in [0i32, 1, 2] {
        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x002d_d0d0, &[mode as u64]);
        libsnd_voice::snd_fxbus_send_config(&mut m, &mut cb, mode);
        assert_eq!(st.borrow().log, cb.log, "SendConfig mode={mode}");
        assert_eq_range(&mut r, &m, G_SOFTMIX, 0x20, "SendConfig softmix");
        assert_eq_range(&mut r, &m, G_FXBUS_SEQ, 4, "SendConfig seq");
        assert_eq_range(&mut r, &m, fx_dst, 0x60, "SendConfig dst");
    }

    // SndSpu_SetReverbMode across all mapped modes + unmapped fallback
    for mode in [0u32, 1, 5, 10, 20, 30, 40, 50, 100, 110, 120, 3] {
        call_r(&mut r, 0x002d_d188, &[mode as u64, 0x55, 0x44]);
        libsnd_voice::snd_spu_set_reverb_mode(&mut m, mode, 0x55, 0x44);
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xabc, 8, "SetReverbMode iop");
        assert_eq_range(&mut r, &m, shared_ptr, 0x10, "SetReverbMode shared");
    }

    // SndFxBus_Apply across all flag combinations, modes, and flag37 = 0/1
    for (flag37, flags, mode) in [
        (0u8, 0x70u32, 1i32),
        (0, 0x70, 2),
        (0, 0x70, 0),
        (1, 0x10, 1),
        (0, 0x40, 20),
    ] {
        w8_both(&mut r, &mut m, G_SND + 0x37, flag37);
        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, FN_FXBUS_APPLY, &[flags as u64, mode as u64]);
        libsnd_voice::snd_fxbus_apply(&mut m, &mut cb, flags, mode);
        assert_eq!(st.borrow().log, cb.log, "FxBusApply f37={flag37} fl={flags:#x} m={mode}");
        assert_eq_range(&mut r, &m, G_SOFTMIX, 0x20, "FxBusApply softmix");
        assert_eq_range(&mut r, &m, shared_ptr, 0x10, "FxBusApply shared");
        assert_eq_range(&mut r, &m, fx_dst, 0x60, "FxBusApply dst");
    }

    // SndFxBus_Configure (gSnd+0x1d8 == 0 and == 1)
    w32_both(&mut r, &mut m, G_SND + 0x248, 2);
    for active in [0u8, 1] {
        w8_both(&mut r, &mut m, G_SND + 0x1d8, active);
        st.borrow_mut().log.clear();
        cb.log.clear();
        let o = call_r(&mut r, 0x002d_d388, &[0x70]);
        let g = libsnd_voice::snd_fxbus_configure(&mut m, &mut cb, 0x70);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.log, "FxBusConfigure active={active}");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xac0, 0x14, "FxBusConfigure iop");
    }

    // SndIop_SetFxLevel (shared != 0 and shared == 0)
    let o1 = call_r(&mut r, 0x002d_d3f0, &[0, 0x73]);
    let g1 = libsnd_voice::snd_iop_set_fx_level(&mut m, 0, 0x73);
    assert_eq!(o1, g1);
    assert_eq_range(&mut r, &m, shared_ptr, 0x10, "SetFxLevel non-null");

    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, 0);
    let o2 = call_r(&mut r, 0x002d_d3f0, &[0, 0x33]);
    let g2 = libsnd_voice::snd_iop_set_fx_level(&mut m, 0, 0x33);
    assert_eq!(o2, g2);
    let _ = G_SPU_REV_SIZES;
}
