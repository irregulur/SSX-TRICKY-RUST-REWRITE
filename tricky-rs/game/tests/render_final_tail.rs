//! Function-runner check for row G7z4 (the final 7 `render` functions, bringing `render` to 0 `not started`:
//! `Gfx_SaveFpRegs` 0x1c09d0, `Gfx_RestoreFpRegs` 0x1c0b60, `Gfx_Vif1Interrupt` 0x1c0c70,
//! `cPS2GraphicsMan::vf81_1e1e68`, `Gfx_VblankStartHandler` 0x1e3fa8, `Gfx_Vif1DmaHandler` 0x1e4028,
//! `Gfx_RenderThread` 0x1e4140).

use r5900::ps2float::Rules;
use r5900::{Error, Runner};
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::pf::Mem;
use tricky_game::rendertail::{self as rt, RenderEnv};

const BASE: u32 = 0x0140_0000;
const FAKE_LENS_CB: u32 = 0x002f_fa00;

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
    assert_eq!(r.load_vu0_chain(0x31cac0).unwrap(), 215, "VU0 micro program");
    for a in [
        0x1c09d0, // Gfx_SaveFpRegs
        0x1c0b60, // Gfx_RestoreFpRegs
        0x1e3fe0, // Gfx_OnVblankStart
        0x1e4060, // Gfx_OnVif1DmaDone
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
    let z = vec![0u8; 0x10000];
    r.mem.write(BASE, &z);
    for &io in &[rt::VIF1_STAT, rt::VIF1_FBRST, rt::D1_CHCR, rt::D1_TADR] {
        r.mem.write(io, &0u32.to_le_bytes());
    }
    let irq_z = vec![0u8; 0x30];
    r.mem.write(rt::G_VIF1_IRQ, &irq_z);
    Mem {
        regions: vec![
            (BASE, vec![0u8; 0x10000]),
            (rt::G_VIF1_IRQ, vec![0u8; 0x30]),
            (0x1000_3c00, vec![0u8; 0x100]),
            (0x1000_9000, vec![0u8; 0x100]),
        ],
    }
}

#[derive(Default)]
struct EnvState {
    calls: Vec<(u32, Vec<u32>)>,
    wait_sema_count: u32,
    stop_after_ticks: u32,
}

struct TestEnv(Rc<RefCell<EnvState>>);

impl RenderEnv for TestEnv {
    fn call(&mut self, _m: &mut Mem, target: u32, args: &[u32]) -> u32 {
        self.0.borrow_mut().calls.push((target, args.to_vec()));
        0
    }
}

fn install_stubs(r: &mut Runner, state: Rc<RefCell<EnvState>>) {
    for &(addr, nargs) in &[
        (rt::I_SIGNAL_SEMA, 1usize),
        (rt::SIGNAL_SEMA, 1),
        (rt::FLUSH_CACHE, 1),
        (rt::GFX_PROGRAM_DISPLAY, 3),
        (FAKE_LENS_CB, 1),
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
    // WaitSema: stops Gfx_RenderThread cleanly by restoring saved $ra from sp+0x90 on the (stop_after_ticks+1)th tick.
    let st = state.clone();
    r.stub(rt::WAIT_SEMA, move |cpu, mem| {
        let a0 = cpu.gpr(4) as u32;
        let mut s = st.borrow_mut();
        if s.stop_after_ticks > 0 && s.wait_sema_count >= s.stop_after_ticks * 2 {
            let sp = cpu.gpr(29) as u32;
            let mut b = [0u8; 8];
            mem.read(sp + 0x90, &mut b).unwrap();
            let saved_ra = u64::from_le_bytes(b);
            cpu.set_gpr(31, saved_ra);
            return;
        }
        s.wait_sema_count += 1;
        s.calls.push((rt::WAIT_SEMA, vec![a0]));
        cpu.set_gpr(2, 0);
    });
}

#[test]
fn g7z4_fp_regs_irq_handlers_and_cull_box_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1c09_cafe_beef);

    // 1. Gfx_SaveFpRegs (0x1c09d0) & Gfx_RestoreFpRegs (0x1c0b60)
    {
        let mut m = make_mem(&mut r);
        let buf = BASE + 0x100;
        let mut fpr = [0u32; 32];
        for i in 0..32 {
            fpr[i] = rng.next();
            r.cpu.fpr[i] = fpr[i];
        }
        rt::gfx_save_fp_regs(&mut m, buf, &fpr);
        r.cpu.set_gpr(4, buf as u64);
        r.call(0x1c09d0).unwrap();
        assert_eq!(mem_slice(&m, buf, 0x100), copy_out(&mut r, buf, 0x100), "SaveFpRegs");

        let mut fpr_out = [0u32; 32];
        r.cpu.fpr = [0u32; 32];
        rt::gfx_restore_fp_regs(&m, buf, &mut fpr_out);
        r.cpu.set_gpr(4, buf as u64);
        r.call(0x1c0b60).unwrap();
        assert_eq!(fpr_out, r.cpu.fpr, "RestoreFpRegs");
    }

    // 2. Gfx_Vif1Interrupt (0x1c0c70)
    for &stat in &[0u32, 0x400, 0x1234_0400, 0x3ff] {
        let mut m = make_mem(&mut r);
        m.w32(rt::VIF1_STAT, stat);
        r.mem.write(rt::VIF1_STAT, &stat.to_le_bytes());
        m.w32(rt::G_VIF1_IRQ + 0xc, 7);
        r.mem.write(rt::G_VIF1_IRQ + 0xc, &7u32.to_le_bytes());
        let mut fpr = [0u32; 32];
        for i in 0..32 {
            fpr[i] = rng.next();
            r.cpu.fpr[i] = fpr[i];
        }
        let sp_buf = BASE + 0x400;
        let got = rt::gfx_vif1_interrupt(&mut m, &mut fpr, sp_buf);
        r.call(0x1c0c70).unwrap();
        let want = r.cpu.gpr(2) as u32;
        assert_eq!(got, want, "Vif1Interrupt ret stat={stat:#x}");
        assert_eq!(fpr, r.cpu.fpr, "Vif1Interrupt fpr stat={stat:#x}");
        assert_eq!(
            mem_slice(&m, rt::VIF1_FBRST, 4),
            copy_out(&mut r, rt::VIF1_FBRST, 4),
            "Vif1Interrupt fbrst stat={stat:#x}"
        );
        assert_eq!(
            mem_slice(&m, rt::G_VIF1_IRQ, 0x20),
            copy_out(&mut r, rt::G_VIF1_IRQ, 0x20),
            "Vif1Interrupt irq state"
        );
    }

    // 3. cPS2GraphicsMan::vf81_1e1e68 (0x1e1e68)
    let gfx = BASE + 0x1000;
    let bmin = BASE + 0x2000;
    let bmax = BASE + 0x2010;
    for case in 0..200 {
        let mut m = make_mem(&mut r);
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        for k in 0..16u32 {
            let v = rng.f(-4.0, 4.0).to_bits();
            w32_both(&mut m, &mut r, gfx + 0x510 + k * 4, v);
        }
        for k in 0..4u32 {
            let a = rng.f(-10.0, 10.0);
            let b = a + rng.f(0.1, 10.0);
            w32_both(&mut m, &mut r, bmin + k * 4, a.to_bits());
            w32_both(&mut m, &mut r, bmax + k * 4, b.to_bits());
        }
        let got = rt::ps2_gfx_cull_box_cached(&m, gfx, bmin, bmax);
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, bmin as u64);
        r.cpu.set_gpr(6, bmax as u64);
        r.call(0x1e1e68).unwrap();
        let want = r.cpu.gpr(2) as u32;
        assert_eq!(got, want, "vf81_1e1e68 case {case}");
    }

    // 4. Gfx_VblankStartHandler (0x1e3fa8) & Gfx_Vif1DmaHandler (0x1e4028)
    for &state_in in &[0u32, 1, 2, 3, 4] {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x6d8, state_in);
        w32_both(&mut m, &mut r, gfx + 0x6f0, 1);
        w32_both(&mut m, &mut r, gfx + 0x6f4, 0);
        w32_both(&mut m, &mut r, gfx + 0x700, 0x11);

        let got = rt::gfx_vblank_start_handler(&mut m, &mut env, 2, gfx);
        r.cpu.set_gpr(4, 2);
        r.cpu.set_gpr(5, gfx as u64);
        r.call(0x1e3fa8).unwrap();
        assert_eq!(got, Some(r.cpu.gpr(2) as u32));
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls);
        assert_eq!(mem_slice(&m, gfx + 0x6d0, 0x40), copy_out(&mut r, gfx + 0x6d0, 0x40));

        // Wrong cause traps with break.
        assert_eq!(rt::gfx_vblank_start_handler(&mut m, &mut env, 3, gfx), None);
        r.cpu.set_gpr(4, 3);
        r.cpu.set_gpr(5, gfx as u64);
        assert!(matches!(r.call(0x1e3fa8), Err(Error::Trap { .. })));

        // Gfx_Vif1DmaHandler
        let mut m2 = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        w32_both(&mut m2, &mut r, gfx + 0x6d8, state_in);
        w32_both(&mut m2, &mut r, gfx + 0x700, 0x11);

        let got2 = rt::gfx_vif1_dma_handler(&mut m2, &mut env, 1, gfx);
        r.cpu.set_gpr(4, 1);
        r.cpu.set_gpr(5, gfx as u64);
        r.call(0x1e4028).unwrap();
        assert_eq!(got2, Some(r.cpu.gpr(2) as u32));
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls);
        assert_eq!(mem_slice(&m2, gfx + 0x6d0, 0x40), copy_out(&mut r, gfx + 0x6d0, 0x40));

        assert_eq!(rt::gfx_vif1_dma_handler(&mut m2, &mut env, 2, gfx), None);
        r.cpu.set_gpr(4, 2);
        r.cpu.set_gpr(5, gfx as u64);
        assert!(matches!(r.call(0x1e4028), Err(Error::Trap { .. })));
    }
}

#[test]
fn g7z4_render_thread_matches_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());

    let gfx = BASE + 0x100;
    let lens_buf = BASE + 0x4000;
    let main_pkt = BASE + 0x5000;

    // Cover all state paths:
    // 0: state=5 -> clears slot & state=0, ProgramDisplay, then slot[next]==2 -> kicks main DMA (state=1)
    // 1: state=5 -> clears slot & state=0, slot[next]==0 -> idle
    // 2: state=0, slot[next]==2 -> kicks main DMA
    // 3: state=2, cb!=0 -> writes DMAend at lens_buf, calls cb, kicks lens DMA (state=3)
    // 4: state=2, cb==0 -> writes DMAend at lens_buf, kicks lens DMA (state=3)
    // 5: state=1 -> no-op tick
    for &(init_state, slot_val, cb_fn, ticks) in &[
        (5u32, 2u32, 0u32, 2u32),
        (5, 0, 0, 1),
        (0, 2, 0, 1),
        (2, 0, FAKE_LENS_CB, 2),
        (2, 0, 0, 1),
        (1, 2, 0, 1),
    ] {
        let mut m = make_mem(&mut r);
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.stop_after_ticks = ticks;
        }
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x694, lens_buf);
        w32_both(&mut m, &mut r, gfx + 0x6d8, init_state);
        w32_both(&mut m, &mut r, gfx + 0x6dc, 3);
        w32_both(&mut m, &mut r, gfx + 0x6e0, slot_val);
        w32_both(&mut m, &mut r, gfx + 0x6e4, 0);
        w32_both(&mut m, &mut r, gfx + 0x6e8, 1);
        w32_both(&mut m, &mut r, gfx + 0x6ec, main_pkt);
        w32_both(&mut m, &mut r, gfx + 0x700, 0x11);
        w32_both(&mut m, &mut r, gfx + 0x704, 0x22);
        w32_both(&mut m, &mut r, gfx + 0x1d88, cb_fn);
        w32_both(&mut m, &mut r, gfx + 0x1d8c, 0x1234_5678);

        for _ in 0..ticks {
            rt::gfx_render_thread_step(&mut m, &mut env, gfx);
        }
        r.cpu.set_gpr(4, gfx as u64);
        r.call(0x1e4140).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "RenderThread st={init_state} cb={cb_fn:#x} calls");
        assert_eq!(
            mem_slice(&m, gfx + 0x6d0, 0x40),
            copy_out(&mut r, gfx + 0x6d0, 0x40),
            "RenderThread st={init_state} gfx"
        );
        assert_eq!(
            mem_slice(&m, lens_buf, 0x10),
            copy_out(&mut r, lens_buf, 0x10),
            "RenderThread st={init_state} lens"
        );
        for &io in &[rt::D1_TADR, rt::D1_CHCR] {
            assert_eq!(mem_slice(&m, io, 4), copy_out(&mut r, io, 4), "RenderThread io {io:#x}");
        }
    }
}
