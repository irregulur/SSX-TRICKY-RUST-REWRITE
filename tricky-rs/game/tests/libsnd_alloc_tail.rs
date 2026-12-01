//! Runner checks for row G10z5: 18 `lib-snd` voice allocator, playback, pan-table, handle & FX-bus functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_alloc::{
    self, AllocCall, FN_SNDHANDLE_IS_DEAD, FN_SNDHANDLE_SET_FX_SEND, FN_SNDHANDLE_STOP,
    FN_SNDLAYER_RUN_CALLBACKS, FN_SNDVOICE_CALC_PITCH_MULT, FN_SNDVOICE_VALIDATE,
    FN_SND_MIDI_PAN_TO_PAN, FN_SND_PARSE_PT_LAYER, FN_SND_RAND, FN_SND_RAND_RANGE,
    G_PAN_CURVE_TABLE, G_VOICE_GROUP_SEQ, G_VOICE_PICKED, G_VOICE_SEQ,
};
use tricky_game::libsnd_dsp::{FxCall, SndMem, FN_SND_MEM_COPY};
use tricky_game::libsnd_iop::{
    IopCall, FN_SND_GET_PAN_LEVELS, FN_SOFTVOICE_GET_POSITION, FN_SOFTVOICE_SET_PLAYING,
    FN_SOFTVOICE_START,
};
use tricky_game::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use tricky_game::libsnd_streamvoice::G_SND;
use tricky_game::libsnd_voice::{
    FN_SOFTREVERB_FREE_BUFFERS, FN_SOFTREVERB_SETUP, FN_SOFTVOICE_SET_DISTORTION,
    FN_SOFTVOICE_SET_FIR_HZ, FN_SOFTVOICE_SET_FX_A, FN_SOFTVOICE_SET_FX_SEND,
    FN_SOFTVOICE_SET_LOWPASS, FN_SOFTVOICE_SET_PITCH, FN_SOFTVOICE_SET_VOLUME, G_SND_FX_CFG,
    G_SND_PAN_TABLE,
};
use tricky_game::libsnd_xfer::{FN_SOFTVOICE_ADD_FX, FN_SOFTVOICE_REMOVE_FX, G_SND_IOP};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x3_0000;
const PAN_SCRATCH: u32 = HEAP_BASE + 0x2e000;
const ALLOC_SCRATCH: u32 = HEAP_BASE + 0x2f000;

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
    rand_seq: u32,
    pt_layers: Vec<[u8; 0x90]>,
    pt_idx: usize,
    dead_handles: Vec<u32>,
}

impl EnvState {
    fn reset(&mut self) {
        self.log.clear();
        self.rand_seq = 17;
        self.pt_idx = 0;
        self.dead_handles.clear();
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

fn validate_handle_impl(read_byte: &mut dyn FnMut(u32) -> u8, h: u32) -> i32 {
    if (h as i32) < 0 {
        return -7;
    }
    let r32 = |rd: &mut dyn FnMut(u32) -> u8, a: u32| -> u32 {
        u32::from_le_bytes([rd(a), rd(a + 1), rd(a + 2), rd(a + 3)])
    };
    let idx = (h & 0xff) as i32;
    let voices = r32(read_byte, G_SND + 0x240);
    let vrec = voices + (idx as u32) * 0x88;
    if r32(read_byte, vrec) == h && read_byte(vrec + 0x65) != 0 {
        idx
    } else {
        -7
    }
}

impl FxCall<DualMem> for RustCb {
    fn call(&mut self, mem: &mut DualMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_SND_GET_PAN_LEVELS => {
                libsnd_alloc::snd_get_pan_levels(mem, a0, a1 as u32);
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
            FN_SNDVOICE_VALIDATE => {
                let rc = validate_handle_impl(&mut |a| mem.r8(a), a0);
                self.st.log.push(vec![target, a0, rc as u32]);
                rc
            }
            FN_SNDHANDLE_IS_DEAD => {
                let dead = if self.st.dead_handles.contains(&a0) { 1 } else { 0 };
                self.st.log.push(vec![target, a0, dead as u32]);
                dead
            }
            FN_SND_RAND_RANGE => {
                let range = a0 as i32;
                let r = (self.st.rand_seq as i32) % (range.abs().max(1));
                self.st.rand_seq = self.st.rand_seq.wrapping_add(13);
                self.st.log.push(vec![target, a0, r as u32]);
                r
            }
            FN_SND_RAND => {
                let r = self.st.rand_seq.wrapping_mul(1103515245).wrapping_add(12345);
                self.st.rand_seq = self.st.rand_seq.wrapping_add(29);
                self.st.log.push(vec![target, r]);
                r as i32
            }
            FN_SND_MIDI_PAN_TO_PAN => {
                let p = ((a0 & 0x7f) << 9) & 0xffff;
                self.st.log.push(vec![target, a0, p]);
                p as i32
            }
            FN_SNDVOICE_CALC_PITCH_MULT => {
                let voices = mem.r32(G_SND + 0x240);
                let vrec = voices + a0 * 0x88;
                mem.w16(vrec + 0x86, 0x1000);
                self.st.log.push(vec![target, a0]);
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
            FN_SNDLAYER_RUN_CALLBACKS => {
                let tag = mem.r16(a0 + 0x56) as u32;
                self.st.log.push(vec![target, tag, a1 as u32]);
                0
            }
            FN_SOFTVOICE_GET_POSITION => {
                self.st.log.push(vec![target, a0]);
                (0x100 + a0 * 11) as i32
            }
            _ => {
                self.st.log.push(vec![target, a0, a1 as u32, a2, a3]);
                0
            }
        }
    }
}

impl IopCall<DualMem> for RustCb {
    fn softvoice_start(
        &mut self,
        _mem: &mut DualMem,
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
    fn sif_call_rpc(&mut self, _: &mut DualMem, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32) -> i32 {
        0
    }
    fn softmix_init(&mut self, _: &mut DualMem, _: u32, _: u8, _: u8, _: u32) {}
    fn sif_load_module(&mut self, _: &mut DualMem, _: &[u8], _: u32, _: u32) -> i32 {
        0
    }
    fn dts_get_work_size(&mut self, _: &mut DualMem, _: u32, _: u32, _: u32) -> (u32, u32) {
        (0, 0)
    }
    fn pan_scratch(&self) -> u32 {
        PAN_SCRATCH
    }
}

impl AllocCall<DualMem> for RustCb {
    fn alloc_scratch(&self) -> u32 {
        ALLOC_SCRATCH
    }
}

fn new_runner() -> (Runner, Rc<RefCell<EnvState>>) {
    let mut r = Runner::from_env().expect("TRICKY_ELF");
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();

    // Allow internal lib-snd functions already ported/part of G10z5
    for &a in &[
        0x002d_35f8, // SND_ApplyFxBusLevels
        0x002d_4ab0, // SndVoice_IsPicked
        0x002d_4ae8, // SndVoice_Alloc
        0x002d_4f58, // SndVoice_Release
        0x002d_5148, // SndVoice_CalcVolume
        0x002d_5350, // SndVoice_NextInGroup
        0x002d_5960, // SndVoice_NextGroupId
        0x002d_59d8, // SndVoice_PlayLayer
        0x002d_65f0, // Snd_PanCurve
        0x002d_68a8, // SND_GetPanLevels
        0x002d_ace0, // SND_GetVoiceRange
        0x002d_c4e8, // SndVoice_UpdatePitch
        0x002d_c6f0, // SndVoice_UpdateFxSend
        0x002d_c8e8, // SndVoice_UpdateVolume
        0x002d_cc88, // SndVoice_SetFxA
        0x002d_cd40, // SndVoice_SetDistortion
        0x002d_cdf0, // SndVoice_SetLowpassHz
        0x002d_ced0, // SndVoice_SetFirHz
        0x002d_d0d0, // SndFxBus_SendConfig
        0x002d_d188, // SndSpu_SetReverbMode
        0x002d_d278, // SndFxBus_Apply
        0x002d_d388, // SndFxBus_Configure
        0x002d_d3f0, // SndIop_SetFxLevel
        0x002d_d408, // SndPan_ApplyQuadrantSigns
        0x002d_d560, // SndVoice_UpdatePan
        0x002d_d9c8, // SndVoice_Start
        0x002d_de08, // SndVoice_GetPosition
        0x002d_eb38, // SndVoice_AddFx
        0x002d_ebf8, // SndVoice_RemoveFx
        0x002d_ef00, // SndSpeaker_NextMask
        0x002d_fef0, // SndVoice_CalcFxSend
        0x002f_5480, // __muldi3
        0x002f_54e8, // __udivdi3
    ] {
        r.allow(a);
    }

    let st = Rc::new(RefCell::new(EnvState::default()));
    st.borrow_mut().reset();

    let generic: &[(u32, usize)] = &[
        (FN_SND_LOCK, 0),
        (FN_SND_UNLOCK, 0),
        (FN_SNDHANDLE_STOP, 1),
        (FN_SNDHANDLE_SET_FX_SEND, 3),
        (FN_SOFTVOICE_SET_VOLUME, 3),
        (FN_SOFTVOICE_SET_PITCH, 2),
        (FN_SOFTVOICE_SET_FX_SEND, 2),
        (FN_SOFTVOICE_SET_FX_A, 2),
        (FN_SOFTVOICE_SET_DISTORTION, 2),
        (FN_SOFTVOICE_SET_FIR_HZ, 2),
        (FN_SOFTVOICE_SET_PLAYING, 1),
        (FN_SOFTVOICE_ADD_FX, 3),
        (FN_SOFTVOICE_REMOVE_FX, 2),
        (FN_SOFTREVERB_SETUP, 2),
        (FN_SOFTREVERB_FREE_BUFFERS, 0),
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
            s.borrow_mut().log.push(vec![
                FN_SOFTVOICE_SET_LOWPASS,
                c.gpr(4) as u32,
                c.fpr[12],
                0,
                0,
            ]);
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
        r.stub(FN_SNDVOICE_VALIDATE, move |c, m| {
            let h = c.gpr(4) as u32;
            let rc = validate_handle_impl(
                &mut |a| {
                    let mut b = [0u8; 1];
                    m.read(a, &mut b).unwrap();
                    b[0]
                },
                h,
            );
            s.borrow_mut()
                .log
                .push(vec![FN_SNDVOICE_VALIDATE, h, rc as u32]);
            c.set_gpr(2, rc as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDHANDLE_IS_DEAD, move |c, _| {
            let h = c.gpr(4) as u32;
            let mut st = s.borrow_mut();
            let dead = if st.dead_handles.contains(&h) { 1 } else { 0 };
            st.log.push(vec![FN_SNDHANDLE_IS_DEAD, h, dead as u32]);
            c.set_gpr(2, dead as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_RAND_RANGE, move |c, _| {
            let a0 = c.gpr(4) as u32;
            let range = a0 as i32;
            let mut st = s.borrow_mut();
            let rv = (st.rand_seq as i32) % (range.abs().max(1));
            st.rand_seq = st.rand_seq.wrapping_add(13);
            st.log.push(vec![FN_SND_RAND_RANGE, a0, rv as u32]);
            c.set_gpr(2, rv as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_RAND, move |c, _| {
            let mut st = s.borrow_mut();
            let rv = st.rand_seq.wrapping_mul(1103515245).wrapping_add(12345);
            st.rand_seq = st.rand_seq.wrapping_add(29);
            st.log.push(vec![FN_SND_RAND, rv]);
            c.set_gpr(2, rv as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SND_MIDI_PAN_TO_PAN, move |c, _| {
            let a0 = c.gpr(4) as u32;
            let p = ((a0 & 0x7f) << 9) & 0xffff;
            s.borrow_mut().log.push(vec![FN_SND_MIDI_PAN_TO_PAN, a0, p]);
            c.set_gpr(2, p as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDVOICE_CALC_PITCH_MULT, move |c, m| {
            let a0 = c.gpr(4) as u32;
            let mut vb = [0u8; 4];
            m.read(G_SND + 0x240, &mut vb).unwrap();
            let voices = u32::from_le_bytes(vb);
            m.write(voices + a0 * 0x88 + 0x86, &0x1000u16.to_le_bytes())
                .unwrap();
            s.borrow_mut()
                .log
                .push(vec![FN_SNDVOICE_CALC_PITCH_MULT, a0]);
            c.set_gpr(2, 0);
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
            st.log
                .push(vec![FN_SND_PARSE_PT_LAYER, idx as u32, more as u32]);
            c.set_gpr(2, more as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SNDLAYER_RUN_CALLBACKS, move |c, m| {
            let a0 = c.gpr(4) as u32;
            let a1 = c.gpr(5) as u32;
            let mut b = [0u8; 2];
            m.read(a0 + 0x56, &mut b).unwrap();
            let tag = u16::from_le_bytes(b) as u32;
            s.borrow_mut()
                .log
                .push(vec![FN_SNDLAYER_RUN_CALLBACKS, tag, a1]);
            c.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_GET_POSITION, move |c, _| {
            let a0 = c.gpr(4) as u32;
            s.borrow_mut()
                .log
                .push(vec![FN_SOFTVOICE_GET_POSITION, a0]);
            c.set_gpr(2, (0x100 + a0 * 11) as u64);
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

    (r, st)
}

fn make_layer(
    vel_lo: i8,
    vel_hi: i8,
    key_lo: i8,
    key_hi: i8,
    nch: i8,
    rate: u16,
    env_ptr: u32,
    saddr_ptr: u32,
    detune_rand: i16,
    req_flags: u16,
) -> [u8; 0x90] {
    let mut b = [0u8; 0x90];
    b[0..2].copy_from_slice(&detune_rand.to_le_bytes());
    b[3] = nch as u8;
    b[4..6].copy_from_slice(&120i16.to_le_bytes()); // cents
    b[6..8].copy_from_slice(&20i16.to_le_bytes()); // pitch rand
    b[8] = vel_lo as u8;
    b[9] = vel_hi as u8;
    b[10] = key_lo as u8;
    b[11] = key_hi as u8;
    b[0x0c] = 50; // prio
    b[0x0d] = 60; // root key
    b[0x0e] = 2;
    b[0x0f] = 3;
    b[0x10] = 2; // bend range
    b[0x11] = 64; // midi pan
    b[0x12] = 10; // pan rand
    b[0x13] = 1; // codec fmt
    b[0x14] = 110; // layer vol
    b[0x15] = 8; // vol rand
    b[0x16] = 60; // fx send
    b[0x1a] = 10; // env start
    b[0x1b] = 4;
    b[0x1c] = 16; // lfo1 mod
    b[0x1d] = 12; // lfo2 mod
    b[0x1e] = 1; // lfo2 rand enable
    b[0x28..0x2c].copy_from_slice(&env_ptr.to_le_bytes());
    b[0x54..0x56].copy_from_slice(&0x100u16.to_le_bytes());
    b[0x56..0x58].copy_from_slice(&rate.to_le_bytes());
    b[0x58..0x5c].copy_from_slice(&0x1000u32.to_le_bytes()); // sample len
    b[0x60..0x64].copy_from_slice(&0u32.to_le_bytes()); // non-looping
    b[0x64..0x68].copy_from_slice(&saddr_ptr.to_le_bytes());
    b[0x68..0x6c].copy_from_slice(&0x200u32.to_le_bytes());
    b[0x6c..0x70].copy_from_slice(&0x600u32.to_le_bytes());
    b[0x7c..0x7e].copy_from_slice(&req_flags.to_le_bytes());
    b[0x80..0x82].copy_from_slice(&0x4000u16.to_le_bytes());
    b[0x82..0x84].copy_from_slice(&0xc000u16.to_le_bytes());
    b
}

#[test]
fn pan_curve_table_levels_master_fxbus_and_handles() {
    let (mut r, st) = new_runner();
    let mut m = DualMem::new(&mut r);
    let mut cb = RustCb::new();

    // 1. Snd_PanCurve 0x2d65f0
    for x in [0i32, 1, 32, 63, 64, 96, 127] {
        assert_eq!(call_r(&mut r, 0x002d_65f0, &[x as u64]), libsnd_alloc::snd_pan_curve(x));
    }

    // 2 & 3. SND_BuildPanTable 0x2d6618 + SND_GetPanLevels 0x2d68a8 across ch_mode = 1, 2, 3, 4, 5
    // Populate speaker angles via SND_SetDefaultConfig values (already known)
    w16_both(&mut r, &mut m, G_SND + 0x60, 0);
    w16_both(&mut r, &mut m, G_SND + 0x6c, 0x4000);
    w16_both(&mut r, &mut m, G_SND + 0x6e, 0xc000);
    w16_both(&mut r, &mut m, G_SND + 0x78, 0x2aaa);
    w16_both(&mut r, &mut m, G_SND + 0x7a, 0x8000);
    w16_both(&mut r, &mut m, G_SND + 0x7c, 0xd555);
    w16_both(&mut r, &mut m, G_SND + 0x84, 0x2000);
    w16_both(&mut r, &mut m, G_SND + 0x86, 0x6000);
    w16_both(&mut r, &mut m, G_SND + 0x88, 0xa000);
    w16_both(&mut r, &mut m, G_SND + 0x8a, 0xe000);
    w16_both(&mut r, &mut m, G_SND + 0x90, 0);
    w16_both(&mut r, &mut m, G_SND + 0x92, 0x2000);
    w16_both(&mut r, &mut m, G_SND + 0x94, 0x6000);
    w16_both(&mut r, &mut m, G_SND + 0x96, 0xa000);
    w16_both(&mut r, &mut m, G_SND + 0x98, 0xe000);

    let pan_out = HEAP_BASE + 0x100;
    for ch_mode in [1u8, 2, 3, 4, 5] {
        w8_both(&mut r, &mut m, G_SND + 0x3b, ch_mode);
        call_r(&mut r, 0x002d_6618, &[]);
        libsnd_alloc::snd_build_pan_table(&mut m);
        assert_eq_range(&mut r, &m, G_PAN_CURVE_TABLE, 256 * 6, "BuildPanTable");

        for ang in [0u32, 0x2345, 0x7fff, 0xc123, 0xffff] {
            call_r(&mut r, 0x002d_68a8, &[ang as u64, pan_out as u64]);
            libsnd_alloc::snd_get_pan_levels(&mut m, ang, pan_out);
            assert_eq_range(&mut r, &m, pan_out, 12, "GetPanLevels");
        }
    }

    // 4-9. SND_SetMasterVolume, SND_StopAll, SndVoice_CalcVolume, SndHandle_GetTimeLeft, AddFx, RemoveFx, SND_SetFxBus, SND_ApplyFxBusLevels
    let voices_ptr = HEAP_BASE + 0x1000;
    let shared_ptr = HEAP_BASE + 0x4000;
    let fx_dst = HEAP_BASE + 0x5000;
    let lfo_tbl = HEAP_BASE + 0x6000;
    let curve_tbl = HEAP_BASE + 0x6100;
    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, shared_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0xb1c, fx_dst);
    w16_both(&mut r, &mut m, G_SND + 0x1e0, 4);
    w8_both(&mut r, &mut m, G_SND + 0x2c, 2);
    w8_both(&mut r, &mut m, G_SND + 0x2b, 1);
    w8_both(&mut r, &mut m, G_SND + 0x3b, 2);
    w8_both(&mut r, &mut m, G_SND + 0x3d, 0);
    w8_both(&mut r, &mut m, G_SND + 0x1d9, 100);
    for i in 0..128u32 {
        w8_both(&mut r, &mut m, lfo_tbl + i, ((i * 3 + 40) % 127) as u8);
        w8_both(&mut r, &mut m, curve_tbl + i, ((i * 5 + 10) % 127) as u8);
    }
    for hw in 0..8u32 {
        w16_both(&mut r, &mut m, G_SND_PAN_TABLE + hw * 0x14, 0x6000);
        w16_both(&mut r, &mut m, G_SND_PAN_TABLE + hw * 0x14 + 2, 0x5000);
    }

    // Voice 0 (SPU, group 3) + Voice 3 (Soft, group 3)
    for &(idx, mask, grp, lfo, curve, loop_len, pitch_m) in &[
        (0u32, 0x0008u16, 3u8, lfo_tbl, curve_tbl, 0u32, 0x1000u16),
        (1, 0x0008, 0, 0, 0, 100, 0x1000),
        (2, 0x0100, 0, 0, 0, 0, 0x0008), // < 0x11 -> 0x7fff_ffff
        (3, 0x0004, 3, 0, 0, 0, 0x1400),
    ] {
        let vr = voices_ptr + idx * 0x88;
        w32_both(&mut r, &mut m, vr, 0x0100 | idx);
        w16_both(&mut r, &mut m, vr + 4, idx as u16);
        w32_both(&mut r, &mut m, vr + 0x14, 44100);
        w32_both(&mut r, &mut m, vr + 0x18, loop_len);
        w16_both(&mut r, &mut m, vr + 0x20, 44100);
        w8_both(&mut r, &mut m, vr + 0x23, 1);
        w16_both(&mut r, &mut m, vr + 0x24, mask);
        w8_both(&mut r, &mut m, vr + 0x2a, grp);
        w16_both(&mut r, &mut m, vr + 0x3a, 100);
        w16_both(&mut r, &mut m, vr + 0x42, 110);
        w8_both(&mut r, &mut m, vr + 0x48, 120);
        w8_both(&mut r, &mut m, vr + 0x5d, 55);
        w8_both(&mut r, &mut m, vr + 0x63, 7);
        w8_both(&mut r, &mut m, vr + 0x65, 1);
        w16_both(&mut r, &mut m, vr + 0x66, 0x1000);
        w32_both(&mut r, &mut m, vr + 0x6c, curve);
        w32_both(&mut r, &mut m, vr + 0x74, lfo);
        w16_both(&mut r, &mut m, vr + 0x86, pitch_m);
    }
    w32_both(&mut r, &mut m, G_SND_IOP + 0x344, 0x1000);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x50, 0x1200);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x110, 0x200);

    // SND_SetMasterVolume 0x2d2f90 (also covers SndVoice_CalcVolume 0x2d5148)
    st.borrow_mut().reset();
    cb.st.reset();
    assert_eq!(call_r(&mut r, 0x002d_2f90, &[95]), libsnd_alloc::snd_set_master_volume(&mut m, &mut cb, 95));
    assert_eq!(st.borrow().log, cb.st.log, "SetMasterVolume");
    assert_eq_range(&mut r, &m, voices_ptr, 4 * 0x88, "SetMasterVolume voices");
    assert_eq_range(&mut r, &m, shared_ptr, 0x200, "SetMasterVolume shared");

    // SndHandle_GetTimeLeft 0x2d3358 (grouped, looping, slow pitch < 0x11, invalid)
    for h in [0x0100u32, 0x0101, 0x0102, 0xffff_ffff] {
        st.borrow_mut().reset();
        cb.st.reset();
        let o = call_r(&mut r, 0x002d_3358, &[h as u64]);
        let g = libsnd_alloc::snd_handle_get_time_left(&mut m, &mut cb, h);
        assert_eq!(o, g, "GetTimeLeft h={h:#x}");
        assert_eq!(st.borrow().log, cb.st.log, "GetTimeLeft log h={h:#x}");
    }

    // SndHandle_AddFx 0x2d3718 & SndHandle_RemoveFx 0x2d3780 (grouped voice 0+3, invalid)
    for h in [0x0100u32, 0x9999] {
        st.borrow_mut().reset();
        cb.st.reset();
        assert_eq!(call_r(&mut r, 0x002d_3718, &[h as u64, 0x0100_9900]), libsnd_alloc::snd_handle_add_fx(&mut m, &mut cb, h, 0x0100_9900));
        assert_eq!(st.borrow().log, cb.st.log, "AddFx h={h:#x}");

        st.borrow_mut().reset();
        cb.st.reset();
        assert_eq!(call_r(&mut r, 0x002d_3780, &[h as u64, 0x0100_9900]), libsnd_alloc::snd_handle_remove_fx(&mut m, &mut cb, h, 0x0100_9900));
        assert_eq!(st.borrow().log, cb.st.log, "RemoveFx h={h:#x}");
    }

    // SND_SetFxBus 0x2d3548 & SND_ApplyFxBusLevels 0x2d35f8 (active & inactive, mode 0 & 2, bus_flags 0 & 0x70)
    for (active, bfl, mode) in [(0u8, 0u32, 2u32), (1, 0x70, 0), (1, 0x50, 2)] {
        w8_both(&mut r, &mut m, G_SND + 0x1d8, active);
        st.borrow_mut().reset();
        cb.st.reset();
        let o = call_r(&mut r, 0x002d_3548, &[bfl as u64, 88, mode as u64, 0x55, 0x66]);
        let g = libsnd_alloc::snd_set_fx_bus(&mut m, &mut cb, bfl, 88, mode, 0x55, 0x66);
        assert_eq!(o, g);
        assert_eq!(st.borrow().log, cb.st.log, "SetFxBus act={active} bfl={bfl:#x} m={mode}");
        assert_eq_range(&mut r, &m, G_SND_FX_CFG, 0x20, "SetFxBus cfg");
        assert_eq_range(&mut r, &m, shared_ptr, 0x10, "SetFxBus shared");
    }

    // SND_StopAll 0x2d32b8
    st.borrow_mut().reset();
    cb.st.reset();
    call_r(&mut r, 0x002d_32b8, &[]);
    libsnd_alloc::snd_stop_all(&mut m, &mut cb);
    assert_eq!(st.borrow().log, cb.st.log, "StopAll");
}

#[test]
fn voice_alloc_release_groups_play_layer_and_play_layers() {
    let (mut r, st) = new_runner();
    let mut m = DualMem::new(&mut r);
    let mut cb = RustCb::new();

    let voices_ptr = HEAP_BASE + 0x1000;
    let shared_ptr = HEAP_BASE + 0x4000;
    let env_ptr = HEAP_BASE + 0x7000;
    let saddr_ptr = HEAP_BASE + 0x7100;
    let params_ptr = HEAP_BASE + 0x7200;
    let bank_snd = HEAP_BASE + 0x7300;
    let out_h = HEAP_BASE + 0x7400;
    let p_cur = HEAP_BASE + 0x7410;

    w32_both(&mut r, &mut m, G_SND + 0x240, voices_ptr);
    w32_both(&mut r, &mut m, G_SND_IOP + 0x154, shared_ptr);
    w16_both(&mut r, &mut m, G_SND + 0x26, 48000);
    w16_both(&mut r, &mut m, G_SND + 0x28, 32000);
    w8_both(&mut r, &mut m, G_SND + 0x2c, 4); // SPU 0..4
    w8_both(&mut r, &mut m, G_SND + 0x2b, 2); // IOP 4..6
    w16_both(&mut r, &mut m, G_SND + 0x1e0, 8); // Soft 6..8
    w8_both(&mut r, &mut m, G_SND + 0x3b, 2);
    w8_both(&mut r, &mut m, G_SND + 0x3c, 0);
    w8_both(&mut r, &mut m, G_SND + 0x3d, 0);
    w8_both(&mut r, &mut m, G_SND + 0x3f, 2);
    w16_both(&mut r, &mut m, G_SND + 0x40, 0x0028); // SPU mask
    w16_both(&mut r, &mut m, G_SND + 0x42, 0x0024); // Soft mask
    w8_both(&mut r, &mut m, G_SND + 0x1d9, 120);
    w32_both(&mut r, &mut m, G_SND + 0x1e4, 500);
    w16_both(&mut r, &mut m, G_SND + 0x6c, 0x4000);
    w16_both(&mut r, &mut m, G_SND + 0x6e, 0xc000);
    call_r(&mut r, 0x002d_6618, &[]);
    libsnd_alloc::snd_build_pan_table(&mut m);

    // 10-12. SndVoice_IsPicked 0x2d4ab0, SndVoice_Alloc 0x2d4ae8 (free + steal + fail), SndVoice_Release 0x2d4f58
    w32_both(&mut r, &mut m, G_VOICE_SEQ, 0x7fff_ff00); // wraps negative -> 0
    // Set voice 0 free (tick 30), voice 1 active prio 40 (tick 20), voice 2 active prio 20 (tick 10, secondary of 1), voice 3 active prio 101 (unstealable)
    for &(i, st_b, h, par, prio, tick) in &[
        (0u32, 0u8, 0u32, 0xffffu16, 0u8, 30u32),
        (1, 1, 0x0301, 0xffff, 40, 20),
        (2, 1, 0xffff_ffff, 1, 20, 10),
        (3, 1, 0x0303, 0xffff, 101, 5),
    ] {
        let vr = voices_ptr + i * 0x88;
        w32_both(&mut r, &mut m, vr, h);
        w16_both(&mut r, &mut m, vr + 0x28, par);
        w32_both(&mut r, &mut m, vr + 0x2c, tick);
        w8_both(&mut r, &mut m, vr + 0x4c, prio);
        w8_both(&mut r, &mut m, vr + 0x65, st_b);
    }

    // Alloc 2 channels from 0..4: picks free 0 + steals lowest prio 2 (whose parent is 1 -> stops 0x0301), sorts [0, 2]
    st.borrow_mut().reset();
    cb.st.reset();
    let o = call_r(&mut r, 0x002d_4ae8, &[2, 60, out_h as u64, 0, 4]);
    let g = libsnd_alloc::snd_voice_alloc(&mut m, &mut cb, 2, 60, out_h, 0, 4);
    assert_eq!(o, g);
    assert_eq!(st.borrow().log, cb.st.log, "VoiceAlloc 2ch");
    assert_eq_range(&mut r, &m, G_VOICE_SEQ, 0x18, "VoiceAlloc seq+picked");
    assert_eq_range(&mut r, &m, out_h, 4, "VoiceAlloc out_handle");
    assert_eq_range(&mut r, &m, voices_ptr, 4 * 0x88, "VoiceAlloc voices");

    // SndVoice_IsPicked 0x2d4ab0
    for v in [0i32, 1, 2] {
        assert_eq!(
            call_r(&mut r, 0x002d_4ab0, &[v as u64, 2]),
            libsnd_alloc::snd_voice_is_picked(&m, v, 2)
        );
    }

    // Alloc 4 channels from 0..4 fails (-9) because voice 3 has prio 101 (>100)
    assert_eq!(
        call_r(&mut r, 0x002d_4ae8, &[4, 60, out_h as u64, 0, 4]),
        libsnd_alloc::snd_voice_alloc(&mut m, &mut cb, 4, 60, out_h, 0, 4)
    );

    // SndVoice_Release 0x2d4f58: group deferred leader release (state 1 -> 2), then last member releases both!
    let v0 = voices_ptr;
    let v1 = voices_ptr + 0x88;
    w8_both(&mut r, &mut m, v0 + 0x2a, 5);
    w8_both(&mut r, &mut m, v0 + 0x26, 1); // leader
    w8_both(&mut r, &mut m, v0 + 0x65, 1);
    w32_both(&mut r, &mut m, v0, 0x0500);
    w8_both(&mut r, &mut m, v1 + 0x2a, 5);
    w8_both(&mut r, &mut m, v1 + 0x26, 0);
    w8_both(&mut r, &mut m, v1 + 0x65, 1);
    w32_both(&mut r, &mut m, v1, 0x0501);

    // Release leader 0 while member 1 is still active -> leader transitions to state 2
    call_r(&mut r, 0x002d_4f58, &[0]);
    libsnd_alloc::snd_voice_release(&mut m, 0);
    assert_eq_range(&mut r, &m, voices_ptr, 2 * 0x88, "Release deferred leader");

    // Release member 1 -> releases BOTH member 1 and deferred leader 0
    call_r(&mut r, 0x002d_4f58, &[1]);
    libsnd_alloc::snd_voice_release(&mut m, 1);
    assert_eq_range(&mut r, &m, voices_ptr, 2 * 0x88, "Release pair cleanup");

    // SndVoice_NextInGroup 0x2d5350 & SndVoice_NextGroupId 0x2d5960 (wrap 255 -> 1 + clash skip)
    w8_both(&mut r, &mut m, G_VOICE_GROUP_SEQ, 255);
    w8_both(&mut r, &mut m, voices_ptr + 0x65, 1);
    w8_both(&mut r, &mut m, voices_ptr + 0x2a, 1); // clashes with 1 -> picks 2
    let o_gid = call_r(&mut r, 0x002d_5960, &[]);
    let g_gid = libsnd_alloc::snd_voice_next_group_id(&mut m) as i32;
    assert_eq!(o_gid, g_gid);
    assert_eq_range(&mut r, &m, G_VOICE_GROUP_SEQ, 4, "NextGroupId");

    w32_both(&mut r, &mut m, p_cur, 0xffff_ffff);
    assert_eq!(
        call_r(&mut r, 0x002d_5350, &[0, p_cur as u64]),
        libsnd_alloc::snd_voice_next_in_group(&mut m, 0, p_cur)
    );
    assert_eq_range(&mut r, &m, p_cur, 4, "NextInGroup");

    // 13 & 14. SndVoice_PlayLayer 0x2d59d8 + SndSound_PlayLayers 0x2d5e18 (multi-layer group + null check)
    // Clear voices 0..8 to free
    sync_both(&mut r, &mut m, voices_ptr, &vec![0u8; 8 * 0x88]);
    w32_both(&mut r, &mut m, env_ptr, 20);
    w32_both(&mut r, &mut m, env_ptr + 4, 127);
    w32_both(&mut r, &mut m, saddr_ptr, 0x0002_0000);
    // Params struct (0x18 bytes)
    w8_both(&mut r, &mut m, params_ptr, 120); // vol
    w8_both(&mut r, &mut m, params_ptr + 1, 2); // bend_r
    w8_both(&mut r, &mut m, params_ptr + 2, 40); // fx
    w8_both(&mut r, &mut m, params_ptr + 3, 60); // key
    w8_both(&mut r, &mut m, params_ptr + 4, 100); // vel
    w16_both(&mut r, &mut m, params_ptr + 8, 0x1000); // pan
    w16_both(&mut r, &mut m, params_ptr + 0x0a, 0x2000);
    w16_both(&mut r, &mut m, params_ptr + 0x0c, 0x1000);
    w16_both(&mut r, &mut m, params_ptr + 0x0e, 0x1000); // tempo / fx_a
    w16_both(&mut r, &mut m, params_ptr + 0x12, 0); // distort
    w16_both(&mut r, &mut m, params_ptr + 0x14, 8000); // lp_hz
    w16_both(&mut r, &mut m, params_ptr + 0x16, 4000); // fir_hz

    // Null bank_snd -> -8
    assert_eq!(
        call_r(&mut r, 0x002d_5e18, &[0, 0, 1, 2, params_ptr as u64]),
        libsnd_alloc::snd_sound_play_layers(&mut m, &mut cb, 0, 0, 1, 2, params_ptr)
    );

    // 3 PT layers: layer 0 matches (1ch SPU), layer 1 filtered out by vel range, layer 2 matches (2ch SPU)
    let layers = vec![
        make_layer(0, 127, 0, 127, 1, 44100, env_ptr, saddr_ptr, 15, 0x0028),
        make_layer(110, 127, 0, 127, 1, 22050, env_ptr, saddr_ptr, 0, 0x0028), // vel=100 excluded
        make_layer(0, 127, 0, 127, 2, 32000, env_ptr, saddr_ptr, 0, 0x0028),
    ];
    st.borrow_mut().reset();
    st.borrow_mut().pt_layers = layers.clone();
    cb.st.reset();
    cb.st.pt_layers = layers;

    let o_pl = call_r(&mut r, 0x002d_5e18, &[0, bank_snd as u64, 1, 5, params_ptr as u64]);
    let g_pl = libsnd_alloc::snd_sound_play_layers(&mut m, &mut cb, 0, bank_snd, 1, 5, params_ptr);
    assert_eq!(o_pl, g_pl, "PlayLayers return");
    assert_eq!(st.borrow().log, cb.st.log, "PlayLayers log");
    assert_eq_range(&mut r, &m, voices_ptr, 8 * 0x88, "PlayLayers voices");
    assert_eq_range(&mut r, &m, shared_ptr, 0x200, "PlayLayers shared");
    let _ = G_VOICE_PICKED;
}
