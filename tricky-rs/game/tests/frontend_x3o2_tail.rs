//! Bit-for-bit runner checks for the final 7 `ported` `frontend` functions
//! (`0x1ace00..0x1ef990`, row X3o2).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::frontend_x3o2_check as fx;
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
fn pause_menu_update_main_page_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let app = HEAP_BASE + 0x2000;
    let rm = HEAP_BASE + 0x2800;
    let ov = HEAP_BASE + 0x2900;
    let dlg = HEAP_BASE + 0x2a00;

    let cases: &[(u32, u32, u32, u32, u32)] = &[
        (0x100, 0, 0, 1, 0),    // back -> pop
        (0x20, 1, 0, 1, 0),     // back in trick book -> clear 0x7f0
        (0x8, 1, 0, 1, 0),      // trick book left
        (0x4, 1, 0, 1, 0),      // trick book right
        (0x1, 0, 0, 1, 0),      // up wrap
        (0x2, 0, 4, 1, 0),      // down wrap
        (0x800, 0, 0, 1, 0),    // item 1 resume
        (0x800, 0, 1, 4, 0),    // item 4 restart confirm
        (0x800, 0, 2, 5, 0),    // item 5 options
        (0x800, 0, 3, 6, 0),    // item 6 trick book
        (0x800, 0, 4, 7, 1),    // item 7 quit (dirty career)
        (0x800, 0, 4, 7, 0),    // item 7 quit (clean career)
    ];

    for &(bits, tb_mode, sel, item_id, dirty) in cases {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x900];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(fx::GLOBAL_APP_PTR, app);
        set32(app + 0x50, 0x0195_5050);
        set32(app + 0x730, rm);
        set32(rm + 0x38, ov);
        set32(ov + 0xc, 3);
        set32(this + 0x42c, dlg);
        set32(this + 0x438 + 0x14, sel);
        set32(this + 0x438 + 0x18, 5);
        set32(this + 0x454 + sel * 0x18, item_id);
        set32(this + 0x7f0, tb_mode);
        set32(this + 0x7f4, 2);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &(t, rv) in &[
            (0x001a_8688u32, bits),
            (0x0016_3f18, 10),
            (0x0016_4060, 6),
            (0x0016_4110, if bits == 0x8 { 0 } else { 5 }),
            (0x0016_1928, dirty),
            (0x002c_5160, 0x0197_0001),
            (0x002c_5160, 0x0197_0002),
            (0x002c_5160, 0x0197_0003),
            (0x002c_5160, 0x0197_0004),
        ] {
            log_orig.borrow_mut().push_ret(t, rv);
            log_ours.borrow_mut().push_ret(t, rv);
        }
        for &(t, nargs) in &[
            (0x001a_8688u32, 2usize),
            (0x001a_8658, 1),
            (0x001a_8648, 1),
            (0x001a_8668, 1),
            (0x001a_c580, 1),
            (0x001a_c410, 2),
            (0x001a_a090, 6),
            (0x0016_3f18, 2),
            (0x0016_4060, 1),
            (0x0016_4110, 1),
            (0x0016_1928, 1),
            (0x002c_5160, 2),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001a_ce00);
        fx::pause_menu_update_main_page(&mut mem, &mut env, this);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls, "bits={bits:#x} id={item_id}");
        assert_eq!(
            mem.read_bytes(this + 0x428, 0x3e0),
            read_runner(&mut r.mem, this + 0x428, 0x3e0),
            "bits={bits:#x} id={item_id}"
        );
    }
}

#[test]
fn pause_menu_update_options_page_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let app = HEAP_BASE + 0x2000;
    let rm = HEAP_BASE + 0x2800;
    let snd = HEAP_BASE + 0x2900;
    let cam = HEAP_BASE + 0x2a00;
    let cam_vt = HEAP_BASE + 0x3a00;
    let dlg = HEAP_BASE + 0x3c00;

    let cases: &[(u32, u32, u32)] = &[
        (0x20, 0, 8),      // back -> pop
        (0x100, 0, 8),     // start -> pop all
        (0x1, 0, 8),       // up
        (0x2, 0, 8),       // down
        (0, 0x4, 8),       // brightness
        (0, 0x4, 9),       // vibration
        (0, 0x8, 10),      // ghost toggle
        (0, 0x4, 11),      // cam p1
        (0, 0x8, 12),      // cam p2
        (0, 0x4, 13),      // sound mode
        (0, 0x4, 14),      // vol ch0
        (0, 0x8, 15),      // vol ch1
        (0, 0x4, 16),      // vol ch2
        (0, 0x8, 19),      // vol ch4
        (0, 0x4, 21),      // vol ch3
    ];

    for &(pressed, repeat, item_id) in cases {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x900];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(fx::GLOBAL_APP_PTR, app);
        set32(fx::GLOBAL_SND_MGR, snd);
        set32(fx::GLOBAL_CAM_PREF_P1, 0);
        set32(fx::GLOBAL_CAM_PREF_P2, 0);
        set32(app + 0x730, rm);
        set32(this + 0x42c, dlg);
        set32(this + 0x7e8, 0);
        set32(this + 0x570 + 0x14, 0);
        set32(this + 0x570 + 0x18, 3);
        let item = this + 0x570 + 0x1c;
        set32(item, item_id);
        set32(item + 8, 10);
        set32(item + 0xc, 20);
        set32(item + 0x10, 0);
        set32(cam + 0xeb8, cam_vt);
        set32(cam_vt + 0x14, 0x007f_0500);
        r.mem.write(cam_vt + 0x10, &0i16.to_le_bytes());
        mem.w16(cam_vt + 0x10, 0);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &(t, rv) in &[
            (0x001a_8688u32, pressed),
            (0x001a_87a0, repeat),
            (0x0018_1470, cam),
            (0x0018_1470, cam),
            (0x0018_1470, cam),
            (0x0017_3e08, 2),
            (0x0021_1f20, 0.5f32.to_bits()),
            (0x0021_1f20, 0.5f32.to_bits()),
        ] {
            log_orig.borrow_mut().push_ret(t, rv);
            log_ours.borrow_mut().push_ret(t, rv);
        }
        for &(t, nargs) in &[
            (0x001a_8688u32, 2usize),
            (0x001a_87a0, 2),
            (0x001a_8658, 1),
            (0x001a_8648, 1),
            (0x001a_8668, 1),
            (0x0017_f168, 2),
            (0x0017_f1a0, 2),
            (0x0018_1470, 1),
            (0x0017_3e70, 2),
            (0x0017_3e08, 1),
            (0x007f_0500, 1),
            (0x0021_3d60, 1),
            (0x0022_5660, 1),
            (0x0022_5618, 1),
            (0x0021_5220, 1),
            (0x0021_1f68, 2),
            (0x0021_1f90, 2),
            (0x0021_2e98, 2),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        stub_log_f12(&mut r, log_orig.clone(), 0x0017_b980, 1);
        stub_log_ret_f0(&mut r, log_orig.clone(), 0x0021_1f20, 2);
        // Special stub for 0x1ac580 that decrements sp (this+0x7e8) so while-loop terminates!
        {
            let log_c = log_orig.clone();
            r.stub(0x001a_c580, move |c, m: &mut Mem| {
                let obj = c.gpr[4] as u32;
                let sp = (m.read_u32(obj + 0x7e8) as i32).wrapping_sub(1);
                m.write_u32(obj + 0x7e8, sp as u32);
                log_c.borrow_mut().calls.push((0x001a_c580, vec![obj]));
            });
        }
        struct OptEnv(Rc<RefCell<Log>>);
        impl RenderX3Env for OptEnv {
            fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
                if target == 0x001a_c580 {
                    let obj = args[0];
                    let sp = (mem.r32(obj + 0x7e8) as i32).wrapping_sub(1);
                    mem.w32(obj + 0x7e8, sp as u32);
                }
                let mut l = self.0.borrow_mut();
                l.calls.push((target, args.to_vec()));
                l.pop_ret(target)
            }
        }
        let mut env = OptEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001a_dd28);
        fx::pause_menu_update_options_page(&mut mem, &mut env, this);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls, "item_id={item_id}");
        assert_eq!(mem.r32(item + 8), r.mem.read_u32(item + 8), "item_id={item_id}");
        assert_eq!(
            mem.r32(fx::GLOBAL_CAM_PREF_P1),
            r.mem.read_u32(fx::GLOBAL_CAM_PREF_P1)
        );
        assert_eq!(
            mem.r32(fx::GLOBAL_CAM_PREF_P2),
            r.mem.read_u32(fx::GLOBAL_CAM_PREF_P2)
        );
    }
}

#[test]
fn overlay_man_create_overlays_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let app = HEAP_BASE + 0x2000;
    let stack_vt = HEAP_BASE + 0x3000;

    for &in_charge in &[1u32, 0u32] {
        let mut mem = TestMem::new();
        let ro0 = read_runner(&mut r.mem, fx::VTABLE_OVERLAYMAN_BASE, 0x98);
        let ro1 = read_runner(&mut r.mem, fx::VTABLE_OVERLAYMAN_SUB, 0x1c8);
        mem.write_bytes(fx::VTABLE_OVERLAYMAN_BASE, &ro0);
        mem.write_bytes(fx::VTABLE_OVERLAYMAN_SUB, &ro1);

        r.mem.write_u32(fx::GLOBAL_APP_PTR, app);
        r.mem.write_u32(app + 0x50, 0x0195_5050);
        mem.w32(fx::GLOBAL_APP_PTR, app);
        mem.w32(app + 0x50, 0x0195_5050);
        if in_charge == 0 {
            r.mem.write_u32(this, this + 0x88c);
            r.mem.write_u32(this + 4, this + 0x454);
            r.mem.write_u32(this + 0x454 + 0x42c, this + 0x10c);
            mem.w32(this, this + 0x88c);
            mem.w32(this + 4, this + 0x454);
            mem.w32(this + 0x454 + 0x42c, this + 0x10c);
        }

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for i in 0..3u32 {
            log_orig.borrow_mut().push_ret(0x002c_5160, 0x0197_1000 + i * 4);
            log_ours.borrow_mut().push_ret(0x002c_5160, 0x0197_1000 + i * 4);
        }
        for &(t, nargs) in &[
            (0x001a_8900u32, 1usize),
            (0x001b_8568, 2),
            (0x001a_acb0, 2),
            (0x002c_5160, 2),
            (0x002c_c808, 3),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = in_charge as u128;
        let orig = run_call(&mut r, 0x001a_f470);
        let ours = fx::overlay_man_create_overlays(&mut mem, &mut env, this, in_charge, stack_vt);
        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(
            mem.read_bytes(fx::GLOBAL_OVERLAY_LABELS, 12),
            read_runner(&mut r.mem, fx::GLOBAL_OVERLAY_LABELS, 12)
        );
    }
}

#[test]
fn save_before_exit_a_and_b_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let app = HEAP_BASE + 0x2000;
    let rm = HEAP_BASE + 0x2800;
    let dlg = HEAP_BASE + 0x2900;

    // SaveBeforeExitA 0x1bbb30
    for &(mc_state, dlg_open, btn, bits, sel) in &[
        (2u32, 0u32, 0u32, 0u32, 0u32),     // saving completes -> exit
        (1, 1, 1, 0, 0),                    // dialog YES with state=1 -> start save
        (0, 0, 0, 0x1, 0),                  // up
        (0, 0, 0, 0x800, 0),                // select unlocked event
        (0, 0, 0, 0x800, 4),                // select quit (cnt=5)
        (0, 0, 0, 0x20, 0),                 // back
    ] {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x600];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(fx::GLOBAL_APP_PTR, app);
        set32(app + 0x50, 0x0195_5050);
        set32(app + 0x730, rm);
        set32(rm + 0x1c, 0x0195_1c1c);
        set32(rm + 0x38, 0x0195_3838);
        set32(this + 0x42c, dlg);
        set32(this + 0x430, mc_state);
        set32(this + 0x438, 5);
        set32(this + 0x558, sel);
        set32(this + 0x4b0, 1);
        set32(this + 0x440, 7);
        set32(dlg + 0x328, dlg_open);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &(t, rv) in &[
            (0x001d_21a0u32, 1u32),
            (0x001d_21c0, 1),
            (0x001a_ac08, btn),
            (0x001a_8688, bits),
            (0x0016_1928, 1),
        ] {
            log_orig.borrow_mut().push_ret(t, rv);
            log_ours.borrow_mut().push_ret(t, rv);
        }
        for &(t, nargs) in &[
            (0x001a_8bd8u32, 1usize),
            (0x001c_eee0, 1),
            (0x001d_21a0, 1),
            (0x001d_21c0, 1),
            (0x001c_eeb0, 1),
            (0x001a_ac08, 2),
            (0x001c_ee68, 1),
            (0x001c_e8b0, 2),
            (0x001c_e778, 2),
            (0x001d_2140, 1),
            (0x001a_8688, 2),
            (0x001a_8648, 1),
            (0x0016_1928, 1),
            (0x002c_5160, 2),
            (0x001a_a090, 6),
            (0x0016_1838, 1),
            (0x001a_7860, 3),
            (0x001a_7848, 3),
            (0x0016_1a98, 1),
            (0x0011_3bb0, 1),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001b_bb30);
        fx::next_event_overlay_save_before_exit_a(&mut mem, &mut env, this);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }

    // SaveBeforeExitB 0x1bc8a0
    for &(bits, sel) in &[
        (0x1u32, 0u32),
        (0x2, 4),
        (0x800, 0),
        (0x800, 1),
        (0x800, 2),
        (0x800, 3),
        (0x800, 4),
        (0x20, 0),
    ] {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x600];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(fx::GLOBAL_APP_PTR, app);
        set32(app + 0x50, 0x0195_5050);
        set32(app + 0x730, rm);
        set32(rm + 0x1c, 0x0195_1c1c);
        set32(rm + 0x38, 0x0195_3838);
        set32(this + 0x42c, dlg);
        set32(this + 0x454, 1);
        set32(this + 0x460, sel);
        set32(this + 0x464, 1);
        set32(dlg + 0x328, 0);
        set32(fx::GLOBAL_CAREER + 0x2afc, 4);
        set32(fx::GLOBAL_CAREER + 0x16b8, 2);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x001a_8688, bits);
        log_ours.borrow_mut().push_ret(0x001a_8688, bits);
        log_orig.borrow_mut().push_ret(0x0016_4288, 9);
        log_ours.borrow_mut().push_ret(0x0016_4288, 9);
        log_orig.borrow_mut().push_ret(0x0016_1928, 0);
        log_ours.borrow_mut().push_ret(0x0016_1928, 0);
        for &(t, nargs) in &[
            (0x001a_8bd8u32, 1usize),
            (0x001a_8688, 2),
            (0x001a_8648, 1),
            (0x001a_8658, 1),
            (0x001a_8668, 1),
            (0x0016_4288, 1),
            (0x0016_1928, 1),
            (0x002c_5160, 2),
            (0x001a_a090, 6),
            (0x001a_7860, 3),
            (0x001a_7848, 3),
            (0x0016_1a98, 1),
            (0x0011_3bb0, 1),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001b_c8a0);
        fx::next_event_overlay_save_before_exit_b(&mut mem, &mut env, this);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls, "bits={bits:#x} sel={sel}");
    }
}

#[test]
fn select_next_event_vf54_and_race_menu_set_state_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let mc = HEAP_BASE + 0x2000;
    let mc_vt = HEAP_BASE + 0x2400;
    let ov_vt = HEAP_BASE + 0x2800;
    let scratch = HEAP_BASE + 0x2c00;

    // cSelectNextEventOverlay::vf54_1ce9f8
    for &st in &[0u32, 1, 2, 3, 6, 9, 11, 12, 13, 14, 15, 17, 19, 24, 29, 30, 31, 33, 35] {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x500];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |a: u32, v: u32| {
            r.mem.write_u32(a, v);
            mem.w32(a, v);
        };
        set32(this + 0x224, mc);
        set32(this + 0x428, ov_vt);
        set32(this + 0x21c, 2);
        set32(this + 0x38, 1);
        set32(mc, mc_vt);
        set32(fx::GLOBAL_MC_BUSY, 0x99);

        let mc_slots: &[(u32, u32, usize)] = &[
            (0x28, 0x007f_0600, 2),
            (0x30, 0x007f_0610, 2),
            (0x40, 0x007f_0620, 1),
            (0x50, 0x007f_0630, 2),
            (0x60, 0x007f_0640, 1),
            (0x70, 0x007f_0650, 3),
            (0xe0, 0x007f_0660, 2),
            (0x108, 0x007f_0670, 3),
        ];
        let ov_slots: &[(u32, u32, usize)] = &[
            (0x20, 0x007f_0700, 1),
            (0x40, 0x007f_0710, 1),
            (0x48, 0x007f_0720, 1),
            (0x1c0, 0x007f_0730, 2),
        ];
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &(off, t, nargs) in mc_slots {
            r.mem.write(mc_vt + off, &0i16.to_le_bytes());
            mem.w16(mc_vt + off, 0);
            r.mem.write_u32(mc_vt + off + 4, t);
            mem.w32(mc_vt + off + 4, t);
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        for &(off, t, nargs) in ov_slots {
            r.mem.write(ov_vt + off, &0i16.to_le_bytes());
            mem.w16(ov_vt + off, 0);
            r.mem.write_u32(ov_vt + off + 4, t);
            mem.w32(ov_vt + off + 4, t);
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        for &(t, nargs) in &[
            (0x001c_e8f8u32, 2usize),
            (0x001d_2f60, 2),
            (0x001d_2fa0, 2),
            (0x001d_2fc8, 2),
            (0x002f_ca28, 5),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = st as u128;
        run_call(&mut r, 0x001c_e9f8);
        fx::cselect_next_event_overlay_vf54(&mut mem, &mut env, this, st, scratch);

        assert_eq!(mem.r32(this + 0x54), r.mem.read_u32(this + 0x54), "st={st}");
        assert_eq!(mem.r32(this + 0x44), r.mem.read_u32(this + 0x44), "st={st}");
        assert_eq!(mem.r32(fx::GLOBAL_MC_BUSY), r.mem.read_u32(fx::GLOBAL_MC_BUSY), "st={st}");
        if st != 15 {
            assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls, "st={st}");
        } else {
            // In state 15, compare call targets sequence (args include stack scratch ptrs)
            let t_ours: Vec<u32> = log_ours.borrow().calls.iter().map(|(t, _)| *t).collect();
            let t_orig: Vec<u32> = log_orig.borrow().calls.iter().map(|(t, _)| *t).collect();
            assert_eq!(t_ours, t_orig);
        }
    }

    // RaceMenuOverlay_SetState 0x1ef990
    {
        let app = HEAP_BASE + 0x4000;
        let rm = HEAP_BASE + 0x4800;
        let race = HEAP_BASE + 0x4900;
        let rep_mgr = HEAP_BASE + 0x4a00;
        let bdr_wrap = HEAP_BASE + 0x4b00;
        let bdr = HEAP_BASE + 0x4c00;
        let cfg = HEAP_BASE + 0x5100;
        let dlg = HEAP_BASE + 0x5200;
        let rep_ov = HEAP_BASE + 0x5300;
        let snd = HEAP_BASE + 0x5900;
        let snd_vt = HEAP_BASE + 0x5a00;

        for &st in &[0u32, 1, 2, 3, 4, 5, 6] {
            let mut mem = TestMem::new();
            let z = vec![0u8; 0x500];
            r.mem.write(this, &z);
            mem.write_bytes(this, &z);

            let mut set32 = |a: u32, v: u32| {
                r.mem.write_u32(a, v);
                mem.w32(a, v);
            };
            set32(fx::GLOBAL_APP_PTR, app);
            set32(fx::GLOBAL_SND_MGR, snd);
            set32(app + 0x50, 0x0195_5050);
            set32(app + 0x730, rm);
            set32(rm + 0x1c, race);
            set32(rm + 0x38, 0x0195_3838);
            set32(rm + 0x40, rep_mgr);
            set32(rm + 0xa0, 0x0195_a0a0);
            set32(race + 0x8c, bdr_wrap);
            set32(bdr_wrap, bdr);
            set32(bdr + 0x464, cfg);
            set32(this + 0x42c, dlg);
            set32(this + 0x440, 0x12);
            set32(snd + 4, snd_vt);
            set32(snd_vt + 0x34, 0x007f_0800);
            r.mem.write(cfg + 0x65, &[2u8]);
            mem.w8(cfg + 0x65, 2);
            r.mem.write(snd_vt + 0x30, &0i16.to_le_bytes());
            mem.w16(snd_vt + 0x30, 0);

            let log_orig = Rc::new(RefCell::new(Log::default()));
            let log_ours = Rc::new(RefCell::new(Log::default()));
            for _ in 0..2 {
                log_orig.borrow_mut().push_ret(0x001a_7c40, rep_ov);
                log_ours.borrow_mut().push_ret(0x001a_7c40, rep_ov);
            }
            log_orig.borrow_mut().push_ret(0x0016_6550, 0);
            log_ours.borrow_mut().push_ret(0x0016_6550, 0);
            log_orig.borrow_mut().push_ret(0x0017_4008, 0x0195_cccc);
            log_ours.borrow_mut().push_ret(0x0017_4008, 0x0195_cccc);
            for &(t, nargs) in &[
                (0x001a_7c40u32, 1usize),
                (0x001d_2140, 1),
                (0x0017_4c30, 0),
                (0x0017_85c0, 2),
                (0x0017_5eb8, 2),
                (0x0019_0c70, 2),
                (0x0019_0c28, 1),
                (0x0019_1b60, 2),
                (0x0016_6550, 2),
                (0x0017_4008, 1),
                (0x0017_3c50, 2),
                (0x0018_1d60, 0),
                (0x001a_7848, 3),
                (0x001a_7860, 3),
                (0x0022_9fa0, 2),
                (0x007f_0800, 1),
                (0x0021_5288, 1),
                (0x0021_53f8, 1),
                (0x0021_5488, 1),
                (0x0022_5280, 1),
                (0x0019_1be0, 0),
                (0x002c_5160, 2),
                (0x001a_a090, 6),
            ] {
                stub_log(&mut r, log_orig.clone(), t, nargs);
            }
            let mut env = TestEnv(log_ours.clone());

            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = st as u128;
            run_call(&mut r, 0x001e_f990);
            fx::race_menu_overlay_set_state(&mut mem, &mut env, this, st);

            assert_eq!(mem.r32(this + 0x438), r.mem.read_u32(this + 0x438), "st={st}");
            assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls, "st={st}");
        }
    }
}
