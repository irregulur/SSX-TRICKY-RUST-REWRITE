//! Bit-for-bit runner checks for all 16 remaining `ported` `ai` functions
//! (`0x115df0..0x1fa108`, row X3p).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::ai_x3p_check as ax;
use tricky_game::libsnd_dsp::SndMem;
use tricky_game::render_x3_check::RenderX3Env;

const HEAP_BASE: u32 = 0x0190_0000;
const HEAP_LEN: usize = 0x0002_0000;

struct TestMem {
    pages: BTreeMap<u32, [u8; 4096]>,
}

impl TestMem {
    fn new() -> Self {
        Self {
            pages: BTreeMap::new(),
        }
    }

    fn write_bytes(&mut self, addr: u32, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            self.w8(addr.wrapping_add(i as u32), b);
        }
    }

    fn read_bytes(&self, addr: u32, len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| self.r8(addr.wrapping_add(i as u32)))
            .collect()
    }
}

impl SndMem for TestMem {
    fn r8(&self, addr: u32) -> u8 {
        let page = addr & !0xfff;
        let off = (addr & 0xfff) as usize;
        self.pages.get(&page).map_or(0, |p| p[off])
    }

    fn w8(&mut self, addr: u32, val: u8) {
        let page = addr & !0xfff;
        let off = (addr & 0xfff) as usize;
        self.pages.entry(page).or_insert([0u8; 4096])[off] = val;
    }
}

fn read_runner(m: &mut Mem, addr: u32, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    m.read(addr, &mut out).expect("runner mem read failed");
    out
}

fn run_call(r: &mut Runner, addr: u32) -> u32 {
    r.call(addr).expect("runner call failed");
    r.cpu.gpr[2] as u32
}

#[derive(Default)]
struct Log {
    calls: Vec<(u32, Vec<u32>)>,
    ret_map: BTreeMap<u32, Vec<u32>>,
}

impl Log {
    fn push_ret(&mut self, target: u32, val: u32) {
        self.ret_map.entry(target).or_default().push(val);
    }

    fn pop_ret(&mut self, target: u32) -> u32 {
        if let Some(q) = self.ret_map.get_mut(&target) {
            if !q.is_empty() {
                return q.remove(0);
            }
        }
        0
    }
}

struct TestEnv(Rc<RefCell<Log>>);

impl RenderX3Env for TestEnv {
    fn call(&mut self, _mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut l = self.0.borrow_mut();
        l.calls.push((target, args.to_vec()));
        l.pop_ret(target)
    }
}

fn stub_log(r: &mut Runner, log: Rc<RefCell<Log>>, target: u32, nargs: usize) {
    r.stub(target, move |c, _| {
        let mut args = Vec::with_capacity(nargs);
        for i in 0..nargs {
            args.push(c.gpr[4 + i] as u32);
        }
        let mut l = log.borrow_mut();
        l.calls.push((target, args));
        let rv = l.pop_ret(target);
        c.gpr[2] = rv as i32 as i64 as u64 as u128;
    });
}

fn stub_log_ret_f0(r: &mut Runner, log: Rc<RefCell<Log>>, target: u32, nargs: usize) {
    r.stub(target, move |c, _| {
        let mut args = Vec::with_capacity(nargs);
        for i in 0..nargs {
            args.push(c.gpr[4 + i] as u32);
        }
        let mut l = log.borrow_mut();
        l.calls.push((target, args));
        let rv = l.pop_ret(target);
        c.fpr[0] = rv;
    });
}

fn stub_log_f12_ret_f0(r: &mut Runner, log: Rc<RefCell<Log>>, target: u32, nargs: usize) {
    r.stub(target, move |c, _| {
        let mut args = Vec::with_capacity(nargs + 1);
        for i in 0..nargs {
            args.push(c.gpr[4 + i] as u32);
        }
        args.push(c.fpr[12]);
        let mut l = log.borrow_mut();
        l.calls.push((target, args));
        let rv = l.pop_ret(target);
        c.fpr[0] = rv;
    });
}

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    Some(r)
}

#[test]
fn clear_slots_random_easy_trick_rival_target_rel_table_throttle_tuck_match() {
    let Some(mut r) = make_runner() else { return };
    let base = HEAP_BASE + 0x100;

    // AIWorld_ClearSlots 0x115df0
    {
        let mut mem = TestMem::new();
        let fill = vec![0x55u8; 0x540];
        r.mem.write(base, &fill);
        mem.write_bytes(base, &fill);
        r.cpu.gpr[4] = base as u128;
        run_call(&mut r, 0x0011_5df0);
        ax::ai_world_clear_slots(&mut mem, base);
        assert_eq!(mem.read_bytes(base, 0x540), read_runner(&mut r.mem, base, 0x540));
    }

    // AIComputer_RandomEasyTrick 0x11d3d8
    {
        let mut mem = TestMem::new();
        let bdr = HEAP_BASE + 0x1000;
        let cfg = HEAP_BASE + 0x1600;
        r.mem.write_u32(bdr + 0x464, cfg);
        r.mem.write_u32(cfg + 0x44, 1);
        r.mem.write_u32(cfg + 0x5c, 0);
        mem.w32(bdr + 0x464, cfg);
        mem.w32(cfg + 0x44, 1);
        mem.w32(cfg + 0x5c, 0);
        for i in 0..4u32 {
            let addr = ax::GLOBAL_TRICK_SLOT_TABLE + 0xf0 + i * 0x10;
            r.mem.write_u32(addr, 100 + i);
            mem.w32(addr, 100 + i);
        }
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &rv in &[0u32, 1, 2, 7] {
            log_orig.borrow_mut().push_ret(0x0023_d4d8, rv);
            log_ours.borrow_mut().push_ret(0x0023_d4d8, rv);
        }
        stub_log(&mut r, log_orig.clone(), 0x0023_d4d8, 0);
        let mut env = TestEnv(log_ours.clone());
        for _ in 0..4 {
            r.cpu.gpr[4] = bdr as u128;
            let orig = run_call(&mut r, 0x0011_d3d8);
            let ours = ax::ai_computer_random_easy_trick(&mut mem, &mut env, bdr);
            assert_eq!(ours, orig);
        }
    }

    // AIComputer_IsRivalTarget 0x139928
    {
        let mut mem = TestMem::new();
        let this = HEAP_BASE + 0x2000;
        let bdr = HEAP_BASE + 0x2100;
        r.mem.write_u32(this, bdr);
        mem.w32(this, bdr);
        for &(gflag, active, tid, mode, flag128, query) in &[
            (0u32, 0u32, 0u32, 0u32, 0u32, 3u32),
            (1, 0, 3, 2, 0, 3),
            (1, 1, 3, 2, 0, 4),
            (1, 1, 3, 2, 0, 3),
            (1, 1, 3, 1, 0, 3),
            (1, 1, 3, 1, 1, 3),
            (1, 1, 3, 0, 0, 3),
        ] {
            r.mem.write_u32(ax::GLOBAL_RIVAL_MODE_FLAG, gflag);
            r.mem.write_u32(bdr + 0x118, active);
            r.mem.write_u32(bdr + 0x120, tid);
            r.mem.write_u32(bdr + 0x124, mode);
            r.mem.write_u32(bdr + 0x128, flag128);
            mem.w32(ax::GLOBAL_RIVAL_MODE_FLAG, gflag);
            mem.w32(bdr + 0x118, active);
            mem.w32(bdr + 0x120, tid);
            mem.w32(bdr + 0x124, mode);
            mem.w32(bdr + 0x128, flag128);

            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = query as u128;
            assert_eq!(
                ax::ai_computer_is_rival_target(&mem, this, query),
                run_call(&mut r, 0x0013_9928)
            );
        }
    }

    // RelTable_GetAttitude 0x167da0 & RelTable_GetRelation 0x167e00
    {
        let mut mem = TestMem::new();
        let tbl = HEAP_BASE + 0x3000;
        for a in 0..4u32 {
            for b in 0..4u32 {
                let off = a * 0xc0 + b * 0x10;
                r.mem.write_u32(tbl + off + 4, a * 10 + b);
                r.mem.write_u32(tbl + off + 12, a * 100 + b);
                mem.w32(tbl + off + 4, a * 10 + b);
                mem.w32(tbl + off + 12, a * 100 + b);

                r.cpu.gpr[4] = tbl as u128;
                r.cpu.gpr[5] = a as u128;
                r.cpu.gpr[6] = b as u128;
                assert_eq!(
                    ax::rel_table_get_attitude(&mem, tbl, a, b),
                    run_call(&mut r, 0x0016_7da0)
                );
                r.cpu.gpr[4] = tbl as u128;
                r.cpu.gpr[5] = a as u128;
                r.cpu.gpr[6] = b as u128;
                assert_eq!(
                    ax::rel_table_get_relation(&mem, tbl, a, b),
                    run_call(&mut r, 0x0016_7e00)
                );
            }
        }
    }

    // AIComputer_SetThrottle 0x139f60 & AIComputer_SetTuck 0x13a028
    {
        let mut mem = TestMem::new();
        let this = HEAP_BASE + 0x4000;
        let bdr = HEAP_BASE + 0x4a00;
        let ctl = HEAP_BASE + 0x4e00;
        r.mem.write_u32(this, bdr);
        mem.w32(this, bdr);

        for &(skill, vx, vy) in &[(1.0f32, 1000.0f32, 0.0f32), (1.5, 1000.0, 200.0), (1.5, 100.0, 50.0)] {
            r.mem.write_u32(this + 0x86c, skill.to_bits());
            r.mem.write_u32(bdr + 0x150, vx.to_bits());
            r.mem.write_u32(bdr + 0x154, vy.to_bits());
            r.mem.write_u32(bdr + 0x158, 0);
            r.mem.write_u32(bdr + 0x15c, 0);
            r.mem.write_u32(ctl, 0x1234_0005);
            mem.w32(this + 0x86c, skill.to_bits());
            mem.w32(bdr + 0x150, vx.to_bits());
            mem.w32(bdr + 0x154, vy.to_bits());
            mem.w32(bdr + 0x158, 0);
            mem.w32(bdr + 0x15c, 0);
            mem.w32(ctl, 0x1234_0005);

            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = ctl as u128;
            run_call(&mut r, 0x0013_9f60);
            ax::ai_computer_set_throttle(&mut mem, this, ctl);
            assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));

            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = ctl as u128;
            run_call(&mut r, 0x0013_a028);
            ax::ai_computer_set_tuck(&mut mem, this, ctl);
            assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));
        }
    }
}

#[test]
fn controls_dispatch_find_markers_and_plan_jump_trick_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let bdr = HEAP_BASE + 0x2000;
    let ctl = HEAP_BASE + 0x9000;
    let scratch = HEAP_BASE + 0x9100;

    // AIComputer_ControlsDispatch 0x1389c8
    for &(shove, has_ev, ev_dir) in &[(0u32, 0u32, 0u32), (1, 1, 0), (1, 1, 1)] {
        let mut mem = TestMem::new();
        r.mem.write_u32(ctl, 0xaaaa_0000);
        mem.w32(ctl, 0xaaaa_0000);
        // Non-virtual PMF at this+0x8a0: delta=0, idx=-1, fn=0x007f_0900
        r.mem.write(this + 0x8a0, &0i16.to_le_bytes());
        r.mem.write(this + 0x8a2, &(-1i16).to_le_bytes());
        r.mem.write_u32(this + 0x8a4, 0x007f_0900);
        mem.w16(this + 0x8a0, 0);
        mem.w16(this + 0x8a2, (-1i16) as u16);
        mem.w32(this + 0x8a4, 0x007f_0900);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x0013_9ab8, shove);
        log_ours.borrow_mut().push_ret(0x0013_9ab8, shove);
        stub_log(&mut r, log_orig.clone(), 0x0013_9ab8, 1);
        stub_log(&mut r, log_orig.clone(), 0x007f_0900, 2);
        {
            let log_c = log_orig.clone();
            r.stub(0x0013_94e0, move |c, m: &mut Mem| {
                let out_p = c.gpr[5] as u32;
                m.write_u32(out_p, ev_dir);
                log_c.borrow_mut().calls.push((0x0013_94e0, vec![c.gpr[4] as u32]));
                c.gpr[2] = has_ev as u128;
            });
        }
        struct DispEnv(Rc<RefCell<Log>>, u32, u32);
        impl RenderX3Env for DispEnv {
            fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
                if target == 0x0013_94e0 {
                    mem.w32(args[1], self.2);
                    self.0.borrow_mut().calls.push((target, vec![args[0]]));
                    return self.1;
                }
                let mut l = self.0.borrow_mut();
                l.calls.push((target, args.to_vec()));
                l.pop_ret(target)
            }
        }
        let mut env = DispEnv(log_ours.clone(), has_ev, ev_dir);

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = ctl as u128;
        run_call(&mut r, 0x0013_89c8);
        ax::ai_computer_controls_dispatch(&mut mem, &mut env, this, ctl, scratch);
        assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }

    // AIComputer_FindJumpMarker 0x1392a8 & AIComputer_FindSpeedHint 0x1393e0
    {
        let mut mem = TestMem::new();
        let path = HEAP_BASE + 0x9400;
        let path_vt = HEAP_BASE + 0x9500;
        let list = HEAP_BASE + 0x9600;
        let m0 = HEAP_BASE + 0x9700;
        let m1 = HEAP_BASE + 0x9720;
        let out_spd = HEAP_BASE + 0x9800;
        let out_zone = HEAP_BASE + 0x9804;
        let out_spin = HEAP_BASE + 0x9808;
        let out_flip = HEAP_BASE + 0x980c;

        r.mem.write_u32(this, bdr);
        r.mem.write_u32(bdr + 0x57a4, path);
        r.mem.write_u32(bdr + 0x340, 100.0f32.to_bits());
        r.mem.write_u32(bdr + 0x344, 250.0f32.to_bits());
        r.mem.write_u32(path + 0x34, path_vt);
        r.mem.write(path_vt + 8, &0i16.to_le_bytes());
        r.mem.write_u32(path_vt + 12, 0x007f_0910);
        r.mem.write_u32(list, m0);
        r.mem.write_u32(list + 4, m1);
        r.mem.write_u32(m0, 0x19);
        r.mem.write_u32(m0 + 4, (50 << 2) | 0b11);
        r.mem.write_u32(m0 + 8, 200.0f32.to_bits());
        r.mem.write_u32(m1, 0x1a);
        r.mem.write_u32(m1 + 4, 42);
        r.mem.write_u32(m1 + 8, 300.0f32.to_bits());

        mem.w32(this, bdr);
        mem.w32(bdr + 0x57a4, path);
        mem.w32(bdr + 0x340, 100.0f32.to_bits());
        mem.w32(bdr + 0x344, 250.0f32.to_bits());
        mem.w32(path + 0x34, path_vt);
        mem.w16(path_vt + 8, 0);
        mem.w32(path_vt + 12, 0x007f_0910);
        mem.w32(list, m0);
        mem.w32(list + 4, m1);
        mem.w32(m0, 0x19);
        mem.w32(m0 + 4, (50 << 2) | 0b11);
        mem.w32(m0 + 8, 200.0f32.to_bits());
        mem.w32(m1, 0x1a);
        mem.w32(m1 + 4, 42);
        mem.w32(m1 + 8, 300.0f32.to_bits());

        r.stub(0x007f_0910, move |c, m: &mut Mem| {
            let out_list = c.gpr[5] as u32;
            m.write_u32(out_list, list);
            c.gpr[2] = 2;
        });
        struct MarkerEnv(u32);
        impl RenderX3Env for MarkerEnv {
            fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
                if target == 0x007f_0910 {
                    mem.w32(args[1], self.0);
                    return 2;
                }
                0
            }
        }
        let mut env = MarkerEnv(list);

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = out_spd as u128;
        r.cpu.gpr[6] = out_zone as u128;
        r.cpu.gpr[7] = out_spin as u128;
        r.cpu.gpr[8] = out_flip as u128;
        let orig = run_call(&mut r, 0x0013_92a8);
        let ours = ax::ai_computer_find_jump_marker(
            &mut mem, &mut env, this, out_spd, out_zone, out_spin, out_flip, scratch,
        );
        assert_eq!(ours, orig);
        assert_eq!(mem.read_bytes(out_spd, 16), read_runner(&mut r.mem, out_spd, 16));

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = out_spd as u128;
        r.cpu.gpr[6] = out_zone as u128;
        let orig2 = run_call(&mut r, 0x0013_93e0);
        let ours2 = ax::ai_computer_find_speed_hint(&mut mem, &mut env, this, out_spd, out_zone, scratch);
        assert_eq!(ours2, orig2);
        assert_eq!(mem.read_bytes(out_spd, 8), read_runner(&mut r.mem, out_spd, 8));
    }

    // AIComputer_PlanJumpTrick 0x139d58
    {
        let mut mem = TestMem::new();
        let cfg = HEAP_BASE + 0x9900;
        r.mem.write_u32(this, bdr);
        r.mem.write_u32(bdr + 0x464, cfg);
        r.mem.write(cfg + 0x1d, &[80u8]);
        r.mem.write_u32(this + 0x86c, 2.0f32.to_bits());
        mem.w32(this, bdr);
        mem.w32(bdr + 0x464, cfg);
        mem.w8(cfg + 0x1d, 80);
        mem.w32(this + 0x86c, 2.0f32.to_bits());

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &rv in &[20u32, 75, 10, 1, 1] {
            log_orig.borrow_mut().push_ret(0x0023_d4d8, rv);
            log_ours.borrow_mut().push_ret(0x0023_d4d8, rv);
        }
        log_orig.borrow_mut().push_ret(0x0011_d368, 7);
        log_ours.borrow_mut().push_ret(0x0011_d368, 7);
        stub_log(&mut r, log_orig.clone(), 0x0023_d4d8, 0);
        stub_log(&mut r, log_orig.clone(), 0x0011_d368, 1);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = 1;
        r.cpu.gpr[6] = 1;
        run_call(&mut r, 0x0013_9d58);
        ax::ai_computer_plan_jump_trick(&mut mem, &mut env, this, 1, 1);
        assert_eq!(
            mem.read_bytes(this + 0x878, 0x18),
            read_runner(&mut r.mem, this + 0x878, 0x18)
        );
    }
}

#[test]
fn ride_line_jump_rival_near_and_spline_model_node_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let bdr = HEAP_BASE + 0x2000;
    let other = HEAP_BASE + 0x2600;
    let app = HEAP_BASE + 0x3000;
    let rm = HEAP_BASE + 0x3800;
    let ctl = HEAP_BASE + 0x3a00;
    let scratch = HEAP_BASE + 0x3c00;

    let mut mem = TestMem::new();
    let pmfs = read_runner(&mut r.mem, ax::GLOBAL_AI_PMF_TABLE, 0x20);
    mem.write_bytes(ax::GLOBAL_AI_PMF_TABLE, &pmfs);

    let setup_common = |r: &mut Runner, mem: &mut TestMem| {
        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(ax::GLOBAL_APP_PTR, app);
        set32(app + 0x730, rm);
        set32(this, bdr);
        set32(this + 0x868, 1000.0f32.to_bits());
        set32(this + 0x86c, 1.5f32.to_bits());
        set32(this + 0x890, 1);
        set32(bdr + 0x1c, 1.2f32.to_bits());
        set32(bdr + 0x140, 10.0f32.to_bits());
        set32(bdr + 0x144, 20.0f32.to_bits());
        set32(bdr + 0x150, 800.0f32.to_bits());
        set32(bdr + 0x154, 0);
        set32(bdr + 0x158, 0);
        set32(bdr + 0x15c, 0);
        set32(bdr + 0x348, 50.0f32.to_bits());
        set32(bdr + 0x360, 110.0f32.to_bits());
        set32(bdr + 0x364, 20.0f32.to_bits());
        set32(bdr + 0x368, 0);
        set32(bdr + 0x370, 0.0f32.to_bits());
        set32(bdr + 0x20 + 0x40, 250.0f32.to_bits());
        set32(bdr + 0x20 + 0x44, 0.2f32.to_bits());
        set32(other + 0x140, 100.0f32.to_bits());
        set32(other + 0x144, 30.0f32.to_bits());
        set32(other + 0x150, 600.0f32.to_bits());
        set32(other + 0x154, 0);
        set32(other + 0x158, 0);
        set32(other + 0x15c, 0);
        set32(ctl, 0);
    };

    // AIComputer_RideLine 0x1375c8
    {
        setup_common(&mut r, &mut mem);
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x0013_72f8, 0.25f32.to_bits());
        log_ours.borrow_mut().push_ret(0x0013_72f8, 0.25f32.to_bits());
        log_orig.borrow_mut().push_ret(0x0013_93e0, 0);
        log_ours.borrow_mut().push_ret(0x0013_93e0, 0);
        log_orig.borrow_mut().push_ret(0x0013_92a8, 1);
        log_ours.borrow_mut().push_ret(0x0013_92a8, 1);
        stub_log_ret_f0(&mut r, log_orig.clone(), 0x0013_72f8, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_93e0, 3);
        stub_log(&mut r, log_orig.clone(), 0x0013_9f60, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_a028, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_92a8, 5);
        stub_log(&mut r, log_orig.clone(), 0x0013_96c8, 2);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = ctl as u128;
        run_call(&mut r, 0x0013_75c8);
        ax::ai_computer_ride_line(&mut mem, &mut env, this, ctl, scratch);
        assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));
        assert_eq!(mem.read_bytes(this + 0x890, 0x18), read_runner(&mut r.mem, this + 0x890, 0x18));
    }

    // AIComputer_RideToJump 0x137858
    {
        setup_common(&mut r, &mut mem);
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x0013_72f8, 0.1f32.to_bits());
        log_ours.borrow_mut().push_ret(0x0013_72f8, 0.1f32.to_bits());
        stub_log_ret_f0(&mut r, log_orig.clone(), 0x0013_72f8, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_9d58, 3);
        stub_log(&mut r, log_orig.clone(), 0x0013_a028, 2);
        r.stub(0x0013_92a8, |c, m: &mut Mem| {
            m.write_u32(c.gpr[6] as u32, 1);
            m.write_u32(c.gpr[7] as u32, 1);
            m.write_u32(c.gpr[8] as u32, 0);
            c.gpr[2] = 1;
        });
        struct JumpEnv(Rc<RefCell<Log>>);
        impl RenderX3Env for JumpEnv {
            fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
                if target == 0x0013_92a8 {
                    mem.w32(args[2], 1);
                    mem.w32(args[3], 1);
                    mem.w32(args[4], 0);
                    return 1;
                }
                let mut l = self.0.borrow_mut();
                l.calls.push((target, args.to_vec()));
                l.pop_ret(target)
            }
        }
        let mut env = JumpEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = ctl as u128;
        run_call(&mut r, 0x0013_7858);
        ax::ai_computer_ride_to_jump(&mut mem, &mut env, this, ctl, scratch);
        assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }

    // AIComputer_RideAtRival 0x137a18 & AIComputer_RideNearRider 0x137dc0
    {
        setup_common(&mut r, &mut mem);
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for _ in 0..2 {
            log_orig.borrow_mut().push_ret(0x0018_14a8, other);
            log_ours.borrow_mut().push_ret(0x0018_14a8, other);
            log_orig.borrow_mut().push_ret(0x0013_72f8, 0.3f32.to_bits());
            log_ours.borrow_mut().push_ret(0x0013_72f8, 0.3f32.to_bits());
            log_orig.borrow_mut().push_ret(0x0013_92a8, 0);
            log_ours.borrow_mut().push_ret(0x0013_92a8, 0);
            log_orig.borrow_mut().push_ret(0x0013_96c8, 0);
            log_ours.borrow_mut().push_ret(0x0013_96c8, 0);
        }
        log_orig.borrow_mut().push_ret(0x0025_10f8, 0.6f32.to_bits());
        log_ours.borrow_mut().push_ret(0x0025_10f8, 0.6f32.to_bits());
        stub_log(&mut r, log_orig.clone(), 0x0018_14a8, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_a028, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_9f60, 2);
        stub_log(&mut r, log_orig.clone(), 0x0013_92a8, 5);
        stub_log(&mut r, log_orig.clone(), 0x0013_96c8, 2);
        stub_log_ret_f0(&mut r, log_orig.clone(), 0x0013_72f8, 2);
        stub_log_f12_ret_f0(&mut r, log_orig.clone(), 0x0025_10f8, 0);
        r.stub(0x0010_2f50, |c, m: &mut Mem| {
            let dst = c.gpr[4] as u32;
            let src = c.gpr[5] as u32;
            let s = f32::from_bits(c.fpr[12]);
            for i in 0..4u32 {
                let v = f32::from_bits(m.read_u32(src + i * 4)) * s;
                m.write_u32(dst + i * 4, v.to_bits());
            }
        });
        r.stub(0x0025_0c10, |c, m: &mut Mem| {
            let sp = c.gpr[4] as u32;
            let cp = c.gpr[5] as u32;
            let ang = f32::from_bits(c.fpr[12]);
            m.write_u32(sp, ang.sin().to_bits());
            m.write_u32(cp, ang.cos().to_bits());
        });
        struct RivalEnv(Rc<RefCell<Log>>);
        impl RenderX3Env for RivalEnv {
            fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
                if target == 0x0010_2f50 {
                    let s = f32::from_bits(args[2]);
                    for i in 0..4u32 {
                        let v = f32::from_bits(mem.r32(args[1] + i * 4)) * s;
                        mem.w32(args[0] + i * 4, v.to_bits());
                    }
                    return 0;
                }
                if target == 0x0025_0c10 {
                    let ang = f32::from_bits(args[2]);
                    mem.w32(args[0], ang.sin().to_bits());
                    mem.w32(args[1], ang.cos().to_bits());
                    return 0;
                }
                let mut l = self.0.borrow_mut();
                l.calls.push((target, args.to_vec()));
                l.pop_ret(target)
            }
        }
        let mut env = RivalEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = ctl as u128;
        run_call(&mut r, 0x0013_7a18);
        ax::ai_computer_ride_at_rival(&mut mem, &mut env, this, ctl, scratch);
        assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));
        assert_eq!(mem.read_bytes(this + 0x890, 0x18), read_runner(&mut r.mem, this + 0x890, 0x18));

        setup_common(&mut r, &mut mem);
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = ctl as u128;
        run_call(&mut r, 0x0013_7dc0);
        ax::ai_computer_ride_near_rider(&mut mem, &mut env, this, ctl, scratch);
        assert_eq!(mem.r32(ctl), r.mem.read_u32(ctl));
        assert_eq!(mem.read_bytes(this + 0x890, 0x18), read_runner(&mut r.mem, this + 0x890, 0x18));
    }

    // SplineModelNode_Create 0x1fa108
    {
        let node = HEAP_BASE + 0x6000;
        let model = HEAP_BASE + 0x6400;
        let sub = HEAP_BASE + 0x6600;
        let sub_vt = HEAP_BASE + 0x6700;
        let desc = HEAP_BASE + 0x6800;
        let alloc_buf = HEAP_BASE + 0x7000;

        let mut mem = TestMem::new();
        let z = vec![0u8; 0x100];
        r.mem.write(node, &z);
        mem.write_bytes(node, &z);

        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(desc + 0xc, 7);
        set32(desc + 0x10, 11);
        set32(desc + 0x14, 12);
        set32(desc + 0x18, 1);
        set32(desc + 0x1c, 12.0f32.to_bits());
        set32(desc + 0x20, 2.5f32.to_bits());
        set32(desc + 0x24, 3);
        for i in 0..4u32 {
            set32(desc + 0x28 + i * 4, 0x4444_0000 + i);
        }
        set32(node + 0x64 + 0x10, 240.0f32.to_bits());
        set32(model + 0x30, 10.0f32.to_bits());
        set32(model + 0x34, 20.0f32.to_bits());
        set32(model + 0x38, 30.0f32.to_bits());
        set32(model + 0x3c, 1.0f32.to_bits());
        set32(model + 0xcc, (-5.0f32).to_bits());
        set32(model + 0xd0, 5.0f32.to_bits());
        set32(model + 0xd4, 15.0f32.to_bits());
        set32(model + 0xd8, 50.0f32.to_bits());
        set32(model + 0xdc, 80.0f32.to_bits());
        set32(model + 0xe0, 60.0f32.to_bits());
        set32(model + 0xe4, sub);
        set32(model + 0xe8, 0x87);
        set32(sub + 8, sub_vt);
        set32(sub_vt + 0xac, 0x007f_0950);
        r.mem.write(sub_vt + 0xa8, &0i16.to_le_bytes());
        mem.w16(sub_vt + 0xa8, 0);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x0023_d3b0, alloc_buf);
        log_ours.borrow_mut().push_ret(0x0023_d3b0, alloc_buf);
        for &(t, nargs) in &[
            (0x0017_d0e0u32, 3usize),
            (0x0023_d3b0, 6),
            (0x002c_c808, 3),
            (0x0025_14c0, 2),
            (0x007f_0950, 1),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = node as u128;
        r.cpu.gpr[5] = 0x0199_0000;
        r.cpu.gpr[6] = model as u128;
        r.cpu.gpr[7] = desc as u128;
        let orig = run_call(&mut r, 0x001f_a108);
        let ours = ax::spline_model_node_create(&mut mem, &mut env, node, 0x0199_0000, model, desc);
        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.read_bytes(node, 0xa0), read_runner(&mut r.mem, node, 0xa0));
        assert_eq!(mem.read_bytes(alloc_buf, 0x20), read_runner(&mut r.mem, alloc_buf, 0x20));
        assert_eq!(mem.r32(model + 0xe8), r.mem.read_u32(model + 0xe8));
    }
}
