//! Bit-for-bit runner verification for all 19 `audio` `WorldEmitter`, `WorldTriggerMgr`,
//! `AudioTGroups`, `CrowdBox`, `SndQueue`, and `cSndPlayOpts` functions
//! (`0x220f98..0x22e400`, row X3g).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_world_check::{
    audio_arm_crowd_box, audio_play_crowd_cheer, audio_set_voice_volume, audio_stop_crowd_box,
    audio_tgroups_add_to_grid, sfx_play_instance_hit, snd_play_opts_ctor,
    snd_queue_start_last_voice, snd_sys_push_entry, world_emitter_is_hit_only_key,
    world_emitter_is_special_key, world_emitter_stop_by_id, world_emitter_was_played,
    world_reset_audio, world_trigger_mgr_create, world_trigger_mgr_has_same_sound,
    world_trigger_mgr_other_key_playing, world_trigger_mgr_set_active,
    world_trigger_mgr_to_bank_program, AudioWorldEnv, GLOBAL_AUDIO_PTR, GLOBAL_TGROUPS_BOUNDS_PTR,
    GLOBAL_WORLD_TRIGGER_MGR,
};
use tricky_game::libsnd_dsp::SndMem;

const AUDIO_ADDR: u32 = 0x0130_0000;
const BOXES_ADDR: u32 = 0x0131_0000;
const OPTS_ADDR: u32 = 0x0132_0000;
const MGR_ADDR: u32 = 0x0133_0000;
const RECS_ADDR: u32 = 0x0134_0000;
const GRID_ADDR: u32 = 0x0135_0000;
const GROUP_ADDR: u32 = 0x0135_1000;
const GROUP_SUB_ADDR: u32 = 0x0135_1100;
const BOUNDS_ADDR: u32 = 0x0135_1200;
const CELLS_ADDR: u32 = 0x0135_2000;
const POOL_ADDR: u32 = 0x0135_4000;
const SCRATCH: u32 = 0x0136_0000;
const HEAP_BASE: u32 = 0x0138_0000;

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
    split_box: u32,
    split_slot: u32,
    tgroup_min: [u32; 2],
    tgroup_max: [u32; 2],
    sound_bank: u32,
    sound_prog: u32,
    alloc_cursor: u32,
    alloc_fail_mask: u32,
    alloc_idx: u32,
}

impl MockState {
    fn ret_for(&self, t: u32) -> u32 {
        *self.ret_map.get(&t).unwrap_or(&0)
    }
    fn next_alloc(&mut self, size: u32) -> u32 {
        let i = self.alloc_idx;
        self.alloc_idx += 1;
        if (self.alloc_fail_mask & (1u32.wrapping_shl(i))) != 0 {
            return 0;
        }
        let p = self.alloc_cursor;
        self.alloc_cursor = self.alloc_cursor.wrapping_add((size + 0x3f) & !0x3f);
        p
    }
}

struct MockEnv(Rc<RefCell<MockState>>);

impl AudioWorldEnv for MockEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut st = self.0.borrow_mut();
        match target {
            0x0022_0f80 => {
                // (this, handle, out_box, out_slot)
                st.calls.push((target, vec![args[0], args[1]]));
                mem.w32(args[2], st.split_box);
                mem.w32(args[3], st.split_slot);
                0
            }
            0x002f_b468 => {
                // memset(dst, byte, len)
                st.calls.push((target, args.to_vec()));
                let dst = args[0];
                let byte = args[1] as u8;
                let len = args[2];
                for i in 0..len {
                    mem.w8(dst.wrapping_add(i), byte);
                }
                dst
            }
            0x002c_cf70 => {
                // EA_Alloc(tag, size, flags)
                st.calls.push((target, args.to_vec()));
                st.next_alloc(args[1])
            }
            0x002c_c808 => {
                // MemFill32(ptr, pattern, size)
                st.calls.push((target, args.to_vec()));
                0
            }
            0x0022_aaa0 => {
                // AudioTGroups_ComputeBounds(grid, group, out_min, out_max)
                st.calls.push((target, vec![args[0], args[1]]));
                mem.w32(args[2], st.tgroup_min[0]);
                mem.w32(args[2].wrapping_add(4), st.tgroup_min[1]);
                mem.w32(args[3], st.tgroup_max[0]);
                mem.w32(args[3].wrapping_add(4), st.tgroup_max[1]);
                0
            }
            0x0022_d8a8 => {
                // SoundId_ToBankProgram(mgr, sound_id, out_bank, out_prog, rider)
                // Mask stack out pointers if they are in scratch/stack range
                st.calls.push((target, vec![args[0], args[1], args[4]]));
                mem.w32(args[2], st.sound_bank);
                mem.w32(args[3], st.sound_prog);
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

    // 1-arg targets
    for t in [
        0x0022_06c8u32,
        0x0022_06e0,
        0x0022_7960,
        0x0022_7708,
        0x0022_d098,
        0x0020_c948,
        0x0022_d408,
        0x0022_e360,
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
        0x0022_03a8u32,
        0x0022_e1b8,
        0x0022_e2d0,
        0x0021_1f38,
        0x0020_fc60,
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
        0x0021_fc68u32,
        0x0021_fc98,
        0x002c_c808,
        0x0021_e498,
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

    // 0x2201f8(box_ptr, slot, f12)
    {
        let s = st.clone();
        r.stub(0x0022_01f8, move |c, _| {
            let mut m = s.borrow_mut();
            m.calls.push((
                0x0022_01f8,
                vec![c.gpr(4) as u32, c.gpr(5) as u32, c.f(12).to_bits()],
            ));
            c.set_gpr(2, 0);
        });
    }

    // 0x220f80(this, handle, out_box, out_slot)
    {
        let s = st.clone();
        r.stub(0x0022_0f80, move |c, mem| {
            let mut m = s.borrow_mut();
            m.calls.push((0x0022_0f80, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            mem.write_u32(c.gpr(6) as u32, m.split_box);
            mem.write_u32(c.gpr(7) as u32, m.split_slot);
            c.set_gpr(2, 0);
        });
    }

    // 0x2fb468 memset(dst, val, len)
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

    // 0x2ccf70 EA_Alloc(tag, size, flags)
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

    // 0x22aaa0 AudioTGroups_ComputeBounds(grid, group, out_min, out_max)
    {
        let s = st.clone();
        r.stub(0x0022_aaa0, move |c, mem| {
            let mut m = s.borrow_mut();
            m.calls.push((0x0022_aaa0, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            let out_min = c.gpr(6) as u32;
            let out_max = c.gpr(7) as u32;
            mem.write_u32(out_min, m.tgroup_min[0]);
            mem.write_u32(out_min.wrapping_add(4), m.tgroup_min[1]);
            mem.write_u32(out_max, m.tgroup_max[0]);
            mem.write_u32(out_max.wrapping_add(4), m.tgroup_max[1]);
            c.set_gpr(2, 0);
        });
    }

    // 0x22d8a8 SoundId_ToBankProgram(mgr, sound_id, out_bank, out_prog, rider)
    {
        let s = st.clone();
        r.stub(0x0022_d8a8, move |c, mem| {
            let mut m = s.borrow_mut();
            let a0 = c.gpr(4) as u32;
            let a1 = c.gpr(5) as u32;
            let a2 = c.gpr(6) as u32;
            let a3 = c.gpr(7) as u32;
            let t0 = c.gpr(8) as u32;
            m.calls.push((0x0022_d8a8, vec![a0, a1, t0]));
            mem.write_u32(a2, m.sound_bank);
            mem.write_u32(a3, m.sound_prog);
            let rv = m.ret_for(0x0022_d8a8);
            c.set_gpr(2, rv as i32 as i64 as u64);
        });
    }

    Some(r)
}

fn init_audio_queue_arrays(r: &mut Runner, sm: &mut Sm, base: u32) {
    // Allocate non-overlapping arrays for SndSys_PushEntry / Sfx_PlayInstanceHit
    let arrs: [(u32, u32); 13] = [
        (0x24, 0x0139_0000),
        (0x38, 0x0139_0200),
        (0x3c, 0x0139_0300),
        (0x40, 0x0139_0400),
        (0x64, 0x0139_0500),
        (0x68, 0x0139_0600),
        (0x6c, 0x0139_0700),
        (0x70, 0x0139_0800),
        (0x74, 0x0139_0900),
        (0x78, 0x0139_0b00),
        (0x7c, 0x0139_0c00),
        (0xa40, 0x0139_0d00),
        (0xa44, 0x0139_0e00),
    ];
    for &(off, addr) in &arrs {
        w32_both(r, sm, base + off, addr);
    }
    w32_both(r, sm, base + 0x20, 0xffff_ffff);
    for i in 0..0x18u32 {
        w8_both(r, sm, base + 8 + i, (0x80u32.wrapping_add(i.wrapping_mul(7))) as u8);
    }
}

#[test]
fn check_crowd_and_queue_helpers() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // 1. WorldEmitter_StopById (0x220f98) & Audio_SetVoiceVolume (0x221000)
    for &(boxes, handle, box_idx, slot, fade, vol) in &[
        (0u32, 5i32, 1u32, 2u32, 0.25f32, 80u32),
        (BOXES_ADDR, -1, 0, 0, 1.0, 40),
        (BOXES_ADDR, 0x302, 3, 7, 0.5, 127),
        (BOXES_ADDR, 0, 0, 11, 0.0, 0),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x372c, boxes);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.split_box = box_idx;
            m.split_slot = slot;
        }
        r.cpu.set_f(12, fade);
        run_call(&mut r, 0x0022_0f98, &[AUDIO_ADDR, handle as u32]);
        world_emitter_stop_by_id(&mut sm, &mut env, AUDIO_ADDR, handle, fade, SCRATCH);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_1000, &[AUDIO_ADDR, handle as u32, vol]);
        audio_set_voice_volume(&mut sm, &mut env, AUDIO_ADDR, handle, vol, SCRATCH);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 2. Audio_PlayCrowdCheer (0x221068), Audio_ArmCrowdBox (0x2210a8), Audio_StopCrowdBox (0x2210c8)
    for &(boxes, level, who) in &[
        (0u32, 2u32, 0u32),
        (BOXES_ADDR, 0, 0),
        (BOXES_ADDR, 2, 3),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x372c, boxes);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_1068, &[AUDIO_ADDR, level, who]);
        audio_play_crowd_cheer(&mut sm, &mut env, AUDIO_ADDR, level, who);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_10a8, &[AUDIO_ADDR, who]);
        audio_arm_crowd_box(&mut sm, &mut env, AUDIO_ADDR, who);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_10c8, &[AUDIO_ADDR, who]);
        audio_stop_crowd_box(&mut sm, &mut env, AUDIO_ADDR, who);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 3. SndSys_PushEntry (0x2210e8)
    init_audio_queue_arrays(&mut r, &mut sm, AUDIO_ADDR);
    for step in 0..3u32 {
        // Test both negative-signed byte (>= 0x80) and positive byte (< 0x80) at +8
        w8_both(&mut r, &mut sm, AUDIO_ADDR + 8, if step == 1 { 0x45 } else { 0xd2 });
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_10e8, &[AUDIO_ADDR]);
        snd_sys_push_entry(&mut sm, &mut env, AUDIO_ADDR);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

        let idx = r32_runner(&mut r.mem, AUDIO_ADDR + 0x20);
        assert_eq!(idx, sm.r32(AUDIO_ADDR + 0x20));
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x28 + (idx << 2)),
            sm.r32(AUDIO_ADDR + 0x28 + (idx << 2))
        );
        for &(arr_off, stride) in &[
            (0x24u32, 0x18u32),
            (0x38, 4),
            (0x3c, 4),
            (0x40, 4),
            (0x64, 4),
            (0x68, 4),
            (0x6c, 4),
            (0x70, 4),
            (0x74, 0x10),
            (0x78, 4),
            (0x7c, 4),
        ] {
            let base = sm.r32(AUDIO_ADDR + arr_off) + idx * stride;
            for j in 0..stride {
                let mut b = [0u8];
                r.mem.read(base + j, &mut b).unwrap();
                assert_eq!(b[0], sm.r8(base + j), "arr {arr_off:#x} +{j}");
            }
        }
    }

    // 4. SndQueue_StartLastVoice (0x2212a0)
    for &(boxes, box_idx, ret_val, a1) in &[
        (0u32, 0u32, 5u32, 0u32),
        (BOXES_ADDR, 2, 0xffff_ffff, 1),
        (BOXES_ADDR, 3, 0, 2),
        (BOXES_ADDR, 5, 0x12, 3),
    ] {
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x372c, boxes);
        w32_both(&mut r, &mut sm, AUDIO_ADDR + 0x20, 2);
        let arr68 = sm.r32(AUDIO_ADDR + 0x68);
        w32_both(&mut r, &mut sm, arr68 + 8, box_idx);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.ret_map.insert(0x0021_fc98, ret_val);
        }
        let orig = run_call(&mut r, 0x0022_12a0, &[AUDIO_ADDR, a1]) as i32;
        let ours = snd_queue_start_last_voice(&mut sm, &mut env, AUDIO_ADDR, a1);
        assert_eq!(orig, ours);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, AUDIO_ADDR + 0x20),
            sm.r32(AUDIO_ADDR + 0x20)
        );
    }

    // 5. cSndPlayOpts::cSndPlayOpts (0x226848)
    for i in 0..0x18u32 {
        w8_both(&mut r, &mut sm, OPTS_ADDR + 8 + i, (0x11 + i * 3) as u8);
    }
    for st in [&st_r, &st_o] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        m.alloc_cursor = HEAP_BASE;
        m.alloc_fail_mask = 0;
        m.alloc_idx = 0;
    }
    let orig = run_call(&mut r, 0x0022_6848, &[OPTS_ADDR]);
    let ours = snd_play_opts_ctor(&mut sm, &mut env, OPTS_ADDR);
    assert_eq!(orig, ours);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    for off in (0..0x80u32).step_by(4) {
        assert_eq!(
            r32_runner(&mut r.mem, OPTS_ADDR + off),
            sm.r32(OPTS_ADDR + off),
            "cSndPlayOpts +{off:#x}"
        );
    }
}

#[test]
fn check_tgroups_and_world_trigger_mgr() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // 6. AudioTGroups_AddToGrid (0x22b008)
    w32_both(&mut r, &mut sm, GLOBAL_TGROUPS_BOUNDS_PTR, BOUNDS_ADDR);
    w32_both(&mut r, &mut sm, BOUNDS_ADDR + 0x2c, 4);
    w32_both(&mut r, &mut sm, BOUNDS_ADDR + 0x30, 3);
    w32_both(&mut r, &mut sm, GRID_ADDR + 0x10, 4);
    w32_both(&mut r, &mut sm, GRID_ADDR + 0x18, CELLS_ADDR);
    wf32_both(&mut r, &mut sm, GRID_ADDR + 0x1c, -100.0);
    wf32_both(&mut r, &mut sm, GRID_ADDR + 0x20, -50.0);
    wf32_both(&mut r, &mut sm, GRID_ADDR + 0x24, 50.0);
    w32_both(&mut r, &mut sm, GRID_ADDR + 0x2c, POOL_ADDR);
    w32_both(&mut r, &mut sm, GRID_ADDR + 0x30, 0);

    // Early exits: null group, group[0]==0, group->sub[1]==0
    for &(grp, g0, sub1) in &[
        (0u32, 0u32, 0u32),
        (GROUP_ADDR, 0, 1),
        (GROUP_ADDR, 1, 0),
    ] {
        if grp != 0 {
            w32_both(&mut r, &mut sm, GROUP_ADDR, g0);
            w32_both(&mut r, &mut sm, GROUP_ADDR + 4, GROUP_SUB_ADDR);
            w32_both(&mut r, &mut sm, GROUP_SUB_ADDR + 4, sub1);
        }
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_b008, &[GRID_ADDR, grp]);
        audio_tgroups_add_to_grid(&mut sm, &mut env, GRID_ADDR, grp, SCRATCH);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // Active insertions including clamping at negative and > max bounds
    w32_both(&mut r, &mut sm, GROUP_ADDR, 1);
    w32_both(&mut r, &mut sm, GROUP_ADDR + 4, GROUP_SUB_ADDR);
    w32_both(&mut r, &mut sm, GROUP_SUB_ADDR + 4, 1);
    for &(min_xy, max_xy) in &[
        ([-250.0f32, -200.0f32], [500.0f32, 500.0f32]),
        ([-40.0, 10.0], [30.0, 80.0]),
        ([10.0, 10.0], [-10.0, -10.0]), // inverted -> empty loop
    ] {
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.tgroup_min = [min_xy[0].to_bits(), min_xy[1].to_bits()];
            m.tgroup_max = [max_xy[0].to_bits(), max_xy[1].to_bits()];
        }
        run_call(&mut r, 0x0022_b008, &[GRID_ADDR, GROUP_ADDR]);
        audio_tgroups_add_to_grid(&mut sm, &mut env, GRID_ADDR, GROUP_ADDR, SCRATCH);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, GRID_ADDR + 0x30),
            sm.r32(GRID_ADDR + 0x30)
        );
        for c in 0..12u32 {
            let a = CELLS_ADDR + c * 0x14 + 0x10;
            assert_eq!(r32_runner(&mut r.mem, a), sm.r32(a));
        }
        let n = sm.r32(GRID_ADDR + 0x30);
        for k in 0..n {
            let node = POOL_ADDR + k * 8;
            assert_eq!(r32_runner(&mut r.mem, node), sm.r32(node));
            assert_eq!(r32_runner(&mut r.mem, node + 4), sm.r32(node + 4));
        }
    }

    // 7. WorldTriggerMgr_Create (0x22be18)
    for &(existing, fail_alloc, ctor_ret) in &[
        (0x0123_4567u32, 0u32, 0x0199_0000u32),
        (0, 1, 0x0199_1111),
        (0, 0, MGR_ADDR),
    ] {
        w32_both(&mut r, &mut sm, GLOBAL_WORLD_TRIGGER_MGR, existing);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.alloc_cursor = HEAP_BASE + 0x4000;
            m.alloc_fail_mask = fail_alloc;
            m.alloc_idx = 0;
            m.ret_map.insert(0x0022_d098, ctor_ret);
        }
        run_call(&mut r, 0x0022_be18, &[]);
        world_trigger_mgr_create(&mut sm, &mut env);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, GLOBAL_WORLD_TRIGGER_MGR),
            sm.r32(GLOBAL_WORLD_TRIGGER_MGR)
        );
    }

    // 8. WorldTriggerMgr_ToBankProgram (0x22c610)
    w32_both(&mut r, &mut sm, GLOBAL_WORLD_TRIGGER_MGR, MGR_ADDR);
    for st in [&st_r, &st_o] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        m.sound_bank = 7;
        m.sound_prog = 42;
        m.ret_map.insert(0x0022_d8a8, 1);
    }
    let out_b = SCRATCH + 0x40;
    let out_p = SCRATCH + 0x44;
    let orig = run_call(&mut r, 0x0022_c610, &[0xdead_beef, 0x1234, out_b, out_p, 2]);
    let ours =
        world_trigger_mgr_to_bank_program(&mut sm, &mut env, 0xdead_beef, 0x1234, out_b, out_p, 2);
    assert_eq!(orig, ours);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    assert_eq!(r32_runner(&mut r.mem, out_b), sm.r32(out_b));
    assert_eq!(r32_runner(&mut r.mem, out_p), sm.r32(out_p));

    // 9. WorldEmitter_IsSpecialKey (0x22c638) & WorldEmitter_IsHitOnlyKey (0x22e240)
    for k in [0u32, 0x10, 0x1c, 0x39, 0x60, 0x61, 0x62, 0x63, 0x64, 0xffff_ffff] {
        let orig_s = run_call(&mut r, 0x0022_c638, &[MGR_ADDR, k]);
        assert_eq!(orig_s, world_emitter_is_special_key(MGR_ADDR, k), "special {k:#x}");
        let orig_h = run_call(&mut r, 0x0022_e240, &[MGR_ADDR, k]);
        assert_eq!(orig_h, world_emitter_is_hit_only_key(MGR_ADDR, k), "hitonly {k:#x}");
    }
}

#[test]
fn check_instance_hit_queries_and_reset() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // 10. Sfx_PlayInstanceHit (0x22d508)
    w32_both(&mut r, &mut sm, GLOBAL_AUDIO_PTR, AUDIO_ADDR);
    for &(inst, prev_inst, e1b8_ret, d8a8_ret, rider, vol) in &[
        (0u32, 0u32, 0u32, 0u32, 0u32, 64i32),
        (0x5555, 0x5555, 1, 1, 0, -5),
        (0x6666, 0x5555, 0, 1, 0x0140_0000, 0x7f),
        (0x7777, 0x6666, 1, 1, 0x0140_0000, 200),
        (0x8888, 0x7777, 1, 1, 0, 0x33),
    ] {
        init_audio_queue_arrays(&mut r, &mut sm, AUDIO_ADDR);
        w32_both(&mut r, &mut sm, MGR_ADDR + 0x4430, prev_inst);
        for st in [&st_r, &st_o] {
            let mut m = st.borrow_mut();
            m.calls.clear();
            m.sound_bank = 3;
            m.sound_prog = 0x19;
            m.ret_map.insert(0x0022_e1b8, e1b8_ret);
            m.ret_map.insert(0x0022_d8a8, d8a8_ret);
            m.ret_map.insert(0x0021_1f38, 0x0a);
            m.ret_map.insert(0x0020_fc60, 2);
            m.ret_map.insert(0x0020_c948, 0x123);
        }
        let orig = run_call(
            &mut r,
            0x0022_d508,
            &[MGR_ADDR, inst, 0x44, rider, vol as u32],
        ) as i32;
        let ours = sfx_play_instance_hit(
            &mut sm,
            &mut env,
            MGR_ADDR,
            inst,
            0x44,
            rider,
            vol,
            SCRATCH,
        );
        assert_eq!(orig, ours);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, MGR_ADDR + 0x4430),
            sm.r32(MGR_ADDR + 0x4430)
        );
        if d8a8_ret != 0 {
            let idx = sm.r32(AUDIO_ADDR + 0x20);
            assert_eq!(r32_runner(&mut r.mem, AUDIO_ADDR + 0x20), idx);
            let arr24 = sm.r32(AUDIO_ADDR + 0x24) + idx * 0x18;
            let mut b = [0u8];
            r.mem.read(arr24, &mut b).unwrap();
            assert_eq!(b[0], sm.r8(arr24));
            for arr_off in [0x38u32, 0x3c, 0x40, 0x68, 0x7c, 0xa40, 0xa44] {
                let a = sm.r32(AUDIO_ADDR + arr_off) + (idx << 2);
                assert_eq!(r32_runner(&mut r.mem, a), sm.r32(a));
            }
            let p28 = AUDIO_ADDR + 0x28 + (idx << 2);
            assert_eq!(r32_runner(&mut r.mem, p28), sm.r32(p28));
        }
    }

    // 11. WorldTriggerMgr_OtherKeyPlaying (0x22dc38) & HasSameSound (0x22dc88)
    w32_both(&mut r, &mut sm, MGR_ADDR, RECS_ADDR);
    for i in 0..0x28u32 {
        let rec = RECS_ADDR + i * 0x50;
        w32_both(&mut r, &mut sm, rec, 0);
        w32_both(&mut r, &mut sm, rec + 4, 0);
        w32_both(&mut r, &mut sm, rec + 8, 0);
        w32_both(&mut r, &mut sm, rec + 0x0c, 0);
        w32_both(&mut r, &mut sm, rec + 0x40, 0xffff_ffff);
    }
    // Empty table
    assert_eq!(
        run_call(&mut r, 0x0022_dc38, &[MGR_ADDR, 0x11]),
        world_trigger_mgr_other_key_playing(&sm, MGR_ADDR, 0x11)
    );
    assert_eq!(
        run_call(&mut r, 0x0022_dc88, &[MGR_ADDR, 2, 9, 0]),
        world_trigger_mgr_has_same_sound(&sm, MGR_ADDR, 2, 9, 0)
    );
    // Populate slot 5 (active, handle -1) and slot 39 (active, handle 7, key 0x11, bank 2, prog 9)
    let r5 = RECS_ADDR + 5 * 0x50;
    w32_both(&mut r, &mut sm, r5, 1);
    w32_both(&mut r, &mut sm, r5 + 0x0c, 0x22);
    w32_both(&mut r, &mut sm, r5 + 0x40, 0xffff_ffff);

    let r39 = RECS_ADDR + 39 * 0x50;
    w32_both(&mut r, &mut sm, r39, 1);
    w32_both(&mut r, &mut sm, r39 + 4, 2);
    w32_both(&mut r, &mut sm, r39 + 8, 9);
    w32_both(&mut r, &mut sm, r39 + 0x0c, 0x11);
    w32_both(&mut r, &mut sm, r39 + 0x40, 7);

    for key in [0x11u32, 0x22] {
        assert_eq!(
            run_call(&mut r, 0x0022_dc38, &[MGR_ADDR, key]),
            world_trigger_mgr_other_key_playing(&sm, MGR_ADDR, key)
        );
    }
    for &(bank, prog, skip) in &[
        (2u32, 9u32, r39),
        (2, 9, r5),
        (2, 8, 0),
        (3, 9, 0),
    ] {
        assert_eq!(
            run_call(&mut r, 0x0022_dc88, &[MGR_ADDR, bank, prog, skip]),
            world_trigger_mgr_has_same_sound(&sm, MGR_ADDR, bank, prog, skip)
        );
    }

    // 12. WorldEmitter_WasPlayed (0x22e270)
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x442c, 3);
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x410c, 0x101);
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x4110, 0x202);
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x4114, 0x303);
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x4434, 0x999);
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x4438, 1);
    for key in [0x999u32, 0x202, 0x202, 0x404, 0x404, 0x101] {
        let orig = run_call(&mut r, 0x0022_e270, &[MGR_ADDR, key]);
        let ours = world_emitter_was_played(&mut sm, MGR_ADDR, key);
        assert_eq!(orig, ours, "was_played {key:#x}");
        assert_eq!(
            r32_runner(&mut r.mem, MGR_ADDR + 0x4434),
            sm.r32(MGR_ADDR + 0x4434)
        );
        assert_eq!(
            r32_runner(&mut r.mem, MGR_ADDR + 0x4438),
            sm.r32(MGR_ADDR + 0x4438)
        );
    }
    // Empty history (count == 0)
    w32_both(&mut r, &mut sm, MGR_ADDR + 0x442c, 0);
    let orig = run_call(&mut r, 0x0022_e270, &[MGR_ADDR, 0x101]);
    let ours = world_emitter_was_played(&mut sm, MGR_ADDR, 0x101);
    assert_eq!(orig, ours);

    // 13. World_ResetAudio (0x22e338)
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0022_e338, &[MGR_ADDR]);
    world_reset_audio(&mut sm, &mut env, MGR_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    // 14. WorldTriggerMgr_SetActive (0x22e400)
    w32_both(&mut r, &mut sm, GLOBAL_AUDIO_PTR, AUDIO_ADDR);
    for &(active, stop_now) in &[(0u32, 0u32), (0, 1), (1, 0), (1, 1)] {
        w32_both(&mut r, &mut sm, MGR_ADDR + 0x443c, 0xaaaa_bbbb);
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0022_e400, &[MGR_ADDR, active, stop_now]);
        world_trigger_mgr_set_active(&mut sm, &mut env, MGR_ADDR, active, stop_now);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
        assert_eq!(
            r32_runner(&mut r.mem, MGR_ADDR + 0x443c),
            sm.r32(MGR_ADDR + 0x443c)
        );
    }
}
