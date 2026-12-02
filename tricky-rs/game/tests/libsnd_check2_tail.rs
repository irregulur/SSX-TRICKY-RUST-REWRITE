//! Bit-for-bit R5900 runner tests for row `X3b` (`libsnd_check2.rs`, final 16 non-SpeechLib `lib-snd` functions).
//!
//! Run with:
//! `TRICKY_ELF=... cargo test --manifest-path tricky-rs/game/Cargo.toml --release --test libsnd_check2_tail`

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::libsnd_check::*;
use tricky_game::libsnd_check2::*;
use tricky_game::libsnd_dsp::SndMem;

const FN_SND_HANDLE_GET_STATE: u32 = 0x002d_2c10;
const FN_SND_HANDLE_SET_PAN: u32 = 0x002d_3480;
const FN_SND_VOICE_VALIDATE: u32 = 0x002d_50f0;
const FN_SND_SOUND_PARSE_HEADER: u32 = 0x002d_60b0;
const FN_SND_HANDLE_SET_BEND: u32 = 0x002d_6a18;
const FN_SND_HANDLE_RELEASE: u32 = 0x002d_fda0;
const FN_SND_PT_NEXT_TAG: u32 = 0x002d_ffe8;
const FN_SND_MT_PULL_STREAM: u32 = 0x002e_17d0;
const FN_SND_FX_PCM_OUT_PULL: u32 = 0x002e_39d0;
const FN_SND_FLOAT_TO_PCM16: u32 = 0x002e_3a5c;
const FN_MATH_UMUL64: u32 = 0x002d_efe8;
const FN_MATH_UDIV64: u32 = 0x002d_f100;
const FN_SND_PT_READ_BE: u32 = 0x002e_5528;
const FN_MEMSET_2FB468: u32 = 0x002f_b468;

const FAKE_FX_PULL: u32 = 0x002f_0200;
const FAKE_PREV_FX: u32 = 0x002f_0210;

struct TestMem {
    bytes: BTreeMap<u32, u8>,
}

impl TestMem {
    fn from_runner(r: &mut Runner, ranges: &[(u32, usize)]) -> Self {
        let mut bytes = BTreeMap::new();
        for &(base, len) in ranges {
            let mut buf = vec![0u8; len];
            r.mem.read(base, &mut buf).unwrap();
            for (i, b) in buf.into_iter().enumerate() {
                bytes.insert(base + i as u32, b);
            }
        }
        Self { bytes }
    }

    fn write_both(m: &mut Self, r: &mut Runner, addr: u32, data: &[u8]) {
        r.mem.write(addr, data).unwrap();
        for (i, &b) in data.iter().enumerate() {
            m.bytes.insert(addr + i as u32, b);
        }
    }

    fn w32_both(m: &mut Self, r: &mut Runner, addr: u32, v: u32) {
        Self::write_both(m, r, addr, &v.to_le_bytes());
    }

    fn w16_both(m: &mut Self, r: &mut Runner, addr: u32, v: u16) {
        Self::write_both(m, r, addr, &v.to_le_bytes());
    }

    fn w8_both(m: &mut Self, r: &mut Runner, addr: u32, v: u8) {
        Self::write_both(m, r, addr, &[v]);
    }

    fn assert_eq_range(&self, r: &mut Runner, base: u32, len: usize, label: &str) {
        let mut orig = vec![0u8; len];
        r.mem.read(base, &mut orig).unwrap();
        let ours: Vec<u8> = (0..len).map(|i| self.r8(base + i as u32)).collect();
        if ours != orig {
            for i in 0..len {
                if ours[i] != orig[i] {
                    panic!(
                        "{label}: mismatch at {:#x} (+{:#x}): rust={:#04x} orig={:#04x}",
                        base + i as u32,
                        i,
                        ours[i],
                        orig[i]
                    );
                }
            }
        }
    }
}

impl SndMem for TestMem {
    fn r8(&self, addr: u32) -> u8 {
        self.bytes.get(&addr).copied().unwrap_or(0)
    }
    fn w8(&mut self, addr: u32, v: u8) {
        self.bytes.insert(addr, v);
    }
}

fn call_orig(r: &mut Runner, addr: u32, args: &[u32]) -> i32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a as i32 as i64 as u64);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as i32
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CallRec {
    addr: u32,
    a0: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
}

#[derive(Clone)]
struct MockEnv {
    stream_ptr: u32,
    find_req_ret: u32,
    group_voices: Vec<u32>,
    group_idx: usize,
    alloc_cursor: u32,
    mt_packets: Vec<(u32, u32)>, // (pkt_ptr, pkt_samples)
    mt_pkt_idx: usize,
    prev_fx_ret: i32,
    log: Vec<CallRec>,
}

impl Default for MockEnv {
    fn default() -> Self {
        Self {
            stream_ptr: 0,
            find_req_ret: 0,
            group_voices: Vec::new(),
            group_idx: 0,
            alloc_cursor: 0,
            mt_packets: Vec::new(),
            mt_pkt_idx: 0,
            prev_fx_ret: 0,
            log: Vec::new(),
        }
    }
}

fn dispatch_mock(
    env: &mut MockEnv,
    read_u8: &mut dyn FnMut(u32) -> u8,
    write_u8: &mut dyn FnMut(u32, u8),
    read_u32: &mut dyn FnMut(u32) -> u32,
    write_u32: &mut dyn FnMut(u32, u32),
    addr: u32,
    a0: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
) -> i32 {
    let mut rec = CallRec { addr, a0, a1, a2, a3, t0 };
    let ret = match addr {
        FN_SND_STREAM_GET => env.stream_ptr as i32,
        FN_SND_STREAM_FIND_REQ => env.find_req_ret as i32,
        FN_SND_VOICE_NEXT_IN_GROUP => {
            rec.a1 = 0; // stack iter pointer
            if env.group_idx < env.group_voices.len() {
                let v = env.group_voices[env.group_idx];
                env.group_idx += 1;
                write_u32(a1, v);
                1
            } else {
                0
            }
        }
        FN_SND_VOICE_CALC_VOL
        | FN_SND_VOICE_UPDATE_VOL
        | FN_SND_VOICE_CALC_PITCH
        | FN_SND_VOICE_UPDATE_PITCH
        | FN_SND_VOICE_STOP_CH
        | FN_SND_VOICE_UPDATE_PAN => 0,
        FN_SND_MEM_ALLOC => {
            let p = env.alloc_cursor;
            env.alloc_cursor = (env.alloc_cursor + a0 + 15) & !15;
            p as i32
        }
        FN_SND_MEM_COPY => {
            for i in 0..a2 {
                let b = read_u8(a1 + i);
                write_u8(a0 + i, b);
            }
            0
        }
        FN_SND_SV_CONSUME => 0,
        FN_SND_SV_GET_PACKET => {
            rec.a3 = 0; // stack flag pointer
            if env.mt_pkt_idx < env.mt_packets.len() {
                let (pkt, nsamp) = env.mt_packets[env.mt_pkt_idx];
                env.mt_pkt_idx += 1;
                write_u32(a2, nsamp);
                pkt as i32
            } else {
                write_u32(a2, 0);
                0
            }
        }
        FN_MT_INIT_DECODER | FN_MT_DECODE_FRAME => 0,
        FAKE_FX_PULL => {
            // Write simple marker into dst (a3) for `a1` samples
            for i in 0..a1 {
                let v = ((i * 3 + 7) & 0xff) as u8;
                write_u8(a3 + i * 2, v);
                write_u8(a3 + i * 2 + 1, 0x11);
            }
            a1 as i32
        }
        FAKE_PREV_FX => {
            let _ = read_u32(a0);
            env.prev_fx_ret
        }
        _ => panic!("unhandled mock {addr:#x}"),
    };
    env.log.push(rec);
    ret
}

struct RustCb {
    env: MockEnv,
    scratch_cursor: u32,
}

impl CheckCb<TestMem> for RustCb {
    fn call(&mut self, mem: &mut TestMem, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32, t0: u32) -> i32 {
        if addr == FN_SND_PLAY_PARAMS_DEFAULTS {
            tricky_game::libsnd_streamvoice::snd_play_params_set_defaults(mem, a0);
            return 0;
        }
        let m_ptr = mem as *mut TestMem;
        dispatch_mock(
            &mut self.env,
            &mut |p| unsafe { (*m_ptr).r8(p) },
            &mut |p, v| unsafe { (*m_ptr).w8(p, v) },
            &mut |p| unsafe { (*m_ptr).r32(p) },
            &mut |p, v| unsafe { (*m_ptr).w32(p, v) },
            addr,
            a0,
            a1,
            a2,
            a3,
            t0,
        )
    }
    fn scratch(&mut self, bytes: u32) -> u32 {
        let p = self.scratch_cursor;
        self.scratch_cursor = (self.scratch_cursor + bytes + 15) & !15;
        p
    }
}

fn install_stubs(r: &mut Runner, env: Rc<RefCell<MockEnv>>) {
    let specs: &[(u32, usize)] = &[
        (FN_SND_STREAM_GET, 1),
        (FN_SND_STREAM_FIND_REQ, 1),
        (FN_SND_VOICE_NEXT_IN_GROUP, 2),
        (FN_SND_VOICE_CALC_VOL, 1),
        (FN_SND_VOICE_UPDATE_VOL, 1),
        (FN_SND_VOICE_CALC_PITCH, 1),
        (FN_SND_VOICE_UPDATE_PITCH, 1),
        (FN_SND_VOICE_STOP_CH, 1),
        (FN_SND_VOICE_UPDATE_PAN, 1),
        (FN_SND_MEM_ALLOC, 1),
        (FN_SND_MEM_COPY, 3),
        (FN_SND_SV_CONSUME, 3),
        (FN_SND_SV_GET_PACKET, 4),
        (FN_MT_INIT_DECODER, 2),
        (FN_MT_DECODE_FRAME, 1),
        (FAKE_FX_PULL, 5),
        (FAKE_PREV_FX, 5),
    ];
    for &(addr, nargs) in specs {
        let env = env.clone();
        r.stub(addr, move |cpu, mem: &mut Mem| {
            let a0 = if nargs >= 1 { cpu.gpr(4) as u32 } else { 0 };
            let a1 = if nargs >= 2 { cpu.gpr(5) as u32 } else { 0 };
            let a2 = if nargs >= 3 { cpu.gpr(6) as u32 } else { 0 };
            let a3 = if nargs >= 4 { cpu.gpr(7) as u32 } else { 0 };
            let t0 = if nargs >= 5 { cpu.gpr(8) as u32 } else { 0 };
            let m_ptr = mem as *mut Mem;
            let ret = dispatch_mock(
                &mut env.borrow_mut(),
                &mut |p| {
                    let mut b = [0u8; 1];
                    unsafe { (*m_ptr).read(p, &mut b).unwrap() };
                    b[0]
                },
                &mut |p, v| unsafe { (*m_ptr).write_u8(p, v) },
                &mut |p| unsafe { (*m_ptr).read_u32(p) },
                &mut |p, v| unsafe { (*m_ptr).write_u32(p, v) },
                addr,
                a0,
                a1,
                a2,
                a3,
                t0,
            );
            cpu.set_gpr(2, ret as i64 as u64);
        });
    }
}

#[test]
fn snd_handle_and_validate_functions_match_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(FN_SND_VOICE_VALIDATE);
    r.allow(FN_MATH_UMUL64);
    r.allow(FN_MATH_UDIV64);
    r.allow(0x002f_5480); // __muldi3

    let orig_env = Rc::new(RefCell::new(MockEnv::default()));
    install_stubs(&mut r, orig_env.clone());

    let voices = r.mem.alloc(4 * 0x88);
    let env_tbl = r.mem.alloc(0x40);
    let stream = r.mem.alloc(0x40);
    let reqs = r.mem.alloc(2 * 0x2c);
    let state_out = r.mem.alloc(0x20);
    let rust_scratch = r.mem.alloc(0x200);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_SND, 0x300),
            (voices, 4 * 0x88),
            (env_tbl, 0x40),
            (stream, 0x40),
            (reqs, 2 * 0x2c),
            (state_out, 0x20),
        ],
    );

    TestMem::w16_both(&mut m, &mut r, G_SND + 0x1e0, 4);
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x240, voices);

    // Voice 1 valid (handle = 0x0501), voice 2 inactive, voice 3 valid (handle = 0x0703)
    let v1 = voices + 0x88;
    TestMem::w32_both(&mut m, &mut r, v1, 0x0501);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x65, 1);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x38, 0x0020_0000);
    TestMem::w16_both(&mut m, &mut r, v1 + 0x84, 0x1000);
    TestMem::w16_both(&mut m, &mut r, v1 + 0x4a, 0x0200);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x2b, 5);
    TestMem::w16_both(&mut m, &mut r, v1 + 0x7e, 12);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x4e, 0);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x4f, 1);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x40, 0x0040_0000);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x68, env_tbl);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 8, 10);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 12, 0);

    let v3 = voices + 3 * 0x88;
    TestMem::w32_both(&mut m, &mut r, v3, 0x0703);
    TestMem::w8_both(&mut m, &mut r, v3 + 0x65, 1);
    TestMem::w8_both(&mut m, &mut r, v3 + 0x4f, 0xff); // -1 -> stops on release!

    // 1. SndVoice_Validate & SndHandle_IsDead
    for &h in &[-1i32, 0x0505, 0x0502, 0x0901, 0x0501] {
        assert_eq!(snd_voice_validate(&m, h), call_orig(&mut r, FN_SND_VOICE_VALIDATE, &[h as u32]));
        assert_eq!(snd_handle_is_dead(&m, h), call_orig(&mut r, FN_SND_HANDLE_IS_DEAD, &[h as u32]));
    }

    // 2. SndHandle_GetState (neg handle, null stream, missing req -> 3, unstarted req -> 0, active req -> 2, queued req -> 1)
    TestMem::w32_both(&mut m, &mut r, stream, reqs);
    TestMem::w16_both(&mut m, &mut r, stream + 0x1c, 44100);
    TestMem::w16_both(&mut m, &mut r, stream + 0x20, 22050);
    TestMem::w32_both(&mut m, &mut r, reqs + 8, 5);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x14, 88200);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x18, 220500);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x1c, 44100);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x2c + 8, 0xffff_ffff);
    for &(h, sp, rp) in &[
        (-1i32, stream, reqs),
        (0x101, 0, reqs),
        (0x101, stream, 0),
        (0x101, stream, reqs + 0x2c),
        (0x101, stream, reqs),
    ] {
        let mut base = MockEnv::default();
        base.stream_ptr = sp;
        base.find_req_ret = rp;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_handle_get_state(&mut m, &mut rcb, h, state_out),
            call_orig(&mut r, FN_SND_HANDLE_GET_STATE, &[h as u32, state_out])
        );
        m.assert_eq_range(&mut r, state_out, 16, "SndHandle_GetState");
    }
    // Also test queued req (state == 1, rate from stream+0x20)
    TestMem::w32_both(&mut m, &mut r, reqs + 0x2c + 8, 2);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x2c + 0x14, 11025);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x2c + 0x18, 44100);
    TestMem::w32_both(&mut m, &mut r, reqs + 0x2c + 0x1c, 22050);
    let mut base = MockEnv::default();
    base.stream_ptr = stream;
    base.find_req_ret = reqs + 0x2c;
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    assert_eq!(
        snd_handle_get_state(&mut m, &mut rcb, 0x201, state_out),
        call_orig(&mut r, FN_SND_HANDLE_GET_STATE, &[0x201, state_out])
    );
    m.assert_eq_range(&mut r, state_out, 16, "SndHandle_GetState queued");

    // 3. SndHandle_Fade, SetVolume, SetPitch, Stop, SetPan, SetPitchBend, Release
    for &(ticks, tgt) in &[(0i32, 80i32), (10, 120)] {
        let mut base = MockEnv::default();
        base.group_voices = vec![1];
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_handle_fade(&mut m, &mut rcb, 0x0501, ticks, tgt),
            call_orig(&mut r, FN_SND_HANDLE_FADE, &[0x0501, ticks as u32, tgt as u32])
        );
        m.assert_eq_range(&mut r, v1, 0x88, "SndHandle_Fade");
    }

    for &vol in &[0x20i32, 0x55] {
        let mut base = MockEnv::default();
        base.group_voices = vec![1];
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_handle_set_volume(&mut m, &mut rcb, 0x0501, vol),
            call_orig(&mut r, FN_SND_HANDLE_SET_VOL, &[0x0501, vol as u32])
        );
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndHandle_SetVolume({vol})");
        m.assert_eq_range(&mut r, v1, 0x88, "SndHandle_SetVolume");
    }

    for &pitch in &[0x1000i32, 0x1234] {
        let mut base = MockEnv::default();
        base.group_voices = vec![1];
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_handle_set_pitch(&mut m, &mut rcb, 0x0501, pitch),
            call_orig(&mut r, FN_SND_HANDLE_SET_PITCH, &[0x0501, pitch as u32])
        );
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndHandle_SetPitch({pitch})");
        m.assert_eq_range(&mut r, v1, 0x88, "SndHandle_SetPitch");
    }

    for &dist in &[-0x5000i32, 0x1234, 0x6000] {
        let mut base = MockEnv::default();
        base.group_voices = vec![1];
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_handle_set_pan(&mut m, &mut rcb, 0x0501, 0x100, dist),
            call_orig(&mut r, FN_SND_HANDLE_SET_PAN, &[0x0501, 0x100, dist as u32])
        );
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndHandle_SetPan({dist})");
        m.assert_eq_range(&mut r, v1, 0x88, "SndHandle_SetPan");
    }

    for &bend in &[5i32, -12] {
        let mut base = MockEnv::default();
        base.group_voices = vec![1];
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_handle_set_pitch_bend(&mut m, &mut rcb, 0x0501, bend),
            call_orig(&mut r, FN_SND_HANDLE_SET_BEND, &[0x0501, bend as u32])
        );
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndHandle_SetPitchBend({bend})");
        m.assert_eq_range(&mut r, v1, 0x88, "SndHandle_SetPitchBend");
    }

    // SndHandle_Release (voice 1 advances to release segment, voice 3 has rel_seg=-1 -> stops)
    let mut base = MockEnv::default();
    base.group_voices = vec![1, 3];
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    assert_eq!(
        snd_handle_release(&mut m, &mut rcb, 0x0501),
        call_orig(&mut r, FN_SND_HANDLE_RELEASE, &[0x0501])
    );
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SndHandle_Release");
    m.assert_eq_range(&mut r, voices, 4 * 0x88, "SndHandle_Release voices");

    // SndHandle_Stop
    let mut base = MockEnv::default();
    base.group_voices = vec![1, 3];
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    assert_eq!(
        snd_handle_stop(&mut m, &mut rcb, 0x0501),
        call_orig(&mut r, FN_SND_HANDLE_STOP, &[0x0501])
    );
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SndHandle_Stop");
}

#[test]
fn pt_parser_and_header_match_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(FN_SND_PT_NEXT_TAG);
    r.allow(FN_SND_PT_READ_BE);
    r.allow(FN_MEMSET_2FB468);
    r.allow(FN_SND_PLAY_PARAMS_DEFAULTS);

    let orig_env = Rc::new(RefCell::new(MockEnv::default()));
    install_stubs(&mut r, orig_env.clone());

    let pt_buf = r.mem.alloc(0x200);
    let iter_buf = r.mem.alloc(0x20);
    let cursor_buf = r.mem.alloc(0x10);
    let layer_out = r.mem.alloc(0xa0);
    let fmt_out = r.mem.alloc(0x10);
    let aux_out = r.mem.alloc(0x80);
    let addrs_out = r.mem.alloc(0x20);
    let alloc_pool = r.mem.alloc(0x200);
    let rust_scratch = r.mem.alloc(0x200);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_SND, 0x300),
            (pt_buf, 0x200),
            (iter_buf, 0x20),
            (cursor_buf, 0x10),
            (layer_out, 0xa0),
            (fmt_out, 0x10),
            (aux_out, 0x80),
            (addrs_out, 0x20),
            (alloc_pool, 0x200),
        ],
    );

    // Seed pan table at G_SND + 0x25c..+0x2a0
    for i in 0..36u32 {
        TestMem::w16_both(&mut m, &mut r, G_SND + 0x25c + i * 2, (i as u16) * 0x100);
    }

    // Build a rich PT stream covering: 0xfc padding, 1/2/3/4-byte BE tags, 0xff extended len, 0x14 callback,
    // high tags (0x80..0xa7), 0xa1 flag remap, 0xfe layer split, and 0xff terminator!
    let pt_bytes: Vec<u8> = vec![
        0x50, 0x54, 0x00, 0x00, // 4-byte header skipped by ParseHeader
        0xfc, 0xfc,             // padding skipped by NextTag
        0x01, 0x01, 0x80,       // tag 1 (signed -128)
        0x02, 0x01, 0x60,       // tag 2
        0x14, 0x03, 0xaa, 0xbb, 0xcc, // callback tag 0x14
        0x80, 0x01, 0x02,       // loop flag
        0x82, 0x01, 0x02,       // 2 channels
        0x84, 0x02, 0xac, 0x44, // sample rate 44100 (0xac44)
        0x85, 0x03, 0x01, 0x23, 0x45, // num_samples
        0x88, 0x02, 0x01, 0x00, // ch0 offset 0x100
        0x89, 0x02, 0x05, 0x00, // ch1 offset 0x500
        0x8a, 0x04, 0x00, 0x20, 0x00, 0x00, // base addr pointer
        0x98, 0x05, 1, 2, 3, 4, 5, // 5-byte aux blob (allocated via SndMem_Alloc)
        0x9c, 0x02, 0x00, 0x20, // ch0 pan offset
        0x9d, 0x02, 0xff, 0xe0, // ch1 pan offset (-32)
        0xa0, 0x01, 0x0f,       // codec 15
        0xa1, 0x01, 0xc3,       // remap flags (bits 0,1,6,7)
        0xfe,                   // layer separator (has_more=1)
        0xfd,                   // bare tag
        0x84, 0xff, 0x00, 0x00, 0x00, 0x02, 0x56, 0x22, // 0xff extended 4-byte length!
        0xff,                   // end
    ];
    TestMem::write_both(&mut m, &mut r, pt_buf, &pt_bytes);

    // 1. Direct SndPT_NextTag walk over the whole stream
    TestMem::w32_both(&mut m, &mut r, iter_buf, pt_buf + 4);
    loop {
        let r_rust = snd_pt_next_tag(&mut m, iter_buf);
        let r_orig = call_orig(&mut r, FN_SND_PT_NEXT_TAG, &[iter_buf]);
        assert_eq!(r_rust, r_orig, "SndPT_NextTag ret");
        m.assert_eq_range(&mut r, iter_buf, 0x14, "SndPT_NextTag iter");
        if r_rust == 0 {
            break;
        }
    }

    // 2. SND_ParsePTLayer (layer 1 stops at 0xfe returning 1; layer 2 stops at 0xff returning 0)
    TestMem::w32_both(&mut m, &mut r, cursor_buf, pt_buf + 4);
    for layer in 0..2 {
        TestMem::write_both(&mut m, &mut r, layer_out, &vec![0x5au8; 0x90]);
        let r_rust = snd_parse_pt_layer(&mut m, cursor_buf, layer_out);
        let r_orig = call_orig(&mut r, FN_SND_PARSE_PT_LAYER, &[cursor_buf, layer_out]);
        assert_eq!(r_rust, r_orig, "SND_ParsePTLayer layer {layer} ret");
        m.assert_eq_range(&mut r, cursor_buf, 4, "SND_ParsePTLayer cursor");
        m.assert_eq_range(&mut r, layer_out, 0x90, &format!("SND_ParsePTLayer layer {layer}"));
    }

    // 3. SndSound_ParseHeader (exercises bank_base add for flags&4, s7 relocation, SndMem_Alloc blob, pan table)
    let mut base = MockEnv::default();
    base.alloc_cursor = alloc_pool;
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    snd_sound_parse_header(&mut m, &mut rcb, 0x0010_0000, pt_buf, fmt_out, aux_out, addrs_out);
    call_orig(&mut r, FN_SND_SOUND_PARSE_HEADER, &[0x0010_0000, pt_buf, fmt_out, aux_out, addrs_out]);
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SndSound_ParseHeader calls");
    m.assert_eq_range(&mut r, fmt_out, 4, "SndSound_ParseHeader fmt");
    m.assert_eq_range(&mut r, aux_out, 0x68, "SndSound_ParseHeader aux");
    m.assert_eq_range(&mut r, addrs_out, 0x1c, "SndSound_ParseHeader addrs");
    m.assert_eq_range(&mut r, alloc_pool, 16, "SndSound_ParseHeader alloc");
}

#[test]
fn mt_pull_stream_pcm_out_and_float_to_pcm16_match_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(FN_MEMSET_2FB468);
    r.allow(FN_SND_FLOAT_TO_PCM16);

    let orig_env = Rc::new(RefCell::new(MockEnv::default()));
    install_stubs(&mut r, orig_env.clone());

    let mt_ctx = r.mem.alloc(0xd80);
    let pkt1 = r.mem.alloc(0x20);
    let pkt2 = r.mem.alloc(0x20);
    let dst_pcm = r.mem.alloc(0x400);
    let fx_node = r.mem.alloc(0x40);
    let prev_node = r.mem.alloc(0x40);
    let src_floats = r.mem.alloc(0x100);
    let rust_scratch = r.mem.alloc(0x200);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (mt_ctx, 0xd80),
            (pkt1, 0x20),
            (pkt2, 0x20),
            (dst_pcm, 0x400),
            (fx_node, 0x40),
            (prev_node, 0x40),
            (src_floats, 0x100),
        ],
    );

    // 1. Snd_FloatToPcm16 (counts 5, 7, 8 — exercises tail 1..3 + 4-wide loop + clamp ±32768/32767)
    let fvals: [f32; 8] = [-50000.0, -32768.0, -123.7, -0.5, 0.0, 42.9, 32767.0, 99999.5];
    for (i, &f) in fvals.iter().enumerate() {
        TestMem::w32_both(&mut m, &mut r, src_floats + (i as u32) * 4, f.to_bits());
    }
    for &cnt in &[5i32, 7, 8] {
        TestMem::write_both(&mut m, &mut r, dst_pcm, &vec![0xaau8; 32]);
        snd_float_to_pcm16(&mut m, cnt, src_floats, dst_pcm);
        call_orig(&mut r, FN_SND_FLOAT_TO_PCM16, &[cnt as u32, src_floats, dst_pcm]);
        m.assert_eq_range(&mut r, dst_pcm, 24, &format!("Snd_FloatToPcm16({cnt})"));
    }

    // 2. SndFx_PcmOut_Pull (null prev, prev returns <=0, prev returns >0)
    TestMem::w32_both(&mut m, &mut r, prev_node + 4, FAKE_PREV_FX);
    TestMem::w16_both(&mut m, &mut r, fx_node + 0xe, 7);
    for &(prev_p, prev_ret) in &[(0u32, 0i32), (prev_node, 0), (prev_node, 8)] {
        TestMem::w32_both(&mut m, &mut r, fx_node, prev_p);
        TestMem::write_both(&mut m, &mut r, dst_pcm, &vec![0x33u8; 32]);
        let mut base = MockEnv::default();
        base.prev_fx_ret = prev_ret;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_fx_pcm_out_pull(&mut m, &mut rcb, fx_node, 8, src_floats, dst_pcm),
            call_orig(&mut r, FN_SND_FX_PCM_OUT_PULL, &[fx_node, 8, src_floats, dst_pcm])
        );
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndFx_PcmOut_Pull");
        m.assert_eq_range(&mut r, dst_pcm, 16, "SndFx_PcmOut_Pull dst");
    }

    // 3. SndMt_PullStream:
    //    - consumes previous 0x40 samples
    //    - fetches pkt1 (hdr byte 1 -> MtInitDecoder), decodes frame (0x1b0), pulls 0x100
    //    - fetches pkt2 (hdr byte 0 -> inline bitstream init), pulls 0x80
    //    - third packet returns 0 -> zero-fills remainder!
    TestMem::w8_both(&mut m, &mut r, pkt1, 1);
    TestMem::w8_both(&mut m, &mut r, pkt2, 0);
    TestMem::w8_both(&mut m, &mut r, pkt2 + 1, 0x5a);
    TestMem::w32_both(&mut m, &mut r, mt_ctx + 0xd54, FAKE_FX_PULL);
    TestMem::w32_both(&mut m, &mut r, mt_ctx + 0xd68, 0x0088_0001);
    TestMem::w32_both(&mut m, &mut r, mt_ctx + 0xd6c, 0x40);
    TestMem::w8_both(&mut m, &mut r, mt_ctx + 0xd74, 1);
    TestMem::write_both(&mut m, &mut r, dst_pcm, &vec![0x77u8; 0x400]);

    let mut base = MockEnv::default();
    base.mt_packets = vec![(pkt1, 0x100), (pkt2, 0x80)];
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    let r_rust = snd_mt_pull_stream(&mut m, &mut rcb, mt_ctx, 0x1c0, 0, dst_pcm);
    let r_orig = call_orig(&mut r, FN_SND_MT_PULL_STREAM, &[mt_ctx, 0x1c0, 0, dst_pcm]);
    assert_eq!(r_rust, r_orig, "SndMt_PullStream ret");
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SndMt_PullStream calls");
    m.assert_eq_range(&mut r, mt_ctx + 0x10, 0x10, "SndMt_PullStream decoder hdr");
    m.assert_eq_range(&mut r, mt_ctx + 0xd60, 0x18, "SndMt_PullStream state");
    m.assert_eq_range(&mut r, dst_pcm, 0x380, "SndMt_PullStream dst");
}
