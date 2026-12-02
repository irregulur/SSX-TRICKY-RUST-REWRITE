//! Bit-for-bit R5900 runner tests for row `X3a` (`libsnd_check.rs`, 18 functions).
//!
//! Run with:
//! `TRICKY_ELF=... cargo test --manifest-path tricky-rs/game/Cargo.toml --release --test libsnd_check_tail`

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::libsnd_check::*;
use tricky_game::libsnd_dsp::SndMem;

const FN_TIMER_WAIT_TICKS: u32 = 0x002c_fbb0;
const FN_SORT_RADIX16: u32 = 0x002c_fc00;
const FN_SND_RUN_TICKS: u32 = 0x002d_05a0;
const FN_SND_TICK: u32 = 0x002d_0698;
const FN_SND_LOCK: u32 = 0x002d_0908;
const FN_SND_UNLOCK: u32 = 0x002d_0938;
const FN_SND_BANK_REGISTER: u32 = 0x002d_0f98;
const FN_SND_BANK_GET_RES_SIZE: u32 = 0x002d_1428;
const FN_SND_BANK_RELOCATE: u32 = 0x002d_1448;
const FN_SND_BANK_IS_PLAYING: u32 = 0x002d_14d0;
const FN_SND_PLAY_BANK_SOUND: u32 = 0x002d_1718;
const FN_SND_STREAM_ON_DATA: u32 = 0x002d_1e88;
const FN_SND_STREAM_QUEUE: u32 = 0x002d_2728;
const FN_SND_STREAM_GET_STATUS: u32 = 0x002d_2b08;
const FN_SND_STREAM_SET_VOL: u32 = 0x002d_2e10;
const FN_SND_STREAM_FADE_VOL: u32 = 0x002d_2e50;
const FN_SND_STREAM_SET_PITCH: u32 = 0x002d_2f10;
const FN_MEMSET: u32 = 0x002c_c808;

const FAKE_TICK_CB_A: u32 = 0x002f_0100;
const FAKE_TICK_CB_B: u32 = 0x002f_0110;
const FAKE_TICK_HOOK: u32 = 0x002f_0120;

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
    extra: Vec<u32>,
}

#[derive(Clone)]
struct MockEnv {
    ticks: u32,
    spu_alloc_ret: [u32; 2],
    upload_polls_left: u32,
    upload_next_h: u32,
    free_slot: u32,
    bank_check_ok: i32,
    parse_layers_left: u32,
    dead_handle_mask: u32,
    stream_ptr: u32,
    strm_queue_ret: u32,
    sv_queued_samples: u32,
    strm_buffered_bytes: u32,
    find_req_ret: u32,
    sv_next_seq: u32,
    log: Vec<CallRec>,
}

impl Default for MockEnv {
    fn default() -> Self {
        Self {
            ticks: 100,
            spu_alloc_ret: [0x0001_0000, 0x0002_0000],
            upload_polls_left: 0,
            upload_next_h: 10,
            free_slot: 1,
            bank_check_ok: 0,
            parse_layers_left: 2,
            dead_handle_mask: 1,
            stream_ptr: 0,
            strm_queue_ret: 0x0077_0001,
            sv_queued_samples: 0,
            strm_buffered_bytes: 0,
            find_req_ret: 0,
            sv_next_seq: 5,
            log: Vec::new(),
        }
    }
}

fn dispatch_mock(
    env: &mut MockEnv,
    read_u32: &mut dyn FnMut(u32) -> u32,
    write_u32: &mut dyn FnMut(u32, u32),
    addr: u32,
    a0: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
) -> i32 {
    let mut rec = CallRec { addr, a0, a1, a2, a3, t0, extra: Vec::new() };
    let ret = match addr {
        FN_TIMER_GET_TICKS => env.ticks as i32,
        FN_DELAY_THREAD => {
            env.ticks = env.ticks.wrapping_add(1);
            0
        }
        FAKE_TICK_HOOK => {
            // Advance tick counter at G_SND + 0x1e4 like SND_Tick does.
            let c = read_u32(G_SND + 0x1e4).wrapping_add(1);
            write_u32(G_SND + 0x1e4, c);
            0
        }
        FN_SND_NOOP_HOOK | FAKE_TICK_CB_A | FAKE_TICK_CB_B => 0,
        FN_SND_SEMA_LOCK | FN_SND_SEMA_UNLOCK => 0,
        FN_SND_VOICE_CALC_PITCH | FN_SND_VOICE_UPDATE_PITCH | FN_SND_VOICE_CALC_VOL | FN_SND_VOICE_UPDATE_VOL => 0,
        FN_SND_HANDLE_STOP => 0,
        FN_SND_BANK_FIND_FREE => env.free_slot as i32,
        FN_SPU_MEM_ALLOC => {
            if a0 == 0x100 { env.spu_alloc_ret[0] as i32 } else { env.spu_alloc_ret[1] as i32 }
        }
        FN_SPU_MEM_FREE => 0,
        FN_SND_UPLOAD => {
            let h = env.upload_next_h;
            env.upload_next_h += 1;
            env.upload_polls_left = 1;
            h as i32
        }
        FN_SND_IS_UPLOAD_DONE => {
            if env.upload_polls_left > 0 {
                env.upload_polls_left -= 1;
                0
            } else {
                1
            }
        }
        FN_SND_BANK_FIX_LAYERS => {
            rec.extra.push(read_u32(a3));
            rec.a3 = 0; // normalize stack temp addr
            0
        }
        FN_SND_BANK_CHECK => {
            if (a0 as i32) == env.bank_check_ok { 0 } else { -8 }
        }
        FN_SND_BANK_GET_SOUND => {
            if a1 == 0 { a0.wrapping_add(0x40) as i32 } else { 0 }
        }
        FN_SND_PARSE_PT_LAYER => {
            let cur = read_u32(a0);
            rec.extra.push(cur);
            rec.a0 = 0;
            rec.a1 = 0;
            write_u32(a0, cur.wrapping_add(8));
            write_u32(a1, cur);
            if env.parse_layers_left > 0 {
                env.parse_layers_left -= 1;
                if env.parse_layers_left > 0 { 1 } else { 0 }
            } else {
                0
            }
        }
        FN_SND_LAYER_RUN_CBS => {
            rec.extra.push(read_u32(a0));
            rec.a0 = 0;
            0
        }
        FN_SND_MEM_COPY => {
            let mut i = 0u32;
            while i + 4 <= a2 {
                let v = read_u32(a1 + i);
                write_u32(a0 + i, v);
                i += 4;
            }
            0
        }
        FN_SND_HANDLE_IS_DEAD => {
            if (a0 & env.dead_handle_mask) != 0 { 1 } else { 0 }
        }
        FN_SND_SOUND_PLAY_LAYERS => 0x1234,
        FN_SND_STREAM_GET => env.stream_ptr as i32,
        FN_STRM_QUEUE_FILE | FN_STRM_QUEUE_HANDLE => env.strm_queue_ret as i32,
        FN_STRM_RELEASE_PACKET => 0,
        FN_SND_SV_QUEUE_PACKET => {
            // Capture the 64-bit header word[1] and first 2 channel pointers from pkt (normalize stack addr).
            rec.extra.push(read_u32(a1 + 4));
            rec.extra.push(read_u32(a1 + 0xc));
            rec.extra.push(read_u32(a1 + 0x10));
            rec.a1 = 0;
            let s = env.sv_next_seq;
            env.sv_next_seq += 1;
            s as i32
        }
        FN_SND_SV_GET_QUEUED_SAMPLES => env.sv_queued_samples as i32,
        FN_SND_STREAM_FIND_REQ => env.find_req_ret as i32,
        FN_STRM_GET_BUFFERED => env.strm_buffered_bytes as i32,
        FN_SND_HANDLE_SET_VOL | FN_SND_HANDLE_FADE | FN_SND_HANDLE_SET_PITCH => 0,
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
        let m_ptr = mem as *mut TestMem;
        dispatch_mock(
            &mut self.env,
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
        (FN_TIMER_GET_TICKS, 0),
        (FN_DELAY_THREAD, 1),
        (FAKE_TICK_HOOK, 0),
        (FN_SND_NOOP_HOOK, 0),
        (FAKE_TICK_CB_A, 0),
        (FAKE_TICK_CB_B, 0),
        (FN_SND_SEMA_LOCK, 0),
        (FN_SND_SEMA_UNLOCK, 0),
        (FN_SND_VOICE_CALC_PITCH, 1),
        (FN_SND_VOICE_UPDATE_PITCH, 1),
        (FN_SND_VOICE_CALC_VOL, 1),
        (FN_SND_VOICE_UPDATE_VOL, 1),
        (FN_SND_HANDLE_STOP, 1),
        (FN_SND_BANK_FIND_FREE, 0),
        (FN_SPU_MEM_ALLOC, 2),
        (FN_SPU_MEM_FREE, 2),
        (FN_SND_UPLOAD, 4),
        (FN_SND_IS_UPLOAD_DONE, 1),
        (FN_SND_BANK_FIX_LAYERS, 4),
        (FN_SND_BANK_CHECK, 1),
        (FN_SND_BANK_GET_SOUND, 2),
        (FN_SND_PARSE_PT_LAYER, 2),
        (FN_SND_LAYER_RUN_CBS, 2),
        (FN_SND_MEM_COPY, 3),
        (FN_SND_HANDLE_IS_DEAD, 1),
        (FN_SND_SOUND_PLAY_LAYERS, 5),
        (FN_SND_STREAM_GET, 1),
        (FN_STRM_QUEUE_FILE, 4),
        (FN_STRM_QUEUE_HANDLE, 4),
        (FN_STRM_RELEASE_PACKET, 2),
        (FN_SND_SV_QUEUE_PACKET, 2),
        (FN_SND_SV_GET_QUEUED_SAMPLES, 1),
        (FN_SND_STREAM_FIND_REQ, 1),
        (FN_STRM_GET_BUFFERED, 1),
        (FN_SND_HANDLE_SET_VOL, 2),
        (FN_SND_HANDLE_FADE, 3),
        (FN_SND_HANDLE_SET_PITCH, 2),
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
fn timer_sort_ticks_and_lock_match_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(FN_MEMSET);

    let orig_env = Rc::new(RefCell::new(MockEnv::default()));
    install_stubs(&mut r, orig_env.clone());

    let keys = r.mem.alloc(0x100);
    let scratch = r.mem.alloc(0x100);
    let voices = r.mem.alloc(6 * 0x88);
    let env_tbl = r.mem.alloc(0x40);
    let rust_scratch = r.mem.alloc(0x200);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_SND, 0x300),
            (keys, 0x100),
            (scratch, 0x100),
            (voices, 6 * 0x88),
            (env_tbl, 0x40),
        ],
    );

    // 1. Timer_WaitTicks (0 ticks and 3 ticks)
    for &wait in &[0u32, 3u32] {
        *orig_env.borrow_mut() = MockEnv::default();
        let mut rcb = RustCb { env: MockEnv::default(), scratch_cursor: rust_scratch };
        timer_wait_ticks(&mut m, &mut rcb, wait);
        call_orig(&mut r, FN_TIMER_WAIT_TICKS, &[wait]);
        assert_eq!(rcb.env.log, orig_env.borrow().log, "Timer_WaitTicks({wait})");
    }

    // 2. Sort_Radix16 (0, 1, and 16 mixed keys with upper-16 payloads & ties)
    let sample_keys: [u32; 16] = [
        0x1111_0005, 0x2222_ffff, 0x3333_0105, 0x4444_0005,
        0x5555_1234, 0x6666_0000, 0x7777_8000, 0x8888_7fff,
        0x9999_0105, 0xaaaa_ff00, 0xbbbb_00ff, 0xcccc_1234,
        0xdddd_0001, 0xeeee_fffe, 0xffff_0202, 0x1234_0000,
    ];
    for &cnt in &[0i32, 1, 16] {
        for (i, &k) in sample_keys.iter().enumerate() {
            TestMem::w32_both(&mut m, &mut r, keys + (i as u32) * 4, k);
        }
        sort_radix16(&mut m, cnt, keys, scratch);
        call_orig(&mut r, FN_SORT_RADIX16, &[cnt as u32, keys, scratch]);
        m.assert_eq_range(&mut r, keys, 64, &format!("Sort_Radix16({cnt})"));
    }

    // 3. SND_Lock & SND_Unlock
    TestMem::w8_both(&mut m, &mut r, G_SND + 0x1db, 2);
    *orig_env.borrow_mut() = MockEnv::default();
    let mut rcb = RustCb { env: MockEnv::default(), scratch_cursor: rust_scratch };
    snd_lock(&mut m, &mut rcb);
    call_orig(&mut r, FN_SND_LOCK, &[]);
    snd_unlock(&mut m, &mut rcb);
    call_orig(&mut r, FN_SND_UNLOCK, &[]);
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SND_Lock/Unlock");
    m.assert_eq_range(&mut r, G_SND + 0x1d8, 8, "SND_Lock/Unlock gSnd");

    // 4. SND_RunTicks (all branches: disabled, reentrant, locked, hz change + multi-tick loop)
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x1e8, FAKE_TICK_HOOK);
    for &(en, busy, lock, prev_hz, hz) in &[
        (0u8, 0u8, 0u8, 60u16, 60u32),
        (1, 1, 0, 60, 60),
        (1, 0, 1, 60, 60),
        (1, 0, 0, 30, 50), // hz changed -> resets counters, runs ticks 0,1,2
        (1, 0, 0, 50, 50), // steady state
    ] {
        TestMem::w8_both(&mut m, &mut r, G_SND + 0x1d8, en);
        TestMem::w8_both(&mut m, &mut r, G_SND + 0x1da, busy);
        TestMem::w8_both(&mut m, &mut r, G_SND + 0x1db, lock);
        TestMem::w16_both(&mut m, &mut r, G_SND + 0x2b0, prev_hz);
        *orig_env.borrow_mut() = MockEnv::default();
        let mut rcb = RustCb { env: MockEnv::default(), scratch_cursor: rust_scratch };
        snd_run_ticks(&mut m, &mut rcb, hz);
        call_orig(&mut r, FN_SND_RUN_TICKS, &[hz]);
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SND_RunTicks({en},{busy},{lock},{prev_hz}->{hz})");
        m.assert_eq_range(&mut r, G_SND + 0x1d8, 0xe0, "SND_RunTicks state");
    }

    // 5. SND_Tick (2 callbacks + 6 voices exercising pitch LFO, vol LFO, pos/neg fade, env advance/inf/stop)
    TestMem::w8_both(&mut m, &mut r, G_SND + 0x1dc, 2);
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x1ec, FAKE_TICK_CB_A);
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x1f0, FAKE_TICK_CB_B);
    TestMem::w16_both(&mut m, &mut r, G_SND + 0x1e0, 6);
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x240, voices);

    // Envelope segments at env_tbl: [0]: (dur=5, tgt=80), [1]: (dur=4, tgt=20), [2]: (dur=-1, tgt=0)
    TestMem::w32_both(&mut m, &mut r, env_tbl + 0x00, 5);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 0x04, 80);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 0x08, 4);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 0x0c, 20);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 0x10, 0xffff_ffff);
    TestMem::w32_both(&mut m, &mut r, env_tbl + 0x14, 0);

    // Voice 0: inactive (state != 1)
    TestMem::w32_both(&mut m, &mut r, voices, 1);
    TestMem::w8_both(&mut m, &mut r, voices + 0x65, 0);

    // Voice 1: active, pitch LFO wraps + vol LFO advances + positive fade clamps + env step
    let v1 = voices + 0x88;
    TestMem::w32_both(&mut m, &mut r, v1, 0x101);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x65, 1);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x78, 1);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x62, 4);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x64, 3); // wraps to 0
    TestMem::w32_both(&mut m, &mut r, v1 + 0x74, 1);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x61, 5);
    TestMem::w8_both(&mut m, &mut r, v1 + 0x63, 2); // advances to 3
    TestMem::w32_both(&mut m, &mut r, v1 + 0x30, 50);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x34, 120);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x38, 100); // clamps to 120, step -> 0
    TestMem::w32_both(&mut m, &mut r, v1 + 0x3c, 100);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x40, 0x10000);
    TestMem::w32_both(&mut m, &mut r, v1 + 0x44, 5);

    // Voice 2: negative fade goes < 0 -> stops handle
    let v2 = voices + 2 * 0x88;
    TestMem::w32_both(&mut m, &mut r, v2, 0x202);
    TestMem::w8_both(&mut m, &mut r, v2 + 0x65, 1);
    TestMem::w32_both(&mut m, &mut r, v2 + 0x30, (-40i32) as u32);
    TestMem::w32_both(&mut m, &mut r, v2 + 0x34, (-10i32) as u32);
    TestMem::w32_both(&mut m, &mut r, v2 + 0x38, 10);

    // Voice 3: env rem hits 0, advances to segment 1 (finite dur=4)
    let v3 = voices + 3 * 0x88;
    TestMem::w32_both(&mut m, &mut r, v3, 0x303);
    TestMem::w8_both(&mut m, &mut r, v3 + 0x65, 1);
    TestMem::w32_both(&mut m, &mut r, v3 + 0x3c, 10);
    TestMem::w32_both(&mut m, &mut r, v3 + 0x40, 0x50000);
    TestMem::w32_both(&mut m, &mut r, v3 + 0x44, 1);
    TestMem::w8_both(&mut m, &mut r, v3 + 0x4d, 3);
    TestMem::w8_both(&mut m, &mut r, v3 + 0x4e, 0);
    TestMem::w32_both(&mut m, &mut r, v3 + 0x68, env_tbl);

    // Voice 4: env rem hits 0, advances to segment 2 (dur=-1 -> 0x7fffffff)
    let v4 = voices + 4 * 0x88;
    TestMem::w32_both(&mut m, &mut r, v4, 0x404);
    TestMem::w8_both(&mut m, &mut r, v4 + 0x65, 1);
    TestMem::w32_both(&mut m, &mut r, v4 + 0x40, 0x20000);
    TestMem::w32_both(&mut m, &mut r, v4 + 0x44, 1);
    TestMem::w8_both(&mut m, &mut r, v4 + 0x4d, 3);
    TestMem::w8_both(&mut m, &mut r, v4 + 0x4e, 1);
    TestMem::w32_both(&mut m, &mut r, v4 + 0x68, env_tbl);

    // Voice 5: env rem hits 0, past last segment -> stops handle
    let v5 = voices + 5 * 0x88;
    TestMem::w32_both(&mut m, &mut r, v5, 0x505);
    TestMem::w8_both(&mut m, &mut r, v5 + 0x65, 1);
    TestMem::w32_both(&mut m, &mut r, v5 + 0x44, 1);
    TestMem::w8_both(&mut m, &mut r, v5 + 0x4d, 2);
    TestMem::w8_both(&mut m, &mut r, v5 + 0x4e, 1);

    *orig_env.borrow_mut() = MockEnv::default();
    let mut rcb = RustCb { env: MockEnv::default(), scratch_cursor: rust_scratch };
    snd_tick(&mut m, &mut rcb);
    call_orig(&mut r, FN_SND_TICK, &[]);
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SND_Tick calls");
    m.assert_eq_range(&mut r, G_SND + 0x1e4, 4, "SND_Tick counter");
    m.assert_eq_range(&mut r, voices, 6 * 0x88, "SND_Tick voices");
}

#[test]
fn snd_bank_functions_match_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(FN_SND_LOCK);
    r.allow(FN_SND_UNLOCK);
    r.allow(FN_SND_BANK_GET_RES_SIZE);

    let orig_env = Rc::new(RefCell::new(MockEnv::default()));
    install_stubs(&mut r, orig_env.clone());

    let bank_tbl = r.mem.alloc(0x80);
    let bank_buf = r.mem.alloc(0x100);
    let bank_dst = r.mem.alloc(0x100);
    let out_h = r.mem.alloc(16);
    let voices = r.mem.alloc(3 * 0x88);
    let rust_scratch = r.mem.alloc(0x400);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_SND, 0x300),
            (bank_tbl, 0x80),
            (bank_buf, 0x100),
            (bank_dst, 0x100),
            (out_h, 16),
            (voices, 3 * 0x88),
        ],
    );

    TestMem::w16_both(&mut m, &mut r, G_SND + 0x24, 3);
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x244, bank_tbl);
    TestMem::w16_both(&mut m, &mut r, G_SND + 0x1e0, 3);
    TestMem::w32_both(&mut m, &mut r, G_SND + 0x240, voices);

    // Build a bank header at bank_buf: version=5, n_sounds=2, res_size=0x40, ram_sz=0x1500, spu_sz=0x1200
    TestMem::w8_both(&mut m, &mut r, bank_buf + 4, 5);
    TestMem::w16_both(&mut m, &mut r, bank_buf + 6, 2);
    TestMem::w32_both(&mut m, &mut r, bank_buf + 8, 0x40);
    TestMem::w32_both(&mut m, &mut r, bank_buf + 0xc, 0x1500);
    TestMem::w32_both(&mut m, &mut r, bank_buf + 0x10, 0x1200);
    TestMem::w32_both(&mut m, &mut r, bank_buf + 0x14, 0x20);
    TestMem::w32_both(&mut m, &mut r, bank_buf + 0x18, 0);

    // 1. SndBank_Register: both SPU+RAM, empty, SPU OOM, RAM OOM
    for &(spu_sz, ram_sz, allocs) in &[
        (0x1200u32, 0x1500u32, [0x1_0000u32, 0x2_0000u32]),
        (0, 0, [0x1_0000, 0x2_0000]),
        (0x400, 0x400, [0, 0x2_0000]),
        (0x400, 0x400, [0x1_0000, 0]),
    ] {
        TestMem::w32_both(&mut m, &mut r, bank_buf + 0x10, spu_sz);
        TestMem::w32_both(&mut m, &mut r, bank_buf + 0xc, ram_sz);
        let mut base = MockEnv::default();
        base.spu_alloc_ret = allocs;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        let r_rust = snd_bank_register(&mut m, &mut rcb, out_h, bank_buf);
        let r_orig = call_orig(&mut r, FN_SND_BANK_REGISTER, &[out_h, bank_buf]);
        assert_eq!(r_rust, r_orig, "SndBank_Register({spu_sz},{ram_sz})");
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndBank_Register calls");
        m.assert_eq_range(&mut r, out_h, 4, "SndBank_Register out_h");
        m.assert_eq_range(&mut r, bank_tbl, 0x40, "SndBank_Register tbl");
    }

    // Re-register valid bank in slot 1 for GetResidentSize / Relocate / IsPlaying / PlayBankSound / Unregister
    TestMem::w32_both(&mut m, &mut r, bank_buf + 0x10, 0x400);
    TestMem::w32_both(&mut m, &mut r, bank_buf + 0xc, 0x400);
    let base = MockEnv::default();
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    snd_bank_register(&mut m, &mut rcb, out_h, bank_buf);
    call_orig(&mut r, FN_SND_BANK_REGISTER, &[out_h, bank_buf]);

    // 2. SndBank_GetResidentSize & SndBank_Relocate
    assert_eq!(
        snd_bank_get_resident_size(&m, 1),
        call_orig(&mut r, FN_SND_BANK_GET_RES_SIZE, &[1])
    );
    *orig_env.borrow_mut() = MockEnv::default();
    let mut rcb = RustCb { env: MockEnv::default(), scratch_cursor: rust_scratch };
    let r_rust = snd_bank_relocate(&mut m, &mut rcb, bank_dst, 1);
    let r_orig = call_orig(&mut r, FN_SND_BANK_RELOCATE, &[bank_dst, 1]);
    assert_eq!(r_rust, r_orig, "SndBank_Relocate");
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SndBank_Relocate calls");
    m.assert_eq_range(&mut r, bank_dst, 0x40, "SndBank_Relocate dst");
    m.assert_eq_range(&mut r, bank_tbl, 0x40, "SndBank_Relocate tbl");

    // 3. SndBank_IsPlaying (invalid, none alive, voice alive)
    TestMem::w16_both(&mut m, &mut r, voices + 0x12, 1);
    TestMem::w32_both(&mut m, &mut r, voices, 0x101); // odd -> dead
    TestMem::w16_both(&mut m, &mut r, voices + 0x88 + 0x12, 1);
    TestMem::w32_both(&mut m, &mut r, voices + 0x88, 0x200); // even -> alive!
    for &(bid, ok_id) in &[(2i32, 1i32), (1, 1)] {
        let mut base = MockEnv::default();
        base.bank_check_ok = ok_id;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        let r_rust = snd_bank_is_playing(&mut m, &mut rcb, bid);
        let r_orig = call_orig(&mut r, FN_SND_BANK_IS_PLAYING, &[bid as u32]);
        assert_eq!(r_rust, r_orig, "SndBank_IsPlaying({bid})");
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndBank_IsPlaying calls");
    }

    // 4. SND_PlayBankSound (bad bank, neg idx, oob idx, valid)
    for &(bid, sidx) in &[(2i32, 0i32), (1, -1), (1, 2), (1, 0)] {
        let mut base = MockEnv::default();
        base.bank_check_ok = 1;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        let r_rust = snd_play_bank_sound(&mut m, &mut rcb, bid, sidx, 0x0044_5566);
        let r_orig = call_orig(&mut r, FN_SND_PLAY_BANK_SOUND, &[bid as u32, sidx as u32, 0x0044_5566]);
        assert_eq!(r_rust, r_orig, "SND_PlayBankSound({bid},{sidx})");
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SND_PlayBankSound calls");
    }

    // 5. SndBank_Unregister (-1 unregisters all, including valid slot 1!)
    let mut base = MockEnv::default();
    base.bank_check_ok = 1;
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    let r_rust = snd_bank_unregister(&mut m, &mut rcb, -1);
    let r_orig = call_orig(&mut r, FN_SND_BANK_UNREGISTER, &[0xffff_ffff]);
    assert_eq!(r_rust, r_orig, "SndBank_Unregister(-1)");
    assert_eq!(rcb.env.log, orig_env.borrow().log, "SndBank_Unregister(-1) calls");
    m.assert_eq_range(&mut r, bank_tbl, 0x40, "SndBank_Unregister tbl");
}

#[test]
fn snd_stream_functions_match_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    r.allow(FN_SND_LOCK);
    r.allow(FN_SND_UNLOCK);

    let orig_env = Rc::new(RefCell::new(MockEnv::default()));
    install_stubs(&mut r, orig_env.clone());

    let stream = r.mem.alloc(0x140);
    let reqs = r.mem.alloc(4 * 0x2c);
    let chunk = r.mem.alloc(0x80);
    let status = r.mem.alloc(0x20);
    let rust_scratch = r.mem.alloc(0x400);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_SND, 0x300),
            (stream, 0x140),
            (reqs, 4 * 0x2c),
            (chunk, 0x80),
            (status, 0x20),
        ],
    );

    TestMem::w32_both(&mut m, &mut r, stream, reqs);
    TestMem::w32_both(&mut m, &mut r, stream + 4, 0x00aa_0001); // strm handle
    TestMem::w32_both(&mut m, &mut r, stream + 8, 0x00bb_0002); // snd handle
    TestMem::w32_both(&mut m, &mut r, stream + 0xc, 0x00cc_0003); // stream voice
    TestMem::w8_both(&mut m, &mut r, stream + 0x15, 2); // max_reqs
    TestMem::w8_both(&mut m, &mut r, stream + 0x16, 0); // num_reqs
    TestMem::w8_both(&mut m, &mut r, stream + 0x17, 0); // active_req
    TestMem::w16_both(&mut m, &mut r, stream + 0x1c, 44100); // rate
    TestMem::w8_both(&mut m, &mut r, stream + 0x1e, 2); // nch
    TestMem::w8_both(&mut m, &mut r, stream + 0x1f, 0xf); // codec = MicroTalk

    // 1. SndStream_Queue (bad stream, mode 0 fail, mode 0 ok, mode 1 ok with seq wrap, full queue -> -13)
    let mut base = MockEnv::default();
    base.stream_ptr = 0;
    *orig_env.borrow_mut() = base.clone();
    let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
    assert_eq!(
        snd_stream_queue(&mut m, &mut rcb, 1, 200, 0x1111, 0x2222, 0),
        call_orig(&mut r, FN_SND_STREAM_QUEUE, &[1, 200, 0x1111, 0x2222, 0])
    );

    TestMem::w32_both(&mut m, &mut r, stream + 0x10, 0x7fff_ff00); // next +0x100 wraps to negative -> resets to 0!
    for &(mode, qret) in &[(0i32, 0u32), (0, 0x9901), (1, 0x9902), (0, 0x9903)] {
        let mut base = MockEnv::default();
        base.stream_ptr = stream;
        base.strm_queue_ret = qret;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        let r_rust = snd_stream_queue(&mut m, &mut rcb, 3, 250, 0x1234, 0x5678, mode);
        let r_orig = call_orig(&mut r, FN_SND_STREAM_QUEUE, &[3, 250, 0x1234, 0x5678, mode as u32]);
        assert_eq!(r_rust, r_orig, "SndStream_Queue({mode},{qret:#x})");
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndStream_Queue calls");
        m.assert_eq_range(&mut r, stream, 0x40, "SndStream_Queue stream");
        m.assert_eq_range(&mut r, reqs, 2 * 0x2c, "SndStream_Queue reqs");
    }

    // 2. SndStream_OnDataChunk (0 samples -> release; MicroTalk 0x480*2 first chunk -> -0x1e1; continuation chunk)
    TestMem::w32_both(&mut m, &mut r, reqs + 0x18, 0x2000);
    TestMem::w8_both(&mut m, &mut r, reqs + 0x2a, 0);
    TestMem::w32_both(&mut m, &mut r, chunk + 0xc, 0x10);
    TestMem::w32_both(&mut m, &mut r, chunk + 0x10, 0x20);
    for &samples in &[0u32, 0x900, 0x480] {
        TestMem::w32_both(&mut m, &mut r, chunk + 8, samples);
        let mut base = MockEnv::default();
        base.stream_ptr = stream;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        snd_stream_on_data_chunk(&mut m, &mut rcb, stream, chunk);
        call_orig(&mut r, FN_SND_STREAM_ON_DATA, &[stream, chunk]);
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndStream_OnDataChunk({samples:#x})");
        m.assert_eq_range(&mut r, reqs, 0x2c, "SndStream_OnDataChunk req");
        m.assert_eq_range(&mut r, chunk, 0x40, "SndStream_OnDataChunk chunk");
    }

    // 3. SndStream_GetStatus (bad stream, queued samples > 0, queued samples == 0 fallback + clamp)
    TestMem::w32_both(&mut m, &mut r, reqs + 0x10, 88200);
    for &(sp, qsamples, buf_bytes) in &[
        (0u32, 0u32, 0u32),
        (stream, 22050, 0),
        (stream, 0, 5_000_000), // clamps at 0x3d0900
    ] {
        let mut base = MockEnv::default();
        base.stream_ptr = sp;
        base.sv_queued_samples = qsamples;
        base.strm_buffered_bytes = buf_bytes;
        base.find_req_ret = reqs;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        let r_rust = snd_stream_get_status(&mut m, &mut rcb, 3, status);
        let r_orig = call_orig(&mut r, FN_SND_STREAM_GET_STATUS, &[3, status]);
        assert_eq!(r_rust, r_orig, "SndStream_GetStatus");
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndStream_GetStatus calls");
        m.assert_eq_range(&mut r, status, 12, "SndStream_GetStatus out");
    }

    // 4. SndStream_SetVolume, SndStream_FadeVolume, SndStream_SetPitch (bad + valid)
    for &sp in &[0u32, stream] {
        let mut base = MockEnv::default();
        base.stream_ptr = sp;
        *orig_env.borrow_mut() = base.clone();
        let mut rcb = RustCb { env: base, scratch_cursor: rust_scratch };
        assert_eq!(
            snd_stream_set_volume(&mut m, &mut rcb, 3, 95),
            call_orig(&mut r, FN_SND_STREAM_SET_VOL, &[3, 95])
        );
        assert_eq!(
            snd_stream_fade_volume(&mut m, &mut rcb, 3, 250, 40),
            call_orig(&mut r, FN_SND_STREAM_FADE_VOL, &[3, 250, 40])
        );
        assert_eq!(
            snd_stream_set_pitch(&mut m, &mut rcb, 3, 0x1080),
            call_orig(&mut r, FN_SND_STREAM_SET_PITCH, &[3, 0x1080])
        );
        assert_eq!(rcb.env.log, orig_env.borrow().log, "SndStream_SetVol/Fade/Pitch({sp:#x})");
        m.assert_eq_range(&mut r, stream + 0xf0, 0x18, "SndStream_SetVol/Fade/Pitch fields");
    }
}
