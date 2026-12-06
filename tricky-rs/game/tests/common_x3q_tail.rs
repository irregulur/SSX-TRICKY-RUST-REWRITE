//! Bit-for-bit runner checks for all 15 remaining `ported` `common` functions
//! (`0x102f50..0x2576a8`, row X3q).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::common_x3q_check as cx;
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
            let mut n = 0u32;
            while mem.r8(args[0].wrapping_add(n)) != 0 {
                n += 1;
            }
            return n;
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
fn vec_mat_color_and_pos_quat_match() {
    let Some(mut r) = make_runner() else { return };
    let dst = HEAP_BASE + 0x100;
    let src = HEAP_BASE + 0x200;
    let src2 = HEAP_BASE + 0x240;
    let mat = HEAP_BASE + 0x300;
    let mut mem = TestMem::new();

    for (i, &v) in [1.5f32, -2.25, 3.75, 0.5].iter().enumerate() {
        r.mem.write_u32(src + (i as u32) * 4, v.to_bits());
        mem.w32(src + (i as u32) * 4, v.to_bits());
    }
    for (i, &v) in [-0.5f32, 4.0, 2.0, 1.0].iter().enumerate() {
        r.mem.write_u32(src2 + (i as u32) * 4, v.to_bits());
        mem.w32(src2 + (i as u32) * 4, v.to_bits());
    }

    // Vec4_Scale 0x102f50 & 0x170440
    for &addr in &[0x0010_2f50u32, 0x0017_0440] {
        r.cpu.gpr[4] = dst as u128;
        r.cpu.gpr[5] = src as u128;
        r.cpu.fpr[12] = 2.5f32.to_bits();
        let orig = run_call(&mut r, addr);
        let ours = if addr == 0x0010_2f50 {
            cx::vec4_scale_102f50(&mut mem, dst, src, 2.5)
        } else {
            cx::vec4_scale_170440(&mut mem, dst, src, 2.5)
        };
        assert_eq!(ours, orig);
        assert_eq!(mem.read_bytes(dst, 16), read_runner(&mut r.mem, dst, 16));
    }

    // Vec4_Set 0x10c120 & 0x14f5f0
    r.cpu.gpr[4] = dst as u128;
    r.cpu.fpr[12] = 1.0f32.to_bits();
    r.cpu.fpr[13] = 2.0f32.to_bits();
    r.cpu.fpr[14] = 3.0f32.to_bits();
    r.cpu.fpr[15] = 4.0f32.to_bits();
    assert_eq!(
        cx::vec4_set_10c120(&mut mem, dst, 1.0, 2.0, 3.0, 4.0),
        run_call(&mut r, 0x0010_c120)
    );
    assert_eq!(mem.read_bytes(dst, 16), read_runner(&mut r.mem, dst, 16));

    r.cpu.gpr[4] = dst as u128;
    r.cpu.fpr[12] = (-1.0f32).to_bits();
    r.cpu.fpr[13] = (-2.0f32).to_bits();
    r.cpu.fpr[14] = (-3.0f32).to_bits();
    r.cpu.fpr[15] = (-4.0f32).to_bits();
    run_call(&mut r, 0x0014_f5f0);
    cx::vec4_set_14f5f0(&mut mem, dst, -1.0, -2.0, -3.0, -4.0);
    assert_eq!(mem.read_bytes(dst, 16), read_runner(&mut r.mem, dst, 16));

    // Vec3_Div 0x137108
    r.cpu.gpr[4] = dst as u128;
    r.cpu.gpr[5] = src as u128;
    r.cpu.fpr[12] = 3.0f32.to_bits();
    assert_eq!(cx::vec3_div(&mut mem, dst, src, 3.0), run_call(&mut r, 0x0013_7108));
    assert_eq!(mem.read_bytes(dst, 12), read_runner(&mut r.mem, dst, 12));

    // Vec3_Dot 0x137140
    r.cpu.gpr[4] = src as u128;
    r.cpu.gpr[5] = src2 as u128;
    run_call(&mut r, 0x0013_7140);
    assert_eq!(cx::vec3_dot(&mem, src, src2).to_bits(), r.cpu.fpr[0]);

    // Color_SetRGB 0x182040
    r.cpu.gpr[4] = dst as u128;
    r.cpu.fpr[12] = 0.25f32.to_bits();
    r.cpu.fpr[13] = 0.5f32.to_bits();
    r.cpu.fpr[14] = 0.75f32.to_bits();
    run_call(&mut r, 0x0018_2040);
    cx::color_set_rgb(&mut mem, dst, 0.25, 0.5, 0.75);
    assert_eq!(mem.read_bytes(dst, 16), read_runner(&mut r.mem, dst, 16));

    // Mat4_TransformVec4 0x178078
    for i in 0..16u32 {
        let fv = (i as f32 - 4.0) * 0.25;
        r.mem.write_u32(mat + i * 4, fv.to_bits());
        mem.w32(mat + i * 4, fv.to_bits());
    }
    r.cpu.gpr[4] = dst as u128;
    r.cpu.gpr[5] = mat as u128;
    r.cpu.gpr[6] = src as u128;
    assert_eq!(
        cx::mat4_transform_vec4(&mut mem, dst, mat, src),
        run_call(&mut r, 0x0017_8078)
    );
    assert_eq!(mem.read_bytes(dst, 16), read_runner(&mut r.mem, dst, 16));

    // Mat4_ToPosQuat 0x2504f0 (trace > 0, and 3 diagonal-max branches i=0,1,2)
    let mats: [[f32; 16]; 4] = [
        // Identity (tr > 0)
        [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 20.0, 30.0, 1.0],
        // 180 deg around X (i = 0)
        [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 2.0, 3.0, 1.0],
        // 180 deg around Y (i = 1)
        [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 4.0, 5.0, 6.0, 1.0],
        // 180 deg around Z (i = 2)
        [-1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 7.0, 8.0, 9.0, 1.0],
    ];
    for m in &mats {
        for (i, &v) in m.iter().enumerate() {
            r.mem.write_u32(mat + (i as u32) * 4, v.to_bits());
            mem.w32(mat + (i as u32) * 4, v.to_bits());
        }
        r.cpu.gpr[4] = dst as u128;
        r.cpu.gpr[5] = mat as u128;
        assert_eq!(cx::mat4_to_pos_quat(&mut mem, dst, mat), run_call(&mut r, 0x0025_04f0));
        assert_eq!(mem.read_bytes(dst, 0x20), read_runner(&mut r.mem, dst, 0x20));
    }
}

#[test]
fn wstr_ring_list_hash_and_vu0_patch_match() {
    let Some(mut r) = make_runner() else { return };
    let dst = HEAP_BASE + 0x100;
    let fmt = HEAP_BASE + 0x200;
    let wide_buf = HEAP_BASE + 0x400;
    let va_buf = HEAP_BASE + 0x900;

    // WStr_Format 0x17ce38 & WStr_FormatAscii 0x17ce70
    {
        let mut mem = TestMem::new();
        let ascii = b"Hi %d\0";
        r.mem.write(fmt, ascii);
        mem.write_bytes(fmt, ascii);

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

        let cap_orig = Rc::new(RefCell::new((0u32, Vec::<u8>::new(), Vec::<u8>::new())));
        {
            let cap = cap_orig.clone();
            r.stub(0x002c_48e8, move |c, m: &mut Mem| {
                let d = c.gpr[4] as u32;
                let f = c.gpr[5] as u32;
                let va = c.gpr[6] as u32;
                *cap.borrow_mut() = (d, read_runner(m, f, 12), read_runner(m, va, 48));
                c.gpr[2] = 77;
            });
        }

        let va = [10u64, 20, 30, 40, 50, 60];
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_ours.borrow_mut().push_ret(0x002c_48e8, 77);
        log_ours.borrow_mut().push_ret(0x002c_48e8, 77);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = dst as u128;
        r.cpu.gpr[5] = fmt as u128;
        for (i, &v) in va.iter().enumerate() {
            r.cpu.gpr[6 + i] = v as u128;
        }
        let orig = run_call(&mut r, 0x0017_ce38);
        let ours = cx::wstr_format(&mut mem, &mut env, dst, fmt, &va, va_buf);
        assert_eq!(ours, orig);
        assert_eq!(cap_orig.borrow().0, dst);
        assert_eq!(cap_orig.borrow().2, mem.read_bytes(va_buf, 48));

        r.cpu.gpr[4] = dst as u128;
        r.cpu.gpr[5] = fmt as u128;
        for (i, &v) in va.iter().enumerate() {
            r.cpu.gpr[6 + i] = v as u128;
        }
        let orig2 = run_call(&mut r, 0x0017_ce70);
        let ours2 = cx::wstr_format_ascii(&mut mem, &mut env, dst, fmt, &va, wide_buf, va_buf);
        assert_eq!(ours2, orig2);
        assert_eq!(cap_orig.borrow().1, mem.read_bytes(wide_buf, 12));
        assert_eq!(cap_orig.borrow().2, mem.read_bytes(va_buf, 48));
    }

    // RingQueue_Destroy 0x209b40
    for &(buf, flags) in &[(0u32, 0u32), (HEAP_BASE + 0x500, 0), (HEAP_BASE + 0x500, 1)] {
        let mut mem = TestMem::new();
        let obj = HEAP_BASE + 0x1000;
        r.mem.write_u32(obj + 4, buf);
        mem.w32(obj + 4, buf);
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        stub_log(&mut r, log_orig.clone(), 0x0014_a040, 1);
        stub_log(&mut r, log_orig.clone(), 0x0011_4f80, 1);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = obj as u128;
        r.cpu.gpr[5] = flags as u128;
        run_call(&mut r, 0x0020_9b40);
        cx::ring_queue_destroy(&mut mem, &mut env, obj, flags);
        assert_eq!(log_ours.borrow().calls, log_orig.borrow().calls);
    }

    // List_PickRandom 0x21ed98
    for &(cnt, rnd) in &[(0u32, 0u32), (4, 0), (4, 7), (4, 15)] {
        let mut mem = TestMem::new();
        let list = HEAP_BASE + 0x1200;
        r.mem.write_u32(list, cnt);
        mem.w32(list, cnt);
        for i in 0..4u32 {
            r.mem.write_u32(list + 4 + i * 4, 0xaaaa_0000 + i);
            mem.w32(list + 4 + i * 4, 0xaaaa_0000 + i);
        }
        let log_orig = Rc::new(RefCell::new(Log::default()));
        let log_ours = Rc::new(RefCell::new(Log::default()));
        log_orig.borrow_mut().push_ret(0x0023_d4a8, rnd);
        log_ours.borrow_mut().push_ret(0x0023_d4a8, rnd);
        stub_log(&mut r, log_orig.clone(), 0x0023_d4a8, 0);
        let mut env = TestEnv(log_ours.clone());

        r.cpu.gpr[4] = list as u128;
        assert_eq!(
            cx::list_pick_random(&mut mem, &mut env, list),
            run_call(&mut r, 0x0021_ed98)
        );
    }

    // Name_ElfHash 0x240e80
    for s in &[b"\0".as_slice(), b"garibaldi\0", b"SSX_TRICKY_LONG_NAME_123456\0"] {
        let mut mem = TestMem::new();
        let out_h = HEAP_BASE + 0x1400;
        let s_addr = HEAP_BASE + 0x1410;
        r.mem.write(s_addr, s);
        mem.write_bytes(s_addr, s);

        r.cpu.gpr[4] = out_h as u128;
        r.cpu.gpr[5] = s_addr as u128;
        let orig = run_call(&mut r, 0x0024_0e80);
        let ours = cx::name_elf_hash(&mut mem, out_h, s_addr);
        assert_eq!(ours, orig);
        assert_eq!(mem.r32(out_h), r.mem.read_u32(out_h));
    }

    // Vu0_RunPatchProgram 0x2576a8
    {
        let mut mem = TestMem::new();
        let src = HEAP_BASE + 0x2000;
        for i in 0..64u32 {
            let fv = (i as f32 - 16.0) * 0.5;
            r.mem.write_u32(src + i * 4, fv.to_bits());
            mem.w32(src + i * 4, fv.to_bits());
        }
        // Minimal VU0 microprogram at 0: [E] vnop | nop + delay pair
        let lo = 0x8000_033cu32.to_le_bytes();
        let hi_e = ((1u32 << 30) | 0x2ff).to_le_bytes();
        let hi = 0x2ffu32.to_le_bytes();
        r.vu0_micro[0..4].copy_from_slice(&lo);
        r.vu0_micro[4..8].copy_from_slice(&hi_e);
        r.vu0_micro[8..12].copy_from_slice(&lo);
        r.vu0_micro[12..16].copy_from_slice(&hi);

        r.cpu.gpr[4] = 0;
        r.cpu.gpr[5] = src as u128;
        run_call(&mut r, 0x0025_76a8);

        let mut vf_ours = [[0.0f32; 4]; 16];
        let cmsar = cx::vu0_run_patch_program(&mem, 0, src, &mut vf_ours);
        assert_eq!(cmsar, r.cpu.cmsar0 as u32);
        for i in 0..16 {
            for c in 0..4 {
                assert_eq!(vf_ours[i][c].to_bits(), r.cpu.vf[i + 1][c].to_bits());
            }
        }
    }
}
