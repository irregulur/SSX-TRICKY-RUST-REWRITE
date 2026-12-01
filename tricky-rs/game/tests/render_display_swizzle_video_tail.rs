//! Function-runner check for row G7y (9 `render` display, dither, image-upload, viewport, texture-swizzle &
//! `cPS2VideoPlayer` functions: `Gfx_SetDisplayMode` 0x1e06e0, `Gfx_SetDitherMatrix` 0x1e09e0, `Gfx_LoadImage`
//! 0x1e4eb8, `cPS2GraphicsMan::vf18_1e89c0`, `Tex_SwizzlePage4` 0x1fb690, `Tex_SwizzlePage8` 0x1fb920,
//! `Tex_Swizzle4` 0x1fbbb0, `cPS2VideoPlayer::vf1_2ba560`, `cPS2VideoPlayer::vf3_2ba810`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::pf::Mem;
use tricky_game::ps2f::F;
use tricky_game::rendertail::{self as rt, RenderEnv};

const BASE: u32 = 0x0140_0000;
const FAKE_VF_58: u32 = 0x002f_fa00;
const FAKE_VF_60: u32 = 0x002f_fa10;
const FAKE_VP_VF2: u32 = 0x002f_fa20;
const FAKE_VP_VF3: u32 = 0x002f_fa30;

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
        0x1e0680, // Gfx_DispatchDisplayMode
        0x1fb4e0, // Tex_SwizzleBlock4
        0x1fb600, // Tex_SwizzleBlock8
        0x1fb690, // Tex_SwizzlePage4
        0x2fb2b4, // memcpy
        0x2fb468, // memset
    ] {
        r.allow(a);
    }
    Some(r)
}

fn call_fn(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (k, &v) in args.iter().enumerate() {
        if k < 8 {
            r.cpu.set_gpr(4 + k, v as i32 as i64 as u64);
        } else {
            let sp = r.cpu.gpr(29) as u32;
            r.mem.write(sp + ((k - 8) as u32) * 4, &v.to_le_bytes());
        }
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

fn make_mem(r: &mut Runner) -> Mem {
    let z = vec![0u8; 0x60000];
    r.mem.write(BASE, &z);
    let sp_z = vec![0u8; 0x4000];
    r.mem.write(rt::SCRATCHPAD_BASE, &sp_z);
    r.mem.write(rt::D2_CHCR, &0u32.to_le_bytes());
    r.mem.write(rt::GS_CSR, &0u64.to_le_bytes());
    r.mem.write(rt::G_DISP_WIDTH, &0u32.to_le_bytes());
    r.mem.write(rt::G_DISP_HEIGHT, &0u32.to_le_bytes());

    let tbl_buf = copy_out(r, rt::G_SWIZZLE_TBL4, 0x800);
    let str_buf = copy_out(r, rt::STR_FALLBACK_MPC, 0x80);
    let g_flags = copy_out(r, rt::G_EAMEM_ALLOC_FLAGS, 0x100);
    let g_app = vec![0u8; 0x10];
    r.mem.write(rt::G_APP, &g_app);

    Mem {
        regions: vec![
            (BASE, vec![0u8; 0x60000]),
            (rt::SCRATCHPAD_BASE, vec![0u8; 0x4000]),
            (rt::D2_CHCR, vec![0u8; 0x10]),
            (rt::GS_CSR, vec![0u8; 0x10]),
            (rt::G_APP, g_app),
            (rt::G_SWIZZLE_TBL4, tbl_buf),
            (rt::STR_FALLBACK_MPC, str_buf),
            (rt::G_EAMEM_ALLOC_FLAGS, g_flags),
        ],
    }
}

#[derive(Default)]
struct EnvState {
    calls: Vec<(u32, Vec<u32>)>,
    screen_w: u32,
    screen_h: u32,
    exists_ret: u32,
    alloc_seq: u32,
    buf_calls: Vec<u32>,
    buf_idx: usize,
    state_calls: Vec<u32>,
    state_idx: usize,
    mpeg_end_ret: u32,
    snd_state_write: u32,
    snd_hdl_override: Option<u32>,
    vf3_stop_after: u32,
    vf3_count: u32,
    csr_clear_after: u32,
    poll_count: u32,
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
        FAKE_VF_58 => s.screen_w,
        FAKE_VF_60 => s.screen_h,
        rt::FILESYS_EXISTS => s.exists_ret,
        rt::EAMEM_ALLOC => {
            s.alloc_seq += 1;
            BASE + 0x10000 + s.alloc_seq * 0x1000
        }
        rt::STRM_CREATE => BASE + 0x20000,
        rt::STRM_GET_CHUNK => BASE + 0x21000,
        rt::VIDEO_STREAM_QUEUE_FILE => 0x77,
        rt::STRM_GET_BUFFERED_BYTES => {
            let v = s.buf_calls.get(s.buf_idx).copied().unwrap_or(0x70000);
            s.buf_idx += 1;
            v
        }
        rt::STRM_GET_STATE => {
            let v = s.state_calls.get(s.state_idx).copied().unwrap_or(0);
            s.state_idx += 1;
            v
        }
        rt::SND_STREAM_CALC_SIZE => 0x4000,
        rt::SND_STREAM_OPEN_EX => BASE + 0x22000,
        rt::SND_STREAM_QUEUE_HANDLE => 0x55,
        rt::MPEG_IS_END => s.mpeg_end_ret,
        rt::SND_HANDLE_GET_STATE => {
            let out_ptr = args[1];
            let v = s.snd_state_write;
            write_u32(out_ptr, v);
            if let Some(ov) = s.snd_hdl_override {
                // out_ptr is this + 0x58, so this + 0xb4 is out_ptr + 0x5c
                write_u32(out_ptr + 0x5c, ov);
            }
            0
        }
        rt::SYS_RUN_POLL_TASKS => {
            s.poll_count += 1;
            if s.csr_clear_after > 0 && s.poll_count >= s.csr_clear_after {
                write_u32(rt::GS_CSR, 0);
                write_u32(rt::GS_CSR + 4, 0);
            }
            0
        }
        FAKE_VP_VF3 => {
            s.vf3_count += 1;
            if s.vf3_count >= s.vf3_stop_after {
                let this_ptr = args[0];
                write_u32(this_ptr + 0x10, 1);
            }
            0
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
        (rt::FLUSH_CACHE, 1),
        (rt::SCE_GS_RESET_GRAPH, 4),
        (rt::GFX_FLIP_DISPLAY, 2),
        (rt::PS2DRAW_SET_ZBUFFER, 3),
        (rt::DMA_SEND_GIF_CHAIN, 2),
        (rt::PS2DRAW_SELECT_VIEWPORT, 2),
        (FAKE_VF_58, 1),
        (FAKE_VF_60, 1),
        (rt::FILESYS_EXISTS, 1),
        (rt::EAMEM_ALLOC, 3),
        (rt::STRM_CREATE, 5),
        (rt::STRM_GET_CHUNK, 2),
        (rt::STRM_SET_PLAYLIST_ENTRY, 5),
        (rt::VIDEO_STREAM_QUEUE_FILE, 4),
        (rt::SCE_MPEG_INIT, 0),
        (rt::SCE_MPEG_CREATE, 3),
        (rt::SCE_MPEG_ADD_CALLBACK, 4),
        (rt::STRM_GET_BUFFERED_BYTES, 1),
        (rt::STRM_GET_STATE, 1),
        (rt::SYS_RUN_POLL_TASKS, 1),
        (rt::SND_PLAY_OPTS_INIT, 1),
        (rt::SND_STREAM_CALC_SIZE, 2),
        (rt::SND_STREAM_OPEN_EX, 6),
        (rt::SND_STREAM_QUEUE_HANDLE, 3),
        (FAKE_VP_VF2, 1),
        (FAKE_VP_VF3, 2),
        (rt::MPEG_IS_END, 1),
        (rt::SND_LOCK, 0),
        (rt::SND_HANDLE_GET_STATE, 2),
        (rt::SND_UNLOCK, 0),
        (rt::VIDEO_STREAM_FLUSH_FRAMES, 2),
        (rt::VIDEO_PLAYER_CLOSE, 1),
        (rt::SCE_MPEG_GET_PICTURE, 3),
        (rt::VIDEO_PLAYER_DRAW_FRAME, 3),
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
}

#[test]
fn g7y_display_dither_loadimage_viewport_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1e06_cafe_1234);

    let gfx = BASE + 0x100;
    let gfx_vt = BASE + 0x3000;
    let dither_mat = BASE + 0x3400;

    // 1. Gfx_SetDisplayMode (0x1e06e0)
    for &(w, h, psm, zpsm, rmode, interlace, fmode) in &[
        (640u32, 448u32, 0u32, 0x30u32, 0i16, 1i16, 1i16),
        (512, 448, 1, 0x31, 0, 1, 0),
        (512, 448, 1, 0x30, 0, 1, 1),
        (384, 224, 2, 0x32, 1, 0, -1),
        (320, 240, 0xa, 0x3a, 0, 1, 1),
        (256, 224, 0x30, 0x31, 0, 0, 0),
        (480, 272, 0x32, 0x32, 0, 1, 1), // non-standard width leaves +0x6b8 untouched
        (640, 448, 0, 0x32, 0, 1, 1),    // invalid pair -> returns 0
        (640, 448, 99, 0x30, 0, 1, 1),   // invalid psm -> returns 0
    ] {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        m.w32(gfx + 0x480, BASE + 0x5000);
        r.mem.write(gfx + 0x480, &(BASE + 0x5000).to_le_bytes());
        m.w32(gfx + 0x6b8, 0x77);
        r.mem.write(gfx + 0x6b8, &0x77u32.to_le_bytes());

        let got = rt::gfx_set_display_mode(&mut m, &mut env, gfx, w, h, psm, zpsm, rmode, interlace, fmode);
        let want = call_fn(
            &mut r,
            0x1e06e0,
            &[
                gfx,
                w,
                h,
                psm,
                zpsm,
                rmode as i32 as u32,
                interlace as i32 as u32,
                fmode as i32 as u32,
            ],
        );
        assert_eq!(got, want, "SetDisplayMode ret ({w},{h},{psm:#x},{zpsm:#x})");
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls);
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800));
        assert_eq!(mem_slice(&m, rt::G_DISP_WIDTH, 8), copy_out(&mut r, rt::G_DISP_WIDTH, 8));
        assert_eq!(mem_slice(&m, rt::GS_CSR, 8), copy_out(&mut r, rt::GS_CSR, 8));
    }

    // 2. Gfx_SetDitherMatrix (0x1e09e0)
    for case in 0..8 {
        let mut m = make_mem(&mut r);
        let init_dimx = ((rng.next() as u64) << 32) | (rng.next() as u64);
        m.w32(gfx + 0x660, init_dimx as u32);
        m.w32(gfx + 0x664, (init_dimx >> 32) as u32);
        r.mem.write(gfx + 0x660, &init_dimx.to_le_bytes());
        for i in 0..16u32 {
            let v = ((rng.next() as u64) << 32) | (rng.next() as u64);
            m.w32(dither_mat + i * 8, v as u32);
            m.w32(dither_mat + i * 8 + 4, (v >> 32) as u32);
            r.mem.write(dither_mat + i * 8, &v.to_le_bytes());
        }
        rt::gfx_set_dither_matrix(&mut m, gfx, dither_mat);
        call_fn(&mut r, 0x1e09e0, &[gfx, dither_mat]);
        assert_eq!(
            mem_slice(&m, gfx + 0x660, 8),
            copy_out(&mut r, gfx + 0x660, 8),
            "SetDitherMatrix case {case}"
        );
    }

    // 3. Gfx_LoadImage (0x1e4eb8)
    for &(src, dst_bp, w, h, dst_bw, psm, dx, dy) in &[
        (BASE + 0x10000, 0x100u32, 64u32, 64u32, 64u32, 0x0u32, 0u32, 0u32),
        (BASE + 0x12000, 0x200, 512, 448, 512, 0x0, 16, 8), // multi-chunk (> 0x7fff0 bytes)
        (BASE + 0x14000, 0x300, 512, 448, 512, 0x1, 0, 16), // PSMCT24 multi-chunk
        (BASE + 0x16000, 0x400, 256, 256, 256, 0x2, 32, 0),
        (BASE + 0x18000, 0x480, 128, 128, 128, 0xa, 4, 12),
        (BASE + 0x1a000, 0x500, 256, 256, 256, 0x13, 0, 0),
        (BASE + 0x1c000, 0x600, 128, 128, 128, 0x14, 8, 4),
    ] {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        rt::gfx_load_image(&mut m, &mut env, gfx, src, dst_bp, w, h, dst_bw, psm, dx, dy);
        call_fn(&mut r, 0x1e4eb8, &[gfx, src, dst_bp, w, h, dst_bw, psm, dx, dy]);
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "LoadImage psm={psm:#x} calls");
        assert_eq!(
            mem_slice(&m, rt::SCRATCHPAD_BASE, 0x400),
            copy_out(&mut r, rt::SCRATCHPAD_BASE, 0x400),
            "LoadImage psm={psm:#x} scratchpad"
        );
    }

    // 4. cPS2GraphicsMan::vf18_1e89c0 (0x1e89c0)
    for case in 0..12 {
        let mut m = make_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        rstate.borrow_mut().screen_w = 640;
        ostate.borrow_mut().screen_w = 640;
        rstate.borrow_mut().screen_h = 448;
        ostate.borrow_mut().screen_h = 448;

        let lb_mode: i32 = match case % 5 {
            0 => -1,
            1 => 0,
            2 => 1,
            3 => 2,
            _ => 3,
        };
        let stack_idx = (case % 3) as u32;
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x10, gfx_vt);
        w16_both(&mut m, &mut r, gfx_vt + 0x58, 0);
        w32_both(&mut m, &mut r, gfx_vt + 0x5c, FAKE_VF_58);
        w16_both(&mut m, &mut r, gfx_vt + 0x60, 0);
        w32_both(&mut m, &mut r, gfx_vt + 0x64, FAKE_VF_60);
        w32_both(&mut m, &mut r, gfx + 0xe4, stack_idx);
        w32_both(&mut m, &mut r, gfx + 0x480, BASE + 0x5000);
        w32_both(&mut m, &mut r, gfx + 0x17d4, lb_mode as u32);
        w32_both(&mut m, &mut r, gfx + 0x17d8, 0.1f32.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17dc, 0.8f32.to_bits());

        let (x, y, w, h) = match case {
            0 => (-10.5f32, -5.0f32, 700.0f32, 500.0f32),
            1 => (10.0, 20.0, 620.0, 420.0),
            2 => (700.0, 500.0, -4.0, -8.0),
            _ => (rng.f(-20.0, 700.0), rng.f(-20.0, 500.0), rng.f(-20.0, 700.0), rng.f(-20.0, 500.0)),
        };
        rt::ps2_gfx_set_viewport(&mut m, &mut env, gfx, F(x), F(y), F(w), F(h));
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.fpr[12] = x.to_bits();
        r.cpu.fpr[13] = y.to_bits();
        r.cpu.fpr[14] = w.to_bits();
        r.cpu.fpr[15] = h.to_bits();
        r.call(0x1e89c0).unwrap();

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf18 case {case} calls");
        assert_eq!(mem_slice(&m, gfx, 0x640), copy_out(&mut r, gfx, 0x640), "vf18 case {case} mem");
    }
}

#[test]
fn g7y_swizzle_and_video_player_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1fb6_dead_beef);

    // 1. Tex_SwizzlePage4 (0x1fb690)
    let src = BASE + 0x1000;
    let dst = BASE + 0x12000;
    for &(w, h) in &[(128i32, 128i32), (64, 64), (32, 16)] {
        let mut m = make_mem(&mut r);
        for i in 0..0x2000u32 {
            let b = (rng.next() & 0xff) as u8;
            m.w8(src + i, b);
            r.mem.write(src + i, &[b]);
        }
        let got = rt::tex_swizzle_page4(&mut m, w, h, src, dst);
        let want = call_fn(&mut r, 0x1fb690, &[BASE, w as u32, h as u32, src, dst]);
        assert_eq!(got, want);
        assert_eq!(
            mem_slice(&m, dst, 0x2000),
            copy_out(&mut r, dst, 0x2000),
            "Tex_SwizzlePage4 ({w},{h})"
        );
    }

    // 2. Tex_SwizzlePage8 (0x1fb920)
    for &(w, h) in &[(128i32, 64i32), (64, 32), (16, 16)] {
        let mut m = make_mem(&mut r);
        for i in 0..0x2000u32 {
            let b = (rng.next() & 0xff) as u8;
            m.w8(src + i, b);
            r.mem.write(src + i, &[b]);
        }
        let got = rt::tex_swizzle_page8(&mut m, w, h, src, dst);
        let want = call_fn(&mut r, 0x1fb920, &[BASE, w as u32, h as u32, src, dst]);
        assert_eq!(got, want);
        assert_eq!(
            mem_slice(&m, dst, 0x2000),
            copy_out(&mut r, dst, 0x2000),
            "Tex_SwizzlePage8 ({w},{h})"
        );
    }

    // 3. Tex_Swizzle4 (0x1fbbb0)
    for &(w, h) in &[
        (0i32, 64i32),
        (48, 64),
        (64, 48),
        (32, 16),
        (64, 64),
        (128, 64),
        (128, 128),
        (256, 128),
        (256, 256),
    ] {
        let mut m = make_mem(&mut r);
        let bytes = ((w.max(0) * h.max(0)) / 2).max(0x100) as usize;
        for i in 0..bytes {
            let b = (rng.next() & 0xff) as u8;
            m.w8(src + i as u32, b);
            r.mem.write(src + i as u32, &[b]);
        }
        let got = rt::tex_swizzle4(&mut m, w, h, src, dst);
        let want = call_fn(&mut r, 0x1fbbb0, &[BASE, w as u32, h as u32, src, dst]) as i32;
        assert_eq!(got, want, "Tex_Swizzle4 ret ({w},{h})");
        if want == 0 {
            assert_eq!(
                mem_slice(&m, dst, bytes),
                copy_out(&mut r, dst, bytes),
                "Tex_Swizzle4 dst ({w},{h})"
            );
        }
    }

    // 4. cPS2VideoPlayer::vf1_2ba560 (0x2ba560)
    let vp = BASE + 0x200;
    let vp_vt = BASE + 0x600;
    let path_ptr = BASE + 0x800;
    for case in 0..3 {
        let mut m = make_mem(&mut r);
        let exists = if case == 0 { 0 } else { 1 };
        let buf_calls = match case {
            0 => vec![0x1000, 0x2000, 0x70000, 0x100],
            1 => vec![0x1000, 0x2000, 0], // stops because state != 1, then audio buf == 0 -> -1
            _ => vec![0x80000, 0x50],
        };
        let state_calls = match case {
            0 => vec![1, 1],
            1 => vec![1, 2],
            _ => vec![],
        };
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.exists_ret = exists;
            s.buf_calls = buf_calls.clone();
            s.state_calls = state_calls.clone();
            s.vf3_stop_after = 2;
        }
        m.w32(vp, vp_vt);
        r.mem.write(vp, &vp_vt.to_le_bytes());
        m.w16(vp_vt + 0x18, 0);
        r.mem.write(vp_vt + 0x18, &0u16.to_le_bytes());
        m.w32(vp_vt + 0x1c, FAKE_VP_VF2);
        r.mem.write(vp_vt + 0x1c, &FAKE_VP_VF2.to_le_bytes());
        m.w16(vp_vt + 0x20, 0);
        r.mem.write(vp_vt + 0x20, &0u16.to_le_bytes());
        m.w32(vp_vt + 0x24, FAKE_VP_VF3);
        r.mem.write(vp_vt + 0x24, &FAKE_VP_VF3.to_le_bytes());

        // Runner's stack buffer for fallback string is sp - 0xe0.
        let fallback_buf = (r.cpu.gpr(29) as u32).wrapping_sub(0xe0);
        m.regions.push((fallback_buf, vec![0u8; 0x100]));

        rt::ps2_video_player_play(&mut m, &mut env, vp, path_ptr, case as u32, fallback_buf);
        call_fn(&mut r, 0x2ba560, &[vp, path_ptr, case as u32]);

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf1 case {case} calls");
        assert_eq!(mem_slice(&m, vp, 0xd0), copy_out(&mut r, vp, 0xd0), "vf1 case {case} vp");
        if exists == 0 {
            assert_eq!(
                mem_slice(&m, fallback_buf, 21),
                copy_out(&mut r, fallback_buf, 21),
                "vf1 case {case} fallback string"
            );
        }
    }

    // 5. cPS2VideoPlayer::vf3_2ba810 (0x2ba810)
    let app = BASE + 0x1000;
    let gfx_ptr = BASE + 0x2000;
    for case in 0..7 {
        let mut m = make_mem(&mut r);
        for st in [&rstate, &ostate] {
            let mut s = st.borrow_mut();
            *s = EnvState::default();
            s.mpeg_end_ret = u32::from(case == 2 || case == 3 || case == 4);
            s.snd_state_write = if case == 3 { 3 } else { 1 };
            s.snd_hdl_override = if case == 4 { Some(0xffff_ffff) } else { None };
            s.csr_clear_after = if case == 0 { 2 } else { 0 };
        }
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, rt::G_APP, app);
        w32_both(&mut m, &mut r, app + 0x724, gfx_ptr);
        w32_both(&mut m, &mut r, vp + 0x24, BASE + 0x30000);
        w32_both(&mut m, &mut r, vp + 0x34, BASE + 0x31000);

        match case {
            0 => {
                // Normal play, valid audio handle, GS_CSR bit 13 set -> polls twice
                w32_both(&mut m, &mut r, vp + 0xb4, 7);
                let csr = 0x2000u64;
                m.w32(rt::GS_CSR, csr as u32);
                m.w32(rt::GS_CSR + 4, (csr >> 32) as u32);
                r.mem.write(rt::GS_CSR, &csr.to_le_bytes());
            }
            1 => {
                // Normal play, negative audio handle -> calls VideoStream_FlushFrames
                w32_both(&mut m, &mut r, vp + 0xb4, 0xffff_ffff);
            }
            2 => {
                // Mpeg_IsEnd = 1, audio state = 1 (not finished) -> no close
                w32_both(&mut m, &mut r, vp + 0xb4, 5);
            }
            3 => {
                // Mpeg_IsEnd = 1, audio state = 3 (finished) -> sets +0x10=1 and closes
                w32_both(&mut m, &mut r, vp + 0xb4, 5);
            }
            4 => {
                // Mpeg_IsEnd = 1, audio state = 1, handle becomes -1 -> flushes frames
                w32_both(&mut m, &mut r, vp + 0xb4, 5);
            }
            5 => {
                // Skip flag +8 = 1 -> sets +0x10=1 and closes
                w32_both(&mut m, &mut r, vp + 8, 1);
            }
            _ => {
                // Already closed (+0x10 = 1, +0x14 = 1) -> returns immediately
                w32_both(&mut m, &mut r, vp + 0x10, 1);
                w32_both(&mut m, &mut r, vp + 0x14, 1);
            }
        }

        rt::ps2_video_player_step(&mut m, &mut env, vp);
        call_fn(&mut r, 0x2ba810, &[vp, 0xffff_ffff]);

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf3 case {case} calls");
        assert_eq!(mem_slice(&m, vp, 0xd0), copy_out(&mut r, vp, 0xd0), "vf3 case {case} vp");
    }
}
