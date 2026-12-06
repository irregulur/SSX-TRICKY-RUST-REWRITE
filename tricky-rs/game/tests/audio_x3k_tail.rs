//! Bit-for-bit runner verification for the final 25 `audio` functions
//! (`0x21c4d0..0x235b70`, row X3k, bringing `audio` to 100% `checked`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_final_check::{
    audio_get_music_fx, audio_play_fe_held01, audio_play_fe_held02, audio_play_fe_held20_and_00,
    audio_play_fe_held32, audio_play_fe_sound01, audio_play_fe_sound11_then_screen,
    audio_resume_after_speech, audio_stop_fe_held, audio_update_systems, bank_instance_update,
    bx_audio_vf3, controller_vf7, jukebox_open, jukebox_play_track, music_end_tricky,
    music_stop_stream_and_fade, sfx_on_clip_play, sfx_on_meter_filled, sfx_play_clip_sound,
    speech_free_char_script_samples, speech_init_char_script_samples, speech_on_script_cue47,
    speech_on_script_cue48, speech_sys_stop_char_script, AudioFinalEnv, GLOBAL_CLIP_RANGE,
};
use tricky_game::libsnd_dsp::SndMem;

const AUDIO_ADDR: u32 = 0x0180_0000;
const VTABLE_ADDR: u32 = 0x0182_0000;
const RIDER_ADDR: u32 = 0x0183_0000;
const INST_ADDR: u32 = 0x0184_0000;
const OWNER_ADDR: u32 = 0x0185_0000;
const OWNER_VT: u32 = 0x0185_1000;
const RING_ADDR: u32 = 0x0186_0000;
const RING_BUF: u32 = 0x0186_0100;
const VOICE_ADDR: u32 = 0x0186_0800;
const SCRATCH: u32 = 0x0186_1000;
const HEAP_BASE: u32 = 0x0187_0000;

const VFN_PLAY_FE: u32 = 0x007f_6000;
const VFN_UPD: u32 = 0x007f_6010;
const VFN_INST_CB: u32 = 0x007f_6020;
const VFN_INST_DIRECT: u32 = 0x007f_6030;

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

fn w16_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u16) {
    r.mem.write(a, &v.to_le_bytes()).unwrap();
    sm.w16(a, v);
}

fn w32_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u32) {
    r.mem.write_u32(a, v);
    sm.w32(a, v);
}

fn wf32_both(r: &mut Runner, sm: &mut Sm, a: u32, v: f32) {
    w32_both(r, sm, a, v.to_bits());
}

fn r32_runner(m: &mut r5900::Mem, a: u32) -> u32 {
    m.read_u32(a)
}

fn run_call(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a as i32 as i64 as u64);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as u32
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct MockState {
    calls: Vec<(u32, Vec<u32>)>,
    ret_map: HashMap<u32, u32>,
    alloc_cursor: u32,
}

impl MockState {
    fn ret_for(&self, t: u32) -> u32 {
        *self.ret_map.get(&t).unwrap_or(&0)
    }
    fn next_alloc(&mut self, sz: u32) -> u32 {
        let p = self.alloc_cursor;
        self.alloc_cursor = self.alloc_cursor.wrapping_add((sz + 0x3f) & !0x3f);
        p
    }
}

struct MockEnv(Rc<RefCell<MockState>>);

impl AudioFinalEnv for MockEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut st = self.0.borrow_mut();
        match target {
            0x002f_b468 => {
                st.calls.push((target, args.to_vec()));
                let (dst, val, len) = (args[0], args[1] as u8, args[2]);
                for i in 0..len {
                    mem.w8(dst.wrapping_add(i), val);
                }
                dst
            }
            0x002c_cf70 => {
                st.calls.push((target, args.to_vec()));
                st.next_alloc(args[1])
            }
            0x0022_ee88 | 0x0022_eed8 => {
                // Log the word written to the stack struct instead of stack addr
                let w = mem.r32(args[0]);
                st.calls.push((target, vec![w]));
                0
            }
            _ => {
                st.calls.push((target, args.to_vec()));
                st.ret_for(target)
            }
        }
    }
}

fn setup_runner(st: &Rc<RefCell<MockState>>, skip: &[u32]) -> Option<Runner> {
    let mut r = Runner::from_env()?;

    // 0-arg targets
    for t in [0x002d_0908u32, 0x002d_0938, 0x0023_d4a8] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 1-arg targets
    for t in [
        0x0021_2680u32,
        0x0021_2960,
        0x002d_3338,
        0x0021_c6d0,
        0x0021_53f8,
        0x0020_aa20,
        0x0020_9408,
        0x0022_0968,
        0x0022_56a0,
        0x0022_8998,
        0x0022_9d98,
        0x0020_c948,
    ] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 2-arg targets
    for t in [
        0x0022_5318u32,
        0x0021_1f38,
        0x002f_d008,
        0x0022_9d40,
        0x0021_bfd0,
        0x0020_ed20,
        0x0022_8d10,
        0x0020_9b40,
        0x0020_fc60,
        0x0022_8e10,
    ] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 3-arg targets
    for t in [
        VFN_PLAY_FE,
        0x0022_9d18,
        0x002c_c808,
        0x0021_d9b0,
        0x0021_d680,
        0x0020_c200,
        0x0022_a1e0,
    ] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls
                .push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 4-arg target: 0x235ba8
    {
        let s = st.clone();
        r.stub(0x0023_5ba8, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0023_5ba8,
                vec![
                    c.gpr(4) as u32,
                    c.gpr(5) as u32,
                    c.gpr(6) as u32,
                    c.gpr(7) as u32,
                ],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 5-arg targets: 0x229ae8, 0x229ed0
    for t in [0x0022_9ae8u32, 0x0022_9ed0] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                t,
                vec![
                    c.gpr(4) as u32,
                    c.gpr(5) as u32,
                    c.gpr(6) as u32,
                    c.gpr(7) as u32,
                    c.gpr(8) as u32,
                ],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 1-int + 1-float: VFN_UPD
    {
        let s = st.clone();
        r.stub(VFN_UPD, move |c, _| {
            s.borrow_mut()
                .calls
                .push((VFN_UPD, vec![c.gpr(4) as u32, c.f(12).to_bits()]));
            c.set_gpr(2, 0);
        });
    }

    // 2-int + 1-float: 0x225468, 0x20b700, VFN_INST_CB, VFN_INST_DIRECT, 0x21e8f0
    for t in [
        0x0022_5468u32,
        0x0020_b700,
        VFN_INST_CB,
        VFN_INST_DIRECT,
        0x0021_e8f0,
    ] {
        if skip.contains(&t) {
            continue;
        }
        let s = st.clone();
        r.stub(t, move |c, _| {
            s.borrow_mut().calls.push((
                t,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.f(12).to_bits()],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 1-int + 2-float: 0x226dd8
    {
        let s = st.clone();
        r.stub(0x0022_6dd8, move |c, _| {
            s.borrow_mut().calls.push((
                0x0022_6dd8,
                vec![c.gpr(4) as u32, c.f(12).to_bits(), c.f(13).to_bits()],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 3-int + 1-float: 0x20c2a0
    {
        let s = st.clone();
        r.stub(0x0020_c2a0, move |c, _| {
            s.borrow_mut().calls.push((
                0x0020_c2a0,
                vec![
                    c.gpr(4) as u32,
                    c.gpr(5) as u32,
                    c.gpr(6) as u32,
                    c.f(12).to_bits(),
                ],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 0x222cc0(a0, a1, cb64=a2, a3, t0..t3)
    {
        let s = st.clone();
        r.stub(0x0022_2cc0, move |c, _| {
            let cb = c.gpr(6);
            s.borrow_mut().calls.push((
                0x0022_2cc0,
                vec![
                    c.gpr(4) as u32,
                    c.gpr(5) as u32,
                    cb as u32,
                    (cb >> 32) as u32,
                    c.gpr(7) as u32,
                    c.gpr(8) as u32,
                    c.gpr(9) as u32,
                    c.gpr(10) as u32,
                    c.gpr(11) as u32,
                ],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 0x22ee88 / 0x22eed8: read word from stack pointer
    for t in [0x0022_ee88u32, 0x0022_eed8] {
        let s = st.clone();
        r.stub(t, move |c, m| {
            let w = m.read_u32(c.gpr(4) as u32);
            s.borrow_mut().calls.push((t, vec![w]));
            c.set_gpr(2, 0);
        });
    }

    // 0x2ccf70 EA_Alloc
    {
        let s = st.clone();
        r.stub(0x002c_cf70, move |c, _| {
            let mut m = s.borrow_mut();
            let a0 = c.gpr(4) as u32;
            let a1 = c.gpr(5) as u32;
            let a2 = c.gpr(6) as u32;
            m.calls.push((0x002c_cf70, vec![a0, a1, a2]));
            let p = m.next_alloc(a1);
            c.set_gpr(2, p as i32 as i64 as u64);
        });
    }

    // 0x2fb468 memset
    {
        let s = st.clone();
        r.stub(0x002f_b468, move |c, mem| {
            let dst = c.gpr(4) as u32;
            let val = c.gpr(5) as u32;
            let len = c.gpr(6) as u32;
            s.borrow_mut().calls.push((0x002f_b468, vec![dst, val, len]));
            for i in 0..len {
                mem.write(dst.wrapping_add(i), &[val as u8]).unwrap();
            }
            c.set_gpr(2, dst as i32 as i64 as u64);
        });
    }

    Some(r)
}

fn init_audio(r: &mut Runner, sm: &mut Sm) {
    w32_both(r, sm, AUDIO_ADDR + 4, VTABLE_ADDR);
    w16_both(r, sm, VTABLE_ADDR + 0x40, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x44, VFN_UPD);
    w16_both(r, sm, VTABLE_ADDR + 0x68, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x6c, VFN_PLAY_FE);
    for &(off, addr) in &[
        (0x24u32, 0x0188_0000u32),
        (0x38, 0x0188_0200),
        (0x3c, 0x0188_0300),
        (0x40, 0x0188_0400),
        (0x64, 0x0188_0500),
        (0x68, 0x0188_0600),
        (0x6c, 0x0188_0700),
        (0x70, 0x0188_0800),
        (0x74, 0x0188_0900),
        (0x78, 0x0188_0b00),
        (0x7c, 0x0188_0c00),
        (0xa40, 0x0188_0d00),
        (0xa44, 0x0188_0e00),
    ] {
        w32_both(r, sm, AUDIO_ADDR + off, addr);
    }
    w32_both(r, sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
    for i in 0..0x18u32 {
        w8_both(r, sm, AUDIO_ADDR + 8 + i, (0x40 + i) as u8);
    }
}

#[test]
fn check_fe_held_jukebox_and_controller() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    init_audio(&mut r, &mut sm);

    // 1. Music_EndTricky (0x21c4d0)
    for &n in &[0i32, 3] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e50, n as u32);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e54, 9);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3704, 1);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_c4d0, &[AUDIO_ADDR]);
        music_end_tricky(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e50), sm.r32(AUDIO_ADDR + 0x6e50));
    }

    // 2..8. FEHeld20And00, 01, 02, 32, FESound01, FESound11ThenScreen, StopFEHeld
    for &(addr, f) in &[
        (0x0021_c808u32, audio_play_fe_held20_and_00 as fn(&mut dyn SndMem, &mut dyn AudioFinalEnv, u32)),
        (0x0021_c868, audio_play_fe_held01),
        (0x0021_c8a8, audio_play_fe_held02),
        (0x0021_c8e8, audio_play_fe_held32),
        (0x0021_c930, audio_play_fe_sound01),
    ] {
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(VFN_PLAY_FE, 0x123);
        }
        run_call(&mut r, addr, &[AUDIO_ADDR]);
        f(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7450), sm.r32(AUDIO_ADDR + 0x7450));
    }

    for &f3714 in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3714, f3714);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7454, 0);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_c960, &[AUDIO_ADDR]);
        audio_play_fe_sound11_then_screen(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7454), sm.r32(AUDIO_ADDR + 0x7454));
    }

    for &(h, dead) in &[(0u32, 0u32), (0x44, 0), (0x44, 1)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7450, h);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7454, 0);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3338, dead);
        }
        run_call(&mut r, 0x0021_c9a8, &[AUDIO_ADDR]);
        audio_stop_fe_held(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7450), sm.r32(AUDIO_ADDR + 0x7450));
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7454), sm.r32(AUDIO_ADDR + 0x7454));
    }

    // 9..11. Jukebox_Open, Jukebox_PlayTrack, Music_StopStreamAndFade
    for st in [&st_r, &st_o] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        m.ret_map.insert(0x0021_1f38, 0x99);
    }
    run_call(&mut r, 0x0021_cf38, &[AUDIO_ADDR]);
    jukebox_open(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e98, 4);
    for &(idx, cmp_ret) in &[(4i32, 1u32), (2, 0), (2, 1)] {
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002f_d008, cmp_ret);
        }
        run_call(&mut r, 0x0021_cfa0, &[AUDIO_ADDR, idx as u32]);
        jukebox_play_track(&mut sm, &mut env, AUDIO_ADDR, idx);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0021_d078, &[AUDIO_ADDR]);
    music_stop_stream_and_fade(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    // 12..15. OnMeterFilled, ResumeAfterSpeech, GetMusicFx, vf3_21e6c0
    w32_both(&mut r, &mut sm, RIDER_ADDR + 0x58a8, 3);
    for &(is_rep, r418, listener, fx_on) in &[
        (1u32, -1i32, RIDER_ADDR, 1u32),
        (0, 0, RIDER_ADDR, 1),
        (0, -1, RIDER_ADDR + 0x100, 1),
        (0, -1, RIDER_ADDR, 1),
        (0, -1, RIDER_ADDR, 0),
    ] {
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x418, r418 as u32);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3844, fx_on);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e88, 0);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e8c, 0);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e90, 0);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_bfd0, is_rep);
            m.ret_map.insert(0x0020_ed20, listener);
            m.ret_map.insert(0x0021_1f38, 0x55);
        }
        run_call(&mut r, 0x0021_dce0, &[AUDIO_ADDR, RIDER_ADDR]);
        sfx_on_meter_filled(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e90), sm.r32(AUDIO_ADDR + 0x6e90));
    }

    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0021_e4f0, &[AUDIO_ADDR]);
    audio_resume_after_speech(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3844, 1);
    assert_eq!(
        run_call(&mut r, 0x0021_e688, &[AUDIO_ADDR]),
        audio_get_music_fx(&sm, AUDIO_ADDR)
    );

    for st in [&st_r, &st_o] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        m.ret_map.insert(0x0023_d4a8, 0xbeef);
    }
    assert_eq!(
        run_call(&mut r, 0x0021_e6c0, &[AUDIO_ADDR]),
        bx_audio_vf3(&mut sm, &mut env)
    );

    // 16..18. cController::vf7_21e9d0, Audio_UpdateSystems, BankInstance_Update (unstubbed)
    w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x8e0, INST_ADDR);
    for &paused in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x8dc, paused);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        r.cpu.set_f(12, 0.016);
        run_call(&mut r, 0x0021_e9d0, &[AUDIO_ADDR]);
        controller_vf7(&mut sm, &mut env, AUDIO_ADDR, 0.016);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    r.cpu.set_f(12, 0.033);
    run_call(&mut r, 0x0021_eb70, &[AUDIO_ADDR]);
    audio_update_systems(&mut sm, &mut env, AUDIO_ADDR, 0.033);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    // BankInstance_Update (0x21e8f0) unstubbed
    let st_r2 = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r2) = setup_runner(&st_r2, &[0x0021_e8f0]) else {
        return;
    };
    let st_o2 = Rc::new(RefCell::new(MockState::default()));
    let mut env2 = MockEnv(st_o2.clone());
    let mut sm2 = Sm::default();
    w32_both(&mut r2, &mut sm2, OWNER_ADDR + 4, OWNER_VT);
    w32_both(&mut r2, &mut sm2, OWNER_VT + 8, 4); // delta = 4 in lo half
    w32_both(&mut r2, &mut sm2, OWNER_VT + 12, VFN_INST_CB);
    for &(done, dt, idx, a0_field) in &[
        (1u32, 0.016f32, 0i16, 0u32),
        (0, 0.0, 0, 0),
        (0, 0.016, 0, 0),
        (0, 0.016, -1, VFN_INST_DIRECT),
        (0, 0.016, 2, 4),
    ] {
        w16_both(&mut r2, &mut sm2, INST_ADDR + 0x9c, 8);
        w16_both(&mut r2, &mut sm2, INST_ADDR + 0x9e, idx as u16);
        w32_both(&mut r2, &mut sm2, INST_ADDR + 0xa0, a0_field);
        for st in [&st_r2, &st_o2] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_aa20, done);
        }
        r2.cpu.set_f(12, dt);
        run_call(&mut r2, 0x0021_e8f0, &[INST_ADDR, OWNER_ADDR]);
        bank_instance_update(&mut sm2, &mut env2, INST_ADDR, OWNER_ADDR, dt);
        assert_eq!(st_r2.borrow().calls, st_o2.borrow().calls);
    }
}

#[test]
fn check_speech_and_clip_sound() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    init_audio(&mut r, &mut sm);

    // 19..20. Speech_OnScriptCue47 & 48
    for &(is_rep, is_human) in &[(1u32, 1u32), (0, 0), (0, 1)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x41c, is_human);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_bfd0, is_rep);
            m.ret_map.insert(0x0021_1f38, 0x77);
        }
        run_call(&mut r, 0x0023_40b8, &[AUDIO_ADDR, RIDER_ADDR]);
        speech_on_script_cue47(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR, SCRATCH);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0023_4308, &[AUDIO_ADDR, RIDER_ADDR]);
        speech_on_script_cue48(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR, SCRATCH);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 21..22. Speech_InitCharScriptSamples & FreeCharScriptSamples
    for &init in &[1u32, 0] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e64, init);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.alloc_cursor = HEAP_BASE;
        }
        run_call(&mut r, 0x0023_55c8, &[AUDIO_ADDR]);
        speech_init_char_script_samples(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7dd4), sm.r32(AUDIO_ADDR + 0x7dd4));
    }

    for &(init, ptr) in &[(0u32, 0u32), (1, 0), (1, RING_ADDR)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e64, init);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7dd4, ptr);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0023_56a0, &[AUDIO_ADDR]);
        speech_free_char_script_samples(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7dd4), sm.r32(AUDIO_ADDR + 0x7dd4));
    }

    // 23..25. Sfx_OnClipPlay, Sfx_PlayClipSound, SpeechSys_StopCharScript
    run_call(&mut r, 0x0023_5778, &[AUDIO_ADDR]);
    sfx_on_clip_play();

    wf32_both(&mut r, &mut sm, GLOBAL_CLIP_RANGE, 45.0);
    w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7dd4, RING_ADDR);
    w32_both(&mut r, &mut sm, RING_ADDR, 4);
    w32_both(&mut r, &mut sm, RING_ADDR + 4, RING_BUF);
    w32_both(&mut r, &mut sm, RING_BUF, 7);
    w32_both(&mut r, &mut sm, RING_BUF + 4, 0xffff_fffe); // -2 sentinel
    for &(en, f6e64, clip_id, head, tail) in &[
        (0u32, 0u32, 10i32, 0u32, 0u32),
        (1, 0, 0x15, 0, 0),
        (1, 0, 0x80 + 0x50, 0, 0),
        (1, 0, 0x80 + 0x51, 0, 0),
        (1, 0, 0x99, 0, 0),
        (1, 0, 0x3e8, 0, 0),
        (1, 1, 0x3e8, 0, 0),
        (1, 1, 0x3e8, 2, 0),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7dd0, en);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e64, f6e64);
        w32_both(&mut r, &mut sm, RING_ADDR + 8, head);
        w32_both(&mut r, &mut sm, RING_ADDR + 0x0c, tail);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_fc60, 1);
            m.ret_map.insert(0x0021_1f38, 0xaa);
            m.ret_map.insert(0x0020_c948, 0xbb);
            m.ret_map.insert(0x0020_c200, VOICE_ADDR);
            m.ret_map.insert(0x0022_8e10, 9);
        }
        run_call(&mut r, 0x0023_5780, &[AUDIO_ADDR, RIDER_ADDR, clip_id as u32]);
        sfx_play_clip_sound(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR, clip_id);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls, "clip {clip_id:#x}");
        assert_eq!(r32_runner(&mut r.mem, RING_ADDR + 0x0c), sm.r32(RING_ADDR + 0x0c));
        assert_eq!(r32_runner(&mut r.mem, VOICE_ADDR + 0x68), sm.r32(VOICE_ADDR + 0x68));
    }

    w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e08, 0x77);
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0023_5b70, &[AUDIO_ADDR]);
    speech_sys_stop_char_script(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
}
