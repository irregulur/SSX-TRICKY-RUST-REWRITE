//! Function-runner check for row G7z2 (2 `render` `cPS2GraphicsMan` virtuals:
//! `cPS2GraphicsMan::vf28_1e99a8`, `cPS2GraphicsMan::vf70_1e3260`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::pf::Mem;
use tricky_game::rendertail::{self as rt, RenderEnv};

const BASE: u32 = 0x0140_0000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }
    fn f(&mut self, lo: f32, hi: f32) -> f32 {
        let u = (self.next() >> 8) as f32 / (1u32 << 24) as f32;
        lo + (hi - lo) * u
    }
}

fn runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x102f50, // Vec4_Scale
        0x1e7e08, // StripPacket_Begin
        0x1e7fc0, // StripPacket_AddVertex
        0x1e80a0, // StripPacket_Destroy
        0x1e81f8, // StripPacket_Init
        0x250c10, // Math_SinCos
    ] {
        r.allow(a);
    }
    Some(r)
}

fn copy_out(r: &mut Runner, at: u32, len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    r.mem.read(at, &mut b).unwrap();
    b
}

fn mem_slice(m: &Mem, at: u32, len: usize) -> Vec<u8> {
    (0..len).map(|i| m.r8(at + i as u32)).collect()
}

fn make_mem(r: &mut Runner) -> Mem {
    let z = vec![0u8; 0x20000];
    r.mem.write(BASE, &z);
    // Identity matrix in gIdentityMat4 (0x346440)
    let mut id_bytes = [0u8; 64];
    for k in 0..4usize {
        id_bytes[(k * 5) * 4..(k * 5) * 4 + 4].copy_from_slice(&1.0f32.to_le_bytes());
    }
    r.mem.write(rt::G_IDENTITY_MAT4, &id_bytes);
    let app = BASE + 0x10000;
    let gfx = BASE + 0x100;
    r.mem.write(rt::G_APP, &app.to_le_bytes());
    r.mem.write(app + 0x724, &gfx.to_le_bytes());
    let mut mem = Mem {
        regions: vec![
            (BASE, vec![0u8; 0x20000]),
            (rt::G_IDENTITY_MAT4, id_bytes.to_vec()),
            (rt::G_APP, app.to_le_bytes().to_vec()),
        ],
    };
    mem.w32(app + 0x724, gfx);
    mem
}

#[derive(Default)]
struct EnvState {
    calls: Vec<(u32, Vec<u32>)>,
    clip_ret: u32,
}

struct TestEnv(Rc<RefCell<EnvState>>);

impl RenderEnv for TestEnv {
    fn call(&mut self, m: &mut Mem, target: u32, args: &[u32]) -> u32 {
        let mut s = self.0.borrow_mut();
        s.calls.push((target, args.to_vec()));
        match target {
            rt::MATH_SIN_COS => {
                let ang = f32::from_bits(args[2]);
                let (sn, cs) = ang.sin_cos();
                m.w32(args[0], sn.to_bits());
                m.w32(args[1], cs.to_bits());
                0
            }
            rt::PS2RENDER_CLIP_LINE => {
                // Slightly perturb clipped endpoints so StripPacket records clip outputs.
                let s_buf = args[2];
                let old_x = f32::from_bits(m.r32(s_buf));
                m.w32(s_buf, (old_x * 0.5).to_bits());
                let old_x2 = f32::from_bits(m.r32(s_buf + 0x10));
                m.w32(s_buf + 0x10, (old_x2 * 0.5).to_bits());
                s.clip_ret
            }
            _ => 0,
        }
    }
}

fn install_stubs(r: &mut Runner, state: Rc<RefCell<EnvState>>) {
    let st_sc = state.clone();
    r.stub(rt::MATH_SIN_COS, move |cpu, mem| {
        let a0 = cpu.gpr(4) as u32;
        let a1 = cpu.gpr(5) as u32;
        let f12 = cpu.fpr[12];
        st_sc.borrow_mut().calls.push((rt::MATH_SIN_COS, vec![a0, a1, f12]));
        let (sn, cs) = f32::from_bits(f12).sin_cos();
        mem.write(a0, &sn.to_bits().to_le_bytes());
        mem.write(a1, &cs.to_bits().to_le_bytes());
    });

    let st_cl = state.clone();
    r.stub(rt::PS2RENDER_CLIP_LINE, move |cpu, mem| {
        let a0 = cpu.gpr(4) as u32;
        let a1 = cpu.gpr(5) as u32;
        let a2 = cpu.gpr(6) as u32;
        let a3 = cpu.gpr(7) as u32;
        let mut s = st_cl.borrow_mut();
        s.calls.push((rt::PS2RENDER_CLIP_LINE, vec![a0, a1, a2, a3]));
        let mut b = [0u8; 4];
        mem.read(a2, &mut b).unwrap();
        let old_x = f32::from_bits(u32::from_le_bytes(b));
        mem.write(a2, &(old_x * 0.5).to_bits().to_le_bytes());
        mem.read(a2 + 0x10, &mut b).unwrap();
        let old_x2 = f32::from_bits(u32::from_le_bytes(b));
        mem.write(a2 + 0x10, &(old_x2 * 0.5).to_bits().to_le_bytes());
        cpu.set_gpr(2, s.clip_ret as i32 as i64 as u64);
    });

    for &(addr, nargs) in &[
        (rt::PS2DRAW_SELECT_MATRIX_SET, 1usize),
        (rt::PS2DRAW_SELECT_VIEWPORT, 2),
        (rt::PS2_RENDER_SUBMIT, 4),
    ] {
        let st = state.clone();
        r.stub(addr, move |cpu, _mem| {
            let mut args = Vec::with_capacity(nargs);
            for k in 0..nargs {
                args.push(cpu.gpr(4 + k) as u32);
            }
            st.borrow_mut().calls.push((addr, args));
            cpu.set_gpr(2, 0);
        });
    }
}

#[test]
fn g7z2_set_camera_euler_and_draw_line_strip_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1e99_cafe_5678);

    let gfx = BASE + 0x100;
    let cur_mat = BASE + 0x3000;
    let pos_ptr = BASE + 0x3100;

    // 1. cPS2GraphicsMan::vf28_1e99a8 (0x1e99a8)
    for case in 0..8u32 {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();

        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x3f4, cur_mat);
        w32_both(&mut m, &mut r, gfx + 0x17d0, 1);
        for k in 0..4u32 {
            let v = if k == 3 { 1.0f32 } else { rng.f(-500.0, 500.0) };
            w32_both(&mut m, &mut r, pos_ptr + k * 4, v.to_bits());
        }
        let (rx, ry, rz) = (rng.f(-3.14, 3.14), rng.f(-3.14, 3.14), rng.f(-3.14, 3.14));
        let sp_frame = 0x01ff_0000u32 - 0xe0;
        m.regions.push((sp_frame, vec![0u8; 0xe0]));

        rt::ps2_gfx_set_camera_euler(&mut m, &mut env, gfx, pos_ptr, rx, ry, rz, sp_frame);
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, pos_ptr as u64);
        r.cpu.fpr[12] = rx.to_bits();
        r.cpu.fpr[13] = ry.to_bits();
        r.cpu.fpr[14] = rz.to_bits();
        r.call(0x1e99a8).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf28 case {case} calls");
        assert_eq!(mem_slice(&m, cur_mat, 64), copy_out(&mut r, cur_mat, 64), "vf28 case {case} mat");
        assert_eq!(
            mem_slice(&m, gfx + 0x17d0, 4),
            copy_out(&mut r, gfx + 0x17d0, 4),
            "vf28 case {case} dirty"
        );
    }

    // 2. cPS2GraphicsMan::vf70_1e3260 (0x1e3260)
    let verts = BASE + 0x4000;
    let pkt_buf = BASE + 0x8000;
    for case in 0..6u32 {
        let mut m = make_mem(&mut r);
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.clip_ret = u32::from(case % 2 == 0);
        }
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x3f4, cur_mat);
        w32_both(&mut m, &mut r, gfx + 0x480, BASE + 0x3500);
        w32_both(&mut m, &mut r, gfx + 0x680, pkt_buf);
        w32_both(&mut m, &mut r, gfx + 0x17d0, case & 1);
        for &base_m in &[cur_mat, gfx + 0x4d0, gfx + 0x570, gfx + 0x1730, gfx + 0x1770] {
            for k in 0..16u32 {
                let v = if base_m == cur_mat || base_m == gfx + 0x1730 || base_m == gfx + 0x1770 {
                    if k % 5 == 0 { 1.0f32.to_bits() } else { 0 }
                } else {
                    rng.f(-2.0, 2.0).to_bits()
                };
                w32_both(&mut m, &mut r, base_m + k * 4, v);
            }
        }
        // Clip bounds: x in [-10, 10], y in [-10, 10], z in [1, 100] (near=100, far=1)
        w32_both(&mut m, &mut r, gfx + 0x17b0, (-10.0f32).to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17b4, (-10.0f32).to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17b8, 100.0f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c0, 10.0f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c4, 10.0f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c8, 1.0f32.to_bits());

        // Sequence hitting every transition:
        // 0: inside -> Begin
        // 1: inside -> AddVertex
        // 2: outside left -> Case 2 (prev_code==0, code!=0) -> ClipLine + AddVertex
        // 3: outside right -> Case 3 (prev_code&code==0) -> ClipLine (+ Begin/AddVertex if ret!=0)
        // 4: outside right again -> Case 3 trivial reject (prev_code&code!=0)
        // 5: inside -> Case 1 entering frustum (prev_code!=0, i>0) -> ClipLine + Begin + AddVertex
        // 6: behind camera (w < 0) -> XOR 0x2f
        let pts: &[[f32; 4]] = if case == 5 {
            &[]
        } else {
            &[
                [0.0, 0.0, 50.0, 1.0],
                [2.0, -3.0, 40.0, 1.0],
                [-25.0, 1.0, 30.0, 1.0],
                [25.0, -2.0, 20.0, 1.0],
                [30.0, 0.0, 20.0, 1.0],
                [1.0, 1.0, 50.0, 1.0],
                [5.0, -5.0, 50.0, -2.0],
            ]
        };
        for (i, p) in pts.iter().enumerate() {
            let v = verts + (i as u32) * 0x30;
            w32_both(&mut m, &mut r, v, rng.f(0.0, 1.0).to_bits());
            w32_both(&mut m, &mut r, v + 4, rng.f(0.0, 1.0).to_bits());
            w32_both(&mut m, &mut r, v + 8, 0);
            w32_both(&mut m, &mut r, v + 0xc, 0);
            w32_both(&mut m, &mut r, v + 0x10, 0x40 + i as u32);
            w32_both(&mut m, &mut r, v + 0x14, 0x50 + i as u32);
            w32_both(&mut m, &mut r, v + 0x18, 0x60 + i as u32);
            w32_both(&mut m, &mut r, v + 0x1c, 0x80);
            for (k, &c) in p.iter().enumerate() {
                w32_both(&mut m, &mut r, v + 0x20 + (k as u32) * 4, c.to_bits());
            }
        }

        let sp_frame = 0x01ff_0000u32 - 0x1a0;
        let sp_z = vec![0u8; 0x1a0];
        r.mem.write(sp_frame, &sp_z);
        m.regions.push((sp_frame, vec![0u8; 0x1a0]));

        rt::ps2_gfx_draw_line_strip(&mut m, &mut env, gfx, pts.len() as i32, verts, sp_frame);
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, pts.len() as u64);
        r.cpu.set_gpr(6, verts as u64);
        r.call(0x1e3260).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf70 case {case} calls");
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800), "vf70 case {case} gfx");
        assert_eq!(mem_slice(&m, pkt_buf, 0x400), copy_out(&mut r, pkt_buf, 0x400), "vf70 case {case} pkt");
    }
}
