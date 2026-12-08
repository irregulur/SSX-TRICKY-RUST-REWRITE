//! Bit-for-bit runner verification for all 25 `audio` race-control, gameplay SFX, and
//! board-config functions (`0x214e00..0x21c078`, row X3j).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_data::snowsfx::{compile_all, MODES, SURFACES};
use tricky_game::audio_sfx_check::{
    audio_big_air_music_duck, audio_get_rider_pos, audio_on_race_go, audio_play_countdown_beep,
    audio_play_pause_sound, audio_play_score_tick, audio_pause_all, audio_rider_count,
    audio_set_music_mode4, audio_start_race_music, audio_unpause_all, audio_stop_intro_stream,
    audio_update_crowd_boxes, sfx_mute_rider_loops, sfx_on_boost, sfx_on_grab_held,
    sfx_on_meter_add, sfx_pickup_multiplier, sfx_pickup_time, sfx_play_wipeout_slide,
    sfx_spin_trick_start, sfx_spin_trick_stop, sfx_unmute_rider_loops, sfx_update_boost_stop,
    AudioSfxEnv, GLOBAL_APP_PTR, GLOBAL_BIGAIR_CUR, GLOBAL_BIGAIR_PREV, GLOBAL_COURSE_ID,
    GLOBAL_GAME_MODE, GLOBAL_WORLD_TRIGGER_MGR,
};
use tricky_game::libsnd_dsp::SndMem;

const AUDIO_ADDR: u32 = 0x0160_0000;
const VTABLE_ADDR: u32 = 0x0162_0000;
const APP_ADDR: u32 = 0x0163_0000;
const GAME_ADDR: u32 = 0x0163_1000;
const FE_ADDR: u32 = 0x0163_2000;
const RACE_ADDR: u32 = 0x0163_3000;
const RIDER_ADDR: u32 = 0x0164_0000;
const WIPEOUT_ADDR: u32 = 0x0165_0000;
const MGR_ADDR: u32 = 0x0166_0000;
const SLOT_BASE: u32 = 0x0167_0000;
const VFN_PLAY_FE: u32 = 0x007f_5000;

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
}

impl MockState {
    fn ret_for(&self, t: u32) -> u32 {
        *self.ret_map.get(&t).unwrap_or(&0)
    }
}

struct MockEnv(Rc<RefCell<MockState>>);

impl AudioSfxEnv for MockEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut st = self.0.borrow_mut();
        if target == 0x002f_b468 {
            st.calls.push((target, args.to_vec()));
            let (dst, val, len) = (args[0], args[1] as u8, args[2]);
            for i in 0..len {
                mem.w8(dst.wrapping_add(i), val);
            }
            return dst;
        }
        if target == 0x0021_1f38 {
            st.calls.push((target, args.to_vec()));
            return SLOT_BASE + args[1] * 4;
        }
        st.calls.push((target, args.to_vec()));
        st.ret_for(target)
    }
}

fn setup_runner(st: &Rc<RefCell<MockState>>, skip: &[u32]) -> Option<Runner> {
    let mut r = Runner::from_env()?;

    // 0-arg targets
    for t in [0x0023_d4a8u32, 0x002d_0908, 0x002d_0938] {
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
        0x0022_5ce0u32,
        0x0021_0b50,
        0x0021_51c8,
        0x0021_5220,
        0x0022_5260,
        0x0022_e360,
        0x0021_0a38,
        0x0023_34b0,
        0x0020_bfe8,
        0x0022_5240,
        0x0022_9e00,
        0x0022_9e68,
        0x0020_c040,
        0x0020_c3e8,
        0x0020_c948,
        0x0021_e688,
        0x002d_3338,
        0x0020_f630,
        0x0020_f8c0,
        0x0024_0ed8,
    ] {
        if skip.contains(&t) {
            continue;
        }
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
        0x0020_f998u32,
        0x0022_9fa0,
        0x0022_5380,
        0x0022_53e8,
        0x0022_10c8,
        0x0022_10a8,
        0x0020_ed20,
        0x0011_f440,
        0x0020_d928,
        0x0020_fc60,
        0x0023_3e78,
        0x0022_5428,
        0x0026_fe50,
    ] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 0x21bfd0: 1-arg or 2-arg depending on caller; check skip_2arg
    {
        let s = st.clone();
        let two_arg = skip.contains(&0x0021_bfd0);
        r.stub(0x0021_bfd0, move |c, _| {
            let mut m = s.borrow_mut();
            if two_arg {
                m.calls
                    .push((0x0021_bfd0, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            } else {
                m.calls.push((0x0021_bfd0, vec![c.gpr(4) as u32]));
            }
            let rv = m.ret_for(0x0021_bfd0);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 0x211f38 returns SLOT_BASE + idx*4
    {
        let s = st.clone();
        r.stub(0x0021_1f38, move |c, _| {
            let a0 = c.gpr(4) as u32;
            let a1 = c.gpr(5) as u32;
            s.borrow_mut().calls.push((0x0021_1f38, vec![a0, a1]));
            let p = SLOT_BASE + a1 * 4;
            c.set_gpr(2, p as i32 as i64 as u64);
        });
    }

    // 3-arg targets
    for t in [0x0020_c200u32, VFN_PLAY_FE] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls
                .push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 4-arg target: 0x224e68
    {
        let s = st.clone();
        r.stub(0x0022_4e68, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0022_4e68,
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

    // 5-arg target: 0x229f18
    {
        let s = st.clone();
        r.stub(0x0022_9f18, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0022_9f18,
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

    // 2-int + 1-float: 0x21d610, 0x20f9b0
    for t in [0x0021_d610u32, 0x0020_f9b0] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                t,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.f(12).to_bits()],
            ));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 3-int + 1-float: 0x20c2a0, 0x20ba00
    for t in [0x0020_c2a0u32, 0x0020_ba00] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                t,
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

    // 64-bit arg1: 0x222df0
    {
        let s = st.clone();
        r.stub(0x0022_2df0, move |c, _| {
            let a1 = c.gpr(5);
            s.borrow_mut().calls.push((
                0x0022_2df0,
                vec![c.gpr(4) as u32, a1 as u32, (a1 >> 32) as u32],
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
    w16_both(r, sm, VTABLE_ADDR + 0x68, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x6c, VFN_PLAY_FE);
    for &(off, addr) in &[
        (0x24u32, 0x0168_0000u32),
        (0x38, 0x0168_0200),
        (0x3c, 0x0168_0300),
        (0x40, 0x0168_0400),
        (0x64, 0x0168_0500),
        (0x68, 0x0168_0600),
        (0x6c, 0x0168_0700),
        (0x70, 0x0168_0800),
        (0x74, 0x0168_0900),
        (0x78, 0x0168_0b00),
        (0x7c, 0x0168_0c00),
        (0xa40, 0x0168_0d00),
        (0xa44, 0x0168_0e00),
    ] {
        w32_both(r, sm, AUDIO_ADDR + off, addr);
    }
    w32_both(r, sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
    for i in 0..0x18u32 {
        w8_both(r, sm, AUDIO_ADDR + 8 + i, (0x30 + i) as u8);
    }
}

#[test]
fn check_race_control_and_bigair_helpers() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    init_audio(&mut r, &mut sm);

    // 1. Audio_SetMusicMode4 (0x214e00)
    run_call(&mut r, 0x0021_4e00, &[AUDIO_ADDR]);
    audio_set_music_mode4(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    // 2. Audio_StopIntroStream (0x214e08)
    for &f in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7448, f);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_4e08, &[AUDIO_ADDR]);
        audio_stop_intro_stream(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7448), sm.r32(AUDIO_ADDR + 0x7448));
    }

    // 3. Audio_StartRaceMusic (0x215220) — unstubbed
    let st_r2 = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r2) = setup_runner(&st_r2, &[0x0021_5220]) else {
        return;
    };
    let st_o2 = Rc::new(RefCell::new(MockState::default()));
    let mut env2 = MockEnv(st_o2.clone());
    let mut sm2 = Sm::default();
    for st in [&st_r2, &st_o2] {
        st.borrow_mut().ret_map.insert(0x0022_5ce0, 5);
    }
    run_call(&mut r2, 0x0021_5220, &[AUDIO_ADDR]);
    audio_start_race_music(&mut sm2, &mut env2, AUDIO_ADDR);
    assert_eq!(st_r2.borrow().calls, st_o2.borrow().calls);

    // 4. Audio_OnRaceGo (0x215288)
    w32_both(&mut r, &mut sm, GLOBAL_WORLD_TRIGGER_MGR, MGR_ADDR);
    w32_both(&mut r, &mut sm, GLOBAL_APP_PTR, APP_ADDR);
    w32_both(&mut r, &mut sm, APP_ADDR + 0x730, GAME_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x1c, RACE_ADDR);
    w32_both(&mut r, &mut sm, RACE_ADDR + 0x18, 0x4242);
    for &(mode, is_rep) in &[(6u32, 0u32), (1, 0), (1, 1)] {
        w32_both(&mut r, &mut sm, GLOBAL_GAME_MODE, mode);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0023_d4a8, 345);
            m.ret_map.insert(0x0021_bfd0, is_rep);
        }
        run_call(&mut r, 0x0021_5288, &[AUDIO_ADDR]);
        audio_on_race_go(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7ddc), sm.r32(AUDIO_ADDR + 0x7ddc));
    }

    // 5. Audio_UpdateCrowdBoxes (0x215370)
    for &(air_flag, air_t) in &[(0u32, 3.0f32), (1, 2.0), (1, 2.5)] {
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x424, air_flag);
        wf32_both(&mut r, &mut sm, RIDER_ADDR + 0x57f4, air_t);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_ed20, RIDER_ADDR);
        }
        run_call(&mut r, 0x0021_5370, &[AUDIO_ADDR, 1]);
        audio_update_crowd_boxes(&mut sm, &mut env, AUDIO_ADDR, 1);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 6..9. ResumeAll, PlayPauseSound, StopAll, PlayCountdownBeep
    for &paused in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3830, paused);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_53f8, &[AUDIO_ADDR]);
        audio_pause_all(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3830, paused);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_5488, &[AUDIO_ADDR]);
        audio_unpause_all(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }
    for &(addr, f) in &[
        (0x0021_5458u32, audio_play_pause_sound as fn(&mut dyn SndMem, &mut dyn AudioSfxEnv, u32)),
        (0x0021_6930, audio_play_countdown_beep),
    ] {
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, addr, &[AUDIO_ADDR]);
        f(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 10. Audio_BigAirMusicDuck (0x21b828)
    wf32_both(&mut r, &mut sm, SLOT_BASE + 4, 0.8);
    wf32_both(&mut r, &mut sm, SLOT_BASE + 16, 0.6);
    wf32_both(&mut r, &mut sm, SLOT_BASE + 24, 0.9);
    for &(in_air, air_t, f3708, course, prev, f5, f2_raw) in &[
        (0u32, 2.0f32, 0u32, 1u32, 1u32, 1.0f32, 2.0f32),
        (1, 1.0, 1, 1, 0, 1.0, 2.0),
        (1, 2.5, 0, 1, 0, 1.0, 2.0),
        (1, 3.0, 0, 7, 1, 2.0, -1.0),
        (1, 2.0, 1, 1, 0, 0.5, 3.0),
    ] {
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x424, in_air);
        wf32_both(&mut r, &mut sm, RIDER_ADDR + 0x57f4, air_t);
        wf32_both(&mut r, &mut sm, RIDER_ADDR + 0x57fc, f5);
        wf32_both(&mut r, &mut sm, RIDER_ADDR + 0x5800, f2_raw);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3708, f3708);
        w32_both(&mut r, &mut sm, GLOBAL_COURSE_ID, course);
        w32_both(&mut r, &mut sm, GLOBAL_BIGAIR_CUR, prev);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_ed20, RIDER_ADDR);
            m.ret_map.insert(0x0021_bfd0, 0);
        }
        run_call(&mut r, 0x0021_b828, &[AUDIO_ADDR]);
        audio_big_air_music_duck(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x389c), sm.r32(AUDIO_ADDR + 0x389c));
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x38a0), sm.r32(AUDIO_ADDR + 0x38a0));
        assert_eq!(r32_runner(&mut r.mem, GLOBAL_BIGAIR_CUR), sm.r32(GLOBAL_BIGAIR_CUR));
        assert_eq!(r32_runner(&mut r.mem, GLOBAL_BIGAIR_PREV), sm.r32(GLOBAL_BIGAIR_PREV));
    }

    // 11..12. Audio_GetRiderPos (0x21c010) & Audio_RiderCount (0x21c078)
    w32_both(&mut r, &mut sm, APP_ADDR + 0x734, FE_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x298, 6);
    for &game in &[GAME_ADDR, 0u32] {
        w32_both(&mut r, &mut sm, APP_ADDR + 0x730, game);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0024_0ed8, 0x1234);
            m.ret_map.insert(0x0026_fe50, 0x0169_0000);
        }
        let orig_p = run_call(&mut r, 0x0021_c010, &[AUDIO_ADDR, 2]);
        let ours_p = audio_get_rider_pos(&mut sm, &mut env, AUDIO_ADDR, 2);
        assert_eq!(orig_p, ours_p);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        let orig_c = run_call(&mut r, 0x0021_c078, &[]);
        assert_eq!(orig_c, audio_rider_count(&sm));
    }
}

#[test]
fn check_gameplay_sfx_functions() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[0x0021_bfd0]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    init_audio(&mut r, &mut sm);

    // 13..15. MuteRiderLoops, UnmuteRiderLoops, OnGrabHeld
    run_call(&mut r, 0x0021_8318, &[AUDIO_ADDR, RIDER_ADDR]);
    sfx_mute_rider_loops(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
    run_call(&mut r, 0x0021_8b68, &[AUDIO_ADDR, RIDER_ADDR]);
    sfx_unmute_rider_loops(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
    run_call(&mut r, 0x0021_8e20, &[AUDIO_ADDR, RIDER_ADDR]);
    sfx_on_grab_held();
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    // 16. Sfx_PlayWipeoutSlide (0x218700)
    w32_both(&mut r, &mut sm, WIPEOUT_ADDR + 0x60, RIDER_ADDR);
    wf32_both(&mut r, &mut sm, RIDER_ADDR + 0x798, 450.0);
    for &(prev_h, is_human, dist_ret, vol_ret) in &[
        (1i32, 1u32, 0i32, 60i32),
        (-1, 0, -1, 60),
        (-1, 0, 0, 200),
        (-1, 1, 0, -10),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x5ae8, prev_h as u32);
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x41c, is_human);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_f9b0, dist_ret as u32);
            m.ret_map.insert(0x0020_d928, vol_ret as u32);
            m.ret_map.insert(0x0020_fc60, 2);
            m.ret_map.insert(0x0020_c948, 0x77);
        }
        run_call(&mut r, 0x0021_8700, &[AUDIO_ADDR, WIPEOUT_ADDR]);
        sfx_play_wipeout_slide(&mut sm, &mut env, AUDIO_ADDR, WIPEOUT_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, RIDER_ADDR + 0x5ae8), sm.r32(RIDER_ADDR + 0x5ae8));
        assert_eq!(r32_runner(&mut r.mem, RIDER_ADDR + 0x5aec), sm.r32(RIDER_ADDR + 0x5aec));
    }

    // 17..18. SpinTrickStart (0x218b78) & SpinTrickStop (0x218e28)
    for &(fx_on, is_human) in &[(0u32, 1u32), (1, 0), (1, 1)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x41c, is_human);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_e688, fx_on);
            m.ret_map.insert(0x0020_fc60, 1);
        }
        run_call(&mut r, 0x0021_8b78, &[AUDIO_ADDR, RIDER_ADDR]);
        sfx_spin_trick_start(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    w32_both(&mut r, &mut sm, RIDER_ADDR + 0x460, 2);
    for &(h, voice) in &[(0xffff_ffffu32, 0u32), (5, 0), (5, 0x0169_5555)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e0c + 8, h);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_c200, voice);
        }
        run_call(&mut r, 0x0021_8e28, &[AUDIO_ADDR, RIDER_ADDR]);
        sfx_spin_trick_stop(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e0c + 8),
            sm.r32(AUDIO_ADDR + 0x6e0c + 8)
        );
    }

    // 19..21. OnMeterAdd, UpdateBoostStop, OnBoost
    for &(is_rep, is_human, cnt) in &[(1u32, 1u32, 0u32), (0, 0, 0), (0, 1, 0), (0, 1, 2)] {
        w32_both(&mut r, &mut sm, RIDER_ADDR + 0x41c, is_human);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e3c, cnt);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e38, 0x33);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_bfd0, is_rep);
        }
        run_call(&mut r, 0x0021_91c0, &[AUDIO_ADDR, RIDER_ADDR]);
        sfx_on_meter_add(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_9760, &[AUDIO_ADDR, RIDER_ADDR]);
        sfx_update_boost_stop(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e3c), sm.r32(AUDIO_ADDR + 0x6e3c));

        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_97d8, &[AUDIO_ADDR, RIDER_ADDR]);
        sfx_on_boost(&mut sm, &mut env, AUDIO_ADDR, RIDER_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 22..24. PickupMultiplier, PickupTime, PlayScoreTick
    for &v in &[2.0f32, 3.0, 5.0, 10.0] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        r.cpu.set_f(12, v);
        run_call(&mut r, 0x0021_9d70, &[AUDIO_ADDR]);
        sfx_pickup_multiplier(&mut sm, &mut env, AUDIO_ADDR, v);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        r.cpu.set_f(12, v);
        run_call(&mut r, 0x0021_9fc0, &[AUDIO_ADDR]);
        sfx_pickup_time(&mut sm, &mut env, AUDIO_ADDR, v);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    for &dead in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x742c, 0x44);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3338, dead);
            m.ret_map.insert(0x0020_c948, 0x55);
        }
        run_call(&mut r, 0x0021_a210, &[AUDIO_ADDR]);
        audio_play_score_tick(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x742c), sm.r32(AUDIO_ADDR + 0x742c));
    }
}

#[test]
fn check_sfx_load_board_config_synthetic() {
    // 25. Sfx_LoadBoardConfig (0x21a7c8) via Sfx_LoadSurfaceConfig (0x210c38) on synthetic
    // in-memory SNOW.INF covering every opcode (zero TRICKY_CONFIG_DIR dependency).
    let snow = b"\
[PACK]
[GLIDE]
LOAD SLIP
LOAD DIG
LOAD LEAN
LOAD BOARD
LOAD BEND
LOADCONST 42
MAP 100
SQUARE
SQRT
LOG
ADD 5
SUB 3
MUL 2
DIV 4
NEG
ABS
BOUND -10 127
PUSH
POP
SADD
SSUB
SMUL
SDIV
ASSIGNVOL
ASSIGNBEND
UNKNOWN_OP
[AIGLIDE]
LOAD BOARD
ASSIGNVOL
[CARVE]
LOAD SLIP
ASSIGNBEND
";
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    for a in [
        0x2217d8u32,
        0x2217f0,
        0x2218c0,
        0x221988,
        0x221a00,
        0x221af0,
        0x221b60,
        0x221918,
        0x221be8,
        0x221c90,
        0x221d58,
        0x221da0,
        0x221de8,
        0x221e90,
        0x221ef8,
        0x221f70,
        0x221fd8,
        0x21a7c8,
        0x2cc808,
    ] {
        r.allow(a);
    }
    fn read_cstr(m: &mut r5900::Mem, mut a: u32) -> Vec<u8> {
        let mut v = Vec::new();
        loop {
            let mut b = [0u8];
            m.read(a, &mut b).unwrap();
            if b[0] == 0 {
                return v;
            }
            v.push(b[0]);
            a += 1;
        }
    }
    r.stub(0x002f_cc98, |c, m| {
        let (a, b) = (read_cstr(m, c.gpr(4) as u32), read_cstr(m, c.gpr(5) as u32));
        let eq = a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase());
        c.set_gpr(2, if eq { 0 } else { 1 });
    });
    r.stub(0x002f_caa0, |c, m| {
        let w = read_cstr(m, c.gpr(4) as u32);
        let s = String::from_utf8_lossy(&w).trim_start().to_string();
        let b = s.as_bytes();
        let mut e = 0;
        if e < b.len() && (b[e] == b'-' || b[e] == b'+') {
            e += 1;
        }
        let d = b[e..].iter().take_while(|x| x.is_ascii_digit()).count();
        if d > 0 {
            let v: i64 = s[..e + d].parse().unwrap();
            m.write_u32(c.gpr(6) as u32, v as i32 as u32);
            c.set_gpr(2, 1);
        } else {
            m.write_u32(c.gpr(6) as u32, 0);
            c.set_gpr(2, 0);
        }
    });
    r.stub(0x002f_b2b4, |c, m| {
        let (d, s, n) = (c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32);
        let mut buf = vec![0u8; n as usize];
        m.read(s, &mut buf).unwrap();
        m.write(d, &buf).unwrap();
        c.set_gpr(2, d as u64);
    });
    let next_alloc = Rc::new(RefCell::new(0x0172_0000u32));
    {
        let na = next_alloc.clone();
        r.stub(0x002c_cf70, move |c, _| {
            let sz = c.gpr(5) as u32;
            let mut cur = na.borrow_mut();
            let p = *cur;
            *cur = (*cur + sz + 0x3f) & !0x3f;
            c.set_gpr(2, p as i32 as i64 as u64);
        });
    }
    let ini_buf = 0x0170_0000u32;
    r.mem.write(ini_buf, snow).unwrap();
    r.mem.write(ini_buf + snow.len() as u32, &[0]).unwrap();
    let snow_len = snow.len() as u32;
    r.stub(0x0022_1668, move |c, m| {
        let reader = c.gpr(4) as u32;
        m.write_u32(reader, snow_len);
        m.write_u32(reader + 4, ini_buf);
        m.write_u32(reader + 8, ini_buf);
        c.set_gpr(2, reader as u64);
    });
    for a in [0x0022_1788u32, 0x0011_4f80] {
        r.stub(a, |_, _| {});
    }

    let snd = 0x0171_0000u32;
    run_call(&mut r, 0x0021_0c38, &[snd]);

    let ours = compile_all(snow);
    for (m_i, _) in MODES.iter().enumerate() {
        for (s_i, _) in SURFACES.iter().enumerate() {
            let entry = snd + 0x745c + (s_i as u32) * 0x50 + (m_i as u32) * 0x320;
            let ptr = r.mem.read_u32(entry);
            let len = r.mem.read_u32(entry + 0x44) as usize;
            let mut orig_bytes = vec![0u8; len];
            if ptr != 0 && len > 0 {
                r.mem.read(ptr, &mut orig_bytes).unwrap();
            }
            assert_eq!(orig_bytes, ours[m_i][s_i], "mode {m_i} surface {s_i}");
        }
    }
}
