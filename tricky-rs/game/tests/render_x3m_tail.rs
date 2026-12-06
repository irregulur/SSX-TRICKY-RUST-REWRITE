//! Bit-for-bit runner checks for the final 17 `ported` `render` functions
//! (`0x1d8488..0x2b9fd8`, row X3m).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::libsnd_dsp::SndMem;
use tricky_game::render_x3_check::RenderX3Env;
use tricky_game::render_x3m_check as rx;

const HEAP_BASE: u32 = 0x0190_0000;
const HEAP_LEN: usize = 0x0002_0000;
const SCRATCH_BASE: u32 = 0x0191_0000;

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
        // Special-case 0x1fb920 (Tex_Swizzle block helper) so both MIPS and Rust
        // transform buf0 -> buf1 identically.
        if target == 0x001f_b920 && args.len() >= 5 {
            let buf0 = args[3];
            let buf1 = args[4];
            for i in 0..0x2000u32 {
                let b = mem.r8(buf0.wrapping_add(i));
                mem.w8(buf1.wrapping_add(i), b ^ ((i & 0xff) as u8) ^ 0x5a);
            }
            self.0
                .borrow_mut()
                .calls
                .push((target, vec![args[0], args[1], args[2]]));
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

fn stub_log_f12(r: &mut Runner, log: Rc<RefCell<Log>>, target: u32) {
    r.stub(target, move |c, _| {
        let f12 = c.fpr[12];
        let mut l = log.borrow_mut();
        l.calls.push((target, vec![f12]));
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
fn particle_node_init_mem_matches() {
    let Some(mut r) = make_runner() else { return };
    for &a0 in &[0u32, 0x1234_5678, HEAP_BASE + 0x100] {
        r.cpu.gpr[4] = a0 as u128;
        let orig = run_call(&mut r, 0x001d_8488);
        let ours = rx::particle_node_init_mem(a0);
        assert_eq!(ours, orig);
    }
}

#[test]
fn ps2_light_man_and_graphics_man_create_match() {
    let Some(mut r) = make_runner() else { return };

    // PS2LightMan_Create 0x1db9f0
    for &alloc_ret in &[HEAP_BASE + 0x100] {
        let log_orig = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x002c_cf70, alloc_ret);
        stub_log(&mut r, log_orig.clone(), 0x002c_cf70, 3);
        stub_log(&mut r, log_orig.clone(), 0x002c_c808, 3);
        stub_log(&mut r, log_orig.clone(), 0x001c_e0f0, 1);

        let mut mem = TestMem::new();
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_ours.borrow_mut().push_ret(0x002c_cf70, alloc_ret);
        let mut env = TestEnv(log_ours.clone());

        let orig = run_call(&mut r, 0x001d_b9f0);
        let ours = rx::ps2_light_man_create(&mut mem, &mut env);
        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.r32(alloc_ret), r.mem.read_u32(alloc_ret));
    }

    // PS2GraphicsMan_Create 0x1dba58
    for &alloc_ret in &[HEAP_BASE + 0x400, 0u32] {
        let log_orig = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x002c_cf70, alloc_ret);
        log_orig.borrow_mut().push_ret(0x001e_a0c0, alloc_ret);
        stub_log(&mut r, log_orig.clone(), 0x002c_cf70, 3);
        stub_log(&mut r, log_orig.clone(), 0x002c_c808, 3);
        stub_log(&mut r, log_orig.clone(), 0x001e_a0c0, 1);

        let mut mem = TestMem::new();
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_ours.borrow_mut().push_ret(0x002c_cf70, alloc_ret);
        log_ours.borrow_mut().push_ret(0x001e_a0c0, alloc_ret);
        let mut env = TestEnv(log_ours.clone());

        let orig = run_call(&mut r, 0x001d_ba58);
        let ours = rx::ps2_graphics_man_create(&mut mem, &mut env);
        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }
}

#[test]
fn cps2_graphics_man_vf99_vf100_vf101_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let pkt = HEAP_BASE + 0x4000;
    let cache = HEAP_BASE + 0x3800;
    let ptrs = HEAP_BASE + 0x3900;
    let blk0 = HEAP_BASE + 0x3a00;
    let blk1 = HEAP_BASE + 0x3a40;

    let setup = |r: &mut Runner, mem: &mut TestMem| {
        let z = vec![0u8; 0x6000];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |addr: u32, v: u32| {
            r.mem.write_u32(addr, v);
            mem.w32(addr, v);
        };
        set32(this + 0x680, pkt);
        set32(this + 0x470, cache);
        set32(this + 0x474, 0);
        set32(ptrs, blk0);
        set32(ptrs + 4, blk1);
        for i in 0..32u32 {
            let fv = (i as f32 + 1.5) * 0.25;
            set32(this + 0x17f0 + i * 4, fv.to_bits());
        }
        for i in 0..16u32 {
            set32(blk0 + i * 4, 0x1100_0000 + i);
            set32(blk1 + i * 4, 0x2200_0000 + i);
        }
    };

    // vf99_1dee80
    for &count in &[0i32, 2] {
        let mut mem = TestMem::new();
        setup(&mut r, &mut mem);
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = count as u32 as u128;
        r.cpu.gpr[6] = ptrs as u128;
        run_call(&mut r, 0x001d_ee80);
        rx::cps2_graphics_man_vf99(&mut mem, this, count, ptrs);

        assert_eq!(mem.r32(this + 0x680), r.mem.read_u32(this + 0x680));
        assert_eq!(mem.r32(this + 0x474), r.mem.read_u32(this + 0x474));
        assert_eq!(mem.read_bytes(cache, 0x20), read_runner(&mut r.mem, cache, 0x20));
        assert_eq!(mem.read_bytes(pkt, 0x180), read_runner(&mut r.mem, pkt, 0x180));
    }

    // vf101_1df120
    {
        let mut mem = TestMem::new();
        setup(&mut r, &mut mem);
        let scale = 2.5f32;
        r.cpu.gpr[4] = this as u128;
        r.cpu.fpr[12] = scale.to_bits();
        run_call(&mut r, 0x001d_f120);
        rx::cps2_graphics_man_vf101(&mut mem, this, scale);

        assert_eq!(mem.r32(this + 0x680), r.mem.read_u32(this + 0x680));
        assert_eq!(mem.r32(this + 0x474), r.mem.read_u32(this + 0x474));
        assert_eq!(
            mem.read_bytes(this + 0x17f0, 0x40),
            read_runner(&mut r.mem, this + 0x17f0, 0x40)
        );
        assert_eq!(mem.read_bytes(cache, 0x20), read_runner(&mut r.mem, cache, 0x20));
        assert_eq!(mem.read_bytes(pkt, 0xa0), read_runner(&mut r.mem, pkt, 0xa0));
    }

    // vf100_1df2d8
    for &count in &[0i32, 2] {
        let mut mem = TestMem::new();
        setup(&mut r, &mut mem);
        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = count as u32 as u128;
        r.cpu.gpr[6] = ptrs as u128;
        run_call(&mut r, 0x001d_f2d8);
        rx::cps2_graphics_man_vf100(&mut mem, this, count, ptrs);

        assert_eq!(mem.r32(this + 0x680), r.mem.read_u32(this + 0x680));
        assert_eq!(mem.read_bytes(pkt, 0x100), read_runner(&mut r.mem, pkt, 0x100));
    }
}

#[test]
fn color_scale_brightness_fade_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let rgb = HEAP_BASE + 0x800;
    let out = HEAP_BASE + 0x820;

    // Render_SetColorScale 0x1e0db8
    {
        let vals = [-0.5f32, 0.5f32, 1.75f32];
        let mut mem = TestMem::new();
        for (i, &v) in vals.iter().enumerate() {
            r.mem.write_u32(rgb + (i as u32) * 4, v.to_bits());
            mem.w32(rgb + (i as u32) * 4, v.to_bits());
        }
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for &ret in &[0u32, 64, 128] {
            log_orig.borrow_mut().push_ret(0x002f_79a8, ret);
            log_ours.borrow_mut().push_ret(0x002f_79a8, ret);
        }
        stub_log_f12(&mut r, log_orig.clone(), 0x002f_79a8);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.gpr[5] = rgb as u128;
        run_call(&mut r, 0x001e_0db8);
        rx::render_set_color_scale(&mut mem, &mut env, this, rgb);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(
            mem.read_bytes(this + 0x66c, 12),
            read_runner(&mut r.mem, this + 0x66c, 12)
        );
    }

    // Gfx_GetBrightness 0x1e0eb8
    {
        let mut mem = TestMem::new();
        for (i, &raw) in [0u32, 64, 0x8000_0080].iter().enumerate() {
            r.mem.write_u32(this + 0x66c + (i as u32) * 4, raw);
            mem.w32(this + 0x66c + (i as u32) * 4, raw);
        }
        r.cpu.gpr[4] = out as u128;
        r.cpu.gpr[5] = this as u128;
        let orig = run_call(&mut r, 0x001e_0eb8);
        let ours = rx::gfx_get_brightness(&mut mem, out, this);
        assert_eq!(ours, orig);
        assert_eq!(mem.read_bytes(out, 12), read_runner(&mut r.mem, out, 12));
    }

    // Render_SetFade 0x1e0fb8
    for &fade in &[-0.25f32, 0.25f32, 2.0f32] {
        let mut mem = TestMem::new();
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x002f_79a8, 96);
        log_ours.borrow_mut().push_ret(0x002f_79a8, 96);
        stub_log_f12(&mut r, log_orig.clone(), 0x002f_79a8);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        r.cpu.fpr[12] = fade.to_bits();
        run_call(&mut r, 0x001e_0fb8);
        rx::render_set_fade(&mut mem, &mut env, this, fade);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.r32(this + 0x678), r.mem.read_u32(this + 0x678));
    }
}

#[test]
fn ps2_render_update_model_matrices_matches() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x1000;
    let mat_cur = HEAP_BASE + 0x3000;
    let light_man = HEAP_BASE + 0x3200;

    for &dirty in &[1u32, 0u32] {
        let mut mem = TestMem::new();
        let z = vec![0u8; 0x2400];
        r.mem.write(this, &z);
        mem.write_bytes(this, &z);

        let mut set32 = |addr: u32, v: u32| {
            r.mem.write_u32(addr, v);
            mem.w32(addr, v);
        };
        set32(this + 0x17d0, dirty);
        set32(this + 0x3f4, mat_cur);
        set32(this + 0x480, light_man);

        for i in 0..16u32 {
            let a = ((i as f32) - 5.0) * 0.25;
            let b = ((i as f32) + 1.0) * 0.125;
            let c = ((i as f32) - 2.0) * 0.5;
            let d = ((i as f32) + 3.0) * 0.0625;
            set32(this + 0x1730 + i * 4, a.to_bits());
            set32(mat_cur + i * 4, b.to_bits());
            set32(this + 0x4d0 + i * 4, c.to_bits());
            set32(this + 0x570 + i * 4, d.to_bits());
        }

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        stub_log(&mut r, log_orig.clone(), 0x001c_4650, 2);
        stub_log(&mut r, log_orig.clone(), 0x001c_4c38, 2);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = this as u128;
        run_call(&mut r, 0x001e_85b0);
        rx::ps2_render_update_model_matrices(&mut mem, &mut env, this);

        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.r32(this + 0x17d0), r.mem.read_u32(this + 0x17d0));
        assert_eq!(
            mem.read_bytes(this + 0x1770, 0x40),
            read_runner(&mut r.mem, this + 0x1770, 0x40)
        );
        assert_eq!(
            mem.read_bytes(this + 0x490, 0x40),
            read_runner(&mut r.mem, this + 0x490, 0x40)
        );
        assert_eq!(
            mem.read_bytes(this + 0x510, 0x40),
            read_runner(&mut r.mem, this + 0x510, 0x40)
        );
        assert_eq!(
            mem.read_bytes(this + 0x5b0, 0x40),
            read_runner(&mut r.mem, this + 0x5b0, 0x40)
        );
    }
}

#[test]
fn tex_swizzle_matches() {
    let Some(mut r) = make_runner() else { return };
    let src = HEAP_BASE + 0x1000;
    let dst = HEAP_BASE + 0x6000;

    // Invalid dims -> -1
    for &(w, h) in &[(0, 64), (128, 3), (2048, 64), (64, 2048)] {
        let mut mem = TestMem::new();
        let mut env = TestEnv(Rc::new(RefCell::new(Log::default())));
        r.cpu.gpr[4] = 0x42;
        r.cpu.gpr[5] = w as u32 as u128;
        r.cpu.gpr[6] = h as u32 as u128;
        r.cpu.gpr[7] = src as u128;
        r.cpu.gpr[8] = dst as u128;
        let orig = run_call(&mut r, 0x001f_be98) as i32;
        let ours = rx::tex_swizzle(&mut mem, &mut env, 0x42, w, h, src, dst, SCRATCH_BASE);
        assert_eq!(ours, orig);
        assert_eq!(ours, -1);
    }

    // Valid dims: small single-block (64x32) and multi-block (256x128)
    for &(w, h) in &[(64i32, 32i32), (256i32, 128i32)] {
        let size = (w * h) as usize;
        let mut mem = TestMem::new();
        let src_bytes: Vec<u8> = (0..size)
            .map(|i| ((i.wrapping_mul(37) ^ (i >> 3)) & 0xff) as u8)
            .collect();
        let z = vec![0u8; size];
        r.mem.write(src, &src_bytes);
        r.mem.write(dst, &z);
        mem.write_bytes(src, &src_bytes);
        mem.write_bytes(dst, &z);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        r.stub(0x002f_b468, |c, m: &mut Mem| {
            let dst = c.gpr[4] as u32;
            let val = c.gpr[5] as u8;
            let len = c.gpr[6] as usize;
            m.write(dst, &vec![val; len]);
            c.gpr[2] = dst as u128;
        });
        r.stub(0x002f_b2b4, |c, m: &mut Mem| {
            let dst = c.gpr[4] as u32;
            let src = c.gpr[5] as u32;
            let len = c.gpr[6] as usize;
            let buf = read_runner(m, src, len);
            m.write(dst, &buf);
            c.gpr[2] = dst as u128;
        });
        {
            let log_c = log_orig.clone();
            r.stub(0x001f_b920, move |c, m: &mut Mem| {
                let a0 = c.gpr[4] as u32;
                let a1 = c.gpr[5] as u32;
                let a2 = c.gpr[6] as u32;
                let buf0 = c.gpr[7] as u32;
                let buf1 = c.gpr[8] as u32;
                let in_b = read_runner(m, buf0, 0x2000);
                let out_b: Vec<u8> = in_b
                    .iter()
                    .enumerate()
                    .map(|(i, &b)| b ^ ((i & 0xff) as u8) ^ 0x5a)
                    .collect();
                m.write(buf1, &out_b);
                log_c.borrow_mut().calls.push((0x001f_b920, vec![a0, a1, a2]));
                c.gpr[2] = 0;
            });
        }
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = 0x77;
        r.cpu.gpr[5] = w as u32 as u128;
        r.cpu.gpr[6] = h as u32 as u128;
        r.cpu.gpr[7] = src as u128;
        r.cpu.gpr[8] = dst as u128;
        let orig = run_call(&mut r, 0x001f_be98) as i32;
        let ours = rx::tex_swizzle(&mut mem, &mut env, 0x77, w, h, src, dst, SCRATCH_BASE);

        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
        assert_eq!(mem.read_bytes(dst, size), read_runner(&mut r.mem, dst, size));
    }
}

#[test]
fn mpf_file_open_and_add_part_match() {
    let Some(mut r) = make_runner() else { return };
    let this = HEAP_BASE + 0x100;
    let data = HEAP_BASE + 0x200;
    let name = HEAP_BASE + 0x600;
    let mut mem = TestMem::new();

    // Header: +4 count=3 (i16), +6 hdr_off=0x20 (i16), +8 data_off=0x180 (u32)
    r.mem.write(data + 4, &3u16.to_le_bytes());
    mem.w16(data + 4, 3);
    r.mem.write(data + 6, &0x20u16.to_le_bytes());
    mem.w16(data + 6, 0x20);
    r.mem.write_u32(data + 8, 0x180);
    mem.w32(data + 8, 0x180);
    // Entry 1 at data + 0x20 + 0x50 has part offset +0x10 = 0x44
    r.mem.write_u32(data + 0x20 + 0x50 + 0x10, 0x44);
    mem.w32(data + 0x20 + 0x50 + 0x10, 0x44);

    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = data as u128;
    run_call(&mut r, 0x0020_8468);
    rx::mpf_file_open(&mut mem, this, data);
    assert_eq!(mem.read_bytes(this, 12), read_runner(&mut r.mem, this, 12));

    // MpfFile_AddPart: mismatch entry 0, match entry 1
    let log_orig = Rc::new(RefCell::new(Log::default()));
    let log_ours = Rc::new(RefCell::new(Log::default()));
    for &ret in &[1u32, 0u32] {
        log_orig.borrow_mut().push_ret(0x002f_d398, ret);
        log_ours.borrow_mut().push_ret(0x002f_d398, ret);
    }
    stub_log(&mut r, log_orig.clone(), 0x002f_d398, 3);
    stub_log(&mut r, log_orig.clone(), 0x0020_6ac0, 3);
    let mut env = TestEnv(log_ours.clone());

    r.cpu.gpr[4] = this as u128;
    r.cpu.gpr[5] = name as u128;
    r.cpu.gpr[6] = 0x5555_1234;
    run_call(&mut r, 0x0020_8488);
    rx::mpf_file_add_part(&mut mem, &mut env, this, name, 0x5555_1234);
    assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
}

#[test]
fn sphere_tree_cache_get_matches() {
    let Some(mut r) = make_runner() else { return };
    let req = HEAP_BASE + 0x100;
    let s_ptrs = HEAP_BASE + 0x200;
    let s_tags = HEAP_BASE + 0x240;
    let l_ptrs = HEAP_BASE + 0x300;
    let l_tags = HEAP_BASE + 0x340;

    let mut mem = TestMem::new();
    let mut set32 = |addr: u32, v: u32| {
        r.mem.write_u32(addr, v);
        mem.w32(addr, v);
    };

    set32(rx::GLOBAL_SPHTREE_SMALL_LIMIT, 100);
    set32(rx::GLOBAL_SPHTREE_SMALL_PTRS, s_ptrs);
    set32(rx::GLOBAL_SPHTREE_SMALL_TAGS, s_tags);
    set32(rx::GLOBAL_SPHTREE_SMALL_CAP, 3);
    set32(rx::GLOBAL_SPHTREE_SMALL_CURSOR, 2);
    set32(rx::GLOBAL_SPHTREE_LARGE_PTRS, l_ptrs);
    set32(rx::GLOBAL_SPHTREE_LARGE_TAGS, l_tags);
    set32(rx::GLOBAL_SPHTREE_LARGE_CAP, 2);
    set32(rx::GLOBAL_SPHTREE_LARGE_CURSOR, 0);

    for i in 0..3u32 {
        set32(s_ptrs + i * 4, 0x0195_0000 + i * 0x100);
        set32(s_tags + i * 4, 10 + i);
    }
    for i in 0..2u32 {
        set32(l_ptrs + i * 4, 0x0196_0000 + i * 0x100);
        set32(l_tags + i * 4, 50 + i);
    }

    let log_orig = Rc::new(RefCell::new(Log::default()));
    let log_ours = Rc::new(RefCell::new(Log::default()));
    stub_log(&mut r, log_orig.clone(), 0x0023_9b20, 2);
    let mut env = TestEnv(log_ours.clone());

    let cases = [
        (11u32, 1u32, 50u32, 0xaaaa_0001u32),
        (12u32, 0u32, 50u32, 0xaaaa_0002u32),
        (99u32, 0u32, 50u32, 0xaaaa_0003u32),
        (77u32, 1u32, 150u32, 0xaaaa_0004u32),
    ];
    for &(id, slot, size, src) in &cases {
        r.mem.write_u32(req, id);
        r.mem.write_u32(req + 4, slot);
        r.mem.write_u32(req + 0xc, size);
        r.mem.write_u32(req + 0x24, src);
        mem.w32(req, id);
        mem.w32(req + 4, slot);
        mem.w32(req + 0xc, size);
        mem.w32(req + 0x24, src);

        r.cpu.gpr[4] = 0;
        r.cpu.gpr[5] = req as u128;
        let orig = run_call(&mut r, 0x0023_8f50);
        let ours = rx::sphere_tree_cache_get(&mut mem, &mut env, 0, req);
        assert_eq!(ours, orig);
        assert_eq!(mem.r32(req + 4), r.mem.read_u32(req + 4));
        assert_eq!(
            mem.r32(rx::GLOBAL_SPHTREE_SMALL_CURSOR),
            r.mem.read_u32(rx::GLOBAL_SPHTREE_SMALL_CURSOR)
        );
        assert_eq!(
            mem.r32(rx::GLOBAL_SPHTREE_LARGE_CURSOR),
            r.mem.read_u32(rx::GLOBAL_SPHTREE_LARGE_CURSOR)
        );
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }
}

#[test]
fn dma_send_gif_and_chain_match() {
    let Some(mut r) = make_runner() else { return };

    // r5900::Mem models PS2 DMAC instant completion by clearing STR (bit 8)
    // on writes to D2_CHCR (0x1000_a000); mirror that in DmaMem so both
    // pre-wait (flags & 4) and post-wait (flags & 2) paths execute identically.
    struct DmaMem(TestMem);
    impl SndMem for DmaMem {
        fn r8(&self, addr: u32) -> u8 {
            self.0.r8(addr)
        }
        fn w8(&mut self, addr: u32, val: u8) {
            let v = if addr == rx::D2_CHCR + 1 { val & !1 } else { val };
            self.0.w8(addr, v);
        }
    }

    for &(addr, qwc, flags) in &[
        (0x0012_3450u32, 16u32, 0u32),
        (0x7000_1230u32, 32u32, 6u32),
    ] {
        let mut mem = DmaMem(TestMem::new());
        for &io in &[rx::GIF_MODE, rx::D2_CHCR, rx::D2_MADR, rx::D2_QWC, rx::D2_TADR] {
            r.mem.write_u32(io, 0);
            mem.w32(io, 0);
        }
        r.mem.write_u32(rx::GIF_MODE, 0xdead_beef);
        mem.w32(rx::GIF_MODE, 0xdead_beef);

        r.cpu.gpr[4] = addr as u128;
        r.cpu.gpr[5] = qwc as u128;
        r.cpu.gpr[6] = flags as u128;
        run_call(&mut r, 0x0024_03a8);
        rx::dma_send_gif(&mut mem, addr, qwc, flags);

        for &io in &[rx::GIF_MODE, rx::D2_CHCR, rx::D2_MADR, rx::D2_QWC] {
            assert_eq!(mem.r32(io), r.mem.read_u32(io), "io={io:#x}");
        }
    }

    for &(addr, flags) in &[
        (0x0020_0000u32, 0u32),
        (0x7000_2340u32, 1u32),
        (0x7000_2340u32, 7u32),
    ] {
        let mut mem = DmaMem(TestMem::new());
        for &io in &[rx::GIF_MODE, rx::D2_CHCR, rx::D2_TADR] {
            r.mem.write_u32(io, 0);
            mem.w32(io, 0);
        }
        r.mem.write_u32(rx::GIF_MODE, 0x1234);
        mem.w32(rx::GIF_MODE, 0x1234);

        r.cpu.gpr[4] = addr as u128;
        r.cpu.gpr[5] = flags as u128;
        run_call(&mut r, 0x0024_08c8);
        rx::dma_send_gif_chain(&mut mem, addr, flags);

        for &io in &[rx::GIF_MODE, rx::D2_CHCR, rx::D2_TADR] {
            assert_eq!(mem.r32(io), r.mem.read_u32(io), "io={io:#x}");
        }
    }
}

#[test]
fn ps2_video_player_create_matches() {
    let Some(mut r) = make_runner() else { return };

    for &(flags, alloc_ret) in &[
        (0x0000_0005u32, HEAP_BASE + 0x100),
        (0x8000_0005u32, HEAP_BASE + 0x200),
        (0x4000_0003u32, HEAP_BASE + 0x300),
        (0xc000_0003u32, 0u32),
    ] {
        let mut mem = TestMem::new();
        r.mem.write_u32(rx::GLOBAL_ALLOC_FLAGS, flags);
        mem.w32(rx::GLOBAL_ALLOC_FLAGS, flags);

        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        for target in [0x0023_d3b0u32, 0x002c_cf70, 0x002b_a098] {
            log_orig.borrow_mut().push_ret(target, alloc_ret);
            log_ours.borrow_mut().push_ret(target, alloc_ret);
        }
        stub_log(&mut r, log_orig.clone(), 0x0023_d3b0, 6);
        stub_log(&mut r, log_orig.clone(), 0x002c_cf70, 3);
        stub_log(&mut r, log_orig.clone(), 0x002c_c808, 3);
        stub_log(&mut r, log_orig.clone(), 0x002b_a098, 1);
        let mut env = TestEnv(log_ours.clone());

        let orig = run_call(&mut r, 0x002b_9fd8);
        let ours = rx::ps2_video_player_create(&mut mem, &mut env);
        assert_eq!(ours, orig);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }
}
