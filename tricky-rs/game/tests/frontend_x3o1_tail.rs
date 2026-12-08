//! Bit-for-bit runner checks for the first 12 of 19 remaining `ported` `frontend` functions
//! (`0x1aa090..0x243b88`, row X3o1).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::frontend_x3o1_check as fx;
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

fn stub_log_f12(r: &mut Runner, log: Rc<RefCell<Log>>, target: u32, nargs: usize) {
    r.stub(target, move |c, _| {
        let mut args = Vec::with_capacity(nargs + 1);
        for i in 0..nargs {
            args.push(c.gpr[4 + i] as u32);
        }
        args.push(c.fpr[12]);
        let mut l = log.borrow_mut();
        l.calls.push((target, args));
        let rv = l.pop_ret(target);
        c.gpr[2] = rv as i32 as i64 as u64 as u128;
    });
}

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    Some(r)
}

#[test]
fn dialog_set_and_poll_buttons_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;

    // Dialog_Set 0x1aa090
    for &(title, msg, b1, b3, b2) in &[
        (0u32, 0u32, 0u32, 0u32, 0u32),
        (0x1001, 0x1002, 0x1003, 0x1004, 0x1005),
        (0, 0x2001, 0x2002, 0, 0x2003),
    ] {
        let mut mem = TestMem::new();
        r.mem.write_u32(this + 4, 0x0195_0000);
        mem.w32(this + 4, 0x0195_0000);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &w in &[120u32, 200, 60, 80, 90] {
            log_orig.borrow_mut().push_ret(0x0019_dc78, w);
            log_ours.borrow_mut().push_ret(0x0019_dc78, w);
        }
        stub_log_f12(&mut r, log_orig.clone(), 0x0019_dc78, 3);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = title as u128;
        r.cpu.gpr[6] = msg as u128;
        r.cpu.gpr[7] = b1 as u128;
        r.cpu.gpr[8] = b3 as u128;
        r.cpu.gpr[9] = b2 as u128;
        run_call(&mut r, 0x001a_a090);
        fx::dialog_set(&mut mem, &mut env, this, title, msg, b1, b3, b2);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(
            mem.read_bytes(this + 0x328, 0x20),
            read_runner(&mut r.mem, this + 0x328, 0x20)
        );
    }

    // Dialog_PollButtons 0x1aac08
    for &bits in &[0u32, 0x40, 0x100, 0x20, 0x800] {
        let mut mem = TestMem::new();
        for &(off, v) in &[(0x328u32, 1u32), (0x330, 1), (0x334, 1), (0x338, 1)] {
            r.mem.write_u32(this + off, v);
            mem.w32(this + off, v);
        }
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x001a_8688, bits);
        log_ours.borrow_mut().push_ret(0x001a_8688, bits);
        stub_log(&mut r, log_orig.clone(), 0x001a_8688, 2);
        stub_log(&mut r, log_orig.clone(), 0x001a_8658, 1);
        stub_log(&mut r, log_orig.clone(), 0x001a_8668, 1);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        let orig = run_call(&mut r, 0x001a_ac08);
        let ours = fx::dialog_poll_buttons(&mut mem, &mut env, this);
        assert_eq!(ours, orig);
        assert_eq!(mem.r32(this + 0x328), r.mem.read_u32(this + 0x328));
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }
}

#[test]
fn cresults_overlay_update_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    for &t in &[0u32, 0x22, 0x23, 0x35, 0x36] {
        let mut mem = TestMem::new();
        r.mem.write_u32(this, 0x0195_1234);
        r.mem.write_u32(this + 0x3c, 99);
        r.mem.write_u32(this + 0x40, t);
        mem.w32(this, 0x0195_1234);
        mem.w32(this + 0x3c, 99);
        mem.w32(this + 0x40, t);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        stub_log(&mut r, log_orig.clone(), 0x001a_8bd8, 1);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001a_b148);
        fx::cresults_overlay_update(&mut mem, &mut env, this);

        assert_eq!(mem.r32(this + 0x3c), r.mem.read_u32(this + 0x3c));
        assert_eq!(mem.r32(this + 0x40), r.mem.read_u32(this + 0x40));
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }
}

#[test]
fn pause_menu_resume_pop_and_build_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let app = HEAP_BASE + 0x2000;
    let race_mgr = HEAP_BASE + 0x2800;
    let snd = HEAP_BASE + 0x2a00;
    let vt = HEAP_BASE + 0x2c00;

    // PauseMenu_PushPage 0x1ac410 (from sp=-1 -> sp=0 with non-virtual PMF, then sp=0 -> sp=1 with virtual PMF)
    {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x900];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        r.mem.write_u32(fx::GLOBAL_SND_MGR, snd);
        mem.w32(fx::GLOBAL_SND_MGR, snd);
        r.mem.write_u32(this + 0x7e8, 0xffff_ffff);
        mem.w32(this + 0x7e8, 0xffff_ffff);
        // Set vptr at this+0 for virtual PMF test
        r.mem.write_u32(this, vt);
        mem.w32(this, vt);
        // vtable slot 2 (index=2 -> entry at vt + 8): delta=4, fn=0x007f_0310
        r.mem.write(vt + 8, &4i16.to_le_bytes());
        mem.w16(vt + 8, 4);
        r.mem.write_u32(vt + 12, 0x007f_0310);
        mem.w32(vt + 12, 0x007f_0310);

        // Page 0 (this + 0x438): enter PMF (+0x128) non-virtual (delta=0, idx=-1, fn=0x007f_0300)
        // exit PMF (+0x130) virtual (delta=2, idx=2, voff=0)
        let p0 = this + 0x438;
        r.mem.write(p0 + 0x128, &0i16.to_le_bytes());
        r.mem.write(p0 + 0x12a, &(-1i16).to_le_bytes());
        mem.w16(p0 + 0x128, 0);
        mem.w16(p0 + 0x12a, (-1i16) as u16);
        r.mem.write_u32(p0 + 0x12c, 0x007f_0300);
        mem.w32(p0 + 0x12c, 0x007f_0300);

        r.mem.write(p0 + 0x130, &2i16.to_le_bytes());
        r.mem.write(p0 + 0x132, &2i16.to_le_bytes());
        r.mem.write(p0 + 0x134, &0i16.to_le_bytes());
        mem.w16(p0 + 0x130, 2);
        mem.w16(p0 + 0x132, 2);
        mem.w16(p0 + 0x134, 0);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &(t, nargs) in &[
            (0x0021_53f8u32, 1usize),
            (0x0021_5458, 1),
            (0x007f_0300, 1),
            (0x007f_0310, 2),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        for &page_idx in &[0i32, 1] {
            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = page_idx as u32 as u128;
            run_call(&mut r, 0x001a_c410);
            fx::pause_menu_resume(&mut mem, &mut env, this, page_idx);
        }
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.r32(this + 0x7e8), r.mem.read_u32(this + 0x7e8));

        // PauseMenu_PopLevel 0x1ac580 (from sp=1 -> sp=0, then sp=0 -> sp=-1)
        r.mem.write_u32(fx::GLOBAL_APP_PTR, app);
        r.mem.write_u32(app + 0x730, race_mgr);
        r.mem.write_u32(race_mgr + 0x38, 0x0195_3333);
        r.mem.write_u32(race_mgr + 0x54, 0);
        mem.w32(fx::GLOBAL_APP_PTR, app);
        mem.w32(app + 0x730, race_mgr);
        mem.w32(race_mgr + 0x38, 0x0195_3333);
        mem.w32(race_mgr + 0x54, 0);

        for &(t, nargs) in &[
            (0x001a_7860u32, 3usize),
            (0x0021_5488, 1),
            (0x0022_5240, 1),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        for _ in 0..2 {
            r.cpu.gpr[4] = this as u128;
            run_call(&mut r, 0x001a_c580);
            fx::pause_menu_pop_level(&mut mem, &mut env, this);
        }
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.r32(this + 0x7e8), r.mem.read_u32(this + 0x7e8));
    }

    // PauseMenu_BuildMainPage 0x1ac678
    {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x140];
        r.mem.write(this + 0x438, &z);
        let ro_pmf = read_runner(&mut r.mem, fx::RO_PAUSE_MAIN_PMF, 16);
        mem.write_bytes(fx::RO_PAUSE_MAIN_PMF, &ro_pmf);
        r.mem.write_u32(fx::GLOBAL_APP_PTR, app);
        r.mem.write_u32(app + 0x50, 0x0195_5050);
        mem.w32(fx::GLOBAL_APP_PTR, app);
        mem.w32(app + 0x50, 0x0195_5050);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for i in 0..6u32 {
            log_orig.borrow_mut().push_ret(0x002c_5160, 0x0197_0000 + i * 0x10);
            log_ours.borrow_mut().push_ret(0x002c_5160, 0x0197_0000 + i * 0x10);
        }
        stub_log(&mut r, log_orig.clone(), 0x002c_5160, 2);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001a_c678);
        fx::pause_menu_build_main_page(&mut mem, &mut env, this);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(
            mem.read_bytes(this + 0x438, 0x138),
            read_runner(&mut r.mem, this + 0x438, 0x138)
        );
    }
}

#[test]
fn view_hi_scores_select_next_race_menu_replay_and_format_time_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let vt = HEAP_BASE + 0x2000;
    let stack_vt = HEAP_BASE + 0x2400;

    // cViewHiScoresOverlay::cViewHiScoresOverlay 0x1b38f0
    for &in_charge in &[1u32, 0u32] {
        let mut mem = TestMem::new();
        let ro_vt = read_runner(&mut r.mem, fx::VTABLE_VIEWHISCORES, 0x98);
        mem.write_bytes(fx::VTABLE_VIEWHISCORES, &ro_vt);
        if in_charge == 0 {
            r.mem.write_u32(this, this + 0x60);
            mem.w32(this, this + 0x60);
        }
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        stub_log(&mut r, log_orig.clone(), 0x001a_8900, 1);
        stub_log(&mut r, log_orig.clone(), 0x001a_acb0, 2);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = in_charge as u128;
        let orig = run_call(&mut r, 0x001b_38f0);
        let ours = fx::cview_hi_scores_overlay_ctor(&mut mem, &mut env, this, in_charge, stack_vt);
        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.r32(this + 0x44), r.mem.read_u32(this + 0x44));
        let vb = mem.r32(this);
        if in_charge != 0 {
            assert_eq!(mem.r32(vb + 0x28), r.mem.read_u32(vb + 0x28));
        } else {
            let orig_svt = r.mem.read_u32(vb + 0x28);
            assert_eq!(
                mem.read_bytes(stack_vt, 0x98),
                read_runner(&mut r.mem, orig_svt, 0x98)
            );
        }
    }

    // cSelectNextEventOverlay::vf1_1d0ec8 & Draw 0x1d11b0
    {
        let mut mem = TestMem::new();
        r.mem.write_u32(this + 0x428, vt);
        mem.w32(this + 0x428, vt);
        for &(off, target) in &[
            (0x18u32, 0x007f_0400u32),
            (0x1a8, 0x007f_0410),
            (0x1b8, 0x007f_0420),
            (0x1c0, 0x007f_0430),
        ] {
            r.mem.write(vt + off, &0i16.to_le_bytes());
            r.mem.write_u32(vt + off + 4, target);
            mem.w16(vt + off, 0);
            mem.w32(vt + off + 4, target);
        }
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        stub_log(&mut r, log_orig.clone(), 0x001d_1e88, 1);
        stub_log(&mut r, log_orig.clone(), 0x007f_0400, 1);
        stub_log(&mut r, log_orig.clone(), 0x007f_0410, 1);
        stub_log(&mut r, log_orig.clone(), 0x007f_0420, 2);
        stub_log(&mut r, log_orig.clone(), 0x007f_0430, 2);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001d_0ec8);
        fx::cselect_next_event_overlay_vf1(&mut mem, &mut env, this);
        assert_eq!(mem.r32(this + 0x220), r.mem.read_u32(this + 0x220));
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);

        for &(active, flags) in &[(0u32, 0u32), (1, 0), (1, 0x80), (1, 0x800)] {
            r.mem.write_u32(this, active);
            mem.w32(this, active);
            log_orig.borrow_mut().push_ret(0x007f_0400, flags);
            log_ours.borrow_mut().push_ret(0x007f_0400, flags);
            r.cpu.gpr[4] = this as u128;
            run_call(&mut r, 0x001d_11b0);
            fx::cselect_next_event_overlay_draw(&mut mem, &mut env, this);
            assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        }
    }

    // RaceMenuOverlay_HandleInput 0x1efdb0 & cReplayOverlay::vf2_1f0498
    {
        let mut mem = TestMem::new();
        let app = HEAP_BASE + 0x3000;
        let pad = HEAP_BASE + 0x3100;
        r.mem.write_u32(fx::GLOBAL_APP_PTR, app);
        r.mem.write_u32(app + 0x24, 0x0195_2424);
        r.mem.write_u32(fx::GLOBAL_ACTIVE_PAD, pad);
        r.mem.write_u32(this + 0x42c, 0x0195_4242);
        mem.w32(fx::GLOBAL_APP_PTR, app);
        mem.w32(app + 0x24, 0x0195_2424);
        mem.w32(fx::GLOBAL_ACTIVE_PAD, pad);
        mem.w32(this + 0x42c, 0x0195_4242);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        stub_log(&mut r, log_orig.clone(), 0x0017_a830, 2);
        stub_log(&mut r, log_orig.clone(), 0x001a_8668, 1);
        stub_log(&mut r, log_orig.clone(), 0x001e_f990, 2);
        stub_log(&mut r, log_orig.clone(), 0x001a_8688, 2);
        let mut env = TestEnv(log_ours.clone());

        for &(state, has_owner, ret_dev) in &[(0u32, 0u32, pad), (1, 0, pad), (1, 1, pad), (1, 1, pad + 4)] {
            r.mem.write_u32(this + 0x438, state);
            r.mem.write_u32(pad + 4, has_owner);
            mem.w32(this + 0x438, state);
            mem.w32(pad + 4, has_owner);
            log_orig.borrow_mut().push_ret(0x0017_a830, ret_dev);
            log_ours.borrow_mut().push_ret(0x0017_a830, ret_dev);

            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = 0;
            run_call(&mut r, 0x001e_fdb0);
            fx::race_menu_overlay_handle_input(&mut mem, &mut env, this, 0);
            assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        }

        log_orig.borrow_mut().push_ret(0x001a_8688, 0x123);
        log_ours.borrow_mut().push_ret(0x001a_8688, 0x123);
        r.cpu.gpr[4] = this as u128;
        assert_eq!(
            fx::creplay_overlay_vf2(&mut mem, &mut env, this),
            run_call(&mut r, 0x001f_0498)
        );
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }

    // FE_FormatRaceTime 0x243b88
    {
        let mut mem = TestMem::new();
        let app = HEAP_BASE + 0x3000;
        let out_buf = HEAP_BASE + 0x3400;
        r.mem.write_u32(fx::GLOBAL_APP_PTR, app);
        r.mem.write_u32(app + 0x50, 0x0195_5050);
        mem.w32(fx::GLOBAL_APP_PTR, app);
        mem.w32(app + 0x50, 0x0195_5050);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for _ in 0..4 {
            log_orig.borrow_mut().push_ret(0x002c_5160, 0x0198_1111);
            log_ours.borrow_mut().push_ret(0x002c_5160, 0x0198_1111);
        }
        stub_log(&mut r, log_orig.clone(), 0x002c_5160, 2);
        stub_log(&mut r, log_orig.clone(), 0x0017_ce38, 2);
        stub_log(&mut r, log_orig.clone(), 0x0017_ccb8, 2);
        stub_log(&mut r, log_orig.clone(), 0x0017_ce70, 5);
        let mut env = TestEnv(log_ours.clone());

        for &cs in &[0xc350i32, -5, 0x0005_7e40, 0, 12345, 359999] {
            r.cpu.gpr[4] = cs as i64 as u64 as u128;
            r.cpu.gpr[5] = out_buf as u128;
            run_call(&mut r, 0x0024_3b88);
            fx::fe_format_race_time(&mut mem, &mut env, cs, out_buf);
            assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls, "cs={cs}");
        }
    }
}
