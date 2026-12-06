//! Bit-for-bit runner tests for `X3s`: all 12 remaining `ported` `game`
//! functions (`0x115dc0..0x259028`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::game_x3s_check::*;
use tricky_game::libsnd_dsp::SndMem;

const HEAP_BASE: u32 = 0x0190_0000;
const HEAP_LEN: usize = 0x0008_0000;

struct TestMem {
    pages: BTreeMap<u32, [u8; 4096]>,
}

impl TestMem {
    fn new() -> Self {
        Self {
            pages: BTreeMap::new(),
        }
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
    fn w32(&mut self, addr: u32, val: u32) {
        let actual = if addr == D0_CHCR { val & !0x100 } else { val };
        for (i, b) in actual.to_le_bytes().into_iter().enumerate() {
            self.w8(addr.wrapping_add(i as u32), b);
        }
    }
}

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    Some(r)
}

fn r_u32(m: &mut Mem, addr: u32) -> u32 {
    let mut b = [0u8; 4];
    m.read(addr, &mut b).unwrap();
    u32::from_le_bytes(b)
}

fn set16(r: &mut Runner, mem: &mut TestMem, addr: u32, v: u16) {
    r.mem.write(addr, &v.to_le_bytes());
    mem.w16(addr, v);
}

fn set32(r: &mut Runner, mem: &mut TestMem, addr: u32, v: u32) {
    r.mem.write_u32(addr, v);
    mem.w32(addr, v);
}

fn call_runner(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.gpr[4 + i] = a as u128;
    }
    r.call(addr).expect("runner call failed");
    r.cpu.gpr[2] as u32
}

#[derive(Default)]
struct LogHost {
    log: Vec<String>,
    w_ret: u32,
    h_ret: u32,
    v1d8_rets: Vec<u32>,
    overlay_active: u32,
    menu_active: u32,
    file_ret: u32,
    shape_count: u32,
}

impl GameX3sHost for LogHost {
    fn ai_world_clear_slots(&mut self, _mem: &mut dyn SndMem, world: u32) {
        self.log.push(format!("ai_clear({world:#x})"));
    }
    fn world_reset_instances(&mut self, _mem: &mut dyn SndMem, world: u32) {
        self.log.push(format!("world_reset({world:#x})"));
    }
    fn gfx_get_width(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) -> u32 {
        self.log.push(format!("gfx_w({fn_ptr:#x},{this:#x})"));
        self.w_ret
    }
    fn gfx_get_height(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) -> u32 {
        self.log.push(format!("gfx_h({fn_ptr:#x},{this:#x})"));
        self.h_ret
    }
    fn gfx_vcall_1f8(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, a1: u32, a2: u32) {
        self.log.push(format!("v1f8({fn_ptr:#x},{this:#x},{a1},{a2})"));
    }
    fn gfx_vcall_a0(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, vp: u32) {
        self.log.push(format!("va0({fn_ptr:#x},{this:#x},{vp:#x})"));
    }
    fn gfx_vcall_a8(
        &mut self,
        _mem: &mut dyn SndMem,
        fn_ptr: u32,
        this: u32,
        f12: f32,
        f13: f32,
        f14: f32,
    ) {
        self.log.push(format!(
            "va8({fn_ptr:#x},{this:#x},{:08x},{:08x},{:08x})",
            f12.to_bits(),
            f13.to_bits(),
            f14.to_bits()
        ));
    }
    fn gfx_vcall_f0(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, mat: u32) {
        self.log.push(format!("vf0({fn_ptr:#x},{this:#x},{mat:#x})"));
    }
    fn gfx_vcall_1e0(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, arg: u32) {
        self.log.push(format!("v1e0({fn_ptr:#x},{this:#x},{arg})"));
    }
    fn gfx_vcall_1d8(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) -> u32 {
        self.log.push(format!("v1d8({fn_ptr:#x},{this:#x})"));
        if !self.v1d8_rets.is_empty() {
            self.v1d8_rets.remove(0)
        } else {
            0
        }
    }
    fn gfx_vcall_1d0(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, val: u32) {
        self.log.push(format!("v1d0({fn_ptr:#x},{this:#x},{val})"));
    }
    fn gfx_vcall_2c8(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) {
        self.log.push(format!("v2c8({fn_ptr:#x},{this:#x})"));
    }
    fn gfx_vcall_98(
        &mut self,
        _mem: &mut dyn SndMem,
        fn_ptr: u32,
        this: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        self.log.push(format!(
            "v98({fn_ptr:#x},{this:#x},{:08x},{:08x},{:08x},{:08x})",
            x.to_bits(),
            y.to_bits(),
            w.to_bits(),
            h.to_bits()
        ));
    }
    fn gfx_vcall_b0(
        &mut self,
        _mem: &mut dyn SndMem,
        fn_ptr: u32,
        this: u32,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        z0: f32,
        z1: f32,
    ) {
        self.log.push(format!(
            "vb0({fn_ptr:#x},{this:#x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x})",
            x0.to_bits(),
            y0.to_bits(),
            x1.to_bits(),
            y1.to_bits(),
            z0.to_bits(),
            z1.to_bits()
        ));
    }
    fn gfx_vcall_80(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) {
        self.log.push(format!("v80({fn_ptr:#x},{this:#x})"));
    }
    fn gfx_vcall_150(
        &mut self,
        _mem: &mut dyn SndMem,
        fn_ptr: u32,
        this: u32,
        shape: u32,
        name: u32,
        flags: u32,
    ) -> u32 {
        self.log
            .push(format!("v150({fn_ptr:#x},{this:#x},{shape:#x},{name:#x},{flags:#x})"));
        shape.wrapping_add(0x1000)
    }
    fn game_draw_lists(&mut self, _mem: &mut dyn SndMem, game: u32) {
        self.log.push(format!("draw_lists({game:#x})"));
    }
    fn overlay_man_is_any_active(&mut self, _mem: &mut dyn SndMem, hud: u32) -> u32 {
        self.log.push(format!("ov_any({hud:#x})"));
        self.overlay_active
    }
    fn render_set_fade(&mut self, _mem: &mut dyn SndMem, gfx: u32, fade: f32) {
        self.log
            .push(format!("set_fade({gfx:#x},{:08x})", fade.to_bits()));
    }
    fn menu_manager_is_active(&mut self, _mem: &mut dyn SndMem, mgr: u32) -> u32 {
        self.log.push(format!("menu_act({mgr:#x})"));
        self.menu_active
    }
    fn menu_manager_draw(&mut self, _mem: &mut dyn SndMem, mgr: u32) {
        self.log.push(format!("menu_draw({mgr:#x})"));
    }
    fn overlay_vcall_18(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) {
        self.log.push(format!("ov18({fn_ptr:#x},{this:#x})"));
    }
    fn vsync_callback(&mut self, _mem: &mut dyn SndMem, cb: u32, arg0: u32) {
        self.log.push(format!("vsync({cb:#x},{arg0:#x})"));
    }
    fn file_load_alloc(&mut self, _mem: &mut dyn SndMem, path: u32, align: u32) -> u32 {
        self.log.push(format!("load({path:#x},{align:#x})"));
        self.file_ret
    }
    fn shape_find_by_name(&mut self, _mem: &mut dyn SndMem, shp: u32, name: u32) -> u32 {
        self.shape_count += 1;
        let idx = self.shape_count;
        self.log.push(format!("find({shp:#x},{name:#x})"));
        if idx % 3 == 0 {
            0
        } else {
            0x0195_0000 + idx * 0x10
        }
    }
    fn ea_mem_free(&mut self, _mem: &mut dyn SndMem, ptr: u32) {
        self.log.push(format!("free({ptr:#x})"));
    }
    fn screen_anim_track_delete(&mut self, _mem: &mut dyn SndMem, track: u32, flags: u32) {
        self.log.push(format!("track_del({track:#x},{flags})"));
    }
    fn mem_delete(&mut self, _mem: &mut dyn SndMem, ptr: u32) {
        self.log.push(format!("mem_del({ptr:#x})"));
    }
    fn flush_cache(&mut self, _mem: &mut dyn SndMem, mode: u32) {
        self.log.push(format!("flush({mode})"));
    }
}

#[test]
fn game_reset_layout_vsync_effects_anim_statbar_vu0_empty_match() {
    let Some(mut r) = make_runner() else { return };
    let mut mem = TestMem::new();

    let app = HEAP_BASE + 0x1000;
    let gfx = HEAP_BASE + 0x2000;
    let gfx_vt = HEAP_BASE + 0x3000;
    let game_obj = HEAP_BASE + 0x4000;

    set32(&mut r, &mut mem, G_APP, app);
    set32(&mut r, &mut mem, app + 0x724, gfx);
    set32(&mut r, &mut mem, gfx + 0x10, gfx_vt);
    set16(&mut r, &mut mem, gfx_vt + 0x58, 4u16);
    set32(&mut r, &mut mem, gfx_vt + 0x5c, 0x002f_0100);
    set16(&mut r, &mut mem, gfx_vt + 0x60, 8u16);
    set32(&mut r, &mut mem, gfx_vt + 0x64, 0x002f_0110);
    set16(&mut r, &mut mem, gfx_vt + 0x150, 0x0cu16);
    set32(&mut r, &mut mem, gfx_vt + 0x154, 0x002f_0120);

    // 1. Game_ResetWorld (0x115dc0)
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x115df0, move |c, _| l1.borrow_mut().push(format!("ai_clear({:#x})", c.gpr[4] as u32)));
        let l2 = log_emu.clone();
        r.stub(0x115fe8, move |c, _| l2.borrow_mut().push(format!("world_reset({:#x})", c.gpr[4] as u32)));
        call_runner(&mut r, 0x115dc0, &[0x0194_5678]);
        let mut host = LogHost::default();
        game_reset_world(&mut mem, &mut host, 0x0194_5678);
        assert_eq!(host.log, *log_emu.borrow());
    }

    // 2. Game_LayoutViewports (0x180350)
    for (n_vp, split_v, w, h) in [(0u32, 0u32, 640u32, 480u32), (1, 0, 640, 480), (2, 1, 641, 480), (2, 0, 640, 449)] {
        set32(&mut r, &mut mem, game_obj + 0x298, n_vp);
        set32(&mut r, &mut mem, game_obj + 0x29c, split_v);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x002f_0100, move |c, _| {
            l1.borrow_mut().push(format!("gfx_w({:#x},{:#x})", 0x002f_0100u32, c.gpr[4] as u32));
            c.gpr[2] = w as u128;
        });
        let l2 = log_emu.clone();
        r.stub(0x002f_0110, move |c, _| {
            l2.borrow_mut().push(format!("gfx_h({:#x},{:#x})", 0x002f_0110u32, c.gpr[4] as u32));
            c.gpr[2] = h as u128;
        });
        call_runner(&mut r, 0x180350, &[game_obj]);
        let mut host = LogHost {
            w_ret: w,
            h_ret: h,
            ..Default::default()
        };
        game_layout_viewports(&mut mem, &mut host, game_obj);
        assert_eq!(host.log, *log_emu.borrow());
        for off in [0x90u32, 0x94, 0x98, 0x9c, 0x110, 0x114, 0x118, 0x11c] {
            assert_eq!(mem.r32(game_obj + off), r_u32(&mut r.mem, game_obj + off));
        }
    }

    // 3. App_VSyncIntcHandler (0x182170)
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l = log_emu.clone();
        r.stub(0x002f_0130, move |c, _| {
            l.borrow_mut().push(format!("vsync({:#x},{:#x})", 0x002f_0130u32, c.gpr[4] as u32));
            // Clobber FPRs inside callback to prove save/restore
            c.fpr[0] = 0xdead_beef;
            c.fpr[31] = 0x1234_5678;
        });
        r.cpu.fpr[0] = 0x3f80_0000;
        r.cpu.fpr[31] = 0x4000_0000;
        let emu = call_runner(&mut r, 0x182170, &[0x42, 0x002f_0130]);
        assert_eq!(r.cpu.fpr[0], 0x3f80_0000);
        assert_eq!(r.cpu.fpr[31], 0x4000_0000);
        let mut host = LogHost::default();
        let rust = app_vsync_intc_handler(&mut mem, &mut host, 0x42, 0x002f_0130);
        assert_eq!(rust, emu);
        assert_eq!(host.log, *log_emu.borrow());
    }

    // 4. EffectsLoader_LoadTextures (0x1caef8)
    let out_arr = HEAP_BASE + 0x5000;
    for i in 0..38u32 {
        set32(&mut r, &mut mem, G_EFFECTS_TEX_TABLE + i * 0x0c + 8, 0x100 + i);
    }
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let cnt = Rc::new(RefCell::new(0u32));
        let l1 = log_emu.clone();
        r.stub(0x2c8018, move |c, _| {
            l1.borrow_mut().push(format!("load({:#x},{:#x})", c.gpr[4] as u32, c.gpr[5] as u32));
            c.gpr[2] = 0x0196_0000;
        });
        let l2 = log_emu.clone();
        let c2 = cnt.clone();
        r.stub(0x2c2528, move |c, _| {
            let mut n = c2.borrow_mut();
            *n += 1;
            let idx = *n;
            l2.borrow_mut().push(format!("find({:#x},{:#x})", c.gpr[4] as u32, c.gpr[5] as u32));
            c.gpr[2] = if idx % 3 == 0 { 0 } else { (0x0195_0000 + idx * 0x10) as u128 };
        });
        let l3 = log_emu.clone();
        r.stub(0x002f_0120, move |c, _| {
            let shp = c.gpr[5] as u32;
            l3.borrow_mut().push(format!(
                "v150({:#x},{:#x},{:#x},{:#x},{:#x})",
                0x002f_0120u32, c.gpr[4] as u32, shp, c.gpr[6] as u32, c.gpr[7] as u32
            ));
            c.gpr[2] = shp.wrapping_add(0x1000) as u128;
        });
        let l4 = log_emu.clone();
        r.stub(0x2ccfc0, move |c, _| l4.borrow_mut().push(format!("free({:#x})", c.gpr[4] as u32)));
        let emu = call_runner(&mut r, 0x1caef8, &[out_arr]);
        let mut host = LogHost {
            file_ret: 0x0196_0000,
            ..Default::default()
        };
        let rust = effects_loader_load_textures(&mut mem, &mut host, out_arr);
        assert_eq!(rust, emu);
        assert_eq!(host.log, *log_emu.borrow());
        for i in 0..38u32 {
            assert_eq!(mem.r32(out_arr + i * 4), r_u32(&mut r.mem, out_arr + i * 4));
        }
    }

    // 5. ScreenAnim_Delete (0x1f1128)
    for flags in [0u32, 1] {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x1f0e60, move |c, _| l1.borrow_mut().push(format!("track_del({:#x},{})", c.gpr[4] as u32, c.gpr[5] as u32)));
        let l2 = log_emu.clone();
        r.stub(0x114f80, move |c, _| l2.borrow_mut().push(format!("mem_del({:#x})", c.gpr[4] as u32)));
        call_runner(&mut r, 0x1f1128, &[HEAP_BASE + 0x6000, flags]);
        let mut host = LogHost::default();
        screen_anim_delete(&mut mem, &mut host, HEAP_BASE + 0x6000, flags);
        assert_eq!(host.log, *log_emu.borrow());
    }

    // 6. LoadScreen_AddStatBar (0x1f11c0) — ZERO STUBS
    let bar = HEAP_BASE + 0x7000;
    set32(&mut r, &mut mem, bar + 8, 1);
    set32(&mut r, &mut mem, bar + 0x10, 50);
    for (a1, a2, a3, a4, a5, a6) in [(10u32, 40u32, 123i32, 0xaa, 0xbb, 0xcc), (20, 85, -45, 0x11, 0x22, 0x33)] {
        r.cpu.gpr[4] = bar as u128;
        r.cpu.gpr[5] = a1 as u128;
        r.cpu.gpr[6] = a2 as u128;
        r.cpu.gpr[7] = a3 as i64 as u64 as u128;
        r.cpu.gpr[8] = a4 as u128;
        r.cpu.gpr[9] = a5 as u128;
        r.cpu.gpr[10] = a6 as u128;
        r.call(0x1f11c0).unwrap();
        let emu = r.cpu.gpr[2] as u32;
        let rust = load_screen_add_stat_bar(&mut mem, bar, a1, a2, a3, a4, a5, a6);
        assert_eq!(rust, emu);
        for off in (0..0x80u32).step_by(4) {
            assert_eq!(mem.r32(bar + off), r_u32(&mut r.mem, bar + off));
        }
    }

    // 7 & 8. App_SendVu0InitChain (0x2575b8) & Game_SendVu0InitChain (0x257630)
    for (fn_addr, is_app) in [(0x2575b8u32, true), (0x257630, false)] {
        set32(&mut r, &mut mem, D0_CHCR, 0);
        set32(&mut r, &mut mem, D0_TADR, 0);
        set32(&mut r, &mut mem, D0_QWC, 0x99);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l = log_emu.clone();
        r.stub(0x306a60, move |c, _| l.borrow_mut().push(format!("flush({})", c.gpr[4] as u32)));
        call_runner(&mut r, fn_addr, &[]);
        let mut host = LogHost::default();
        if is_app {
            app_send_vu0_init_chain(&mut mem, &mut host);
        } else {
            game_send_vu0_init_chain(&mut mem, &mut host);
        }
        assert_eq!(host.log, *log_emu.borrow());
        assert_eq!(mem.r32(D0_TADR), r_u32(&mut r.mem, D0_TADR));
        assert_eq!(mem.r32(D0_QWC), r_u32(&mut r.mem, D0_QWC));
        assert_eq!(mem.r32(D0_CHCR), r_u32(&mut r.mem, D0_CHCR));
    }

    // 9. Game_EmptyHook (0x259028)
    call_runner(&mut r, 0x259028, &[]);
    game_empty_hook();
}

#[test]
fn game_draw_frame_and_init_tables_match() {
    let Some(mut r) = make_runner() else { return };
    let mut mem = TestMem::new();

    // 10. Game_DrawFrame (0x1c72e8)
    let app = HEAP_BASE + 0x1000;
    let gfx = HEAP_BASE + 0x2000;
    let gfx_vt = HEAP_BASE + 0x3000;
    let game_ctx = HEAP_BASE + 0x4000;
    let riders_mgr = HEAP_BASE + 0x4400;
    let replay = HEAP_BASE + 0x4800;
    let hud = HEAP_BASE + 0x4c00;
    let this = HEAP_BASE + 0x5000;
    let cfg = HEAP_BASE + 0x5800;
    let overlay = HEAP_BASE + 0x5c00;
    let ov_vt = HEAP_BASE + 0x5d00;

    set32(&mut r, &mut mem, G_APP, app);
    set32(&mut r, &mut mem, app + 0x724, gfx);
    set32(&mut r, &mut mem, app + 0x730, game_ctx);
    set32(&mut r, &mut mem, game_ctx + 0x1c, riders_mgr);
    set32(&mut r, &mut mem, game_ctx + 0x38, hud);
    set32(&mut r, &mut mem, gfx + 0x10, gfx_vt);

    let vslots: [(u32, u32); 12] = [
        (0x58, 0x002f_0200),
        (0x60, 0x002f_0210),
        (0x80, 0x002f_0220),
        (0x98, 0x002f_0230),
        (0xa0, 0x002f_0240),
        (0xa8, 0x002f_0250),
        (0xb0, 0x002f_0260),
        (0xf0, 0x002f_0270),
        (0x1d0, 0x002f_0280),
        (0x1d8, 0x002f_0290),
        (0x1e0, 0x002f_02a0),
        (0x1f8, 0x002f_02b0),
    ];
    for &(off, addr) in &vslots {
        set16(&mut r, &mut mem, gfx_vt + off, 0);
        set32(&mut r, &mut mem, gfx_vt + off + 4, addr);
    }
    set16(&mut r, &mut mem, gfx_vt + 0x2c8, 0);
    set32(&mut r, &mut mem, gfx_vt + 0x2cc, 0x002f_02c0);

    set32(&mut r, &mut mem, overlay + 8, ov_vt);
    set16(&mut r, &mut mem, ov_vt + 0x18, 4u16);
    set32(&mut r, &mut mem, ov_vt + 0x1c, 0x002f_02d0);

    set32(&mut r, &mut mem, cfg + 0x60, 20000.0_f32.to_bits());
    set32(&mut r, &mut mem, cfg + 0x64, 15000.0_f32.to_bits());

    for (case_idx, (n_vp, in_rep, mode, ov_act, menu_act, has_ov, fade0, fade1)) in [
        (1u32, true, 0u32, 0u32, 1u32, true, 0.35_f32, 0.0_f32),
        (2, false, 0, 1, 0, false, 0.25, 1.5),
        (1, false, 1, 0, 0, false, -0.5, 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        set32(&mut r, &mut mem, app + 0x10, 102);
        set32(&mut r, &mut mem, this + 0x6c, 100);
        set32(&mut r, &mut mem, this + 0x70, (-1.0_f32).to_bits());
        set32(&mut r, &mut mem, this + 0x2c, cfg);
        set32(&mut r, &mut mem, this + 0x34, if has_ov { overlay } else { 0 });
        set32(&mut r, &mut mem, this + 0x298, n_vp);
        set32(&mut r, &mut mem, game_ctx + 0x40, if in_rep { replay } else { 0 });
        set32(&mut r, &mut mem, replay + 0x20, 3);
        set32(&mut r, &mut mem, riders_mgr + 0x1c, mode);
        // vp0 and vp1 fields
        set32(&mut r, &mut mem, this + 0x90 + 0x70, 60.0_f32.to_bits());
        set32(&mut r, &mut mem, this + 0x90 + 0x74, 10.0_f32.to_bits());
        set32(&mut r, &mut mem, this + 0x108, fade0.to_bits());
        set32(&mut r, &mut mem, this + 0x110 + 0x70, 55.0_f32.to_bits());
        set32(&mut r, &mut mem, this + 0x110 + 0x74, 12.0_f32.to_bits());
        set32(&mut r, &mut mem, this + 0x188, fade1.to_bits());

        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let d8_queue = Rc::new(RefCell::new(vec![11u32, 22, 33, 44]));
        macro_rules! st {
            ($addr:expr, $body:expr) => {{
                let l = log_emu.clone();
                r.stub($addr, move |c, _| {
                    let f: fn(&mut Vec<String>, &mut r5900::Cpu) = $body;
                    f(&mut l.borrow_mut(), c);
                });
            }};
        }
        st!(0x002f_0200, |l, c| { l.push(format!("gfx_w({:#x},{:#x})", 0x002f_0200u32, c.gpr[4] as u32)); c.gpr[2] = 640; });
        st!(0x002f_0210, |l, c| { l.push(format!("gfx_h({:#x},{:#x})", 0x002f_0210u32, c.gpr[4] as u32)); c.gpr[2] = 480; });
        st!(0x002f_0220, |l, c| l.push(format!("v80({:#x},{:#x})", 0x002f_0220u32, c.gpr[4] as u32)));
        st!(0x002f_0230, |l, c| l.push(format!("v98({:#x},{:#x},{:08x},{:08x},{:08x},{:08x})", 0x002f_0230u32, c.gpr[4] as u32, c.fpr[12], c.fpr[13], c.fpr[14], c.fpr[15])));
        st!(0x002f_0240, |l, c| l.push(format!("va0({:#x},{:#x},{:#x})", 0x002f_0240u32, c.gpr[4] as u32, c.gpr[5] as u32)));
        st!(0x002f_0250, |l, c| l.push(format!("va8({:#x},{:#x},{:08x},{:08x},{:08x})", 0x002f_0250u32, c.gpr[4] as u32, c.fpr[12], c.fpr[13], c.fpr[14])));
        st!(0x002f_0260, |l, c| l.push(format!("vb0({:#x},{:#x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x})", 0x002f_0260u32, c.gpr[4] as u32, c.fpr[12], c.fpr[13], c.fpr[14], c.fpr[15], c.fpr[16], c.fpr[17])));
        st!(0x002f_0270, |l, c| l.push(format!("vf0({:#x},{:#x},{:#x})", 0x002f_0270u32, c.gpr[4] as u32, c.gpr[5] as u32)));
        st!(0x002f_0280, |l, c| l.push(format!("v1d0({:#x},{:#x},{})", 0x002f_0280u32, c.gpr[4] as u32, c.gpr[5] as u32)));
        {
            let l = log_emu.clone();
            let q = d8_queue.clone();
            r.stub(0x002f_0290, move |c, _| {
                l.borrow_mut().push(format!("v1d8({:#x},{:#x})", 0x002f_0290u32, c.gpr[4] as u32));
                c.gpr[2] = q.borrow_mut().remove(0) as u128;
            });
        }
        st!(0x002f_02a0, |l, c| l.push(format!("v1e0({:#x},{:#x},{})", 0x002f_02a0u32, c.gpr[4] as u32, c.gpr[5] as u32)));
        st!(0x002f_02b0, |l, c| l.push(format!("v1f8({:#x},{:#x},{},{})", 0x002f_02b0u32, c.gpr[4] as u32, c.gpr[5] as u32, c.gpr[6] as u32)));
        st!(0x002f_02c0, |l, c| l.push(format!("v2c8({:#x},{:#x})", 0x002f_02c0u32, c.gpr[4] as u32)));
        st!(0x002f_02d0, |l, c| l.push(format!("ov18({:#x},{:#x})", 0x002f_02d0u32, c.gpr[4] as u32)));
        st!(0x1c7290, |l, c| l.push(format!("draw_lists({:#x})", c.gpr[4] as u32)));
        {
            let l = log_emu.clone();
            r.stub(0x1a77f8, move |c, _| {
                l.borrow_mut().push(format!("ov_any({:#x})", c.gpr[4] as u32));
                c.gpr[2] = ov_act as u128;
            });
        }
        st!(0x1e0fb8, |l, c| l.push(format!("set_fade({:#x},{:08x})", c.gpr[4] as u32, c.fpr[12])));
        {
            let l = log_emu.clone();
            r.stub(0x1895c8, move |c, _| {
                l.borrow_mut().push(format!("menu_act({:#x})", c.gpr[4] as u32));
                c.gpr[2] = menu_act as u128;
            });
        }
        st!(0x1897b0, |l, c| l.push(format!("menu_draw({:#x})", c.gpr[4] as u32)));

        call_runner(&mut r, 0x1c72e8, &[this]);
        let mut host = LogHost {
            w_ret: 640,
            h_ret: 480,
            v1d8_rets: vec![11, 22, 33, 44],
            overlay_active: ov_act,
            menu_active: menu_act,
            ..Default::default()
        };
        game_draw_frame(&mut mem, &mut host, this);
        assert_eq!(host.log, *log_emu.borrow(), "Game_DrawFrame case {case_idx}");
        assert_eq!(mem.r32(this + 0x6c), r_u32(&mut r.mem, this + 0x6c));
        assert_eq!(mem.r32(this + 0x70), r_u32(&mut r.mem, this + 0x70));
        assert_eq!(mem.r32(gfx + 0x640), r_u32(&mut r.mem, gfx + 0x640));
    }

    // 11. LoadScreen_InitSpriteTable (0x1f7f28) — ZERO STUBS
    let ls = HEAP_BASE + 0x20000;
    r.mem.write(ls, &vec![0xa5u8; 0x1620]);
    for off in (0..0x1620u32).step_by(4) {
        mem.w32(ls + off, 0xa5a5_a5a5);
    }
    call_runner(&mut r, 0x1f7f28, &[ls]);
    load_screen_init_sprite_table(&mut mem, ls);
    for off in (0..0x1620u32).step_by(4) {
        assert_eq!(mem.r32(ls + off), r_u32(&mut r.mem, ls + off), "LoadScreen_InitSpriteTable +{off:#x}");
    }

    // 12. Game_InitVenueTable (0x257dc0) — ZERO STUBS
    let vt = HEAP_BASE + 0x30000;
    r.mem.write(vt, &vec![0x5au8; 0x800]);
    for off in (0..0x800u32).step_by(4) {
        mem.w32(vt + off, 0x5a5a_5a5a);
    }
    call_runner(&mut r, 0x257dc0, &[vt]);
    game_init_venue_table(&mut mem, vt);
    for off in (0..0x800u32).step_by(4) {
        assert_eq!(mem.r32(vt + off), r_u32(&mut r.mem, vt + off), "Game_InitVenueTable +{off:#x}");
    }
}
