//! Bit-for-bit runner verification for all 20 `audio` front-end, menu, and loading-screen
//! sound functions (`0x212300..0x214dd0`, row X3i).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_fe_check::{
    audio_load_loading_screen_bank, audio_play_fe_rider_change, audio_play_fe_screen_change,
    audio_play_fe_screen_sound20, audio_play_fe_sound11, audio_play_fe_sound12,
    audio_play_fe_sound30, audio_play_fe_sound32, audio_play_fe_sound32_gated,
    audio_play_fe_volume_test, audio_play_load_screen_loop, audio_play_menu_back_sound,
    audio_play_menu_error_sound, audio_play_menu_move_sound, audio_play_menu_tick_sound,
    audio_play_pause_volume_test, audio_play_text_cursor_sound, audio_poll_load_screen_bank,
    audio_stop_load_screen_loop, audio_unload_load_screen_bank, AudioFeEnv,
};
use tricky_game::libsnd_dsp::SndMem;

const AUDIO_ADDR: u32 = 0x0150_0000;
const VTABLE_ADDR: u32 = 0x0152_0000;
const BANKS_ADDR: u32 = 0x0153_0000;
const VFN_PLAY_FE: u32 = 0x007f_4000;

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

impl AudioFeEnv for MockEnv {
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
        st.calls.push((target, args.to_vec()));
        st.ret_for(target)
    }
}

fn setup_runner(st: &Rc<RefCell<MockState>>, skip: &[u32]) -> Option<Runner> {
    let mut r = Runner::from_env()?;

    // 0-arg targets
    for t in [0x002d_0908u32, 0x002d_0938] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 1-arg targets
    for t in [0x002d_3338u32, 0x0020_c948, 0x0021_2680] {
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
        0x0021_1f38u32,
        0x0021_1f50,
        0x0020_a5f0,
        0x0020_9088,
        0x0020_a508,
    ] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 3-arg target: VFN_PLAY_FE(this, bank, prog)
    {
        let s = st.clone();
        r.stub(VFN_PLAY_FE, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                VFN_PLAY_FE,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32],
            ));
            let rv = m.ret_for(VFN_PLAY_FE);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    // 3-int + 1-float: 0x20c2a0(this, h, flag, f12)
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

    // 4-arg target: 0x20a520
    {
        let s = st.clone();
        r.stub(0x0020_a520, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0020_a520,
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

    // 5-arg target: 0x20a5d0
    {
        let s = st.clone();
        r.stub(0x0020_a5d0, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0020_a5d0,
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
    w32_both(r, sm, AUDIO_ADDR + 0xa3c, BANKS_ADDR);
    for &(off, addr) in &[
        (0x24u32, 0x0154_0000u32),
        (0x38, 0x0154_0200),
        (0x3c, 0x0154_0300),
        (0x40, 0x0154_0400),
        (0x64, 0x0154_0500),
        (0x68, 0x0154_0600),
        (0x6c, 0x0154_0700),
        (0x70, 0x0154_0800),
        (0x74, 0x0154_0900),
        (0x78, 0x0154_0b00),
        (0x7c, 0x0154_0c00),
        (0xa40, 0x0154_0d00),
        (0xa44, 0x0154_0e00),
    ] {
        w32_both(r, sm, AUDIO_ADDR + off, addr);
    }
    w32_both(r, sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
    for i in 0..0x18u32 {
        w8_both(r, sm, AUDIO_ADDR + 8 + i, (0x20 + i) as u8);
    }
}

fn check_queue_entry(r: &mut Runner, sm: &Sm) {
    let idx = sm.r32(AUDIO_ADDR + 0x20);
    assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x20), idx);
    for arr_off in [0x40u32, 0xa40, 0xa44, 0x7c] {
        let a = sm.r32(AUDIO_ADDR + arr_off) + (idx << 2);
        assert_eq!(r32_runner(&mut r.mem, a), sm.r32(a), "arr {arr_off:#x}");
    }
    let a24 = sm.r32(AUDIO_ADDR + 0x24) + idx * 0x18;
    for j in 0..4u32 {
        let mut b = [0u8];
        r.mem.read(a24 + j, &mut b).unwrap();
        assert_eq!(b[0], sm.r8(a24 + j));
    }
}

#[test]
fn check_fe_and_screen_sounds() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[0x0021_2680]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    init_audio(&mut r, &mut sm);

    // 1..4. Gated32, 30, 12, 32, TextCursorSound
    for &gate in &[3u32, 4] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3714, gate);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_2300, &[AUDIO_ADDR]);
        audio_play_fe_sound32_gated(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    for &(addr, f) in &[
        (0x0021_2348u32, audio_play_fe_sound30 as fn(&mut dyn SndMem, &mut dyn AudioFeEnv, u32)),
        (0x0021_23c8, audio_play_fe_sound12),
        (0x0021_23f8, audio_play_fe_sound32),
        (0x0021_4dd0, audio_play_text_cursor_sound),
    ] {
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, addr, &[AUDIO_ADDR]);
        f(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 5..6. PlayFERiderChange (0x212428) & PlayFESound11 (0x212680)
    for &dead in &[0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7430, 0x55);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7434, 0x66);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3338, dead);
            m.ret_map.insert(0x0021_1f38, 0x99);
            m.ret_map.insert(0x0020_c948, 0x77);
        }
        run_call(&mut r, 0x0021_2428, &[AUDIO_ADDR]);
        audio_play_fe_rider_change(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7430), sm.r32(AUDIO_ADDR + 0x7430));
        check_queue_entry(&mut r, &sm);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_2680, &[AUDIO_ADDR]);
        audio_play_fe_sound11(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7434), sm.r32(AUDIO_ADDR + 0x7434));
        check_queue_entry(&mut r, &sm);
    }

    // 7..8. PlayFEScreenSound20 (0x2128d8) & PlayFEScreenChange (0x212960)
    for &(f3714, f7454, dead) in &[(0u32, 0u32, 0u32), (0, 1, 0), (1, 0, 1), (1, 1, 0)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x3714, f3714);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7454, f7454);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x7438, 0x88);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3338, dead);
            m.ret_map.insert(VFN_PLAY_FE, 0xab);
        }
        run_call(&mut r, 0x0021_28d8, &[AUDIO_ADDR]);
        audio_play_fe_screen_sound20(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_2960, &[AUDIO_ADDR]);
        audio_play_fe_screen_change(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7438), sm.r32(AUDIO_ADDR + 0x7438));
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x7454), sm.r32(AUDIO_ADDR + 0x7454));
    }
}

#[test]
fn check_volume_tests_menu_and_load_screen() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r, &[]) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();
    init_audio(&mut r, &mut sm);

    // 9..10. PlayFEVolumeTest (0x2129f8) & PlayPauseVolumeTest (0x212e98)
    for ch in [-2i32, -1, 0, 1, 2, 3, 4, 5] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_1f38, 0xaa);
            m.ret_map.insert(0x0021_1f50, 0xbb);
            m.ret_map.insert(0x0020_c948, 0xcc);
        }
        run_call(&mut r, 0x0021_29f8, &[AUDIO_ADDR, ch as u32]);
        audio_play_fe_volume_test(&mut sm, &mut env, AUDIO_ADDR, ch);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls, "fe_vol {ch}");

        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_2e98, &[AUDIO_ADDR, ch as u32]);
        audio_play_pause_volume_test(&mut sm, &mut env, AUDIO_ADDR, ch);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls, "pause_vol {ch}");
    }

    // 11..14. MenuTick, MenuMove, MenuBack, MenuError
    for &(addr, f) in &[
        (0x0021_3b38u32, audio_play_menu_tick_sound as fn(&mut dyn SndMem, &mut dyn AudioFeEnv, u32)),
        (0x0021_3d60, audio_play_menu_move_sound),
        (0x0021_3f88, audio_play_menu_back_sound),
        (0x0021_41d0, audio_play_menu_error_sound),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x6e48, 0x33);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3338, 0);
            m.ret_map.insert(0x0021_1f38, 0xdd);
            m.ret_map.insert(0x0020_c948, 0xee);
        }
        run_call(&mut r, addr, &[AUDIO_ADDR]);
        f(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x6e48), sm.r32(AUDIO_ADDR + 0x6e48));
        check_queue_entry(&mut r, &sm);
    }

    // 15..19. LoadLoadingScreenBank, PollLoadScreenBank, PlayLoadScreenLoop, StopLoadScreenLoop, UnloadLoadScreenBank
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0021_4878, &[AUDIO_ADDR]);
    audio_load_loading_screen_bank(&mut sm, &mut env, AUDIO_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    for state in [0u32, 1, 2] {
        w32_both(&mut r, &mut sm, BANKS_ADDR + 0x4e0, state);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        let orig = run_call(&mut r, 0x0021_48c8, &[AUDIO_ADDR]);
        let ours = audio_poll_load_screen_bank(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(orig, ours);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    for which in [0u32, 1] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 0xffff_ffff);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_1f38, 0x11);
            m.ret_map.insert(0x0020_c948, 0x22 + which);
        }
        run_call(&mut r, 0x0021_4910, &[AUDIO_ADDR, which]);
        audio_play_load_screen_loop(&mut sm, &mut env, AUDIO_ADDR, which);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x744c), sm.r32(AUDIO_ADDR + 0x744c));
        check_queue_entry(&mut r, &sm);
    }

    for &(handle, long_fade) in &[(-1i32, 0u32), (0, 1), (5, 0), (5, 1)] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x744c, handle as u32);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_4d10, &[AUDIO_ADDR, long_fade]);
        audio_stop_load_screen_loop(&mut sm, &mut env, AUDIO_ADDR, long_fade);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x744c), sm.r32(AUDIO_ADDR + 0x744c));
    }

    for state in [0u32, 1] {
        w32_both(&mut r, &mut sm, BANKS_ADDR + 0x4e0, state);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0021_4d78, &[AUDIO_ADDR]);
        audio_unload_load_screen_bank(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }
}
