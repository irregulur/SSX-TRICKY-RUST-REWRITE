//! Bit-for-bit runner verification for all 19 `audio` system-lifecycle & race-audio
//! functions (`0x193c68`, `0x20da50..0x212270`, row X3h).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_sys_check::{
    audio_cancel_race_events, audio_create_system, audio_delete_system, audio_free_course_audio,
    audio_get_listener_rider, audio_in_game_update, audio_race_init, audio_set_music_fx,
    audio_shutdown, audio_shutdown_race, audio_start_frontend_music, audio_stop_music_and_speech,
    audio_stop_race_audio, bx_audio_ctor, bx_audio_vf14, bx_audio_vf15,
    replay_start_rider_sounds, snd_mgr_get_slot, snd_mgr_get_volume, AudioSysEnv,
    GLOBAL_APP_PTR, GLOBAL_AUDIO_PTR, GLOBAL_AUDIO_SPEAKER_MODE, GLOBAL_COURSE_ID,
    GLOBAL_GAME_MODE, GLOBAL_INTRO_FADE, GLOBAL_WORLD_TRIGGER_MGR,
};
use tricky_game::libsnd_dsp::SndMem;

const AUDIO_ADDR: u32 = 0x0140_0000;
const VTABLE_ADDR: u32 = 0x0142_0000;
const APP_ADDR: u32 = 0x0143_0000;
const GAME_ADDR: u32 = 0x0143_1000;
const RACE_ADDR: u32 = 0x0143_2000;
const REPLAY_ADDR: u32 = 0x0143_3000;
const RIDER0_ADDR: u32 = 0x0144_0000;
const RIDER1_ADDR: u32 = 0x0144_8000;
const STATS0_ADDR: u32 = 0x0145_0000;
const STATS1_ADDR: u32 = 0x0145_1000;
const MGR_ADDR: u32 = 0x0146_0000;
const HEAP_BASE: u32 = 0x0147_0000;

const VFN_DTOR: u32 = 0x007f_3000;
const VFN_RAND: u32 = 0x007f_3010;
const VFN_STOP: u32 = 0x007f_3020;
const VFN_CANCEL: u32 = 0x007f_3030;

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
    ret_seq: HashMap<u32, VecDeque<u32>>,
    alloc_ret: u32,
}

impl MockState {
    fn ret_for(&mut self, t: u32) -> u32 {
        if let Some(q) = self.ret_seq.get_mut(&t) {
            if let Some(v) = q.pop_front() {
                return v;
            }
        }
        *self.ret_map.get(&t).unwrap_or(&0)
    }
}

struct MockEnv(Rc<RefCell<MockState>>);

impl AudioSysEnv for MockEnv {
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
                st.alloc_ret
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
    for t in [0x0023_d4a8u32] {
        if skip.contains(&t) {
            continue;
        }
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
        0x0021_0a38u32,
        0x0020_d9f0,
        0x0021_2018,
        0x0021_b828,
        0x0021_c6d0,
        0x0021_d0c0,
        0x0021_5658,
        0x0021_5488,
        0x0022_5240,
        0x0022_9d98,
        0x0020_9a98,
        0x0022_88d8,
        0x0022_5280,
        0x0020_8c48,
        0x0022_2db0,
        0x0023_56a0,
        0x0020_f8c0,
        0x0022_5660,
        0x0021_5220,
        0x0021_51c8,
        0x002c_fbb0,
        0x002c_ed00,
        0x0011_4f80,
        0x0023_0d78,
        0x0022_0bb8,
        0x0021_c4d0,
        0x0021_d5c8,
        0x0022_e360,
        0x0021_0b50,
        VFN_RAND,
        VFN_STOP,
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

    // 1-arg float-return target: 0x155410
    if !skip.contains(&0x0015_5410) {
        let s = st.clone();
        r.stub(0x0015_5410, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((0x0015_5410, vec![c.gpr(4) as u32]));
            let rv = m.ret_for(0x0015_5410);
            c.set_f(0, f32::from_bits(rv));
        });
    }

    // 2-arg targets
    for t in [
        0x0021_bca8u32,
        0x0021_ce78,
        0x0020_fb68,
        0x0022_a2b8,
        0x0020_ed20,
        0x0021_bfd0,
        0x0018_14a8,
        0x0019_3ce0,
        0x0017_f1f0,
        0x0022_a178,
        0x0022_9f60,
        0x0020_f998,
        0x0022_53e8,
        0x0021_1f38,
        0x0022_5380,
        0x0022_8d10,
        0x0020_a508,
        0x0021_4e60,
        0x0022_9d40,
        0x0020_a5f0,
        0x0020_a628,
        0x0022_9fa0,
        0x0021_5c28,
        VFN_DTOR,
    ] {
        if skip.contains(&t) {
            continue;
        }
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 3-arg targets
    for t in [0x002c_c808u32, 0x0020_c200, 0x0022_a228] {
        if skip.contains(&t) {
            continue;
        }
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls
                .push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 4-arg targets
    for t in [
        0x0020_db18u32,
        0x0021_e8a0,
        0x0020_bd68,
        0x0020_abb8,
        0x0022_4e68,
    ] {
        if skip.contains(&t) {
            continue;
        }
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
                ],
            ));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 5-arg targets
    for t in [0x0022_9ed0u32, 0x0022_9f18, 0x0021_5998] {
        if skip.contains(&t) {
            continue;
        }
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
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 2-int + 1-float targets: 0x211db0, 0x21eb70, 0x21d610, 0x20ee58
    for t in [0x0021_1db0u32, 0x0021_eb70, 0x0021_d610, 0x0020_ee58] {
        if skip.contains(&t) {
            continue;
        }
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

    // 1-int + 2-float: 0x226dd8
    {
        let s = st.clone();
        r.stub(0x0022_6dd8, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0022_6dd8,
                vec![c.gpr(4) as u32, c.f(12).to_bits(), c.f(13).to_bits()],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 2-int + 2-float: 0x211fb8
    {
        let s = st.clone();
        r.stub(0x0021_1fb8, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0021_1fb8,
                vec![
                    c.gpr(4) as u32,
                    c.gpr(5) as u32,
                    c.f(12).to_bits(),
                    c.f(13).to_bits(),
                ],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 3-int + 1-float: 0x20c2a0
    {
        let s = st.clone();
        r.stub(0x0020_c2a0, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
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

    // 64-bit arg1 targets: 0x222df0, VFN_CANCEL
    for t in [0x0022_2df0u32, VFN_CANCEL] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            let a1 = c.gpr(5);
            m.calls.push((
                t,
                vec![c.gpr(4) as u32, a1 as u32, (a1 >> 32) as u32],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 0x2ccf70 EA_Alloc
    {
        let s = st.clone();
        r.stub(0x002c_cf70, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x002c_cf70,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32],
            ));
            let p = m.alloc_ret;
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

fn setup_vtable(r: &mut Runner, sm: &mut Sm, obj: u32) {
    w32_both(r, sm, obj + 4, VTABLE_ADDR);
    w16_both(r, sm, VTABLE_ADDR + 8, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x0c, VFN_DTOR);
    w16_both(r, sm, VTABLE_ADDR + 0x20, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x24, VFN_RAND);
    w16_both(r, sm, VTABLE_ADDR + 0x30, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x34, VFN_STOP);
    w16_both(r, sm, VTABLE_ADDR + 0x38, 0);
    w32_both(r, sm, VTABLE_ADDR + 0x3c, VFN_CANCEL);
}

#[test]
fn check_create_delete_ctor_and_getters() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // 1. Replay_StartRiderSounds (0x193c68)
    w32_both(&mut r, &mut sm, GLOBAL_AUDIO_PTR, AUDIO_ADDR);
    for &(f54, f20) in &[(1u32, 0u32), (0, 9), (0, 2)] {
        w32_both(&mut r, &mut sm, REPLAY_ADDR + 0x54, f54);
        w32_both(&mut r, &mut sm, REPLAY_ADDR + 0x20, f20);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0019_3c68, &[REPLAY_ADDR]);
        replay_start_rider_sounds(&mut sm, &mut env, REPLAY_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, REPLAY_ADDR + 0x20),
            sm.r32(REPLAY_ADDR + 0x20)
        );
    }

    // 2. Audio_CreateSystem (0x20da50)
    for &(existing, alloc_ret, ctor_ret) in &[
        (AUDIO_ADDR, HEAP_BASE, AUDIO_ADDR),
        (0, 0, AUDIO_ADDR),
        (0, HEAP_BASE, AUDIO_ADDR),
    ] {
        w32_both(&mut r, &mut sm, GLOBAL_AUDIO_PTR, existing);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.alloc_ret = alloc_ret;
            m.ret_map.insert(0x0020_db18, ctor_ret);
        }
        run_call(&mut r, 0x0020_da50, &[2]);
        audio_create_system(&mut sm, &mut env, 2);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, GLOBAL_AUDIO_PTR),
            sm.r32(GLOBAL_AUDIO_PTR)
        );
    }

    // 3. Audio_DeleteSystem (0x20dad0)
    setup_vtable(&mut r, &mut sm, AUDIO_ADDR);
    for &existing in &[0u32, AUDIO_ADDR] {
        w32_both(&mut r, &mut sm, GLOBAL_AUDIO_PTR, existing);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0020_dad0, &[]);
        audio_delete_system(&mut sm, &mut env);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, GLOBAL_AUDIO_PTR),
            sm.r32(GLOBAL_AUDIO_PTR)
        );
    }

    // 4. SndMgr_GetVolume (0x211f20), SndMgr_GetSlot (0x211f38), Audio_SetMusicFx (0x212270)
    for idx in 0..5u32 {
        let vol = 0.125f32 * (idx as f32 + 1.0);
        wf32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3848 + idx * 0x0c, vol);
        run_call(&mut r, 0x0021_1f20, &[AUDIO_ADDR, idx]);
        assert_eq!(
            r.cpu.f(0).to_bits(),
            snd_mgr_get_volume(&sm, AUDIO_ADDR, idx).to_bits()
        );
        let orig_slot = run_call(&mut r, 0x0021_1f38, &[AUDIO_ADDR, idx]);
        assert_eq!(orig_slot, snd_mgr_get_slot(AUDIO_ADDR, idx));
    }
    for val in [0u32, 1, 7] {
        run_call(&mut r, 0x0021_2270, &[AUDIO_ADDR, val]);
        audio_set_music_fx(&mut sm, AUDIO_ADDR, val);
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x3844),
            sm.r32(AUDIO_ADDR + 0x3844)
        );
    }

    // 5. cBXAudio::cBXAudio (0x20db18) — unstubbed
    let st_r2 = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r2) = setup_runner(&st_r2, &[0x0020_db18]) else {
        return;
    };
    let st_o2 = Rc::new(RefCell::new(MockState::default()));
    let mut env2 = MockEnv(st_o2.clone());
    let mut sm2 = Sm::default();
    w32_both(&mut r2, &mut sm2, GLOBAL_AUDIO_SPEAKER_MODE, 2);
    for &alloc_ret in &[0u32, HEAP_BASE] {
        for st in [&st_r2, &st_o2] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.alloc_ret = alloc_ret;
        }
        let orig = run_call(&mut r2, 0x0020_db18, &[AUDIO_ADDR, 0x0e, 4, 3]);
        let ours = bx_audio_ctor(&mut sm2, &mut env2, AUDIO_ADDR, 0x0e, 4, 3);
        assert_eq!(orig, ours);
        assert_eq!(st_r2.borrow().calls, st_o2.borrow().calls);
        for &off in &[
            4u32, 0x3830, 0x3834, 0x3838, 0x3840, 0x3844, 0x38a4, 0x38a8, 0x38c0, 0x38c4, 0x38d4,
            0x38d8, 0x6e24, 0x6e28, 0x6e2c, 0x6e30, 0x6e68, 0x6e6c, 0x6e78, 0x7424, 0x743c, 0x7440,
            0x745c, 0x777c, 0x7a9c, 0x7dbc, 0x7dd4,
        ] {
            assert_eq!(
                r32_runner(&mut r2.mem, AUDIO_ADDR + off),
                sm2.r32(AUDIO_ADDR + off),
                "ctor +{off:#x}"
            );
        }
    }
}

#[test]
fn check_vf14_vf15_listener_and_ingame_update() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[0x0020_ed20, 0x0020_ee58]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // Queue arrays for vf14
    for &(off, addr) in &[
        (0x24u32, 0x0149_0000u32),
        (0x38, 0x0149_0200),
        (0x3c, 0x0149_0300),
        (0x40, 0x0149_0400),
        (0x64, 0x0149_0500),
        (0x68, 0x0149_0600),
        (0x6c, 0x0149_0700),
        (0x70, 0x0149_0800),
        (0x74, 0x0149_0900),
        (0x78, 0x0149_0b00),
        (0x7c, 0x0149_0c00),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + off, addr);
    }
    w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
    w8_both(&mut r, &mut sm, AUDIO_ADDR + 8, 0x7f);

    // 6. cBXAudio::vf14_20e430 (0x20e430)
    for &(s2_ret, f12, t0, s1_ret) in &[
        (-1i32, 0.0f32, 0u32, 0u32),
        (2, 0.0, 0, 0),
        (3, 12.5, 0x0145_5555, 0x0145_9999),
    ] {
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0022_9ed0, s2_ret as u32);
            m.ret_map.insert(0x0020_fb68, 4);
            m.ret_map.insert(0x0020_bd68, s1_ret);
            m.ret_map.insert(0x0022_a2b8, 0x77);
        }
        r.cpu.set_f(12, f12);
        let orig = run_call(
            &mut r,
            0x0020_e430,
            &[AUDIO_ADDR, 1, 2, 3, t0, 5, 6],
        ) as i32;
        let ours = bx_audio_vf14(&mut sm, &mut env, AUDIO_ADDR, 1, 2, 3, t0, 5, 6, f12);
        assert_eq!(orig, ours);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x20),
            sm.r32(AUDIO_ADDR + 0x20)
        );
    }

    // 7. Audio_GetListenerRider (0x20ed20)
    w32_both(&mut r, &mut sm, GLOBAL_APP_PTR, APP_ADDR);
    w32_both(&mut r, &mut sm, APP_ADDR + 0x730, GAME_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x1c, RACE_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x40, REPLAY_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0xa4 + 0x80, RIDER1_ADDR);
    w32_both(&mut r, &mut sm, RACE_ADDR + 0x88, 2);
    for &(is_replay, pidx, match_idx) in &[
        (0u32, 1i32, 0u32),
        (0, -1, 1),
        (1, 0, 1),
        (0, -1, 99),
    ] {
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_bfd0, is_replay);
            m.ret_map.insert(0x0018_14a8, RIDER0_ADDR);
            let mut seq = VecDeque::new();
            seq.push_back(u32::from(match_idx == 0));
            seq.push_back(u32::from(match_idx == 1));
            m.ret_seq.insert(0x0017_f1f0, seq.clone());
            m.ret_seq.insert(0x0019_3ce0, seq);
        }
        let orig = run_call(&mut r, 0x0020_ed20, &[AUDIO_ADDR, pidx as u32]);
        let ours = audio_get_listener_rider(&mut sm, &mut env, AUDIO_ADDR, pidx);
        assert_eq!(orig, ours);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 8. cBXAudio::vf15_20ea38 (0x20ea38) — with 0x20ed20 stubbed
    let st_r3 = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r3) = setup_runner(&st_r3, &[]) else {
        return;
    };
    let st_o3 = Rc::new(RefCell::new(MockState::default()));
    let mut env3 = MockEnv(st_o3.clone());
    let mut sm3 = Sm::default();
    for &(f1, f2) in &[
        (2.5f32, 0.3f32),
        (2.0, 0.0),
        (1.0, 0.1),
        (1.0, 0.3),
        (1.0, 0.7),
    ] {
        wf32_both(&mut r3, &mut sm3, RIDER0_ADDR + 0x57b8, f1);
        for st in [&st_r3, &st_o3] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0020_ed20, RIDER0_ADDR);
            m.ret_map.insert(0x0015_5410, f2.to_bits());
        }
        let orig = run_call(&mut r3, 0x0020_ea38, &[AUDIO_ADDR, 0xffff_ffff]);
        let ours = bx_audio_vf15(&mut sm3, &mut env3, AUDIO_ADDR, 0xffff_ffff);
        assert_eq!(orig, ours);
        assert_eq!(st_r3.borrow().calls, st_o3.borrow().calls);
    }

    // 9. Audio_InGameUpdate (0x20ee58) — with 0x20ed20 stubbed
    let st_r4 = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r4) = setup_runner(&st_r4, &[0x0020_ee58]) else {
        return;
    };
    let st_o4 = Rc::new(RefCell::new(MockState::default()));
    let mut env4 = MockEnv(st_o4.clone());
    let mut sm4 = Sm::default();
    setup_vtable(&mut r4, &mut sm4, AUDIO_ADDR);
    w32_both(&mut r4, &mut sm4, GLOBAL_APP_PTR, APP_ADDR);
    w32_both(&mut r4, &mut sm4, APP_ADDR + 0x730, GAME_ADDR);
    w32_both(&mut r4, &mut sm4, GAME_ADDR + 0x1c, RACE_ADDR);
    wf32_both(&mut r4, &mut sm4, GLOBAL_INTRO_FADE, 0.75);
    wf32_both(&mut r4, &mut sm4, AUDIO_ADDR + 0x7440, 0.4);
    w32_both(&mut r4, &mut sm4, RIDER0_ADDR + 0x110, 3);
    wf32_both(&mut r4, &mut sm4, RIDER0_ADDR + 0x1c, 0.5);

    for &(active, duck_slot, duck_play, duck_flag, state, course, rcount) in &[
        (0u32, 4u32, 0u32, 0u32, 2u32, 1u32, 6u32),
        (1, 1, 1, 0, 2, 1, 6),
        (1, 1, 0, 1, 3, 7, 6),
        (1, 4, 0, 0, 4, 2, 6),
        (1, 4, 0, 0, 6, 1, 6),
        (1, 4, 0, 0, 6, 1, 1),
        (1, 4, 0, 0, 6, 0x0a, 1),
    ] {
        w32_both(&mut r4, &mut sm4, AUDIO_ADDR + 0x743c, duck_slot);
        w32_both(&mut r4, &mut sm4, AUDIO_ADDR + 0x7444, duck_flag);
        w32_both(&mut r4, &mut sm4, AUDIO_ADDR + 0x6e34, state);
        w32_both(&mut r4, &mut sm4, AUDIO_ADDR + 0x6e44, 0x0f);
        w32_both(&mut r4, &mut sm4, GLOBAL_COURSE_ID, course);
        w32_both(&mut r4, &mut sm4, RACE_ADDR + 0x88, rcount);
        for st in [&st_r4, &st_o4] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0022_a178, duck_play);
            m.ret_map.insert(0x0020_d9f0, 2);
            m.ret_map.insert(0x0022_9f60, 1);
            m.ret_map.insert(VFN_RAND, 0x1234);
            m.ret_map.insert(0x0020_ed20, RIDER0_ADDR);
        }
        r4.cpu.set_f(12, 0.016);
        run_call(&mut r4, 0x0020_ee58, &[AUDIO_ADDR, active]);
        audio_in_game_update(&mut sm4, &mut env4, AUDIO_ADDR, active, 0.016);
        assert_eq!(st_r4.borrow().calls, st_o4.borrow().calls);
        assert_eq!(
            r32_runner(&mut r4.mem, AUDIO_ADDR + 0x7444),
            sm4.r32(AUDIO_ADDR + 0x7444)
        );
        assert_eq!(
            r32_runner(&mut r4.mem, AUDIO_ADDR + 0x6e44),
            sm4.r32(AUDIO_ADDR + 0x6e44)
        );
    }
}

#[test]
fn check_frontend_race_and_shutdown() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[0x0021_0b50]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    setup_vtable(&mut r, &mut sm, AUDIO_ADDR);

    // 10. Audio_StartFrontendMusic (0x20f430)
    for &lang in &[0u32, 3] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3838, lang);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_1f38, AUDIO_ADDR + 0x385c);
        }
        run_call(&mut r, 0x0020_f430, &[AUDIO_ADDR]);
        audio_start_frontend_music(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e68),
            sm.r32(AUDIO_ADDR + 0x6e68)
        );
    }

    // 11. Audio_StopMusicAndSpeech (0x20f530)
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0020_f530, &[AUDIO_ADDR]);
    audio_stop_music_and_speech(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    assert_eq!(
        r32_runner(&mut r.mem, AUDIO_ADDR + 0x7dd0),
        sm.r32(AUDIO_ADDR + 0x7dd0)
    );

    // 12. Audio_Shutdown (0x20f578)
    for &has_script in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e64, has_script);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0020_f578, &[AUDIO_ADDR]);
        audio_shutdown(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 13. Audio_CancelRaceEvents (0x210b50)
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0021_0b50, &[AUDIO_ADDR]);
    audio_cancel_race_events(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    for &off in &[0x6e80u32, 0x6e88, 0x6e8c, 0x6e90] {
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + off),
            sm.r32(AUDIO_ADDR + off)
        );
    }

    // 14. Audio_RaceInit (0x2116d8)
    w32_both(&mut r, &mut sm, GLOBAL_APP_PTR, APP_ADDR);
    w32_both(&mut r, &mut sm, APP_ADDR + 0x730, GAME_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x1c, RACE_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x40, REPLAY_ADDR);
    w32_both(&mut r, &mut sm, RACE_ADDR + 0x88, 2);
    w32_both(&mut r, &mut sm, RIDER0_ADDR + 0x41c, 1);
    w32_both(&mut r, &mut sm, RIDER0_ADDR + 0x464, STATS0_ADDR);
    w32_both(&mut r, &mut sm, STATS0_ADDR + 0x74, 3);
    w32_both(&mut r, &mut sm, RIDER1_ADDR + 0x41c, 0);
    w32_both(&mut r, &mut sm, RIDER1_ADDR + 0x464, STATS1_ADDR);
    for &(replay_active, mode) in &[(1u32, 1u32), (0, 6), (0, 1)] {
        w32_both(&mut r, &mut sm, REPLAY_ADDR + 0x4c, replay_active);
        w32_both(&mut r, &mut sm, GLOBAL_GAME_MODE, mode);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(VFN_RAND, 0x1000);
            m.ret_map.insert(0x0023_d4a8, 12345);
            let mut riders = VecDeque::new();
            riders.push_back(RIDER0_ADDR);
            riders.push_back(RIDER1_ADDR);
            m.ret_seq.insert(0x0018_14a8, riders);
        }
        run_call(&mut r, 0x0021_16d8, &[AUDIO_ADDR]);
        audio_race_init(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e68),
            sm.r32(AUDIO_ADDR + 0x6e68)
        );
    }

    // 15. Audio_FreeCourseAudio (0x211b18)
    for &has_script in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e64, has_script);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_1b18, &[AUDIO_ADDR]);
        audio_free_course_audio(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 16. Audio_ShutdownRace (0x211960) & Audio_StopRaceAudio (0x211b58) — with 0x210b50 stubbed
    let st_r2 = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r2) = setup_runner(&st_r2, &[]) else {
        return;
    };
    let st_o2 = Rc::new(RefCell::new(MockState::default()));
    let mut env2 = MockEnv(st_o2.clone());
    let mut sm2 = Sm::default();
    setup_vtable(&mut r2, &mut sm2, AUDIO_ADDR);
    w32_both(&mut r2, &mut sm2, AUDIO_ADDR + 0x8e8, 1);
    w32_both(&mut r2, &mut sm2, AUDIO_ADDR + 0x6e48, 4);
    for i in 0..10u32 {
        let base = AUDIO_ADDR + 0x745c + i * 0x50;
        w32_both(&mut r2, &mut sm2, base, 0x100 + i);
        w32_both(&mut r2, &mut sm2, base + 0x320, 0x200 + i);
        w32_both(&mut r2, &mut sm2, base + 0x640, 0x300 + i);
    }
    for st in [&st_r2, &st_o2] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        let mut poll = VecDeque::new();
        poll.push_back(1);
        poll.push_back(0);
        m.ret_seq.insert(0x0020_c200, poll);
    }
    run_call(&mut r2, 0x0021_1960, &[AUDIO_ADDR]);
    audio_shutdown_race(&mut sm2, &mut env2, AUDIO_ADDR);
    assert_eq!(st_r2.borrow().calls, st_o2.borrow().calls);
    assert_eq!(
        r32_runner(&mut r2.mem, AUDIO_ADDR + 0x745c),
        sm2.r32(AUDIO_ADDR + 0x745c)
    );

    w32_both(&mut r2, &mut sm2, GLOBAL_AUDIO_PTR, AUDIO_ADDR);
    w32_both(&mut r2, &mut sm2, GLOBAL_WORLD_TRIGGER_MGR, MGR_ADDR);
    w32_both(&mut r2, &mut sm2, AUDIO_ADDR + 0x80, 0x1000);
    w32_both(&mut r2, &mut sm2, AUDIO_ADDR + 0x6e38, 0x42);
    for &(mode, cnt) in &[(6u32, 0u32), (4, 1), (1, 0)] {
        w32_both(&mut r2, &mut sm2, GLOBAL_GAME_MODE, mode);
        w32_both(&mut r2, &mut sm2, AUDIO_ADDR + 0x6e3c, cnt);
        w32_both(&mut r2, &mut sm2, AUDIO_ADDR + 0x7dcc, 0x0000_00ff);
        for st in [&st_r2, &st_o2] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(VFN_RAND, 0x1000);
        }
        run_call(&mut r2, 0x0021_1b58, &[AUDIO_ADDR]);
        audio_stop_race_audio(&mut sm2, &mut env2, AUDIO_ADDR);
        assert_eq!(st_r2.borrow().calls, st_o2.borrow().calls);
        assert_eq!(
            r32_runner(&mut r2.mem, AUDIO_ADDR + 0x7dcc),
            sm2.r32(AUDIO_ADDR + 0x7dcc)
        );
    }
}
