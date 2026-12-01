//! Function-runner check for row G7z (3 `render` `cPS2GraphicsMan` & display-program functions:
//! `cPS2GraphicsMan::vf1_1dbad8`, `cPS2GraphicsMan::vf21_1dce08`, `Gfx_ProgramDisplay` 0x1e4288).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::pf::Mem;
use tricky_game::ps2f::F;
use tricky_game::rendertail::{self as rt, RenderEnv};

const BASE: u32 = 0x0140_0000;
const FAKE_DRAW_STATE_VF: u32 = 0x002f_fa00;
const FAKE_GFX_VF_30: u32 = 0x002f_fa10;
const FAKE_GFX_VF_58: u32 = 0x002f_fa20;
const FAKE_GFX_VF_60: u32 = 0x002f_fa30;
const FAKE_GFX_VF_68: u32 = 0x002f_fa40;
const FAKE_GFX_VF_120: u32 = 0x002f_fa50;
const FAKE_GFX_VF_1B0: u32 = 0x002f_fa60;
const FAKE_GFX_VF_318: u32 = 0x002f_fa70;
const FAKE_BEZ_VF_10: u32 = 0x002f_fa80;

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
    r.step_limit = 50_000_000;
    for a in [
        0x1e09e0, // Gfx_SetDitherMatrix
        0x2cc808, // EAMem_Set
        0x2fb468, // memset
    ] {
        r.allow(a);
    }
    Some(r)
}

fn call_fn(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (k, &v) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + k, v as i32 as i64 as u64);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as u32
}

fn copy_out(r: &mut Runner, at: u32, len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    r.mem.read(at, &mut b).unwrap();
    b
}

fn mem_slice(m: &Mem, at: u32, len: usize) -> Vec<u8> {
    (0..len).map(|i| m.r8(at + i as u32)).collect()
}

fn make_mem(r: &mut Runner, base_size: usize) -> Mem {
    let z = vec![0u8; base_size];
    r.mem.write(BASE, &z);
    let sp_z = vec![0u8; 0x100];
    r.mem.write(rt::SCRATCHPAD_BASE, &sp_z);
    let pkt_z = vec![0u8; 0x400];
    r.mem.write(rt::G_DISPLAY_PKT, &pkt_z);

    // Clear IO & GS registers, with GS_CSR FIFO=1 (0x4000).
    for &io in &[
        rt::GIF_CTRL,
        rt::VIF1_STAT,
        rt::VIF1_FBRST,
        rt::VIF1_ERR,
        rt::D1_CHCR,
        rt::D1_MADR,
        rt::D1_QWC,
        rt::D2_CHCR,
        rt::D_STAT,
    ] {
        r.mem.write(io, &0u32.to_le_bytes());
    }
    for &gs in &[
        rt::GS_PMODE,
        rt::GS_SMODE2,
        rt::GS_DISPFB2,
        rt::GS_DISPLAY2,
        rt::GS_BGCOLOR,
    ] {
        r.mem.write(gs, &0u64.to_le_bytes());
    }
    let csr_init = 0x4000u64;
    r.mem.write(rt::GS_CSR, &csr_init.to_le_bytes());

    let dither_tbl = copy_out(r, rt::G_DEFAULT_DITHER, 0x80);
    let mut csr_buf = vec![0u8; 0x10];
    csr_buf[..8].copy_from_slice(&csr_init.to_le_bytes());

    Mem {
        regions: vec![
            (BASE, vec![0u8; base_size]),
            (rt::SCRATCHPAD_BASE, vec![0u8; 0x100]),
            (rt::G_DISPLAY_PKT, vec![0u8; 0x400]),
            (rt::G_DEFAULT_DITHER, dither_tbl),
            (0x1000_3000, vec![0u8; 0x1000]),
            (0x1000_9000, vec![0u8; 0x2000]),
            (0x1000_e000, vec![0u8; 0x100]),
            (0x1200_0000, vec![0u8; 0x100]),
            (rt::GS_CSR, csr_buf),
        ],
    }
}

#[derive(Default)]
struct EnvState {
    calls: Vec<(u32, Vec<u32>)>,
    screen_w: u32,
    screen_h: u32,
    alloc_idx: usize,
    alloc_ptrs: Vec<u32>,
    bez_vt: u32,
    sema_seq: u32,
}

struct TestEnv(Rc<RefCell<EnvState>>);

fn handle_stub(
    st: &Rc<RefCell<EnvState>>,
    target: u32,
    args: &[u32],
    write_u32: &mut dyn FnMut(u32, u32),
) -> u32 {
    let mut s = st.borrow_mut();
    s.calls.push((target, args.to_vec()));
    match target {
        FAKE_GFX_VF_58 => s.screen_w,
        FAKE_GFX_VF_60 => s.screen_h,
        rt::EAMEM_ALLOC => {
            let p = s.alloc_ptrs.get(s.alloc_idx).copied().unwrap_or(0);
            s.alloc_idx += 1;
            p
        }
        rt::CREATE_SEMA => {
            s.sema_seq += 1;
            0x10 + s.sema_seq
        }
        rt::CREATE_THREAD => 0x22,
        rt::ADD_INTC_HANDLER2 => 0x33,
        rt::ADD_DMAC_HANDLER2 => 0x44,
        rt::CPS2BEZIERMAN_CTOR => {
            let obj = args[0];
            let vt = s.bez_vt;
            if obj != 0 {
                write_u32(obj, vt);
            }
            obj
        }
        _ => 0,
    }
}

impl RenderEnv for TestEnv {
    fn call(&mut self, m: &mut Mem, target: u32, args: &[u32]) -> u32 {
        handle_stub(&self.0, target, args, &mut |a, v| m.w32(a, v))
    }
}

fn install_stubs(r: &mut Runner, state: Rc<RefCell<EnvState>>) {
    let stubs: &[(u32, usize)] = &[
        (rt::EAMEM_ALLOC, 3),
        (rt::SCE_DEV_VIF0_RESET, 0),
        (rt::SCE_DEV_VU0_RESET, 0),
        (rt::SCE_DEV_VU1_RESET, 0),
        (rt::SCE_DEV_VIF1_RESET, 0),
        (rt::SCE_DMA_RESET, 1),
        (rt::CREATE_SEMA, 1),
        (rt::CREATE_THREAD, 1),
        (rt::DISABLE_INTC, 1),
        (rt::ADD_INTC_HANDLER2, 4),
        (rt::ENABLE_INTC, 1),
        (rt::DISABLE_DMAC, 1),
        (rt::ADD_DMAC_HANDLER2, 4),
        (rt::ENABLE_DMAC, 1),
        (rt::START_THREAD, 2),
        (rt::RENDER_FORMAT_VRAM_STATS, 1),
        (rt::TEXMAN_INIT, 1),
        (rt::GFX_INIT_STATE_POOLS, 1),
        (rt::CPS2BEZIERMAN_CTOR, 1),
        (rt::GFX_START_VIF1_IRQ, 1),
        (rt::RENDER_SET_COLOR_SCALE, 2),
        (rt::PS2RENDER_RESET_MESH_CACHE, 1),
        (rt::FLUSH_CACHE, 1),
        (rt::DMA_SEND_GIF, 3),
        (FAKE_DRAW_STATE_VF, 1),
        (FAKE_GFX_VF_30, 5),
        (FAKE_GFX_VF_58, 1),
        (FAKE_GFX_VF_60, 1),
        (FAKE_GFX_VF_68, 2),
        (FAKE_GFX_VF_120, 2),
        (FAKE_GFX_VF_1B0, 1),
        (FAKE_GFX_VF_318, 3),
        (FAKE_BEZ_VF_10, 1),
    ];
    for &(addr, nargs) in stubs {
        let st = state.clone();
        r.stub(addr, move |cpu, mem| {
            let mut args = Vec::with_capacity(nargs);
            for k in 0..nargs {
                args.push(cpu.gpr(4 + k) as u32);
            }
            let rv = handle_stub(&st, addr, &args, &mut |a, v| {
                mem.write(a, &v.to_le_bytes());
            });
            cpu.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
    // Render_SetFade(a0: this, f12: fade)
    let st = state.clone();
    r.stub(rt::RENDER_SET_FADE, move |cpu, _mem| {
        let a0 = cpu.gpr(4) as u32;
        let f12 = cpu.fpr[12];
        st.borrow_mut().calls.push((rt::RENDER_SET_FADE, vec![a0, f12]));
        cpu.set_gpr(2, 0);
    });
}

#[test]
fn g7z_gfx_init_and_set_ortho_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1dba_beef_cafe);

    // 1. cPS2GraphicsMan::vf1_1dbad8 (0x1dbad8)
    {
        let mut m = make_mem(&mut r, 0x380000);
        let gfx = BASE + 0x100;
        let gfx_vt = BASE + 0x4000;
        let ds_vt = BASE + 0x4800;
        let bez_vt = BASE + 0x4900;

        let bm_ptr = BASE + 0x5004; // intentionally unaligned to test +0xf & !0xf
        let vif_ptr = BASE + 0x20010; // intentionally unaligned to test +0x7f & !0x7f
        let lens_ptr = BASE + 0x360000;
        let tex_ptr = BASE + 0x368100;
        let rend_ptr = BASE + 0x368200;
        let bez_ptr = BASE + 0x378000;

        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.alloc_ptrs = vec![bm_ptr, vif_ptr, lens_ptr, tex_ptr, rend_ptr, bez_ptr];
            s.bez_vt = bez_vt;
        }

        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };

        // Wire vtables
        w32_both(&mut m, &mut r, gfx + 0x10, gfx_vt);
        w32_both(&mut m, &mut r, gfx + 0x3fc + 0x18, ds_vt);
        w16_both(&mut m, &mut r, ds_vt + 8, 0);
        w32_both(&mut m, &mut r, ds_vt + 0xc, FAKE_DRAW_STATE_VF);
        w16_both(&mut m, &mut r, bez_vt + 0x10, 0);
        w32_both(&mut m, &mut r, bez_vt + 0x14, FAKE_BEZ_VF_10);
        for &(off, f) in &[
            (0x30u32, FAKE_GFX_VF_30),
            (0x68, FAKE_GFX_VF_68),
            (0x120, FAKE_GFX_VF_120),
            (0x1b0, FAKE_GFX_VF_1B0),
            (0x318, FAKE_GFX_VF_318),
        ] {
            w16_both(&mut m, &mut r, gfx_vt + off, 0);
            w32_both(&mut m, &mut r, gfx_vt + off + 4, f);
        }

        let sp_frame = 0x01ff_0000u32 - 0x160;
        m.regions.push((sp_frame, vec![0u8; 0x160]));

        rt::ps2_gfx_init(&mut m, &mut env, gfx, sp_frame);
        call_fn(&mut r, 0x1dbad8, &[gfx]);

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf1_1dbad8 calls");
        assert_eq!(mem_slice(&m, gfx, 0x1da0), copy_out(&mut r, gfx, 0x1da0), "vf1_1dbad8 gfx");
        assert_eq!(
            mem_slice(&m, rend_ptr + 0xfa30, 0x20),
            copy_out(&mut r, rend_ptr + 0xfa30, 0x20),
            "vf1_1dbad8 rend_man vtable"
        );
        assert_eq!(
            mem_slice(&m, sp_frame, 0xe0),
            copy_out(&mut r, sp_frame, 0xe0),
            "vf1_1dbad8 stack structs"
        );
        for &io in &[rt::D_STAT, rt::D1_CHCR, rt::D1_MADR, rt::D1_QWC, rt::D2_CHCR, rt::GIF_CTRL, rt::VIF1_FBRST, rt::VIF1_ERR] {
            assert_eq!(mem_slice(&m, io, 4), copy_out(&mut r, io, 4), "vf1_1dbad8 io {io:#x}");
        }
    }

    // 2. cPS2GraphicsMan::vf21_1dce08 (0x1dce08)
    let gfx = BASE + 0x100;
    let gfx_vt = BASE + 0x3000;
    for case in 0..8 {
        let mut m = make_mem(&mut r, 0x8000);
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.screen_w = if case % 2 == 0 { 640 } else { 512 };
            s.screen_h = if case % 2 == 0 { 448 } else { 224 };
        }
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };

        let slot = (case % 3) as u32;
        let zpsm = if case < 4 { 0x31u32 } else { 0x32u32 };
        w32_both(&mut m, &mut r, gfx + 0x10, gfx_vt);
        w16_both(&mut m, &mut r, gfx_vt + 0x58, 0);
        w32_both(&mut m, &mut r, gfx_vt + 0x5c, FAKE_GFX_VF_58);
        w16_both(&mut m, &mut r, gfx_vt + 0x60, 0);
        w32_both(&mut m, &mut r, gfx_vt + 0x64, FAKE_GFX_VF_60);
        w32_both(&mut m, &mut r, gfx + 0xe4, slot);
        w32_both(&mut m, &mut r, gfx + 0x6a4, zpsm);

        let entry = gfx + slot * 0x34;
        let (vx, vy, vw, vh) = (
            rng.f(-16.0, 80.0),
            rng.f(-8.0, 60.0),
            rng.f(200.0, 700.0),
            rng.f(100.0, 500.0),
        );
        w32_both(&mut m, &mut r, entry + 0x18, vx.to_bits());
        w32_both(&mut m, &mut r, entry + 0x1c, vy.to_bits());
        w32_both(&mut m, &mut r, entry + 0x20, vw.to_bits());
        w32_both(&mut m, &mut r, entry + 0x24, vh.to_bits());

        let (left, top, width, height, near, far) = (
            rng.f(-100.0, 100.0),
            rng.f(-100.0, 100.0),
            rng.f(100.0, 800.0),
            rng.f(100.0, 600.0),
            rng.f(0.1, 10.0),
            rng.f(100.0, 5000.0),
        );

        rt::ps2_gfx_set_ortho(
            &mut m,
            &mut env,
            gfx,
            F(left),
            F(top),
            F(width),
            F(height),
            F(near),
            F(far),
        );
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.fpr[12] = left.to_bits();
        r.cpu.fpr[13] = top.to_bits();
        r.cpu.fpr[14] = width.to_bits();
        r.cpu.fpr[15] = height.to_bits();
        r.cpu.fpr[16] = near.to_bits();
        r.cpu.fpr[17] = far.to_bits();
        r.call(0x1dce08).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf21 case {case} calls");
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800), "vf21 case {case} mem");
    }
}

#[test]
fn g7z_program_display_matches_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());

    let gfx = BASE + 0x100;
    for case in 0..8u32 {
        let mut m = make_mem(&mut r, 0x8000);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();

        let fade_on = case & 1;
        let do_vsync = (case >> 1) & 1;
        let letterbox = (case >> 2) & 1;
        let init_frame = case;

        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };

        w32_both(&mut m, &mut r, gfx + 0x658, case & 1);
        w32_both(&mut m, &mut r, gfx + 0x660, 0x1234_5678);
        w32_both(&mut m, &mut r, gfx + 0x664, 0x0504_0302);
        w32_both(&mut m, &mut r, gfx + 0x668, fade_on);
        w32_both(&mut m, &mut r, gfx + 0x66c, 0x80);
        w32_both(&mut m, &mut r, gfx + 0x670, 0x60);
        w32_both(&mut m, &mut r, gfx + 0x674, 0x40);
        w32_both(&mut m, &mut r, gfx + 0x678, if case % 3 == 0 { 0x80 } else { 0x40 });
        w32_both(&mut m, &mut r, gfx + 0x67c, 0.75f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x698, 512);
        w32_both(&mut m, &mut r, gfx + 0x69c, 448);
        w32_both(&mut m, &mut r, gfx + 0x6a0, 1);
        w32_both(&mut m, &mut r, gfx + 0x6a4, 0x31);
        w16_both(&mut m, &mut r, gfx + 0x6a8, 1);
        w16_both(&mut m, &mut r, gfx + 0x6aa, (case & 1) as u16);
        w32_both(&mut m, &mut r, gfx + 0x6b0, 8);
        w32_both(&mut m, &mut r, gfx + 0x6b4, 2);
        w32_both(&mut m, &mut r, gfx + 0x6b8, 4);
        w32_both(&mut m, &mut r, gfx + 0x6c4, init_frame);
        w32_both(&mut m, &mut r, gfx + 0x6c8, 0);
        w32_both(&mut m, &mut r, gfx + 0x6cc, 0x70);
        w32_both(&mut m, &mut r, gfx + 0x1710, 0xe0);
        w32_both(&mut m, &mut r, gfx + 0x1724, 0x0011_2233);
        let lb_frac = if letterbox != 0 { 0.75f32 } else { 1.0f32 };
        w32_both(&mut m, &mut r, gfx + 0x17dc, lb_frac.to_bits());

        let pmode_val = if case % 2 == 0 { 1 } else { 2 };
        rt::gfx_program_display(&mut m, &mut env, gfx, pmode_val, do_vsync);
        call_fn(&mut r, 0x1e4288, &[gfx, pmode_val, do_vsync]);

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "ProgramDisplay case {case} calls");
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800), "ProgramDisplay case {case} gfx");
        assert_eq!(
            mem_slice(&m, rt::G_DISPLAY_PKT, 0x400),
            copy_out(&mut r, rt::G_DISPLAY_PKT, 0x400),
            "ProgramDisplay case {case} pkt"
        );
        for &gs in &[rt::GS_PMODE, rt::GS_SMODE2, rt::GS_DISPFB2, rt::GS_DISPLAY2, rt::GS_BGCOLOR, rt::GS_CSR] {
            assert_eq!(
                mem_slice(&m, gs, 8),
                copy_out(&mut r, gs, 8),
                "ProgramDisplay case {case} gs {gs:#x}"
            );
        }
    }
}
