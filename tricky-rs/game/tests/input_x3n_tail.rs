//! Bit-for-bit runner checks for all 20 remaining `ported` `input` functions
//! (`0x152770..0x17a830`, row X3n).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::input_x3n_check as ix;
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
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        if target == 0x002f_d260 && !args.is_empty() {
            // strlen
            let mut n = 0u32;
            while mem.r8(args[0].wrapping_add(n)) != 0 {
                n += 1;
            }
            return n;
        }
        if target == 0x002f_d478 && args.len() >= 3 {
            // strncasecmp
            let (a, b, n) = (args[0], args[1], args[2]);
            for i in 0..n {
                let ca = mem.r8(a.wrapping_add(i)).to_ascii_lowercase();
                let cb = mem.r8(b.wrapping_add(i)).to_ascii_lowercase();
                if ca != cb {
                    return (ca as i32 - cb as i32) as u32;
                }
                if ca == 0 {
                    return 0;
                }
            }
            return 0;
        }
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

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    Some(r)
}

#[test]
fn career_toggle_character_cheat_matches() {
    let Some(mut r) = make_runner() else { return };
    for &(init0, init1, idx) in &[
        (0u32, 0u32, 0u32),
        (1, 1, 0),
        (1, 0, 1),
        (1, 1, 1),
    ] {
        let mut mem = TestMem::new();
        r.mem.write_u32(ix::GLOBAL_CHAR_CHEAT_FLAGS, init0);
        r.mem.write_u32(ix::GLOBAL_CHAR_CHEAT_FLAGS + 4, init1);
        mem.w32(ix::GLOBAL_CHAR_CHEAT_FLAGS, init0);
        mem.w32(ix::GLOBAL_CHAR_CHEAT_FLAGS + 4, init1);

        r.cpu.gpr[4] = 0;
        r.cpu.gpr[5] = idx as u128;
        run_call(&mut r, 0x0016_a998);
        ix::career_toggle_character_cheat(&mut mem, 0, idx);

        assert_eq!(
            mem.read_bytes(ix::GLOBAL_CHAR_CHEAT_FLAGS, 8),
            read_runner(&mut r.mem, ix::GLOBAL_CHAR_CHEAT_FLAGS, 8)
        );
    }
}

#[test]
fn input_bind_and_vtable_queries_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let dev = HEAP_BASE + 0x600;
    let vt = HEAP_BASE + 0x700;
    let mut mem = TestMem::new();

    // Input_BindButton, Input_BindAxis, Input_SetShownButton
    r.mem.write_u32(this, dev);
    mem.w32(this, dev);

    for &(slot, mask, excl) in &[(0u32, 0x10u32, 0x20u32), (5, 0xffff_ffff, 0)] {
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = slot as u128;
        r.cpu.gpr[6] = mask as u128;
        r.cpu.gpr[7] = excl as u128;
        run_call(&mut r, 0x0017_9818);
        ix::input_bind_button(&mut mem, this, slot, mask, excl);
    }
    for &(slot, mask, inv) in &[(0u32, 0x1001u32, 1u32), (3, 0x8008, 0)] {
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = slot as u128;
        r.cpu.gpr[6] = mask as u128;
        r.cpu.gpr[7] = inv as u128;
        run_call(&mut r, 0x0017_9838);
        ix::input_bind_axis(&mut mem, this, slot, mask, inv);
    }
    for &(slot, mask) in &[(2u32, 0x400u32), (0x28, 0x40)] {
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = slot as u128;
        r.cpu.gpr[6] = mask as u128;
        run_call(&mut r, 0x0017_9850);
        ix::input_set_shown_button(&mut mem, this, slot, mask);
    }
    assert_eq!(mem.read_bytes(this, 0x280), read_runner(&mut r.mem, this, 0x280));

    // cInput::vf0..vf3
    for &(prev, held) in &[(0u32, 0x10u32), (0x10, 0x10), (0, 0x30), (0x20, 0x10)] {
        r.mem.write_u32(dev + 0xc, prev);
        r.mem.write_u32(dev + 0x10, held);
        mem.w32(dev + 0xc, prev);
        mem.w32(dev + 0x10, held);

        for &slot in &[0u32, 5] {
            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = slot as u128;
            assert_eq!(ix::cinput_vf0(&mem, this, slot), run_call(&mut r, 0x0017_9860));
            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = slot as u128;
            assert_eq!(ix::cinput_vf1(&mem, this, slot), run_call(&mut r, 0x0017_9890));
            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = slot as u128;
            assert_eq!(ix::cinput_vf2(&mem, this, slot), run_call(&mut r, 0x0017_98c8));
            r.cpu.gpr[4] = this as u128;
            r.cpu.gpr[5] = slot as u128;
            assert_eq!(ix::cinput_vf3(&mem, this, slot), run_call(&mut r, 0x0017_9900));
        }
    }

    // Input_ComboHeld / AnyHeld / ComboPressed / AnyPressed + Pad_GetAxis
    r.mem.write_u32(this + 0x270, vt);
    mem.w32(this + 0x270, vt);
    let stubs = [
        (0x08u32, 0x007f_0100u32, 0x0017_9758u32, 11u32),
        (0x10, 0x007f_0110, 0x0017_9780, 22),
        (0x18, 0x007f_0120, 0x0017_97a8, 33),
        (0x20, 0x007f_0130, 0x0017_97d0, 44),
    ];
    let log_orig = Rc::new(RefCell::new(Log::default()));
    let log_ours = Rc::new(RefCell::new(Log::default()));
    for &(off, target, _, ret) in &stubs {
        r.mem.write(vt + off, &4i16.to_le_bytes());
        r.mem.write_u32(vt + off + 4, target);
        mem.w16(vt + off, 4);
        mem.w32(vt + off + 4, target);
        log_orig.borrow_mut().push_ret(target, ret);
        log_ours.borrow_mut().push_ret(target, ret);
        stub_log(&mut r, log_orig.clone(), target, 2);
    }
    log_orig.borrow_mut().push_ret(0x0017_9940, 0x3f00_0000);
    log_ours.borrow_mut().push_ret(0x0017_9940, 0x3f00_0000);
    stub_log(&mut r, log_orig.clone(), 0x0017_9940, 2);
    let mut env = TestEnv(log_ours.clone());

    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = 3;
    assert_eq!(
        ix::input_combo_held(&mut mem, &mut env, this, 3),
        run_call(&mut r, 0x0017_9758)
    );
    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = 4;
    assert_eq!(
        ix::input_any_held(&mut mem, &mut env, this, 4),
        run_call(&mut r, 0x0017_9780)
    );
    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = 5;
    assert_eq!(
        ix::input_combo_pressed(&mut mem, &mut env, this, 5),
        run_call(&mut r, 0x0017_97a8)
    );
    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = 6;
    assert_eq!(
        ix::input_any_pressed(&mut mem, &mut env, this, 6),
        run_call(&mut r, 0x0017_97d0)
    );
    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = 2;
    assert_eq!(
        ix::pad_get_axis(&mut mem, &mut env, this, 2),
        run_call(&mut r, 0x0017_97f8)
    );
    assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
}

#[test]
fn input_init_defaults_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let dev = HEAP_BASE + 0x600;
    let mut mem = TestMem::new();

    r.mem.write_u32(dev + 0xc, 0x0001);
    r.mem.write_u32(dev + 0x10, 0x0004);
    r.mem.write_u32(dev + 0x2c, 0x9999);
    mem.w32(dev + 0xc, 0x0001);
    mem.w32(dev + 0x10, 0x0004);
    mem.w32(dev + 0x2c, 0x9999);

    let log_orig = Rc::new(RefCell::new(Log::default()));
    let log_ours = Rc::new(RefCell::new(Log::default()));
    stub_log(&mut r, log_orig.clone(), 0x0017_9818, 4);
    stub_log(&mut r, log_orig.clone(), 0x0017_9838, 4);
    let mut env = TestEnv(log_ours.clone());

    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = dev as u128;
    run_call(&mut r, 0x0017_9238);
    ix::input_init_defaults(&mut mem, &mut env, this, dev);

    assert_eq!(mem.r32(this), r.mem.read_u32(this));
    assert_eq!(mem.read_bytes(dev, 0x34), read_runner(&mut r.mem, dev, 0x34));
    assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
}

#[test]
fn pad_load_button_map_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let name = HEAP_BASE + 0x200;
    let path_buf = HEAP_BASE + 0x300;

    for &(exists, data_ptr, file_sz) in &[
        (0u32, 0u32, 0u32),
        (1, 0, 0),
        (1, HEAP_BASE + 0x400, 0x123),
    ] {
        let mut mem = TestMem::new();
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &(t, rv) in &[
            (0x002c_7e38u32, exists),
            (0x002c_8018, data_ptr),
            (0x002c_d9b0, file_sz),
        ] {
            log_orig.borrow_mut().push_ret(t, rv);
            log_ours.borrow_mut().push_ret(t, rv);
        }
        // Normalize stack buffer arg0 for sprintf/exists/load so we compare logical args
        for &(t, nargs) in &[
            (0x002f_ca28u32, 3usize),
            (0x002c_7e38, 1),
            (0x002c_8018, 2),
            (0x002c_d9b0, 1),
            (0x0017_9b18, 1),
            (0x0014_a040, 1),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = name as u128;
        let orig = run_call(&mut r, 0x0017_9a88);
        let ours = ix::pad_load_button_map(&mut mem, &mut env, this, name, path_buf);

        assert_eq!(ours, orig);
        assert_eq!(mem.read_bytes(this, 8), read_runner(&mut r.mem, this, 8));
        // Compare call targets and non-stack args
        let norm = |calls: &[(u32, Vec<u32>)]| -> Vec<(u32, Vec<u32>)> {
            calls
                .iter()
                .map(|(t, a)| {
                    let mut v = a.clone();
                    if matches!(*t, 0x002f_ca28 | 0x002c_7e38 | 0x002c_8018) && !v.is_empty() {
                        v[0] = 0; // stack path_buf
                    }
                    (*t, v)
                })
                .collect()
        };
        assert_eq!(norm(&log_ours.borrow().calls), norm(&log_orig.borrow().calls));
    }
}

#[test]
fn pad_parse_button_names_matches() {
    let Some(mut r) = make_runner() else { return };
    let mut mem = TestMem::new();

    // Mirror the real button-name table from ELF memory (0x0033_7a90..0x0033_7c08)
    // and all referenced C strings into TestMem.
    let tbl_bytes = read_runner(&mut r.mem, ix::GLOBAL_BUTTON_NAME_TABLE, 0x178);
    mem.write_bytes(ix::GLOBAL_BUTTON_NAME_TABLE, &tbl_bytes);
    for off in (0..0x178u32).step_by(8) {
        let sptr = mem.r32(ix::GLOBAL_BUTTON_NAME_TABLE + off);
        if sptr != 0 {
            let mut b = [0u8; 32];
            r.mem.read(sptr, &mut b).unwrap();
            mem.write_bytes(sptr, &b);
        }
    }

    // Stub strlen (0x2fd260) and strncasecmp (0x2fd478) in runner
    r.stub(0x002f_d260, |c, m: &mut Mem| {
        let p = c.gpr[4] as u32;
        let mut n = 0u32;
        let mut b = [0u8; 1];
        while {
            m.read(p.wrapping_add(n), &mut b);
            b[0] != 0
        } {
            n += 1;
        }
        c.gpr[2] = n as u128;
    });
    r.stub(0x002f_d478, |c, m: &mut Mem| {
        let a = c.gpr[4] as u32;
        let b = c.gpr[5] as u32;
        let n = c.gpr[6] as u32;
        let mut res = 0i32;
        let mut ba = [0u8; 1];
        let mut bb = [0u8; 1];
        for i in 0..n {
            m.read(a.wrapping_add(i), &mut ba);
            m.read(b.wrapping_add(i), &mut bb);
            let ca = ba[0].to_ascii_lowercase();
            let cb = bb[0].to_ascii_lowercase();
            if ca != cb {
                res = ca as i32 - cb as i32;
                break;
            }
            if ca == 0 {
                break;
            }
        }
        c.gpr[2] = res as i64 as u64 as u128;
    });

    // Read first 3 real button names from the table to compose test strings
    let read_cstr = |m: &TestMem, mut p: u32| -> String {
        let mut out = Vec::new();
        while m.r8(p) != 0 {
            out.push(m.r8(p));
            p += 1;
        }
        String::from_utf8(out).unwrap()
    };
    let n0 = read_cstr(&mem, mem.r32(ix::GLOBAL_BUTTON_NAME_TABLE));
    let n1 = read_cstr(&mem, mem.r32(ix::GLOBAL_BUTTON_NAME_TABLE + 8));
    let n2 = read_cstr(&mem, mem.r32(ix::GLOBAL_BUTTON_NAME_TABLE + 16));

    let s_addr = HEAP_BASE + 0x800;
    let cases = [
        String::new(),
        n0.clone(),
        format!("{n0} | {n1}\t{n2}"),
        format!("{n0}|UNKNOWN|{n2}"),
    ];
    let mut env = TestEnv(Rc::new(RefCell::new(Log::default())));
    for case in &cases {
        let mut bytes = case.as_bytes().to_vec();
        bytes.push(0);
        r.mem.write(s_addr, &bytes);
        mem.write_bytes(s_addr, &bytes);

        r.cpu.gpr[4] = 0;
        r.cpu.gpr[5] = s_addr as u128;
        let orig = run_call(&mut r, 0x0017_9e60);
        let ours = ix::pad_parse_button_names(&mut mem, &mut env, 0, s_addr);
        assert_eq!(ours, orig, "case={case:?}");
    }
}

#[test]
fn input_init_free_and_get_device_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let dev0 = HEAP_BASE + 0x400;
    let dev1 = HEAP_BASE + 0x700;
    let vt = HEAP_BASE + 0xa00;
    let buf = HEAP_BASE + 0xc00;
    let mut mem = TestMem::new();

    // Set vtable on dev0 and dev1: +0x48 size getter, +0x08 dtor
    r.mem.write_u32(dev0 + 0x38, vt);
    r.mem.write_u32(dev1 + 0x38, vt);
    mem.w32(dev0 + 0x38, vt);
    mem.w32(dev1 + 0x38, vt);
    r.mem.write(vt + 0x48, &0i16.to_le_bytes());
    r.mem.write_u32(vt + 0x4c, 0x007f_0200);
    r.mem.write(vt + 0x08, &0i16.to_le_bytes());
    r.mem.write_u32(vt + 0x0c, 0x007f_0210);
    mem.w16(vt + 0x48, 0);
    mem.w32(vt + 0x4c, 0x007f_0200);
    mem.w16(vt + 0x08, 0);
    mem.w32(vt + 0x0c, 0x007f_0210);

    let log_orig = Rc::new(RefCell::new(Log::default()));
    let log_ours = Rc::new(RefCell::new(Log::default()));
    for &(t, rv) in &[
        (0x002c_cf70u32, dev0),
        (0x002c_cf70, dev1),
        (0x002c_cf70, buf),
        (0x0017_ac40, dev0),
        (0x0017_ac40, dev1),
        (0x007f_0200, 0x20),
        (0x007f_0200, 0x30),
    ] {
        log_orig.borrow_mut().push_ret(t, rv);
        log_ours.borrow_mut().push_ret(t, rv);
    }
    stub_log(&mut r, log_orig.clone(), 0x002c_cf70, 3);
    stub_log(&mut r, log_orig.clone(), 0x002c_c808, 3);
    stub_log(&mut r, log_orig.clone(), 0x0017_ac40, 5);
    stub_log(&mut r, log_orig.clone(), 0x007f_0200, 1);
    stub_log(&mut r, log_orig.clone(), 0x007f_0210, 2);
    stub_log(&mut r, log_orig.clone(), 0x0014_a040, 1);
    let mut env = TestEnv(log_ours.clone());

    // Input_Init 0x17a420
    r.cpu.gpr[4] = this as u128;
    run_call(&mut r, 0x0017_a420);
    ix::input_init(&mut mem, &mut env, this);
    assert_eq!(mem.read_bytes(this, 0x24), read_runner(&mut r.mem, this, 0x24));
    assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);

    // Input_GetDevice 0x17a830
    for idx in 0..2u32 {
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = idx as u128;
        assert_eq!(ix::input_get_device(&mem, this, idx), run_call(&mut r, 0x0017_a830));
    }

    // Input_FreeDevices 0x17a5c0
    r.cpu.gpr[4] = this as u128;
    run_call(&mut r, 0x0017_a5c0);
    ix::input_free_devices(&mut mem, &mut env, this);
    assert_eq!(mem.read_bytes(this, 0x24), read_runner(&mut r.mem, this, 0x24));
    assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
}

#[test]
fn pad_setup_vibration_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let owner = HEAP_BASE + 0x1000;
    let cfg = HEAP_BASE + 0x1600;
    let inp = HEAP_BASE + 0x1800;
    let map_obj = HEAP_BASE + 0x1900;
    let vib_mem = HEAP_BASE + 0x1a00;

    for &loaded in &[0u32, 1u32] {
        let mut mem = TestMem::new();
        let mut set32 = |addr: u32, v: u32| {
            r.mem.write_u32(addr, v);
            mem.w32(addr, v);
        };
        set32(this, owner);
        set32(owner + 0x464, cfg);
        set32(cfg + 0x6c, 0x0038_1111);
        set32(cfg + 0x44, 1);
        set32(cfg + 0x5c, 0);
        set32(cfg + 0x38, 2);
        set32(inp, 0x0199_8877);

        // Mirror trick slot table (style 1, stance 0 -> 0x333098 + 0xf0) and show style table
        let style_entry = ix::GLOBAL_SHOW_STYLE_TABLE + 2 * 0xf0 + 8;
        set32(style_entry, 1);
        for i in 0..15u32 {
            let slot_addr = ix::GLOBAL_TRICK_SLOT_TABLE + 0xf0 + i * 0x10;
            set32(slot_addr, i);
        }

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x0017_9a88, loaded);
        log_ours.borrow_mut().push_ret(0x0017_9a88, loaded);
        log_orig.borrow_mut().push_ret(0x002c_cf70, vib_mem);
        log_ours.borrow_mut().push_ret(0x002c_cf70, vib_mem);
        log_orig.borrow_mut().push_ret(0x0015_0a70, vib_mem);
        log_ours.borrow_mut().push_ret(0x0015_0a70, vib_mem);

        for &(t, nargs) in &[
            (0x0017_9a88u32, 2usize),
            (0x0017_a128, 2),
            (0x0017_a138, 2),
            (0x0017_a018, 2),
            (0x0017_a028, 2),
            (0x0017_a108, 2),
            (0x0017_a118, 2),
            (0x0017_9818, 4),
            (0x0017_9838, 4),
            (0x0017_9850, 3),
            (0x002c_cf70, 3),
            (0x002c_c808, 3),
            (0x0015_0a70, 2),
            (0x0014_f550, 2),
        ] {
            stub_log(&mut r, log_orig.clone(), t, nargs);
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = inp as u128;
        run_call(&mut r, 0x0015_2770);
        ix::pad_setup_vibration(&mut mem, &mut env, this, inp, map_obj);

        assert_eq!(mem.r32(this + 0x870), r.mem.read_u32(this + 0x870));
        assert_eq!(mem.r32(this + 0x874), r.mem.read_u32(this + 0x874));
        let norm = |calls: &[(u32, Vec<u32>)]| -> Vec<(u32, Vec<u32>)> {
            calls
                .iter()
                .map(|(t, a)| {
                    let mut v = a.clone();
                    if matches!(
                        *t,
                        0x0017_9a88
                            | 0x0017_a128
                            | 0x0017_a138
                            | 0x0017_a018
                            | 0x0017_a028
                            | 0x0017_a108
                            | 0x0017_a118
                            | 0x0014_f550
                    ) && !v.is_empty()
                    {
                        v[0] = 0; // stack map_obj
                    }
                    (*t, v)
                })
                .collect()
        };
        assert_eq!(norm(&log_ours.borrow().calls), norm(&log_orig.borrow().calls));
    }
}
