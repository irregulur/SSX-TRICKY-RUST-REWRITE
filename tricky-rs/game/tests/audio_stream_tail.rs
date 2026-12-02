//! Bit-for-bit runner verification for all 16 `audio` `Stream_*` / `cStreamSys` / `SndSys_OpenStream` /
//! `StreamSys_*` / `SndHandle_IsDone` functions (`0x229268..0x22a278`, row X3e).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_stream_check::{
    snd_handle_is_done, snd_sys_open_stream, stream_delete, stream_get_play_time, stream_get_state,
    stream_get_time_left_ms, stream_has_reached, stream_is_playing, stream_set_pan,
    stream_set_pitch, stream_set_volume, stream_stop, stream_sys_dtor, stream_sys_get_slot_handle,
    stream_sys_set_file, stream_sys_stop_stream, StreamEnv,
};
use tricky_game::libsnd_dsp::SndMem;

const STREAM_A: u32 = 0x0120_0000;
const STREAM_B: u32 = 0x0120_0200;
const SYS_ADDR: u32 = 0x0120_1000;
const SLOTS_ARR: u32 = 0x0120_2000;
const INFO_SCRATCH: u32 = 0x0120_2400;

#[derive(Default, Clone)]
struct Sm(HashMap<u32, u8>);
impl SndMem for Sm {
    fn r8(&self, a: u32) -> u8 {
        *self.0.get(&a).unwrap_or(&0)
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.0.insert(a, v);
    }
}

fn w8_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u8) {
    r.mem.write(a, &[v]).unwrap();
    sm.w8(a, v);
}

fn w32_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u32) {
    r.mem.write_u32(a, v);
    sm.w32(a, v);
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct MockState {
    calls: Vec<(u32, Vec<u32>)>,
    info_words: [u32; 3],
    ret_val: u32,
}

struct MockEnv(Rc<RefCell<MockState>>);

impl StreamEnv for MockEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut st = self.0.borrow_mut();
        match target {
            0x0022_94d8 => {
                // (this, info_buf, flag) -> mask info_buf ptr
                st.calls.push((target, vec![args[0], args[2]]));
                let info = args[1];
                for i in 0..3u32 {
                    mem.w32(info + i * 4, st.info_words[i as usize]);
                }
                0
            }
            0x0022_9490 => {
                // (this, info_buf) -> mask info_buf ptr
                st.calls.push((target, vec![args[0]]));
                let info = args[1];
                for i in 0..3u32 {
                    mem.w32(info + i * 4, st.info_words[i as usize]);
                }
                0
            }
            0x002d_2c10 => {
                // SndHandle_GetState(handle, info_buf)
                st.calls.push((target, vec![args[0]]));
                let info = args[1];
                for i in 0..3u32 {
                    mem.w32(info + i * 4, st.info_words[i as usize]);
                }
                st.ret_val
            }
            0x002f_b468 => {
                // memset(dst, byte, n)
                st.calls.push((target, args.to_vec()));
                let (dst, b, n) = (args[0], args[1] as u8, args[2]);
                for i in 0..n {
                    mem.w8(dst + i, b);
                }
                dst
            }
            _ => {
                st.calls.push((target, args.to_vec()));
                st.ret_val
            }
        }
    }
}

fn setup_runner(st: &Rc<RefCell<MockState>>) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.allow(0x0022_9268);
    r.allow(0x0022_9868);

    // 0-arg targets
    for t in [0x002d_0908u32, 0x002d_0938] {
        let s = st.clone();
        r.stub(t, move |_, _| {
            s.borrow_mut().calls.push((t, vec![]));
        });
    }
    // 1-arg targets
    for t in [0x002d_28a8u32, 0x0014_a040, 0x002c_cfc0, 0x0011_4f80, 0x002d_2968, 0x0022_9680] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32]));
            let rv = m.ret_val;
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    // 2-arg targets
    for t in [0x002d_2f10u32, 0x0022_2100, 0x0022_92e8] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            let rv = m.ret_val;
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    // 3-arg target: 0x2d2eb8
    {
        let s = st.clone();
        r.stub(0x002d_2eb8, move |c, _| {
            s.borrow_mut()
                .calls
                .push((0x002d_2eb8, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
        });
    }
    // 4-arg target: 0x2299f8
    {
        let s = st.clone();
        r.stub(0x0022_99f8, move |c, _| {
            s.borrow_mut().calls.push((
                0x0022_99f8,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32, c.gpr(7) as u32],
            ));
        });
    }
    // memset 0x2fb468
    {
        let s = st.clone();
        r.stub(0x002f_b468, move |c, m| {
            let (dst, b, n) = (c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32);
            s.borrow_mut().calls.push((0x002f_b468, vec![dst, b, n]));
            let buf = vec![b as u8; n as usize];
            m.write(dst, &buf).unwrap();
            c.set_gpr(2, dst as u64);
        });
    }
    // info writers
    {
        let s = st.clone();
        r.stub(0x0022_94d8, move |c, m| {
            let mut st = s.borrow_mut();
            st.calls.push((0x0022_94d8, vec![c.gpr(4) as u32, c.gpr(6) as u32]));
            let info = c.gpr(5) as u32;
            for i in 0..3u32 {
                m.write_u32(info + i * 4, st.info_words[i as usize]);
            }
        });
    }
    {
        let s = st.clone();
        r.stub(0x0022_9490, move |c, m| {
            let mut st = s.borrow_mut();
            st.calls.push((0x0022_9490, vec![c.gpr(4) as u32]));
            let info = c.gpr(5) as u32;
            for i in 0..3u32 {
                m.write_u32(info + i * 4, st.info_words[i as usize]);
            }
        });
    }
    {
        let s = st.clone();
        r.stub(0x002d_2c10, move |c, m| {
            let mut st = s.borrow_mut();
            st.calls.push((0x002d_2c10, vec![c.gpr(4) as u32]));
            let info = c.gpr(5) as u32;
            for i in 0..3u32 {
                m.write_u32(info + i * 4, st.info_words[i as usize]);
            }
            let rv = st.ret_val;
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    Some(r)
}

#[test]
fn stream_controls_and_queries_match() {
    let r_st = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&r_st) else { return };
    let mut sm = Sm::default();
    let p_st = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(p_st.clone());

    // Stream_Delete 0x229268 across all combinations of p0, p70, delete_flags
    for &p0 in &[0u32, 0x0130_0010] {
        for &p70 in &[0u32, 0x0130_0020] {
            for del in 0..4u32 {
                w32_both(&mut r, &mut sm, STREAM_A, p0);
                w32_both(&mut r, &mut sm, STREAM_A + 4, 0x1234_5678);
                w32_both(&mut r, &mut sm, STREAM_A + 0x70, p70);
                r_st.borrow_mut().calls.clear();
                p_st.borrow_mut().calls.clear();
                r.cpu.set_gpr(4, STREAM_A as u64);
                r.cpu.set_gpr(5, del as u64);
                r.call(0x0022_9268).unwrap();
                stream_delete(&mut sm, &mut env, STREAM_A, del);
                assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "Delete p0={p0:#x} p70={p70:#x} del={del}");
            }
        }
    }

    // Stream_SetPan 0x229348, Stream_SetVolume 0x229398, Stream_SetPitch 0x2293a0, Stream_Stop 0x229868
    w32_both(&mut r, &mut sm, STREAM_A + 4, 0x00ab_cdef);
    for &(pan, ms) in &[(0u32, 0u32), (0x40, 250), (0xffff_ff80, 1000)] {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.cpu.set_gpr(5, pan as u64);
        r.cpu.set_gpr(6, ms as u64);
        r.call(0x0022_9348).unwrap();
        stream_set_pan(&mut sm, &mut env, STREAM_A, pan, ms);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "SetPan");
    }

    for vol in [0u8, 1, 64, 127, 255] {
        w8_both(&mut r, &mut sm, STREAM_A + 8, 0xaa);
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.cpu.set_gpr(5, vol as u64);
        r.call(0x0022_9398).unwrap();
        stream_set_volume(&mut sm, STREAM_A, vol);
        let mut b = [0u8];
        r.mem.read(STREAM_A + 8, &mut b).unwrap();
        assert_eq!(sm.r8(STREAM_A + 8), b[0], "SetVolume {vol}");
    }

    for pitch in [0u32, 0x10000, 0x0002_3456] {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.cpu.set_gpr(5, pitch as u64);
        r.call(0x0022_93a0).unwrap();
        stream_set_pitch(&mut sm, &mut env, STREAM_A, pitch);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "SetPitch");
    }

    r_st.borrow_mut().calls.clear();
    p_st.borrow_mut().calls.clear();
    r_st.borrow_mut().ret_val = 0x55;
    p_st.borrow_mut().ret_val = 0x55;
    r.cpu.set_gpr(4, STREAM_A as u64);
    r.call(0x0022_9868).unwrap();
    let want_stop = r.cpu.gpr(2) as u32;
    let got_stop = stream_stop(&mut sm, &mut env, STREAM_A);
    assert_eq!(got_stop, want_stop, "Stream_Stop ret");
    assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "Stream_Stop calls");

    // Stream_GetTimeLeftMs 0x229578, Stream_HasReached 0x2295c0, Stream_IsPlaying 0x229628,
    // Stream_GetPlayTime 0x2296c0, Stream_GetState 0x229870
    let infos: &[[u32; 3]] = &[
        [0, 100, 200],
        [1, 500, 1200],
        [2, 1234, 5678],
        [2, (-50i32) as u32, 1000],
        [3, 9999, 0],
    ];
    for &info in infos {
        r_st.borrow_mut().info_words = info;
        p_st.borrow_mut().info_words = info;

        // GetTimeLeftMs
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.call(0x0022_9578).unwrap();
        let want_f = r.cpu.f(0).to_bits();
        let got_f = stream_get_time_left_ms(&mut sm, &mut env, STREAM_A, INFO_SCRATCH).to_bits();
        assert_eq!(got_f, want_f, "GetTimeLeftMs {info:?}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);

        // IsPlaying
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.call(0x0022_9628).unwrap();
        let want_p = r.cpu.gpr(2) as u32 as i32;
        let got_p = stream_is_playing(&mut sm, &mut env, STREAM_A, INFO_SCRATCH);
        assert_eq!(got_p, want_p, "IsPlaying {info:?}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);

        // GetPlayTime
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.call(0x0022_96c0).unwrap();
        let want_t = r.cpu.f(0).to_bits();
        let got_t = stream_get_play_time(&mut sm, &mut env, STREAM_A, INFO_SCRATCH).to_bits();
        assert_eq!(got_t, want_t, "GetPlayTime {info:?}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);

        // GetState
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, STREAM_A as u64);
        r.call(0x0022_9870).unwrap();
        let want_s = r.cpu.gpr(2) as u32;
        let got_s = stream_get_state(&mut sm, &mut env, STREAM_A, INFO_SCRATCH);
        assert_eq!(got_s, want_s, "GetState {info:?}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);

        // HasReached
        for &ms in &[-10i32, 0, 200, 1000, 5678, 5679] {
            r_st.borrow_mut().calls.clear();
            p_st.borrow_mut().calls.clear();
            r.cpu.set_gpr(4, STREAM_A as u64);
            r.cpu.set_gpr(5, ms as i64 as u64);
            r.call(0x0022_95c0).unwrap();
            let want_h = r.cpu.gpr(2) as u32 as i32;
            let got_h = stream_has_reached(&mut sm, &mut env, STREAM_A, ms, INFO_SCRATCH);
            assert_eq!(got_h, want_h, "HasReached {info:?} ms={ms}");
            assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
        }
    }
}

#[test]
fn stream_sys_and_handle_done_match() {
    let r_st = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&r_st) else { return };
    let mut sm = Sm::default();
    let p_st = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(p_st.clone());

    // Set up cStreamSys slot array with [STREAM_A, 0, STREAM_B]
    w32_both(&mut r, &mut sm, STREAM_A, 0x0131_0000);
    w32_both(&mut r, &mut sm, STREAM_A + 4, 0x11);
    w32_both(&mut r, &mut sm, STREAM_A + 0x70, 0x0131_0100);
    w32_both(&mut r, &mut sm, STREAM_B, 0);
    w32_both(&mut r, &mut sm, STREAM_B + 4, 0x22);
    w32_both(&mut r, &mut sm, STREAM_B + 0x70, 0);
    w32_both(&mut r, &mut sm, SLOTS_ARR + 0, STREAM_A);
    w32_both(&mut r, &mut sm, SLOTS_ARR + 4, 0);
    w32_both(&mut r, &mut sm, SLOTS_ARR + 8, STREAM_B);
    w32_both(&mut r, &mut sm, SYS_ADDR + 0xa4c, 3);
    w32_both(&mut r, &mut sm, SYS_ADDR + 0xa50, SLOTS_ARR);

    // StreamSys_SetFile 0x229d18
    for slot in 0..3u32 {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, SYS_ADDR as u64);
        r.cpu.set_gpr(5, slot as u64);
        r.cpu.set_gpr(6, 0x0140_0000);
        r.call(0x0022_9d18).unwrap();
        stream_sys_set_file(&mut sm, &mut env, SYS_ADDR, slot, 0x0140_0000);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "SetFile slot={slot}");
    }

    // StreamSys_StopStream 0x229fa0
    for slot in 0..3u32 {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, SYS_ADDR as u64);
        r.cpu.set_gpr(5, slot as u64);
        r.call(0x0022_9fa0).unwrap();
        stream_sys_stop_stream(&mut sm, &mut env, SYS_ADDR, slot);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "StopStream slot={slot}");
    }

    // StreamSys_GetSlotHandle 0x22a278
    for slot in 0..3u32 {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r_st.borrow_mut().ret_val = 0x77 + slot;
        p_st.borrow_mut().ret_val = 0x77 + slot;
        r.cpu.set_gpr(4, SYS_ADDR as u64);
        r.cpu.set_gpr(5, slot as u64);
        r.call(0x0022_a278).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = stream_sys_get_slot_handle(&mut sm, &mut env, SYS_ADDR, slot);
        assert_eq!(got, want, "GetSlotHandle slot={slot}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "GetSlotHandle calls slot={slot}");
    }

    // cStreamSys::~cStreamSys 0x229948 (count > 0 and count == 0, arr != 0 and arr == 0)
    for &(cnt, arr, del) in &[(3u32, SLOTS_ARR, 3u32), (0, SLOTS_ARR, 0), (0, 0, 2)] {
        w32_both(&mut r, &mut sm, SYS_ADDR + 4, 0xdead_beef);
        w32_both(&mut r, &mut sm, SYS_ADDR + 0xa4c, cnt);
        w32_both(&mut r, &mut sm, SYS_ADDR + 0xa50, arr);
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, SYS_ADDR as u64);
        r.cpu.set_gpr(5, del as u64);
        r.call(0x0022_9948).unwrap();
        stream_sys_dtor(&mut sm, &mut env, SYS_ADDR, del);
        assert_eq!(sm.r32(SYS_ADDR + 4), r.mem.read_u32(SYS_ADDR + 4), "dtor vtable");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "dtor calls cnt={cnt} arr={arr:#x}");
    }

    // SndHandle_IsDone 0x22a0c8
    for &state in &[0u32, 1, 2, 3, 4] {
        for &ret in &[-1i32, 0, 1] {
            r_st.borrow_mut().calls.clear();
            p_st.borrow_mut().calls.clear();
            r_st.borrow_mut().info_words = [state, 0, 0];
            p_st.borrow_mut().info_words = [state, 0, 0];
            r_st.borrow_mut().ret_val = ret as u32;
            p_st.borrow_mut().ret_val = ret as u32;
            r.cpu.set_gpr(4, SYS_ADDR as u64);
            r.cpu.set_gpr(5, 0x0001_0002);
            r.call(0x0022_a0c8).unwrap();
            let want = r.cpu.gpr(2) as u32 as i32;
            let got = snd_handle_is_done(&mut sm, &mut env, 0x0001_0002, INFO_SCRATCH);
            assert_eq!(got, want, "IsDone state={state} ret={ret}");
            assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
        }
    }
}

#[test]
fn snd_sys_open_stream_matches() {
    let r_st = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&r_st) else { return };
    let mut sm = Sm::default();
    let p_st = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(p_st.clone());

    let obj = 0x0121_0000u32;
    let buf24 = 0x0121_1000u32; // depth * 0x18
    let buf38 = 0x0121_2000u32;
    let buf3c = 0x0121_2100u32;
    let buf40 = 0x0121_2200u32;
    let buf64 = 0x0121_2300u32;
    let buf68 = 0x0121_2400u32;
    let buf6c = 0x0121_2500u32;
    let buf70 = 0x0121_2600u32;
    let buf74 = 0x0121_2700u32; // depth * 0x10
    let buf78 = 0x0121_2800u32;
    let buf7c = 0x0121_2900u32;

    for &(init_depth, first_byte, a1, a2, a3, t0) in &[
        (0u32, 0x7fu8, 0x1111u32, 0x2222u32, 0x3333u32, 0x4444u32),
        (2u32, 0x85u8, 0xaaaa, 0xbbbb, 0xcccc, 0xdddd),
    ] {
        // Fill region with poison pattern
        for off in 0..0x2a00u32 {
            w8_both(&mut r, &mut sm, obj + off, 0x55);
        }
        // Set up 24-byte header payload at obj+8..obj+0x20
        for i in 0..0x18u32 {
            let b = if i == 0 { first_byte } else { (i as u8).wrapping_mul(13).wrapping_add(7) };
            w8_both(&mut r, &mut sm, obj + 8 + i, b);
        }
        w32_both(&mut r, &mut sm, obj + 0x20, init_depth);
        w32_both(&mut r, &mut sm, obj + 0x24, buf24);
        w32_both(&mut r, &mut sm, obj + 0x38, buf38);
        w32_both(&mut r, &mut sm, obj + 0x3c, buf3c);
        w32_both(&mut r, &mut sm, obj + 0x40, buf40);
        w32_both(&mut r, &mut sm, obj + 0x64, buf64);
        w32_both(&mut r, &mut sm, obj + 0x68, buf68);
        w32_both(&mut r, &mut sm, obj + 0x6c, buf6c);
        w32_both(&mut r, &mut sm, obj + 0x70, buf70);
        w32_both(&mut r, &mut sm, obj + 0x74, buf74);
        w32_both(&mut r, &mut sm, obj + 0x78, buf78);
        w32_both(&mut r, &mut sm, obj + 0x7c, buf7c);

        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, obj as u64);
        r.cpu.set_gpr(5, a1 as u64);
        r.cpu.set_gpr(6, a2 as u64);
        r.cpu.set_gpr(7, a3 as u64);
        r.cpu.set_gpr(8, t0 as u64);
        r.call(0x0022_9ae8).unwrap();
        snd_sys_open_stream(&mut sm, &mut env, obj, a1, a2, a3, t0);

        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "OpenStream calls depth={init_depth}");
        let mut r_mem = vec![0u8; 0x2a00];
        r.mem.read(obj, &mut r_mem).unwrap();
        for off in 0..0x2a00usize {
            assert_eq!(
                sm.r8(obj + off as u32),
                r_mem[off],
                "OpenStream depth={init_depth} byte +{off:#x}"
            );
        }
    }
}
