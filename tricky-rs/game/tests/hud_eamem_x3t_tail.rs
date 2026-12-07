//! Bit-for-bit runner tests for `X3t`: all 3 remaining `ported` `lib-eamem`
//! functions (`0x2ced00..0x2cf648`) and all 8 remaining `ported` `hud`
//! functions (`0x14eee8..0x1fccc8`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::hud_eamem_x3t_check::*;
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
}

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    Some(r)
}

fn r_u8(m: &mut Mem, addr: u32) -> u8 {
    let mut b = [0u8; 1];
    m.read(addr, &mut b).unwrap();
    b[0]
}

fn r_u16(m: &mut Mem, addr: u32) -> u16 {
    let mut b = [0u8; 2];
    m.read(addr, &mut b).unwrap();
    u16::from_le_bytes(b)
}

fn r_u32(m: &mut Mem, addr: u32) -> u32 {
    let mut b = [0u8; 4];
    m.read(addr, &mut b).unwrap();
    u32::from_le_bytes(b)
}

fn set8(r: &mut Runner, mem: &mut TestMem, addr: u32, v: u8) {
    r.mem.write(addr, &[v]);
    mem.w8(addr, v);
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
    poll_tick_bump: u32,
    next_alloc: u32,
    alloc_ptrs: Vec<u32>,
    career_profiles: u32,
    prev_z_ret: u32,
}

impl HudEamemHost for LogHost {
    fn call_poll_task(&mut self, mem: &mut dyn SndMem, fn_ptr: u32, arg: u32, delta: u32) -> u32 {
        self.log
            .push(format!("poll({fn_ptr:#x},{arg:#x},{delta:#x})"));
        if self.poll_tick_bump != 0 {
            let cur = mem.r32(G_SYS_TICK);
            mem.w32(G_SYS_TICK, cur.wrapping_add(self.poll_tick_bump));
        }
        (fn_ptr & 0xff) | 0x100
    }
    fn get_thread_id(&mut self) -> u32 {
        self.log.push("get_tid()".into());
        0x2a
    }
    fn change_thread_priority(&mut self, tid: u32, prio: u32) {
        self.log.push(format!("chg_prio({tid:#x},{prio:#x})"));
    }
    fn rec_mutex_create(&mut self) -> u32 {
        self.log.push("rec_mutex()".into());
        0x0195_1234
    }
    fn add_intc_handler(&mut self, cause: u32, handler: u32, next: u32) -> u32 {
        self.log
            .push(format!("add_intc({cause:#x},{handler:#x},{next:#x})"));
        0x77
    }
    fn enable_intc(&mut self, cause: u32) {
        self.log.push(format!("enable_intc({cause:#x})"));
    }
    fn sys_add_exit_handler(&mut self, handler: u32) {
        self.log.push(format!("add_exit({handler:#x})"));
    }

    fn file_load_alloc(&mut self, path: u32, flags: u32) -> u32 {
        let p = self.alloc_ptrs.get(self.next_alloc as usize).copied().unwrap_or(0);
        self.next_alloc += 1;
        self.log
            .push(format!("file_load({path:#x},{flags:#x})={p:#x}"));
        p
    }
    fn font_parse_glyphs(&mut self, font: u32, buf: u32, adv: u32, y_add: u32) {
        self.log
            .push(format!("parse_glyphs({font:#x},{buf:#x},{adv:#x},{y_add:#x})"));
    }
    fn mem_free(&mut self, ptr: u32) {
        self.log.push(format!("mem_free({ptr:#x})"));
    }
    fn eamem_alloc(&mut self, name: u32, size: u32, flags: u32) -> u32 {
        let p = self.alloc_ptrs.get(self.next_alloc as usize).copied().unwrap_or(0);
        self.next_alloc += 1;
        self.log
            .push(format!("eamem_alloc({name:#x},{size:#x},{flags:#x})={p:#x}"));
        p
    }
    fn eamem_set(&mut self, mem: &mut dyn SndMem, dst: u32, val: u32, len: u32) {
        self.log
            .push(format!("eamem_set({dst:#x},{val:#x},{len:#x})"));
        if dst != 0 {
            let b = val as u8;
            for i in 0..len {
                mem.w8(dst.wrapping_add(i), b);
            }
        }
    }

    fn rend_upload_font_tex(
        &mut self,
        fn_ptr: u32,
        this: u32,
        pix: u32,
        name: u32,
        w: u32,
        h: u32,
        a5: u32,
        a6: u32,
        a7: u32,
        pal: u32,
        sp8: u32,
    ) -> u32 {
        self.log.push(format!(
            "upload_font({fn_ptr:#x},{this:#x},{pix:#x},{name:#x},{w},{h},{a5},{a6},{a7},{pal:#x},{sp8})"
        ));
        0x55aa_0011
    }
    fn rend_vf_u32(&mut self, fn_ptr: u32, this: u32, a1: u32) {
        self.log.push(format!("vf1({fn_ptr:#x},{this:#x},{a1:#x})"));
    }
    fn rend_vf_u32_u32(&mut self, fn_ptr: u32, this: u32, a1: u32, a2: u32) {
        self.log
            .push(format!("vf2({fn_ptr:#x},{this:#x},{a1:#x},{a2:#x})"));
    }
    fn rend_vf_get_u32(&mut self, fn_ptr: u32, this: u32) -> u32 {
        self.log
            .push(format!("vf0({fn_ptr:#x},{this:#x})={:#x}", self.prev_z_ret));
        self.prev_z_ret
    }
    fn rend_draw_string(
        &mut self,
        fn_ptr: u32,
        this: u32,
        font: u32,
        text: u32,
        drawer: u32,
        f: [u32; 7],
    ) {
        self.log.push(format!(
            "draw_str({fn_ptr:#x},{this:#x},{font:#x},{text:#x},{drawer:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x})",
            f[0], f[1], f[2], f[3], f[4], f[5], f[6]
        ));
    }

    fn draw_filled_rect(&mut self, drawer: u32, x: u32, y: u32, w: u32, h: u32) {
        self.log
            .push(format!("rect({drawer:#x},{x:#x},{y:#x},{w:#x},{h:#x})"));
    }
    fn career_count_profiles(&mut self, career: u32) -> u32 {
        self.log
            .push(format!("career({career:#x})={}", self.career_profiles));
        self.career_profiles
    }
    fn sprintf_f64(&mut self, fmt: u32, val_bits: u64) {
        self.log.push(format!("sprintf({fmt:#x},{val_bits:#x})"));
    }
    fn strcat(&mut self, src: u32) {
        self.log.push(format!("strcat({src:#x})"));
    }
    fn font_print_ascii_shadowed_right(&mut self, font: u32, scale: u32, x: u32, y: u32) {
        self.log
            .push(format!("print_right({font:#x},{scale:#x},{x:#x},{y:#x})"));
    }
    fn font_printf_shadowed(&mut self, font: u32, scale: u32, x: u32, y: u32) {
        self.log
            .push(format!("printf_shad({font:#x},{scale:#x},{x:#x},{y:#x})"));
    }
    fn loc_get_string(&mut self, loc: u32, id: u32) -> u32 {
        let ret = 0x0196_0000 + id;
        self.log.push(format!("loc({loc:#x},{id:#x})={ret:#x}"));
        ret
    }
    fn font_print_shadowed_centered(&mut self, font: u32, s: u32, scale: u32, x: u32, y: u32) {
        self.log.push(format!(
            "print_ctr({font:#x},{s:#x},{scale:#x},{x:#x},{y:#x})"
        ));
    }
    fn hud_draw_sprite(
        &mut self,
        hud: u32,
        idx: u32,
        flags: u32,
        x: u32,
        y: u32,
        sx: u32,
        sy: u32,
    ) {
        self.log.push(format!(
            "hud_spr({hud:#x},{idx:#x},{flags:#x},{x:#x},{y:#x},{sx:#x},{sy:#x})"
        ));
    }

    fn submit_gradient_quad(
        &mut self,
        rotated: bool,
        drawer: u32,
        c0: [u32; 4],
        c1: [u32; 4],
        c2: [u32; 4],
        c3: [u32; 4],
        g: [u32; 8],
    ) {
        self.log.push(format!(
            "quad(rot={rotated},{drawer:#x},{c0:x?},{c1:x?},{c2:x?},{c3:x?},{g:x?})"
        ));
    }
}

#[test]
fn lib_eamem_3_match_original() {
    let Some(mut r) = make_runner() else { return };

    // 1. Sys_RunPollTasks 0x2ced00
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        let poll_fn1 = 0x002f_0010u32;
        let poll_fn2 = 0x002f_0020u32;
        for &pf in &[poll_fn1, poll_fn2] {
            let l = rlog.clone();
            r.stub(pf, move |cpu, mem| {
                let a0 = cpu.gpr[4] as u32;
                let a1 = cpu.gpr[5] as u32;
                l.borrow_mut().push(format!("poll({pf:#x},{a0:#x},{a1:#x})"));
                let cur = r_u32(mem, G_SYS_TICK);
                mem.write_u32(G_SYS_TICK, cur.wrapping_add(3));
                cpu.gpr[2] = ((pf & 0xff) | 0x100) as u128;
            });
        }

        // Case A: same tick -> early return 0
        let mut mem = TestMem::new();
        let mut host = LogHost {
            poll_tick_bump: 3,
            ..Default::default()
        };
        set32(&mut r, &mut mem, G_POLL_LAST_TICK, 100);
        set32(&mut r, &mut mem, G_SYS_TICK, 100);
        let rv = call_runner(&mut r, 0x2ced00, &[0x1234]);
        let pv = sys_run_poll_tasks(&mut mem, &mut host, 0x1234);
        assert_eq!(rv, pv);
        assert_eq!(*rlog.borrow(), host.log);

        // Case B: tick advanced, mix of empty, future, busy, and ready slots
        rlog.borrow_mut().clear();
        host.log.clear();
        set32(&mut r, &mut mem, G_POLL_LAST_TICK, 100);
        set32(&mut r, &mut mem, G_SYS_TICK, 150);
        for i in 0..16u32 {
            let b = G_POLL_TASKS + (i << 4);
            for o in (0..16).step_by(4) {
                set32(&mut r, &mut mem, b + o, 0);
            }
        }
        // Slot 0: ready
        set32(&mut r, &mut mem, G_POLL_TASKS, poll_fn1);
        set32(&mut r, &mut mem, G_POLL_TASKS + 4, 10);
        set32(&mut r, &mut mem, G_POLL_TASKS + 8, 140);
        set32(&mut r, &mut mem, G_POLL_TASKS + 12, 0);
        // Slot 1: future (next=200 > 150)
        set32(&mut r, &mut mem, G_POLL_TASKS + 16, poll_fn2);
        set32(&mut r, &mut mem, G_POLL_TASKS + 20, 10);
        set32(&mut r, &mut mem, G_POLL_TASKS + 24, 200);
        set32(&mut r, &mut mem, G_POLL_TASKS + 28, 0);
        // Slot 2: busy
        set32(&mut r, &mut mem, G_POLL_TASKS + 32, poll_fn2);
        set32(&mut r, &mut mem, G_POLL_TASKS + 36, 10);
        set32(&mut r, &mut mem, G_POLL_TASKS + 40, 100);
        set32(&mut r, &mut mem, G_POLL_TASKS + 44, 1);
        // Slot 5: ready (sees bumped tick 153)
        set32(&mut r, &mut mem, G_POLL_TASKS + 80, poll_fn2);
        set32(&mut r, &mut mem, G_POLL_TASKS + 84, 25);
        set32(&mut r, &mut mem, G_POLL_TASKS + 88, 153);
        set32(&mut r, &mut mem, G_POLL_TASKS + 92, 0);

        let rv = call_runner(&mut r, 0x2ced00, &[0xabcd]);
        let pv = sys_run_poll_tasks(&mut mem, &mut host, 0xabcd);
        assert_eq!(rv, pv);
        assert_eq!(*rlog.borrow(), host.log);
        assert_eq!(r_u32(&mut r.mem, G_POLL_LAST_TICK), mem.r32(G_POLL_LAST_TICK));
        for i in 0..16u32 {
            let b = G_POLL_TASKS + (i << 4);
            for o in (0..16).step_by(4) {
                assert_eq!(r_u32(&mut r.mem, b + o), mem.r32(b + o));
            }
        }
    }

    // 2. Sys_InitMainThread 0x2ceec0
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let l = rlog.clone();
            r.stub(0x3066d0, move |cpu, _| {
                l.borrow_mut().push("get_tid()".into());
                cpu.gpr[2] = 0x2a;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x306670, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "chg_prio({:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x2cf468, move |cpu, _| {
                l.borrow_mut().push("rec_mutex()".into());
                cpu.gpr[2] = 0x0195_1234;
            });
        }
        let mut mem = TestMem::new();
        let mut host = LogHost::default();
        set32(&mut r, &mut mem, G_MAIN_THREAD_ID, 0);
        set32(&mut r, &mut mem, G_MAIN_MUTEX, 0);
        call_runner(&mut r, 0x2ceec0, &[]);
        sys_init_main_thread(&mut mem, &mut host);
        assert_eq!(*rlog.borrow(), host.log);
        assert_eq!(r_u32(&mut r.mem, G_MAIN_THREAD_ID), mem.r32(G_MAIN_THREAD_ID));
        assert_eq!(r_u32(&mut r.mem, G_MAIN_MUTEX), mem.r32(G_MAIN_MUTEX));
    }

    // 3. Timer_Init 0x2cf648
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let l = rlog.clone();
            r.stub(0x3064c0, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "add_intc({:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
                ));
                cpu.gpr[2] = 0x77;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x307270, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("enable_intc({:#x})", cpu.gpr[4] as u32));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x2ce9d0, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("add_exit({:#x})", cpu.gpr[4] as u32));
            });
        }

        for &(init_id, hz) in &[(0u32, 0i32), (0, 60), (0, 195), (0, 196), (0, 1000), (0, 3150), (0, 10000), (5, 1000)] {
            rlog.borrow_mut().clear();
            let mut mem = TestMem::new();
            let mut host = LogHost::default();
            set32(&mut r, &mut mem, G_TIMER_INTC_ID, init_id);
            set16(&mut r, &mut mem, G_TIMER_COMP, 0x1234);
            set32(&mut r, &mut mem, G_TIMER_RATE, 0x5678);
            set32(&mut r, &mut mem, T1_COUNT, 0xaaaa);
            set32(&mut r, &mut mem, T1_MODE, 0xbbbb);
            set32(&mut r, &mut mem, T1_COMP, 0xcccc);

            let rv = call_runner(&mut r, 0x2cf648, &[hz as u32]);
            let pv = timer_init(&mut mem, &mut host, hz);
            assert_eq!(rv, pv, "Timer_Init({init_id}, {hz}) ret");
            assert_eq!(*rlog.borrow(), host.log, "Timer_Init({init_id}, {hz}) log");
            assert_eq!(r_u32(&mut r.mem, G_TIMER_INTC_ID), mem.r32(G_TIMER_INTC_ID));
            assert_eq!(r_u16(&mut r.mem, G_TIMER_COMP), mem.r16(G_TIMER_COMP));
            assert_eq!(r_u32(&mut r.mem, G_TIMER_RATE), mem.r32(G_TIMER_RATE));
            assert_eq!(r_u32(&mut r.mem, T1_COUNT), mem.r32(T1_COUNT));
            assert_eq!(r_u32(&mut r.mem, T1_MODE), mem.r32(T1_MODE));
            assert_eq!(r_u32(&mut r.mem, T1_COMP), mem.r32(T1_COMP));
        }
    }
}

#[test]
fn hud_font_and_score_delta_match_original() {
    let Some(mut r) = make_runner() else { return };

    // 4. Font_SetColorV 0x14eee8
    {
        let mut mem = TestMem::new();
        let dst = HEAP_BASE + 0x100;
        let src = HEAP_BASE + 0x200;
        for (i, &w) in [0x3f80_0000u32, 0x3f00_0000, 0x3e80_0000, 0x3f4c_cccd]
            .iter()
            .enumerate()
        {
            set32(&mut r, &mut mem, src + 4 * i as u32, w);
            set32(&mut r, &mut mem, dst + 4 * i as u32, 0);
        }
        call_runner(&mut r, 0x14eee8, &[dst, src]);
        font_set_color_v(&mut mem, dst, src);
        for i in 0..4u32 {
            assert_eq!(r_u32(&mut r.mem, dst + 4 * i), mem.r32(dst + 4 * i));
        }
    }

    // 5. Font_ParseSfn 0x19c858
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        let r_buf = Rc::new(RefCell::new(0u32));
        {
            let l = rlog.clone();
            let b = r_buf.clone();
            r.stub(0x2c8018, move |cpu, _| {
                let p = *b.borrow();
                l.borrow_mut().push(format!(
                    "file_load({:#x},{:#x})={p:#x}",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
                cpu.gpr[2] = p as u128;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x19c910, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "parse_glyphs({:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32,
                    cpu.gpr[5] as u32,
                    cpu.gpr[6] as u32,
                    cpu.gpr[7] as u32
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x14a040, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("mem_free({:#x})", cpu.gpr[4] as u32));
            });
        }
        for &(alloc_flag, buf) in &[(0u32, 0u32), (0, HEAP_BASE + 0x500), (1, HEAP_BASE + 0x600)] {
            rlog.borrow_mut().clear();
            *r_buf.borrow_mut() = buf;
            let mut mem = TestMem::new();
            let mut host = LogHost {
                alloc_ptrs: vec![buf],
                ..Default::default()
            };
            let font = HEAP_BASE + 0x300;
            for o in (0..0x40).step_by(4) {
                set32(&mut r, &mut mem, font + o, 0xdead_beef);
            }
            call_runner(&mut r, 0x19c858, &[font, HEAP_BASE + 0x400, alloc_flag]);
            font_parse_sfn(&mut mem, &mut host, font, HEAP_BASE + 0x400, alloc_flag);
            assert_eq!(*rlog.borrow(), host.log);
            for o in (0..0x40).step_by(4) {
                assert_eq!(r_u32(&mut r.mem, font + o), mem.r32(font + o));
            }
        }
    }

    // 6. Font_BuildTexture 0x19cca8
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        let alloc_idx = Rc::new(RefCell::new(0usize));
        let pix_buf = HEAP_BASE + 0x4000;
        let pal_buf = HEAP_BASE + 0x8000;
        let allocs = [pix_buf, pal_buf];
        let vf_upload = 0x002f_0100u32;
        {
            let l = rlog.clone();
            let idx = alloc_idx.clone();
            r.stub(0x2ccf70, move |cpu, _| {
                let i = *idx.borrow();
                *idx.borrow_mut() = i + 1;
                let p = allocs[i];
                l.borrow_mut().push(format!(
                    "eamem_alloc({:#x},{:#x},{:#x})={p:#x}",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
                ));
                cpu.gpr[2] = p as u128;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x2cc808, move |cpu, mem| {
                let dst = cpu.gpr[4] as u32;
                let val = cpu.gpr[5] as u32;
                let len = cpu.gpr[6] as u32;
                l.borrow_mut()
                    .push(format!("eamem_set({dst:#x},{val:#x},{len:#x})"));
                if dst != 0 {
                    mem.write(dst, &vec![val as u8; len as usize]);
                }
            });
        }
        {
            let l = rlog.clone();
            r.stub(vf_upload, move |cpu, mem| {
                let sp = cpu.gpr[29] as u32;
                let pal = r_u32(mem, sp);
                let sp8 = r_u32(mem, sp + 8);
                l.borrow_mut().push(format!(
                    "upload_font({vf_upload:#x},{:#x},{:#x},{:#x},{},{},{},{},{},{pal:#x},{sp8})",
                    cpu.gpr[4] as u32,
                    cpu.gpr[5] as u32,
                    cpu.gpr[6] as u32,
                    cpu.gpr[7] as u32,
                    cpu.gpr[8] as u32,
                    cpu.gpr[9] as u32,
                    cpu.gpr[10] as u32,
                    cpu.gpr[11] as u32,
                ));
                cpu.gpr[2] = 0x55aa_0011;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x14a040, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("mem_free({:#x})", cpu.gpr[4] as u32));
            });
        }

        let app = HEAP_BASE + 0x1000;
        let rend = HEAP_BASE + 0x1800;
        let vt = HEAP_BASE + 0x1c00;
        let font = HEAP_BASE + 0x2000;
        let shp = HEAP_BASE + 0x2400;

        for &(alloc_flag, w, h) in &[(0u32, 16u16, 12u16), (1, 32, 8)] {
            rlog.borrow_mut().clear();
            *alloc_idx.borrow_mut() = 0;
            let mut mem = TestMem::new();
            let mut host = LogHost {
                alloc_ptrs: vec![pix_buf, pal_buf],
                ..Default::default()
            };
            set32(&mut r, &mut mem, G_APP, app);
            set32(&mut r, &mut mem, app + 0x724, rend);
            set32(&mut r, &mut mem, rend + 0x10, vt);
            set16(&mut r, &mut mem, vt + 0x158, 4);
            set32(&mut r, &mut mem, vt + 0x15c, vf_upload);
            set32(&mut r, &mut mem, font, alloc_flag);
            set32(&mut r, &mut mem, font + 0x30, 0);
            set32(&mut r, &mut mem, font + 0x34, 0);
            set32(&mut r, &mut mem, font + 0x38, 0);
            set16(&mut r, &mut mem, shp + 4, w);
            set16(&mut r, &mut mem, shp + 6, h);
            for i in 0..((w as u32 / 2) * h as u32) {
                set8(&mut r, &mut mem, shp + 0x10 + i, ((i * 37 + 11) & 0xff) as u8);
            }

            call_runner(&mut r, 0x19cca8, &[font, shp]);
            font_build_texture(&mut mem, &mut host, font, shp);

            assert_eq!(*rlog.borrow(), host.log);
            assert_eq!(r_u32(&mut r.mem, font + 0x30), mem.r32(font + 0x30));
            assert_eq!(r_u32(&mut r.mem, font + 0x34), mem.r32(font + 0x34));
            assert_eq!(r_u32(&mut r.mem, font + 0x38), mem.r32(font + 0x38));
            let dim = mem.r32(font + 0x30);
            for i in 0..(dim * dim) {
                assert_eq!(r_u8(&mut r.mem, pix_buf + i), mem.r8(pix_buf + i), "pix[{i}]");
            }
            for i in 0..64u32 {
                assert_eq!(r_u8(&mut r.mem, pal_buf + i), mem.r8(pal_buf + i), "pal[{i}]");
            }
        }
    }

    // 7 & 8. Font_DrawStringRaw 0x19cf70 & Font_DrawStringA 0x19d0c0
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        let vf_1e0 = 0x002f_0200u32;
        let vf_1f8 = 0x002f_0210u32;
        let vf_1f0 = 0x002f_0220u32;
        let vf_248 = 0x002f_0230u32;
        let vf_250 = 0x002f_0240u32;
        {
            let l = rlog.clone();
            r.stub(vf_1e0, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "vf1({vf_1e0:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
            });
        }
        for &vf in &[vf_1f8, vf_1f0] {
            let l = rlog.clone();
            r.stub(vf, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "vf2({vf:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
                ));
            });
        }
        for &vf in &[vf_248, vf_250] {
            let l = rlog.clone();
            r.stub(vf, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "draw_str({vf:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32,
                    cpu.gpr[5] as u32,
                    cpu.gpr[6] as u32,
                    cpu.gpr[7] as u32,
                    cpu.fpr[12],
                    cpu.fpr[13],
                    cpu.fpr[14],
                    cpu.fpr[15],
                    cpu.fpr[16],
                    cpu.fpr[17],
                    cpu.fpr[18],
                ));
            });
        }

        let app = HEAP_BASE + 0x1000;
        let rend = HEAP_BASE + 0x1800;
        let vt = HEAP_BASE + 0x1c00;
        let font = HEAP_BASE + 0x2000;
        let text = HEAP_BASE + 0x2100;
        let mut mem = TestMem::new();
        set32(&mut r, &mut mem, G_APP, app);
        set32(&mut r, &mut mem, app + 0x724, rend);
        set32(&mut r, &mut mem, rend + 0x10, vt);
        set16(&mut r, &mut mem, vt + 0x1e0, 0);
        set32(&mut r, &mut mem, vt + 0x1e4, vf_1e0);
        set16(&mut r, &mut mem, vt + 0x1f8, 4);
        set32(&mut r, &mut mem, vt + 0x1fc, vf_1f8);
        set16(&mut r, &mut mem, vt + 0x1f0, 8);
        set32(&mut r, &mut mem, vt + 0x1f4, vf_1f0);
        set16(&mut r, &mut mem, vt + 0x248, 0xc);
        set32(&mut r, &mut mem, vt + 0x24c, vf_248);
        set16(&mut r, &mut mem, vt + 0x250, 0x10);
        set32(&mut r, &mut mem, vt + 0x254, vf_250);

        set32(&mut r, &mut mem, font + 0x10, (-3i32) as u32);
        set32(&mut r, &mut mem, font + 0x14, 5u32);
        set32(&mut r, &mut mem, font + 0x18, 1.25f32.to_bits());
        set32(&mut r, &mut mem, font + 0x1c, 0.75f32.to_bits());
        set32(&mut r, &mut mem, font + 0x20, 2.5f32.to_bits());
        set32(&mut r, &mut mem, font + 0x24, (-1.5f32).to_bits());
        set32(&mut r, &mut mem, font + 0x30, 256);
        set32(&mut r, &mut mem, font + 0x34, 128);
        set32(&mut r, &mut mem, font + 0x38, 0x777);
        set32(&mut r, &mut mem, G_DRAWER + 0x10, 0.5f32.to_bits());

        for &(addr, is_a) in &[(0x19cf70u32, false), (0x19d0c0, true)] {
            rlog.borrow_mut().clear();
            let mut host = LogHost::default();
            r.cpu.gpr[4] = font as u128;
            r.cpu.gpr[5] = text as u128;
            r.cpu.fpr[12] = 100.0f32.to_bits();
            r.cpu.fpr[13] = 200.0f32.to_bits();
            r.cpu.fpr[14] = 0.8f32.to_bits();
            r.call(addr).unwrap();
            if is_a {
                font_draw_string_a(&mut mem, &mut host, font, text, 100.0, 200.0, 0.8);
            } else {
                font_draw_string_raw(&mut mem, &mut host, font, text, 100.0, 200.0, 0.8);
            }
            assert_eq!(*rlog.borrow(), host.log, "addr={addr:#x}");
        }
    }

    // 9. HUD_DrawScoreDelta 0x1a91c8
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        let career_ret = Rc::new(RefCell::new(0u32));
        let vf_1d8 = 0x002f_0300u32;
        let vf_1f0 = 0x002f_0310u32;
        let vf_1d0 = 0x002f_0320u32;
        {
            let l = rlog.clone();
            r.stub(vf_1d8, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("vf0({vf_1d8:#x},{:#x})=0x22", cpu.gpr[4] as u32));
                cpu.gpr[2] = 0x22;
            });
        }
        {
            let l = rlog.clone();
            r.stub(vf_1f0, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "vf2({vf_1f0:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(vf_1d0, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "vf1({vf_1d0:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x19b108, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "rect({:#x},{:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.fpr[12], cpu.fpr[13], cpu.fpr[14], cpu.fpr[15]
                ));
            });
        }
        {
            let l = rlog.clone();
            let c = career_ret.clone();
            r.stub(0x164288, move |cpu, _| {
                let v = *c.borrow();
                l.borrow_mut()
                    .push(format!("career({:#x})={v}", cpu.gpr[4] as u32));
                cpu.gpr[2] = v as u128;
            });
        }
        {
            r.stub(0x2f7aa8, move |cpu, _| {
                cpu.gpr[2] = (f32::from_bits(cpu.fpr[12]) as f64).to_bits() as u128;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x2fca28, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "sprintf({:#x},{:#x})",
                    cpu.gpr[5] as u32, cpu.gpr[6] as u64
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x2fcd4c, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("strcat({:#x})", cpu.gpr[5] as u32));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x19d800, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "print_right({:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.fpr[12], cpu.fpr[13], cpu.fpr[14]
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x19d3f0, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "printf_shad({:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.fpr[12], cpu.fpr[13], cpu.fpr[14]
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x2c5160, move |cpu, _| {
                let id = cpu.gpr[5] as u32;
                let ret = 0x0196_0000 + id;
                l.borrow_mut()
                    .push(format!("loc({:#x},{id:#x})={ret:#x}", cpu.gpr[4] as u32));
                cpu.gpr[2] = ret as u128;
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x19d770, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "print_ctr({:#x},{:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32,
                    cpu.gpr[5] as u32,
                    cpu.fpr[12],
                    cpu.fpr[13],
                    cpu.fpr[14]
                ));
            });
        }
        {
            let l = rlog.clone();
            r.stub(0x1c0068, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "hud_spr({:#x},{:#x},{:#x},{:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32,
                    cpu.gpr[5] as u32,
                    cpu.gpr[6] as u32,
                    cpu.fpr[12],
                    cpu.fpr[13],
                    cpu.fpr[14],
                    cpu.fpr[15]
                ));
            });
        }

        let app = HEAP_BASE + 0x1000;
        let rend = HEAP_BASE + 0x1800;
        let vt = HEAP_BASE + 0x1c00;
        let hud = HEAP_BASE + 0x2200;
        let font = HEAP_BASE + 0x2300;
        let loc = HEAP_BASE + 0x2400;

        for &(profiles, old_v, new_v) in &[
            (1u32, 10.0f32, 15.0f32),
            (1, 50.0, 30.0),
            (1, 70.0, 70.0),
            (2, 60.0, 95.0),
        ] {
            rlog.borrow_mut().clear();
            *career_ret.borrow_mut() = profiles;
            let mut mem = TestMem::new();
            let mut host = LogHost {
                career_profiles: profiles,
                prev_z_ret: 0x22,
                ..Default::default()
            };
            set32(&mut r, &mut mem, G_APP, app);
            set32(&mut r, &mut mem, app + 0x50, loc);
            set32(&mut r, &mut mem, app + 0x724, rend);
            set32(&mut r, &mut mem, rend + 0x10, vt);
            set16(&mut r, &mut mem, vt + 0x1d8, 0);
            set32(&mut r, &mut mem, vt + 0x1dc, vf_1d8);
            set16(&mut r, &mut mem, vt + 0x1f0, 4);
            set32(&mut r, &mut mem, vt + 0x1f4, vf_1f0);
            set16(&mut r, &mut mem, vt + 0x1d0, 8);
            set32(&mut r, &mut mem, vt + 0x1d4, vf_1d0);
            set32(&mut r, &mut mem, hud + 4, font);
            for i in 0..4u32 {
                set32(&mut r, &mut mem, G_DRAWER + 4 * i, 0);
            }

            r.cpu.gpr[4] = hud as u128;
            r.cpu.fpr[12] = 120.0f32.to_bits();
            r.cpu.fpr[13] = 240.0f32.to_bits();
            r.cpu.fpr[14] = old_v.to_bits();
            r.cpu.fpr[15] = new_v.to_bits();
            r.cpu.fpr[16] = 4.5f32.to_bits();
            r.call(0x1a91c8).unwrap();

            hud_draw_score_delta(&mut mem, &mut host, hud, 120.0, 240.0, old_v, new_v, 4.5);

            assert_eq!(*rlog.borrow(), host.log, "score_delta({profiles},{old_v},{new_v})");
            for i in 0..4u32 {
                assert_eq!(r_u32(&mut r.mem, G_DRAWER + 4 * i), mem.r32(G_DRAWER + 4 * i));
            }
        }
    }
}

#[test]
fn hud_sprite_init_and_tiled_gradient_match_original() {
    let Some(mut r) = make_runner() else { return };

    // 10. SpriteSet_InitFrontEndRects 0x1f1580
    {
        const SET_SIZE: u32 = 0x1700;
        for &(base, seed) in &[
            (HEAP_BASE + 0x10000, 0xa55a_3c3cu32),
            (HEAP_BASE + 0x14000, 0x1357_9bdfu32),
        ] {
            let mut mem = TestMem::new();
            for off in (0..SET_SIZE).step_by(4) {
                set32(&mut r, &mut mem, base + off, seed ^ off.wrapping_mul(0x9e37_79b9));
            }
            call_runner(&mut r, 0x1f1580, &[base]);
            sprite_set_init_front_end_rects(&mut mem, base);
            for off in (0..SET_SIZE).step_by(4) {
                assert_eq!(
                    r_u32(&mut r.mem, base + off),
                    mem.r32(base + off),
                    "SpriteSet_InitFrontEndRects mismatch at base={base:#x} +{off:#x}"
                );
            }
        }
    }

    // 11. Sprite_DrawTiledGradient 0x1fccc8
    {
        let rlog = Rc::new(RefCell::new(Vec::<String>::new()));
        let vf_1f0 = 0x002f_0400u32;
        {
            let l = rlog.clone();
            r.stub(vf_1f0, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "vf2({vf_1f0:#x},{:#x},{:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
                ));
            });
        }
        for &(addr, rot) in &[(0x19b4d8u32, false), (0x19bf90, true)] {
            let l = rlog.clone();
            r.stub(addr, move |cpu, mem| {
                let mut rd = |p: u32| [r_u32(mem, p), r_u32(mem, p + 4), r_u32(mem, p + 8), r_u32(mem, p + 12)];
                let c0 = rd(cpu.gpr[5] as u32);
                let c1 = rd(cpu.gpr[6] as u32);
                let c2 = rd(cpu.gpr[7] as u32);
                let c3 = rd(cpu.gpr[8] as u32);
                let g = [
                    cpu.fpr[12],
                    cpu.fpr[13],
                    cpu.fpr[14],
                    cpu.fpr[15],
                    cpu.fpr[16],
                    cpu.fpr[17],
                    cpu.fpr[18],
                    cpu.fpr[19],
                ];
                l.borrow_mut().push(format!(
                    "quad(rot={rot},{:#x},{c0:x?},{c1:x?},{c2:x?},{c3:x?},{g:x?})",
                    cpu.gpr[4] as u32
                ));
            });
        }

        let app = HEAP_BASE + 0x1000;
        let rend = HEAP_BASE + 0x1800;
        let vt = HEAP_BASE + 0x1c00;
        let spr = HEAP_BASE + 0x2000;
        let c00 = HEAP_BASE + 0x2100;
        let c10 = HEAP_BASE + 0x2110;
        let c01 = HEAP_BASE + 0x2120;
        let c11 = HEAP_BASE + 0x2130;

        let cases: &[(u32, f32, f32, f32, f32, f32, f32)] = &[
            (0x00, 10.0, 20.0, 100.0, 80.0, 0.0, 2.0),     // early return tiles_x <= 0
            (0x00, 10.0, 20.0, 100.0, 80.0, 2.0, -1.0),    // early return tiles_y <= 0
            (0x00, 10.0, 20.0, 100.0, 80.0, 2.0, 2.0),     // exact integer grid
            (0x00, 10.0, 20.0, 100.0, 80.0, 2.5, 1.5),     // fractional both, unrotated
            (0x10, 10.0, 20.0, 100.0, 80.0, 2.5, 1.5),     // fractional both, rotated
            (0x03, 50.0, 60.0, 90.0, 45.0, 0.75, 0.5),     // sub-1 tiles, flip H+V
            (0x7f, 100.0, 120.0, 64.0, 32.0, 1.25, 0.6),   // all flags set (flip+rot+align)
        ];

        for &(flags, x, y, w, h, tx, ty) in cases {
            rlog.borrow_mut().clear();
            let mut mem = TestMem::new();
            let mut host = LogHost::default();
            set32(&mut r, &mut mem, G_APP, app);
            set32(&mut r, &mut mem, app + 0x724, rend);
            set32(&mut r, &mut mem, rend + 0x10, vt);
            set16(&mut r, &mut mem, vt + 0x1f0, 4);
            set32(&mut r, &mut mem, vt + 0x1f4, vf_1f0);

            set32(&mut r, &mut mem, spr, 0x3344);
            set32(&mut r, &mut mem, spr + 0xc, 0.1f32.to_bits());
            set32(&mut r, &mut mem, spr + 0x10, 0.2f32.to_bits());
            set32(&mut r, &mut mem, spr + 0x14, 0.8f32.to_bits());
            set32(&mut r, &mut mem, spr + 0x18, 0.9f32.to_bits());

            let cols = [
                (c00, [1.0f32, 0.1, 0.2, 0.3]),
                (c10, [0.9, 0.8, 0.2, 0.4]),
                (c01, [0.8, 0.3, 0.9, 0.5]),
                (c11, [0.7, 0.4, 0.5, 1.0]),
            ];
            for (ptr, vals) in cols {
                for (i, v) in vals.iter().enumerate() {
                    set32(&mut r, &mut mem, ptr + 4 * i as u32, v.to_bits());
                }
            }

            r.cpu.gpr[4] = spr as u128;
            r.cpu.gpr[5] = flags as u128;
            r.cpu.gpr[6] = c00 as u128;
            r.cpu.gpr[7] = c10 as u128;
            r.cpu.gpr[8] = c01 as u128;
            r.cpu.gpr[9] = c11 as u128;
            r.cpu.fpr[12] = x.to_bits();
            r.cpu.fpr[13] = y.to_bits();
            r.cpu.fpr[14] = w.to_bits();
            r.cpu.fpr[15] = h.to_bits();
            r.cpu.fpr[16] = tx.to_bits();
            r.cpu.fpr[17] = ty.to_bits();
            r.call(0x1fccc8).unwrap();

            sprite_draw_tiled_gradient(
                &mut mem, &mut host, spr, flags, c00, c10, c01, c11, x, y, w, h, tx, ty,
            );
            assert_eq!(
                *rlog.borrow(),
                host.log,
                "Sprite_DrawTiledGradient(flags={flags:#x}, tx={tx}, ty={ty})"
            );
        }
    }
}
