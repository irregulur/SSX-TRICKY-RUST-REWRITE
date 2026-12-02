//! Bit-for-bit runner verification for all 17 `audio` `cMonitor`, `PathX_*`, `PathDriver_*`,
//! and `StreamSlot_*` functions (`0x222b10..0x223c40`, row X3f).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_pathx_check::{
    monitor_ctor, monitor_dtor, path_driver_get_track_bytes, pathx_free_track,
    pathx_get_position_ms, pathx_init, pathx_open_song, pathx_set_track_prebuffer,
    pathx_stop_driver, pathx_time_ms, stream_slot_fade, stream_slot_get_position,
    stream_slot_is_done, stream_slot_play, stream_slot_set_pitch, stream_slot_set_volume,
    stream_slot_stop, PathXEnv, PATHX_SLOTS_BASE, PATHX_SLOT_STRIDE,
};
use tricky_game::libsnd_dsp::SndMem;

const MON_ADDR: u32 = 0x0120_0000;
const NAME_ADDR: u32 = 0x0121_0000;
const OPTS_ADDR: u32 = 0x0121_0100;
const TMP_BUF: u32 = 0x0121_0200;
const SCRATCH: u32 = 0x0121_0400;
const OUT_A: u32 = 0x0121_0800;
const OUT_B: u32 = 0x0121_0804;
const STOP_CB: u32 = 0x007f_2100;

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

fn write_cstr_both(r: &mut Runner, sm: &mut Sm, a: u32, s: &[u8]) {
    for (i, &b) in s.iter().enumerate() {
        w8_both(r, sm, a + i as u32, b);
    }
    w8_both(r, sm, a + s.len() as u32, 0);
}

fn read_cstr_runner(m: &mut r5900::Mem, mut a: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut b = [0u8];
        m.read(a, &mut b).unwrap();
        if b[0] == 0 {
            return out;
        }
        out.push(b[0]);
        a += 1;
    }
}

fn read_cstr_sm(m: &dyn SndMem, mut a: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = m.r8(a);
        if b == 0 {
            return out;
        }
        out.push(b);
        a += 1;
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct MockState {
    calls: Vec<(u32, Vec<u32>)>,
    ret_map: HashMap<u32, u32>,
    b08_words: [u32; 4],
    c10_words: [u32; 4],
    d1570_rate: u16,
    d1570_samples: u32,
}

impl MockState {
    fn ret_for(&self, t: u32) -> u32 {
        *self.ret_map.get(&t).unwrap_or(&0)
    }
}

struct MockEnv(Rc<RefCell<MockState>>);

impl PathXEnv for MockEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut st = self.0.borrow_mut();
        match target {
            0x002f_d14c => {
                // strcpy(dst, src) - don't log stack dst address
                let s = read_cstr_sm(mem, args[1]);
                for (i, &b) in s.iter().enumerate() {
                    mem.w8(args[0] + i as u32, b);
                }
                mem.w8(args[0] + s.len() as u32, 0);
                args[0]
            }
            0x002f_d260 => read_cstr_sm(mem, args[0]).len() as u32,
            0x002f_ca28 => {
                // sprintf(dst, "%-8s", src)
                let src = read_cstr_sm(mem, args[2]);
                let s = String::from_utf8_lossy(&src);
                let formatted = format!("{:<8}", s);
                let b = formatted.as_bytes();
                for (i, &ch) in b.iter().enumerate() {
                    mem.w8(args[0] + i as u32, ch);
                }
                mem.w8(args[0] + b.len() as u32, 0);
                st.calls.push((target, vec![args[0], args[1]]));
                b.len() as u32
            }
            0x002d_2b08 => {
                // (handle, info_buf) -> mask stack info_buf
                st.calls.push((target, vec![args[0]]));
                let info = args[1];
                for i in 0..4u32 {
                    mem.w32(info + i * 4, st.b08_words[i as usize]);
                }
                st.ret_for(target)
            }
            0x002d_2c10 => {
                // (handle, info_buf) -> mask stack info_buf
                st.calls.push((target, vec![args[0]]));
                let info = args[1];
                for i in 0..4u32 {
                    mem.w32(info + i * 4, st.c10_words[i as usize]);
                }
                st.ret_for(target)
            }
            0x002d_1570 => {
                // (h0, idx, out_rate_struct, out_info, out_samples)
                st.calls.push((target, vec![args[0], args[1]]));
                mem.w16(args[2], st.d1570_rate);
                mem.w32(args[4], st.d1570_samples);
                st.ret_for(target)
            }
            _ => {
                st.calls.push((target, args.to_vec()));
                st.ret_for(target)
            }
        }
    }
}

fn setup_runner(st: &Rc<RefCell<MockState>>) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.allow(0x0022_3b70);

    // 0-arg targets
    for t in [0x002d_0908u32, 0x002d_0938, 0x002c_fac0, 0x0022_2fb0, STOP_CB] {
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
        0x0022_6848u32,
        0x0022_2998,
        0x002d_0968,
        0x002d_09a0,
        0x002d_4a60,
        0x002d_1200,
        0x002c_cfc0,
        0x002d_28a8,
        0x002d_3358,
        0x002c_ec98,
        0x002d_2968,
        0x002d_2d50,
        0x002d_3260,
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
        0x0022_29b0u32,
        0x0022_6cc0,
        0x002d_2ac0,
        0x0022_2fe8,
        0x002d_31b8,
        0x002d_2f10,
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
    for t in [0x002c_ebe8u32, 0x002d_1718, 0x002d_3048, 0x002d_2e50] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
            let rv = m.ret_for(t);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    // 4-arg target: 0x2d2948
    {
        let s = st.clone();
        r.stub(0x002d_2948, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x002d_2948,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32, c.gpr(7) as u32],
            ));
            let rv = m.ret_for(0x002d_2948);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    // 5-arg target: 0x2d2888
    {
        let s = st.clone();
        r.stub(0x002d_2888, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x002d_2888,
                vec![
                    c.gpr(4) as u32,
                    c.gpr(5) as u32,
                    c.gpr(6) as u32,
                    c.gpr(7) as u32,
                    c.gpr(8) as u32,
                ],
            ));
            let rv = m.ret_for(0x002d_2888);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    // strcpy / strlen / sprintf
    r.stub(0x002f_d14c, |c, m| {
        let dst = c.gpr(4) as u32;
        let src = read_cstr_runner(m, c.gpr(5) as u32);
        m.write(dst, &src).unwrap();
        m.write(dst + src.len() as u32, &[0]).unwrap();
        c.set_gpr(2, dst as u64);
    });
    r.stub(0x002f_d260, |c, m| {
        let s = read_cstr_runner(m, c.gpr(4) as u32);
        c.set_gpr(2, s.len() as u64);
    });
    {
        let s = st.clone();
        r.stub(0x002f_ca28, move |c, m| {
            let (dst, fmt, arg) = (c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32);
            let src = read_cstr_runner(m, arg);
            let txt = String::from_utf8_lossy(&src);
            let formatted = format!("{:<8}", txt);
            let b = formatted.as_bytes();
            m.write(dst, b).unwrap();
            m.write(dst + b.len() as u32, &[0]).unwrap();
            s.borrow_mut().calls.push((0x002f_ca28, vec![dst, fmt]));
            c.set_gpr(2, b.len() as u64);
        });
    }
    // info writers
    {
        let s = st.clone();
        r.stub(0x002d_2b08, move |c, m| {
            let mut st = s.borrow_mut();
            st.calls.push((0x002d_2b08, vec![c.gpr(4) as u32]));
            let info = c.gpr(5) as u32;
            for i in 0..4u32 {
                m.write_u32(info + i * 4, st.b08_words[i as usize]);
            }
            let rv = st.ret_for(0x002d_2b08);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(0x002d_2c10, move |c, m| {
            let mut st = s.borrow_mut();
            st.calls.push((0x002d_2c10, vec![c.gpr(4) as u32]));
            let info = c.gpr(5) as u32;
            for i in 0..4u32 {
                m.write_u32(info + i * 4, st.c10_words[i as usize]);
            }
            let rv = st.ret_for(0x002d_2c10);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    {
        let s = st.clone();
        r.stub(0x002d_1570, move |c, m| {
            let mut st = s.borrow_mut();
            st.calls.push((0x002d_1570, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            m.write(c.gpr(6) as u32, &st.d1570_rate.to_le_bytes()).unwrap();
            m.write_u32(c.gpr(8) as u32, st.d1570_samples);
            let rv = st.ret_for(0x002d_1570);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    Some(r)
}

fn assert_slot_eq(r: &mut Runner, sm: &Sm, slot: u32, label: &str) {
    let base = PATHX_SLOTS_BASE + slot * PATHX_SLOT_STRIDE;
    let mut buf = [0u8; PATHX_SLOT_STRIDE as usize];
    r.mem.read(base, &mut buf).unwrap();
    for i in 0..PATHX_SLOT_STRIDE as usize {
        assert_eq!(sm.r8(base + i as u32), buf[i], "{label} slot {slot} +{i:#x}");
    }
}

#[test]
fn monitor_ctor_dtor_and_time_bytes_match() {
    let r_st = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&r_st) else { return };
    let mut sm = Sm::default();
    let p_st = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(p_st.clone());

    // cMonitor::cMonitor 0x222b10
    for off in 0..0x90u32 {
        w8_both(&mut r, &mut sm, MON_ADDR + off, 0xaa);
    }
    w32_both(&mut r, &mut sm, 0x0034_3128, 0x1111_1111);
    r.cpu.set_gpr(4, MON_ADDR as u64);
    r.call(0x0022_2b10).unwrap();
    let want = r.cpu.gpr(2) as u32;
    let got = monitor_ctor(&mut sm, &mut env, MON_ADDR);
    assert_eq!(got, want, "cMonitor::cMonitor ret");
    assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "cMonitor::cMonitor calls");
    assert_eq!(sm.r32(0x0034_3128), r.mem.read_u32(0x0034_3128));
    for off in [4u32, 0x80, 0x84, 0x88] {
        assert_eq!(sm.r32(MON_ADDR + off), r.mem.read_u32(MON_ADDR + off), "ctor +{off:#x}");
    }

    // cMonitor::~cMonitor 0x222ba0
    for del in [0u32, 3] {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        w32_both(&mut r, &mut sm, 0x0034_3128, MON_ADDR);
        r.cpu.set_gpr(4, MON_ADDR as u64);
        r.cpu.set_gpr(5, del as u64);
        r.call(0x0022_2ba0).unwrap();
        monitor_dtor(&mut sm, &mut env, MON_ADDR, del);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "cMonitor::~cMonitor del={del}");
        assert_eq!(sm.r32(0x0034_3128), r.mem.read_u32(0x0034_3128));
        assert_eq!(sm.r32(MON_ADDR + 4), r.mem.read_u32(MON_ADDR + 4));
    }

    // PathX_TimeMs 0x223158
    for &(ticks, freq) in &[(0i32, 100i32), (25, 100), (12345, 60), (999999, 1000)] {
        w32_both(&mut r, &mut sm, 0x003b_ba9c, freq as u32);
        r_st.borrow_mut().ret_map.insert(0x002c_fac0, ticks as u32);
        p_st.borrow_mut().ret_map.insert(0x002c_fac0, ticks as u32);
        r.call(0x0022_3158).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = pathx_time_ms(&mut sm, &mut env);
        assert_eq!(got, want, "PathX_TimeMs ticks={ticks} freq={freq}");
    }

    // PathDriver_GetTrackBytes 0x2231a8
    for &(a0, a1, ret) in &[(1u32, -5i32, 0x100u32), (1, 0, 0x100), (2, 1, 0x4000), (3, 128, 0x1_2345)] {
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r_st.borrow_mut().ret_map.insert(0x002d_2ac0, ret);
        p_st.borrow_mut().ret_map.insert(0x002d_2ac0, ret);
        r.cpu.set_gpr(4, a0 as u64);
        r.cpu.set_gpr(5, a1 as i64 as u64);
        r.call(0x0022_31a8).unwrap();
        let want = r.cpu.gpr(2) as u32;
        let got = path_driver_get_track_bytes(&mut sm, &mut env, a0, a1);
        assert_eq!(got, want, "GetTrackBytes a1={a1}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
    }
}

#[test]
fn pathx_init_stop_open_free_match() {
    let r_st = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&r_st) else { return };
    let mut sm = Sm::default();
    let p_st = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(p_st.clone());

    // Sync 0x3bbaac from ELF into sm
    let v_baac = r.mem.read_u32(0x003b_baac);
    sm.w32(0x003b_baac, v_baac);

    // PathX_Init 0x223648
    for off in 0..(24 * PATHX_SLOT_STRIDE) {
        w8_both(&mut r, &mut sm, PATHX_SLOTS_BASE + off, 0x55);
    }
    r.cpu.set_gpr(4, 1);
    r.cpu.set_gpr(5, 0x0012_3400);
    r.cpu.set_gpr(6, STOP_CB as u64);
    r.call(0x0022_3648).unwrap();
    pathx_init(&mut sm, &mut env, 1, 0x0012_3400, STOP_CB);
    assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "PathX_Init calls");
    for s in 0..24u32 {
        assert_slot_eq(&mut r, &sm, s, "PathX_Init");
    }
    for addr in [0x0034_3130u32, 0x0034_3134, 0x0034_313c, 0x0034_3140, 0x0034_3144, 0x003b_b9b4, 0x003b_b9b8] {
        assert_eq!(sm.r32(addr), r.mem.read_u32(addr), "PathX_Init global {addr:#x}");
    }

    // PathX_StopDriver 0x223710 (active with cb, active without cb, inactive)
    for &(active, cb) in &[(1u32, STOP_CB), (1, 0), (0, STOP_CB)] {
        w32_both(&mut r, &mut sm, 0x0034_313c, active);
        w32_both(&mut r, &mut sm, 0x0034_3140, 0x0012_3400);
        w32_both(&mut r, &mut sm, 0x0034_3144, cb);
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.call(0x0022_3710).unwrap();
        pathx_stop_driver(&mut sm, &mut env);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "StopDriver active={active} cb={cb:#x}");
        for addr in [0x0034_313cu32, 0x0034_3140, 0x0034_3144] {
            assert_eq!(sm.r32(addr), r.mem.read_u32(addr), "StopDriver global {addr:#x}");
        }
    }

    // PathX_OpenSong 0x2231d8
    for i in 0..24u32 {
        w8_both(&mut r, &mut sm, OPTS_ADDR + i, (i as u8).wrapping_mul(9).wrapping_add(3));
    }
    let open_cases: &[(i32, &[u8], u32, i32, i32)] = &[
        (-1, b"music/song1.asf", OPTS_ADDR, 1024, 5),
        (2, b"data/music/tricky.asf", OPTS_ADDR, 2048, 0x42),
        (3, b"host:tracks\\demo.bnk", 0, 0, 0x77),
        (4, b"plain.asf", OPTS_ADDR, 512, -5),
        (5, b"noext", 0, -1, -9),
    ];
    for (ci, &(slot, name, opts, a3, h_ret)) in open_cases.iter().enumerate() {
        if slot >= 0 {
            let base = PATHX_SLOTS_BASE + (slot as u32) * PATHX_SLOT_STRIDE;
            for off in 0..PATHX_SLOT_STRIDE {
                w8_both(&mut r, &mut sm, base + off, 0x33);
            }
        }
        write_cstr_both(&mut r, &mut sm, NAME_ADDR, name);
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r_st.borrow_mut().ret_map.insert(0x0022_2fb0, slot as u32);
        p_st.borrow_mut().ret_map.insert(0x0022_2fb0, slot as u32);
        r_st.borrow_mut().ret_map.insert(0x002d_2888, h_ret as u32);
        p_st.borrow_mut().ret_map.insert(0x002d_2888, h_ret as u32);
        r_st.borrow_mut().ret_map.insert(0x0022_2fe8, h_ret as u32);
        p_st.borrow_mut().ret_map.insert(0x0022_2fe8, h_ret as u32);

        r.cpu.set_gpr(4, NAME_ADDR as u64);
        r.cpu.set_gpr(5, opts as u64);
        r.cpu.set_gpr(6, 0x1111);
        r.cpu.set_gpr(7, a3 as i64 as u64);
        r.cpu.set_gpr(8, 0x2222);
        r.cpu.set_gpr(9, 0x3333);
        r.call(0x0022_31d8).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = pathx_open_song(&mut sm, &mut env, NAME_ADDR, opts, 0x1111, a3, 0x2222, 0x3333, TMP_BUF);
        assert_eq!(got, want, "OpenSong case {ci} ret");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "OpenSong case {ci} calls");
        if slot >= 0 {
            assert_slot_eq(&mut r, &sm, slot as u32, &format!("OpenSong {ci}"));
        }
    }

    // PathX_FreeTrack 0x223450
    for &(is_bank, p20) in &[(0u8, 0u32), (1, 0), (1, 0x0150_0000)] {
        let slot = 6u32;
        let base = PATHX_SLOTS_BASE + slot * PATHX_SLOT_STRIDE;
        w32_both(&mut r, &mut sm, base + 0, 0x00aa_0001);
        w32_both(&mut r, &mut sm, base + 4, 0x00aa_0002);
        w32_both(&mut r, &mut sm, base + 8, 0x00aa_0003);
        w32_both(&mut r, &mut sm, base + 0x0c, 0x00aa_0004);
        w32_both(&mut r, &mut sm, base + 0x10, 0x00aa_0005);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        w8_both(&mut r, &mut sm, base + 0x17, b'X');
        w32_both(&mut r, &mut sm, base + 0x20, p20);

        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, slot as u64);
        r.call(0x0022_3450).unwrap();
        pathx_free_track(&mut sm, &mut env, slot);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "FreeTrack bank={is_bank} p20={p20:#x}");
        assert_slot_eq(&mut r, &sm, slot, "FreeTrack");
    }
}

#[test]
fn stream_slot_status_position_and_controls_match() {
    let r_st = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&r_st) else { return };
    let mut sm = Sm::default();
    let p_st = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(p_st.clone());

    let slot = 7u32;
    let base = PATHX_SLOTS_BASE + slot * PATHX_SLOT_STRIDE;

    // StreamSlot_IsDone 0x2234e0
    let done_cases: &[(u8, i32, [u32; 4], i32, [u32; 4])] = &[
        (1, 0, [0; 4], 0, [0; 4]),
        (0, -1, [0; 4], 0, [0; 4]),
        (0, 0, [2, 10, 0, 0], 0, [0; 4]),
        (0, 0, [1, 10, 0, 0], -2, [2, 0, 100, 200]),
        (0, 0, [1, 10, 0, 0], 0, [3, 0, 100, 50]),
        (0, 0, [1, 10, 0, 0], 0, [1, 0, 100, 200]),
        (0, 0, [1, 10, 0, 0], 0, [2, 0, 200, 199]),
        (0, 0, [1, 10, 0, 0], 0, [2, 0, 200, 200]),
        (0, 0, [1, 10, 0, 0], 0, [2, 0, 200, 250]),
    ];
    for (ci, &(is_bank, r0, b08, r1, c10)) in done_cases.iter().enumerate() {
        w32_both(&mut r, &mut sm, base + 0, 0x333);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        for st in [&r_st, &p_st] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_2b08, r0 as u32);
            m.ret_map.insert(0x002d_2c10, r1 as u32);
            m.b08_words = b08;
            m.c10_words = c10;
        }
        r.cpu.set_gpr(4, slot as u64);
        r.call(0x0022_34e0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = stream_slot_is_done(&mut sm, &mut env, slot, SCRATCH);
        assert_eq!(got, want, "IsDone case {ci}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "IsDone calls {ci}");
    }

    // PathX_GetPositionMs 0x2235a0
    for &(is_bank, v3358, b08_2) in &[(1u8, -1i32, 0u32), (1, 0, 0), (1, 125, 0), (0, 0, (-10i32) as u32), (0, 0, 4567)] {
        w32_both(&mut r, &mut sm, base + 0, 0x444);
        w32_both(&mut r, &mut sm, base + 4, 0x555);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        for st in [&r_st, &p_st] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3358, v3358 as u32);
            m.b08_words = [0, 0, b08_2, 0];
        }
        r.cpu.set_gpr(4, slot as u64);
        r.call(0x0022_35a0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = pathx_get_position_ms(&mut sm, &mut env, slot, SCRATCH);
        assert_eq!(got, want, "GetPositionMs bank={is_bank} v={v3358} b={b08_2}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
    }

    // StreamSlot_GetPosition 0x223780
    let pos_cases: &[(i32, u8, i32, i32, i32, u16, u32, i32, i32)] = &[
        (-1, 0, 0, 0, 0, 44100, 0, 0, 0),
        (10, 1, -1, 0, 0, 44100, 0, 0, 0),
        (10, 1, 2, -4, 0, 44100, 0, 0, 0),
        (10, 1, 2, 0, -3, 44100, 0, 0, 0),
        (10, 1, 2, 0, 50, 44100, 441000, 0, 0),
        (10, 1, 2, 0, 12, 48000, 0x8000_0005, 0, 0),
        (10, 0, 0, 0, 0, 0, 0, -2, 0),
        (10, 0, 0, 0, 0, 0, 0, 0, -3),
        (10, 0, 0, 0, 0, 0, 0, 0, 0),
    ];
    for (ci, &(h0, is_bank, idx, rc1570, pos3358, rate, samples, r0, r1)) in pos_cases.iter().enumerate() {
        w32_both(&mut r, &mut sm, base + 0, h0 as u32);
        w32_both(&mut r, &mut sm, base + 4, 0x0000_7777);
        w32_both(&mut r, &mut sm, base + 0x0c, idx as u32);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        w32_both(&mut r, &mut sm, OUT_A, 0xdead_beef);
        w32_both(&mut r, &mut sm, OUT_B, 0xdead_beef);
        for st in [&r_st, &p_st] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_1570, rc1570 as u32);
            m.ret_map.insert(0x002d_3358, pos3358 as u32);
            m.ret_map.insert(0x002d_2b08, r0 as u32);
            m.ret_map.insert(0x002d_2c10, r1 as u32);
            m.d1570_rate = rate;
            m.d1570_samples = samples;
            m.b08_words = [1, 0x0000_8888, 0, 0];
            m.c10_words = [2, 1111, 2222, 3333];
        }
        r.cpu.set_gpr(4, slot as u64);
        r.cpu.set_gpr(5, OUT_A as u64);
        r.cpu.set_gpr(6, OUT_B as u64);
        r.call(0x0022_3780).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = stream_slot_get_position(&mut sm, &mut env, slot, OUT_A, OUT_B, SCRATCH);
        assert_eq!(got, want, "GetPosition case {ci} ret");
        assert_eq!(sm.r32(OUT_A), r.mem.read_u32(OUT_A), "GetPosition case {ci} out_a");
        assert_eq!(sm.r32(OUT_B), r.mem.read_u32(OUT_B), "GetPosition case {ci} out_b");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "GetPosition case {ci} calls");
    }

    // StreamSlot_Play 0x223950
    for &(is_bank, t0, t1, t2) in &[
        (1u8, 80i8, 2i8, 0i8),
        (1, -1, 0, 1),
        (0, 127, 0, 0),
        (0, -5, 0, 1),
    ] {
        w32_both(&mut r, &mut sm, base + 0, 0x900);
        w32_both(&mut r, &mut sm, base + 4, 0x111);
        w32_both(&mut r, &mut sm, base + 8, 0x222);
        w32_both(&mut r, &mut sm, base + 0x0c, 0x333);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        w8_both(&mut r, &mut sm, base + 0x24, 0x44);
        for st in [&r_st, &p_st] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_1718, 0xabcd);
            m.ret_map.insert(0x002d_2948, 0xbcde);
        }
        r.cpu.set_gpr(4, slot as u64);
        r.cpu.set_gpr(5, 0x1234);
        r.cpu.set_gpr(6, 0x5678);
        r.cpu.set_gpr(7, 5);
        r.cpu.set_gpr(8, t0 as u8 as u64);
        r.cpu.set_gpr(9, t1 as u8 as u64);
        r.cpu.set_gpr(10, t2 as u8 as u64);
        r.call(0x0022_3950).unwrap();
        let want = r.cpu.gpr(2) as u32;
        let got = stream_slot_play(&mut sm, &mut env, slot, 0x1234, 0x5678, 5, t0, t1, t2);
        assert_eq!(got, want, "Play bank={is_bank} t0={t0} t2={t2}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
        assert_slot_eq(&mut r, &sm, slot, "Play");
    }

    // PathX_SetTrackPrebuffer 0x223a90
    for is_bank in [0u8, 1] {
        w32_both(&mut r, &mut sm, base + 8, 0x0055_0066);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, slot as u64);
        r.call(0x0022_3a90).unwrap();
        pathx_set_track_prebuffer(&mut sm, &mut env, slot);
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls, "Prebuffer bank={is_bank}");
    }

    // StreamSlot_Fade 0x223ac0
    for &(is_bank, vol, ms) in &[(1u8, 64u32, 250i32), (1, 0, -35), (0, 127, 500)] {
        w32_both(&mut r, &mut sm, base + 0, 0x1111);
        w32_both(&mut r, &mut sm, base + 4, 0x2222);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        for st in [&r_st, &p_st] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x002d_3048, 0x11);
            m.ret_map.insert(0x002d_2e50, 0x22);
        }
        r.cpu.set_gpr(4, slot as u64);
        r.cpu.set_gpr(5, vol as u64);
        r.cpu.set_gpr(6, ms as i64 as u64);
        r.call(0x0022_3ac0).unwrap();
        let want = r.cpu.gpr(2) as u32;
        let got = stream_slot_fade(&mut sm, &mut env, slot, vol, ms);
        assert_eq!(got, want, "Fade bank={is_bank} ms={ms}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
        assert_slot_eq(&mut r, &sm, slot, "Fade");
    }

    // StreamSlot_SetVolume 0x223b70
    r.call(0x0022_3b70).unwrap();
    assert_eq!(stream_slot_set_volume(), r.cpu.gpr(2) as u32 as i32);

    // StreamSlot_SetPitch 0x223b78
    for &(is_bank, flag) in &[(1u8, 1u8), (1, 0), (0, 1), (0, 0)] {
        w32_both(&mut r, &mut sm, base + 0, 0x3333);
        w32_both(&mut r, &mut sm, base + 4, 0x4444);
        w16_both(&mut r, &mut sm, base + 0x14, 0x1234);
        w16_both(&mut r, &mut sm, base + 0x30, 0x5678);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, slot as u64);
        r.cpu.set_gpr(5, flag as u64);
        r.call(0x0022_3b78).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = stream_slot_set_pitch(&mut sm, &mut env, slot, flag);
        assert_eq!(got, want, "SetPitch bank={is_bank} flag={flag}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
        assert_slot_eq(&mut r, &sm, slot, "SetPitch");
    }

    // StreamSlot_Stop 0x223c40
    for is_bank in [0u8, 1] {
        w32_both(&mut r, &mut sm, base + 0, 0x5555);
        w32_both(&mut r, &mut sm, base + 4, 0x6666);
        w8_both(&mut r, &mut sm, base + 0x16, is_bank);
        r_st.borrow_mut().calls.clear();
        p_st.borrow_mut().calls.clear();
        r.cpu.set_gpr(4, slot as u64);
        r.call(0x0022_3c40).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = stream_slot_stop(&mut sm, &mut env, slot);
        assert_eq!(got, want, "Stop bank={is_bank}");
        assert_eq!(p_st.borrow().calls, r_st.borrow().calls);
    }
}
