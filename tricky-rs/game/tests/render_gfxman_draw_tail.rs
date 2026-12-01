//! Function-runner check for row G7z1 (4 `render` `cPS2GraphicsMan` draw/transform virtuals:
//! `cPS2GraphicsMan::vf72_1dd9f8`, `vf78_1e1730`, `vf76_1e3a98`, `vf77_1e8210`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::pf::Mem;
use tricky_game::ps2f::F;
use tricky_game::rendertail::{self as rt, RenderEnv};

const BASE: u32 = 0x0140_0000;
const FAKE_VF_D8: u32 = 0x002f_fa00;
const FAKE_VF_E0: u32 = 0x002f_fa10;
const FAKE_VF_F8: u32 = 0x002f_fa20;
const FAKE_VF_108: u32 = 0x002f_fa30;
const FAKE_VF_1E0: u32 = 0x002f_fa40;
const FAKE_VF_1F0: u32 = 0x002f_fa50;
const FAKE_VF_238: u32 = 0x002f_fa60;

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
        0x1e1ec8, // PS2Render_ProjectToScreen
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
    r.mem.write(rt::G_CIRCLE_INIT, &0u32.to_le_bytes());
    let cz = vec![0u8; 0x100];
    r.mem.write(rt::G_CIRCLE_TBL, &cz);
    Mem {
        regions: vec![
            (BASE, vec![0u8; 0x20000]),
            (rt::G_CIRCLE_INIT, vec![0u8; 0x10]),
            (rt::G_CIRCLE_TBL, vec![0u8; 0x100]),
        ],
    }
}

#[derive(Default)]
struct EnvState {
    calls: Vec<(u32, Vec<u32>)>,
    mv_ptr: u32,
    glyph_base: u32,
}

struct TestEnv(Rc<RefCell<EnvState>>);

fn handle_stub(st: &Rc<RefCell<EnvState>>, target: u32, args: &[u32]) -> u32 {
    let mut s = st.borrow_mut();
    s.calls.push((target, args.to_vec()));
    match target {
        FAKE_VF_F8 => s.mv_ptr,
        rt::FONT_FIND_GLYPH => {
            let ch = args[1];
            if ch == b'?' as u32 {
                0
            } else {
                s.glyph_base + (ch & 7) * 0x10
            }
        }
        _ => 0,
    }
}

impl RenderEnv for TestEnv {
    fn call(&mut self, _m: &mut Mem, target: u32, args: &[u32]) -> u32 {
        handle_stub(&self.0, target, args)
    }
}

fn install_stubs(r: &mut Runner, state: Rc<RefCell<EnvState>>) {
    let stubs: &[(u32, usize)] = &[
        (rt::PS2RENDER_UPDATE_MODEL_MATRICES, 1),
        (rt::FONT_FIND_GLYPH, 2),
        (rt::PS2_RENDER_SUBMIT, 4),
        (rt::PS2DRAW_SELECT_MATRIX_SET, 1),
        (rt::PS2DRAW_SELECT_VIEWPORT, 2),
        (FAKE_VF_D8, 1),
        (FAKE_VF_E0, 1),
        (FAKE_VF_F8, 1),
        (FAKE_VF_108, 1),
        (FAKE_VF_1E0, 2),
        (FAKE_VF_1F0, 3),
        (FAKE_VF_238, 4),
    ];
    for &(addr, nargs) in stubs {
        let st = state.clone();
        r.stub(addr, move |cpu, _mem| {
            let mut args = Vec::with_capacity(nargs);
            for k in 0..nargs {
                args.push(cpu.gpr(4 + k) as u32);
            }
            let rv = handle_stub(&st, addr, &args);
            cpu.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
}

#[test]
fn g7z1_font_string_and_project_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1dd9_cafe_beef);

    let gfx = BASE + 0x100;
    let cur_mat = BASE + 0x3000;
    let color = BASE + 0x3200;
    let text = BASE + 0x3300;
    let glyphs = BASE + 0x3400;
    let pkt = BASE + 0x4000;

    // 1. cPS2GraphicsMan::vf72_1dd9f8 (0x1dd9f8)
    for case in 0..4u32 {
        let mut m = make_mem(&mut r);
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.glyph_base = glyphs;
        }
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w8_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u8| {
            m.w8(a, v);
            r.mem.write(a, &[v]);
        };

        let ortho = case & 1;
        let slot = case >> 1;
        w32_both(&mut m, &mut r, gfx + 0xe4, slot);
        w32_both(&mut m, &mut r, gfx + slot * 0x34 + 0x14, ortho);
        w32_both(&mut m, &mut r, gfx + 0x680, pkt);

        // Screen/model matrices
        for k in 0..16u32 {
            let v1 = rng.f(-4.0, 4.0).to_bits();
            let v2 = rng.f(-4.0, 4.0).to_bits();
            w32_both(&mut m, &mut r, gfx + 0x1730 + k * 4, v1);
            w32_both(&mut m, &mut r, gfx + 0x1770 + k * 4, v2);
        }
        // Keep w component non-zero for perspective divide
        w32_both(&mut m, &mut r, gfx + 0x1770 + 0x3c, 12.0f32.to_bits());

        // Color (a, r, g, b)
        for k in 0..4u32 {
            let c = rng.f(0.1, 1.0).to_bits();
            w32_both(&mut m, &mut r, color + k * 4, c);
        }

        // 8 glyphs at glyphs + i*0x10
        for i in 0..8u32 {
            let g = glyphs + i * 0x10;
            w8_both(&mut m, &mut r, g + 2, 12 + i as u8);
            w8_both(&mut m, &mut r, g + 3, 18 + i as u8);
            w16_both(&mut m, &mut r, g + 4, (i * 16) as u16);
            w16_both(&mut m, &mut r, g + 6, (i * 20) as u16);
            w8_both(&mut m, &mut r, g + 8, (10 + i) as u8);
            w8_both(&mut m, &mut r, g + 9, (-2i8 + i as i8) as u8);
            w8_both(&mut m, &mut r, g + 0xa, (-3i8 + i as i8) as u8);
        }

        let s: &[u8] = if case == 3 { b"\0" } else { b"AB?CD\0" };
        for (i, &b) in s.iter().enumerate() {
            w8_both(&mut m, &mut r, text + i as u32, b);
        }

        let (x, y, sx, sy, us, vs, z) = (20.0f32, 35.0f32, 1.5f32, 1.25f32, 1.0 / 256.0, 1.0 / 256.0, 5.0f32);
        rt::ps2_gfx_draw_font_string(
            &mut m,
            &mut env,
            gfx,
            BASE + 0x5000,
            text,
            color,
            F(x),
            F(y),
            F(sx),
            F(sy),
            F(us),
            F(vs),
            F(z),
        );
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, (BASE + 0x5000) as u64);
        r.cpu.set_gpr(6, text as u64);
        r.cpu.set_gpr(7, color as u64);
        r.cpu.fpr[12] = x.to_bits();
        r.cpu.fpr[13] = y.to_bits();
        r.cpu.fpr[14] = sx.to_bits();
        r.cpu.fpr[15] = sy.to_bits();
        r.cpu.fpr[16] = us.to_bits();
        r.cpu.fpr[17] = vs.to_bits();
        r.cpu.fpr[18] = z.to_bits();
        r.call(0x1dd9f8).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf72 case {case} calls");
        assert_eq!(mem_slice(&m, gfx + 0x680, 4), copy_out(&mut r, gfx + 0x680, 4), "vf72 case {case} ptr");
        assert_eq!(mem_slice(&m, pkt, 0x200), copy_out(&mut r, pkt, 0x200), "vf72 case {case} pkt");
    }

    // 2. cPS2GraphicsMan::vf78_1e1730 (0x1e1730)
    let out_v = BASE + 0x6000;
    let in_v = BASE + 0x6100;
    for case in 0..6u32 {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x3f4, cur_mat);
        w32_both(&mut m, &mut r, gfx + 0x480, BASE + 0x7000);
        w32_both(&mut m, &mut r, gfx + 0x698, 640);
        w32_both(&mut m, &mut r, gfx + 0x69c, 448);
        w32_both(&mut m, &mut r, gfx + 0x17d0, case & 1);
        for &base_m in &[cur_mat, gfx + 0x4d0, gfx + 0x570, gfx + 0x1730, gfx + 0x1770] {
            for k in 0..16u32 {
                let v = rng.f(-4.0, 4.0).to_bits();
                w32_both(&mut m, &mut r, base_m + k * 4, v);
            }
        }
        w32_both(&mut m, &mut r, gfx + 0x1770 + 0x3c, 2.5f32.to_bits());
        let z_in = match case {
            0 => -5000.0f32,
            1 => 20_000_000.0f32,
            _ => rng.f(-50.0, 50.0),
        };
        for (k, val) in [rng.f(-10.0, 10.0), rng.f(-10.0, 10.0), z_in, 1.0f32].iter().enumerate() {
            w32_both(&mut m, &mut r, in_v + (k as u32) * 4, val.to_bits());
        }

        let got = rt::ps2_gfx_project_to_pixel(&mut m, &mut env, out_v, gfx, in_v);
        r.cpu.set_gpr(4, out_v as u64);
        r.cpu.set_gpr(5, gfx as u64);
        r.cpu.set_gpr(6, in_v as u64);
        r.call(0x1e1730).unwrap();
        let want = r.cpu.gpr(2) as u32;

        assert_eq!(got, want, "vf78 case {case} ret");
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf78 case {case} calls");
        assert_eq!(mem_slice(&m, out_v, 16), copy_out(&mut r, out_v, 16), "vf78 case {case} out");
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800), "vf78 case {case} gfx");
    }
}

#[test]
fn g7z1_draw_circle_and_clip_point_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1e3a_dead_1234);

    let gfx = BASE + 0x100;
    let gfx_vt = BASE + 0x3000;
    let mv_mat = BASE + 0x3400;
    let center = BASE + 0x3500;
    let color = BASE + 0x3520;
    let cur_mat = BASE + 0x3600;
    let pt = BASE + 0x3700;

    // 1. cPS2GraphicsMan::vf76_1e3a98 (0x1e3a98)
    for &(z_val, step_in, pre_init) in &[
        (3500.0f32, 0i32, 0u32), // culled
        (500.0, 0, 0),           // step=1, initializes table
        (1000.0, 0, 1),          // step=2, already initialized
        (2500.0, 0, 1),          // step=4
        (400.0, 3, 0),           // explicit step=3
    ] {
        let mut m = make_mem(&mut r);
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.mv_ptr = mv_mat;
        }
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };

        w32_both(&mut m, &mut r, rt::G_CIRCLE_INIT, pre_init);
        if pre_init != 0 {
            for k in 0..64u32 {
                let v = rng.f(-1.0, 1.0).to_bits();
                w32_both(&mut m, &mut r, rt::G_CIRCLE_TBL + k * 4, v);
            }
        }
        w32_both(&mut m, &mut r, gfx + 0x10, gfx_vt);
        for &(off, f) in &[
            (0xd8u32, FAKE_VF_D8),
            (0xe0, FAKE_VF_E0),
            (0xf8, FAKE_VF_F8),
            (0x108, FAKE_VF_108),
            (0x1e0, FAKE_VF_1E0),
            (0x1f0, FAKE_VF_1F0),
            (0x238, FAKE_VF_238),
        ] {
            w16_both(&mut m, &mut r, gfx_vt + off, 0);
            w32_both(&mut m, &mut r, gfx_vt + off + 4, f);
        }
        // Identity MV matrix so center.z == z_val
        for k in 0..4u32 {
            w32_both(&mut m, &mut r, mv_mat + k * 20, 1.0f32.to_bits());
        }
        w32_both(&mut m, &mut r, center, 12.5f32.to_bits());
        w32_both(&mut m, &mut r, center + 4, (-8.25f32).to_bits());
        w32_both(&mut m, &mut r, center + 8, z_val.to_bits());
        w32_both(&mut m, &mut r, center + 0xc, 1.0f32.to_bits());
        for k in 0..4u32 {
            w32_both(&mut m, &mut r, color + k * 4, rng.f(0.0, 1.0).to_bits());
        }

        let sp_frame = 0x01ff_0000u32 - 0x460;
        let sp_z = vec![0u8; 0x460];
        r.mem.write(sp_frame, &sp_z);
        m.regions.push((sp_frame, vec![0u8; 0x460]));

        let radius = 15.5f32;
        rt::ps2_gfx_draw_circle(&mut m, &mut env, gfx, center, color, step_in, F(radius), sp_frame);
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, center as u64);
        r.cpu.set_gpr(6, color as u64);
        r.cpu.set_gpr(7, step_in as i64 as u64);
        r.cpu.fpr[12] = radius.to_bits();
        r.call(0x1e3a98).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf76 z={z_val} step={step_in} calls");
        assert_eq!(
            mem_slice(&m, rt::G_CIRCLE_INIT, 4),
            copy_out(&mut r, rt::G_CIRCLE_INIT, 4),
            "vf76 init flag"
        );
        assert_eq!(
            mem_slice(&m, rt::G_CIRCLE_TBL, 0x100),
            copy_out(&mut r, rt::G_CIRCLE_TBL, 0x100),
            "vf76 table"
        );
        if z_val <= 3000.0 {
            assert_eq!(
                mem_slice(&m, sp_frame + 0x60, 0x330),
                copy_out(&mut r, sp_frame + 0x60, 0x330),
                "vf76 verts z={z_val} step={step_in}"
            );
        }
    }

    // 2. cPS2GraphicsMan::vf77_1e8210 (0x1e8210)
    for case in 0..12u32 {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x3f4, cur_mat);
        w32_both(&mut m, &mut r, gfx + 0x480, BASE + 0x7000);
        w32_both(&mut m, &mut r, gfx + 0x17d0, case & 1);
        for &base_m in &[cur_mat, gfx + 0x4d0, gfx + 0x570, gfx + 0x1730, gfx + 0x1770] {
            for k in 0..16u32 {
                let v = if case < 8 && base_m == gfx + 0x1770 {
                    if k % 5 == 0 { 1.0f32.to_bits() } else { 0 }
                } else {
                    rng.f(-2.0, 2.0).to_bits()
                };
                w32_both(&mut m, &mut r, base_m + k * 4, v);
            }
        }
        // Clip bounds: x in [-10, 10], y in [-10, 10], z in [1.0, 100.0] (near=100, far=1)
        w32_both(&mut m, &mut r, gfx + 0x17b0, (-10.0f32).to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17b4, (-10.0f32).to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17b8, 100.0f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c0, 10.0f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c4, 10.0f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c8, 1.0f32.to_bits());

        let p: [f32; 4] = match case {
            0 => [0.0, 0.0, 50.0, 1.0],      // inside
            1 => [-20.0, 0.0, 50.0, 1.0],    // left
            2 => [20.0, 20.0, 150.0, 1.0],   // right + bottom + near
            3 => [0.0, -20.0, 0.5, 1.0],     // top + far
            4 => [5.0, -5.0, 50.0, -2.0],    // behind camera (1/w < 0 -> XOR 0x2f)
            5 => [-50.0, 50.0, 50.0, -1.0],  // behind camera + outside
            _ => [rng.f(-20.0, 20.0), rng.f(-20.0, 20.0), rng.f(-50.0, 150.0), rng.f(-2.0, 2.0)],
        };
        for (k, &v) in p.iter().enumerate() {
            w32_both(&mut m, &mut r, pt + (k as u32) * 4, v.to_bits());
        }

        let got = rt::ps2_gfx_clip_point(&mut m, &mut env, gfx, pt);
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, pt as u64);
        r.call(0x1e8210).unwrap();
        let want = r.cpu.gpr(2) as u32;

        assert_eq!(got, want, "vf77 case {case} code");
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf77 case {case} calls");
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800), "vf77 case {case} gfx");
    }
}
