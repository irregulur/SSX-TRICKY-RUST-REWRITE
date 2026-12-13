//! Bit-for-bit runner tests for `X3w`: next 25 of 48 remaining `ported`
//! `boarder` functions (`0x11c6b0..0x128150`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::boarder_x3w_check::*;
use tricky_game::libsnd_dsp::SndMem;

const HEAP_BASE: u32 = 0x0190_0000;
const HEAP_LEN: usize = 0x0008_0000;

const BDR: u32 = 0x0191_0000;
const HOLDER: u32 = 0x0192_0000;
const STATS: u32 = 0x0192_1000;
const VTBL: u32 = 0x0192_2000;
const VCALL78_FN: u32 = 0x0192_2400;
const VCALL88_FN: u32 = 0x0192_2440;
const APP_OBJ: u32 = 0x0192_3000;
const GAME_OBJ: u32 = 0x0192_4000;
const TIMER_OBJ: u32 = 0x0192_4400;
const LESSON_OBJ: u32 = 0x0192_4800;
const HIT_INFO: u32 = 0x0192_5000;
const OUT_AXIS: u32 = 0x0192_5200;
const OUT_ANG: u32 = 0x0192_5240;
const VEC_TMP: u32 = 0x0192_5300;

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

fn setf(r: &mut Runner, mem: &mut TestMem, addr: u32, v: f32) {
    set32(r, mem, addr, v.to_bits());
}

fn setvec4(r: &mut Runner, mem: &mut TestMem, addr: u32, v: [f32; 4]) {
    for (i, &c) in v.iter().enumerate() {
        setf(r, mem, addr + (i as u32) * 4, c);
    }
}

fn assert_eq_words(r: &mut Runner, mem: &TestMem, addrs: &[u32], ctx: &str) {
    for &a in addrs {
        let got = mem.r32(a);
        let exp = r_u32(&mut r.mem, a);
        assert_eq!(got, exp, "{ctx} mismatch at {a:#x}: port={got:#x} ps2={exp:#x}");
    }
}

#[derive(Default, Clone)]
struct MockState {
    mult_ret: f32,
    tricky_ret: u32,
    finish_done_ret: u32,
    qrot_ret: [f32; 4],
    clip_ret: u32,
    clip_type_ret: u32,
}

struct LogHooks {
    log: Vec<String>,
    st: MockState,
}

impl LogHooks {
    fn new(st: MockState) -> Self {
        Self { log: Vec::new(), st }
    }
}

impl BoarderX3wHooks for LogHooks {
    fn dispatch_state_fn(&mut self, _mem: &mut dyn SndMem, target: u32, arg: u32) {
        self.log.push(format!("disp({target:#x},{arg:#x})"));
    }
    fn boarder_exit_control_state(&mut self, _mem: &mut dyn SndMem, holder: u32) {
        self.log.push(format!("exit_ctrl({holder:#x})"));
    }
    fn boarder_enter_control_state(&mut self, _mem: &mut dyn SndMem, holder: u32, prev: u32) {
        self.log.push(format!("enter_ctrl({holder:#x},{prev:#x})"));
    }
    fn boarder_change_control_state(&mut self, _mem: &mut dyn SndMem, holder: u32, state: u32) {
        self.log.push(format!("chg_ctrl({holder:#x},{state:#x})"));
    }
    fn boarder_change_motion_state(&mut self, _mem: &mut dyn SndMem, holder: u32, motion: u32) {
        self.log.push(format!("chg_mot({holder:#x},{motion:#x})"));
    }
    fn score_get_multiplier(&mut self, _mem: &mut dyn SndMem, sc: u32) -> f32 {
        self.log.push(format!("get_mult({sc:#x})"));
        self.st.mult_ret
    }
    fn boarder_is_tricky(&mut self, _mem: &mut dyn SndMem, bdr: u32) -> u32 {
        self.log.push(format!("is_tricky({bdr:#x})"));
        self.st.tricky_ret
    }
    fn sfx_on_wipeout(&mut self, _mem: &mut dyn SndMem, sfx: u32, bdr: u32, mult: f32) {
        self.log.push(format!("sfx_wo({sfx:#x},{bdr:#x},{:#x})", mult.to_bits()));
    }
    fn boarder_set_state(&mut self, _mem: &mut dyn SndMem, bdr: u32, state: u32) {
        self.log.push(format!("set_st({bdr:#x},{state:#x})"));
    }
    fn boarder_set_motion(&mut self, _mem: &mut dyn SndMem, bdr: u32, motion: u32) {
        self.log.push(format!("set_mot({bdr:#x},{motion:#x})"));
    }
    fn vcall_78(&mut self, _mem: &mut dyn SndMem, fp: u32, this: u32, a1: u32) {
        self.log.push(format!("vcall78({fp:#x},{this:#x},{a1:#x})"));
    }
    fn vcall_88(&mut self, _mem: &mut dyn SndMem, fp: u32, this: u32, f12: f32) {
        self.log.push(format!("vcall88({fp:#x},{this:#x},{:#x})", f12.to_bits()));
    }
    fn finish_line_control_is_done(&mut self, _mem: &mut dyn SndMem, ctrl: u32) -> u32 {
        self.log.push(format!("fin_done({ctrl:#x})"));
        self.st.finish_done_ret
    }
    fn hud_show_item(&mut self, _mem: &mut dyn SndMem, hud: u32, item: u32, player: u32) {
        self.log.push(format!("hud_show({hud:#x},{item:#x},{player:#x})"));
    }
    fn quat_rotate_vec_to_vec(&mut self, q: &mut [f32; 4], from: [f32; 4], to: [f32; 4]) {
        self.log.push(format!(
            "qrot([{:#x},{:#x},{:#x},{:#x}],[{:#x},{:#x},{:#x},{:#x}])",
            from[0].to_bits(), from[1].to_bits(), from[2].to_bits(), from[3].to_bits(),
            to[0].to_bits(), to[1].to_bits(), to[2].to_bits(), to[3].to_bits(),
        ));
        *q = self.st.qrot_ret;
    }
    fn score_crash(&mut self, _mem: &mut dyn SndMem, sc: u32, is_race: u32) {
        self.log.push(format!("sc_crash({sc:#x},{is_race:#x})"));
    }
    fn scoring_msg_knockdown(&mut self, _mem: &mut dyn SndMem, sc: u32) {
        self.log.push(format!("sc_kd({sc:#x})"));
    }
    fn boarder_add_meter(&mut self, _mem: &mut dyn SndMem, bdr: u32, amt: f32) {
        self.log.push(format!("add_meter({bdr:#x},{:#x})", amt.to_bits()));
    }
    fn coll_body_update_from_bones(&mut self, _mem: &mut dyn SndMem, cb: u32) {
        self.log.push(format!("cb_bones({cb:#x})"));
    }
    fn coll_body_get_sphere_bounds(&mut self, _mem: &mut dyn SndMem, cb: u32, out_box: u32) {
        self.log.push(format!("cb_bounds({cb:#x},{out_box:#x})"));
    }
    fn coll_body_translate(&mut self, _mem: &mut dyn SndMem, cb: u32, delta_ptr: u32) {
        self.log.push(format!("cb_trans({cb:#x},{delta_ptr:#x})"));
    }
    fn broadphase_move_box(&mut self, _mem: &mut dyn SndMem, bp: u32, proxy: u32) {
        self.log.push(format!("bp_move({bp:#x},{proxy:#x})"));
    }
    fn anim_ctl_get_clip(&mut self, _mem: &mut dyn SndMem, anim: u32, layer: u32) -> u32 {
        self.log.push(format!("get_clip({anim:#x},{layer:#x})"));
        self.st.clip_ret
    }
    fn anim_ctl_get_clip_type(&mut self, _mem: &mut dyn SndMem, anim: u32, layer: u32) -> u32 {
        self.log.push(format!("get_ctype({anim:#x},{layer:#x})"));
        self.st.clip_type_ret
    }
    fn anim_ctl_play_clip(
        &mut self,
        mem: &mut dyn SndMem,
        anim: u32,
        clip: u32,
        a2: u32,
        a3: u32,
    ) {
        let mask = mem.r32(anim.wrapping_add(0x1c));
        self.log
            .push(format!("play({anim:#x},{clip:#x},{a2:#x},{a3:#x},m={mask:#x})"));
    }
    fn speech_disappointed(&mut self, _mem: &mut dyn SndMem, sfx: u32, bdr: u32) {
        self.log.push(format!("sp_disapp({sfx:#x},{bdr:#x})"));
    }
    fn speech_celebrate(&mut self, _mem: &mut dyn SndMem, sfx: u32, bdr: u32, val: f32) {
        self.log.push(format!("sp_celeb({sfx:#x},{bdr:#x},{:#x})", val.to_bits()));
    }
}

fn read_vec4_runner(mem: &mut Mem, addr: u32) -> [u32; 4] {
    [
        r_u32(mem, addr),
        r_u32(mem, addr + 4),
        r_u32(mem, addr + 8),
        r_u32(mem, addr + 12),
    ]
}

fn make_runner(st: Rc<RefCell<MockState>>) -> Option<(Runner, Rc<RefCell<Vec<String>>>)> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    r.allow(0x102f50); // Vec4_Scale
    r.allow(0x102f80); // Vec3_Scale
    r.allow(0x10c120); // Vec4_Set
    r.allow(0x102e80); // Quat_Multiply
    let log: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    // Motion & control dispatch targets
    for &t in &[
        0x108368u32, 0x10aec8, 0x10b090, 0x10d680, 0x110290,
        0x108310, 0x109858, 0x10b068, 0x10c198, 0x110260,
        0x104388, 0x1033c0, 0x104178, 0x104688, 0x106140, 0x104780, 0x104790,
        0x104e38, 0x1055a8, 0x1075f0, 0x1029d0, 0x108190, 0x108280, 0x106a48,
        0x104190, 0x102fb0, 0x103eb8, 0x106600, 0x105d80, 0x105f48, 0x106228,
        0x104788, 0x1049f8, 0x1000b8, 0x105070, 0x106dc8, 0x100598, 0x108110,
        0x106500, 0x106a88,
    ] {
        let l = log.clone();
        r.hook(t, move |cpu, _| {
            l.borrow_mut().push(format!("disp({t:#x},{:#x})", cpu.gpr[4] as u32));
            true
        });
    }

    macro_rules! hook_void {
        ($addr:expr, $fmt:expr, $($idx:expr),*) => {{
            let l = log.clone();
            r.hook($addr, move |cpu, _| {
                l.borrow_mut().push(format!($fmt, $(cpu.gpr[$idx] as u32),*));
                true
            });
        }};
    }

    hook_void!(0x11c840, "exit_ctrl({:#x})", 4);
    hook_void!(0x11c8e8, "enter_ctrl({:#x},{:#x})", 4, 5);
    hook_void!(0x11c7d8, "chg_ctrl({:#x},{:#x})", 4, 5);
    hook_void!(0x11c648, "chg_mot({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x155410, move |cpu, _| {
            l.borrow_mut().push(format!("get_mult({:#x})", cpu.gpr[4] as u32));
            cpu.fpr[0] = s.borrow().mult_ret.to_bits();
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x11f430, move |cpu, _| {
            l.borrow_mut().push(format!("is_tricky({:#x})", cpu.gpr[4] as u32));
            cpu.gpr[2] = s.borrow().tricky_ret as u128;
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x2181e8, move |cpu, _| {
            l.borrow_mut().push(format!(
                "sfx_wo({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.fpr[12]
            ));
            true
        });
    }
    hook_void!(0x11f608, "set_st({:#x},{:#x})", 4, 5);
    hook_void!(0x11f610, "set_mot({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        r.hook(VCALL78_FN, move |cpu, _| {
            l.borrow_mut().push(format!(
                "vcall78({:#x},{:#x},{:#x})",
                VCALL78_FN, cpu.gpr[4] as u32, cpu.gpr[5] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(VCALL88_FN, move |cpu, _| {
            l.borrow_mut().push(format!(
                "vcall88({:#x},{:#x},{:#x})",
                VCALL88_FN, cpu.gpr[4] as u32, cpu.fpr[12]
            ));
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x1065c8, move |cpu, _| {
            l.borrow_mut().push(format!("fin_done({:#x})", cpu.gpr[4] as u32));
            cpu.gpr[2] = s.borrow().finish_done_ret as u128;
            true
        });
    }
    hook_void!(0x1a7848, "hud_show({:#x},{:#x},{:#x})", 4, 5, 6);
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x2508b8, move |cpu, mem| {
            let qptr = cpu.gpr[4] as u32;
            let from = read_vec4_runner(mem, cpu.gpr[5] as u32);
            let to = read_vec4_runner(mem, cpu.gpr[6] as u32);
            l.borrow_mut().push(format!(
                "qrot([{:#x},{:#x},{:#x},{:#x}],[{:#x},{:#x},{:#x},{:#x}])",
                from[0], from[1], from[2], from[3], to[0], to[1], to[2], to[3]
            ));
            let qr = s.borrow().qrot_ret;
            for (i, &c) in qr.iter().enumerate() {
                mem.write_u32(qptr + (i as u32) * 4, c.to_bits());
            }
            true
        });
    }
    r.hook(0x250fd0, move |cpu, _| {
        let x = f32::from_bits(cpu.fpr[12]);
        cpu.fpr[0] = x.asin().to_bits();
        true
    });
    r.hook(0x250d60, move |cpu, _| {
        let x = f32::from_bits(cpu.fpr[12]);
        cpu.fpr[0] = x.sin().to_bits();
        true
    });
    r.hook(0x250c10, move |cpu, mem| {
        let x = f32::from_bits(cpu.fpr[12]);
        let sp = cpu.gpr[4] as u32;
        let cp = cpu.gpr[5] as u32;
        mem.write_u32(sp, x.sin().to_bits());
        mem.write_u32(cp, x.cos().to_bits());
        true
    });
    r.hook(0x2510f8, move |cpu, _| {
        let x = f32::from_bits(cpu.fpr[12]);
        cpu.fpr[0] = x.atan().to_bits();
        true
    });

    hook_void!(0x156de0, "sc_crash({:#x},{:#x})", 4, 5);
    hook_void!(0x155d98, "sc_kd({:#x})", 4);
    {
        let l = log.clone();
        r.hook(0x11b018, move |cpu, _| {
            l.borrow_mut()
                .push(format!("add_meter({:#x},{:#x})", cpu.gpr[4] as u32, cpu.fpr[12]));
            true
        });
    }
    hook_void!(0x2361b0, "cb_bones({:#x})", 4);
    hook_void!(0x236758, "cb_bounds({:#x},{:#x})", 4, 5);
    hook_void!(0x236448, "cb_trans({:#x},{:#x})", 4, 5);
    hook_void!(0x14fe68, "bp_move({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x15fdd0, move |cpu, _| {
            l.borrow_mut()
                .push(format!("get_clip({:#x},{:#x})", cpu.gpr[4] as u32, cpu.gpr[5] as u32));
            cpu.gpr[2] = s.borrow().clip_ret as u128;
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x15eec0, move |cpu, _| {
            l.borrow_mut()
                .push(format!("get_ctype({:#x},{:#x})", cpu.gpr[4] as u32, cpu.gpr[5] as u32));
            cpu.gpr[2] = s.borrow().clip_type_ret as u128;
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x15fcf8, move |cpu, mem| {
            let anim = cpu.gpr[4] as u32;
            let mask = r_u32(mem, anim.wrapping_add(0x1c));
            l.borrow_mut().push(format!(
                "play({anim:#x},{:#x},{:#x},{:#x},m={mask:#x})",
                cpu.gpr[5] as u32, cpu.gpr[6] as u32, cpu.gpr[7] as u32
            ));
            true
        });
    }
    hook_void!(0x235468, "sp_disapp({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        r.hook(0x235298, move |cpu, _| {
            l.borrow_mut().push(format!(
                "sp_celeb({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.fpr[12]
            ));
            true
        });
    }

    Some((r, log))
}

fn call_u(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.gpr[4 + i] = a as u128;
    }
    r.call(addr).expect("runner call failed");
    r.cpu.gpr[2] as u32
}

#[test]
fn x3w_state_dispatch_and_scoring() {
    let st = Rc::new(RefCell::new(MockState::default()));
    let Some((mut r, log)) = make_runner(st.clone()) else {
        return;
    };
    let mut mem = TestMem::new();
    set32(&mut r, &mut mem, HOLDER, BDR);
    set32(&mut r, &mut mem, BDR + 0x5ae0, HOLDER);
    set32(&mut r, &mut mem, G_SFX_SYS, 0x0195_3333);
    set32(&mut r, &mut mem, G_APP, APP_OBJ);
    set32(&mut r, &mut mem, APP_OBJ + 0x730, GAME_OBJ);
    set32(&mut r, &mut mem, GAME_OBJ + 0x1c, TIMER_OBJ);
    set32(&mut r, &mut mem, GAME_OBJ + 0x30, 0x0195_4444);
    set32(&mut r, &mut mem, GAME_OBJ + 0x38, 0x0195_5555);

    // 1 & 2. Boarder_ExitMotionState 0x11c6b0 & Boarder_EnterMotionState 0x11c710 (all 0..=7)
    for m in 0..=7u32 {
        set32(&mut r, &mut mem, BDR + 0x424, m);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11c6b0, &[HOLDER]);
        boarder_exit_motion_state(&mut mem, &mut h, HOLDER);
        assert_eq!(h.log, *log.borrow(), "ExitMotionState({m})");

        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11c710, &[HOLDER]);
        boarder_enter_motion_state(&mut mem, &mut h, HOLDER);
        assert_eq!(h.log, *log.borrow(), "EnterMotionState({m})");
    }

    // 3, 4, 5. Boarder_ExitControlState 0x11c840 & EnterControlState 0x11c8e8 (all 0..=0x17) + ChangeControlState 0x11c7d8
    for cs in 0..=0x17u32 {
        set32(&mut r, &mut mem, BDR + 0x428, cs);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11c840, &[HOLDER]);
        boarder_exit_control_state(&mut mem, &mut h, HOLDER);
        assert_eq!(h.log, *log.borrow(), "ExitControlState({cs:#x})");

        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11c8e8, &[HOLDER]);
        boarder_enter_control_state(&mut mem, &mut h, HOLDER);
        assert_eq!(h.log, *log.borrow(), "EnterControlState({cs:#x})");
    }
    // ChangeControlState calls exit/enter hooks directly; test via separate runner or check same/diff
    {
        // Note: in `make_runner`, 0x11c840 and 0x11c8e8 are hooked, so calling 0x11c7d8 directly needs unhooked 0x11c7d8.
        // We already hooked 0x11c7d8 for SetState; test SetState/SetMotion first, then test ChangeControlState with a dedicated runner!
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11f608, &[BDR, 0x0c]);
        boarder_set_state(&mut mem, &mut h, BDR, 0x0c);
        assert_eq!(h.log, *log.borrow(), "Boarder_SetState");

        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11f610, &[BDR, 3]);
        boarder_set_motion(&mut mem, &mut h, BDR, 3);
        assert_eq!(h.log, *log.borrow(), "Boarder_SetMotion");
    }

    // 6. Boarder_GetSpeedStat 0x11d7b0
    set32(&mut r, &mut mem, BDR + 0x464, STATS);
    for &(b12, b1e, boost) in &[(0u8, 100u8, 0.0f32), (128, 200, 0.5), (255, 255, 1.0)] {
        set8(&mut r, &mut mem, STATS + 0x12, b12);
        set8(&mut r, &mut mem, STATS + 0x1e, b1e);
        setf(&mut r, &mut mem, BDR + 0x130, boost);
        call_u(&mut r, 0x11d7b0, &[BDR]);
        let ps2 = r.cpu.fpr[0];
        let port = boarder_get_speed_stat(&mem, BDR).to_bits();
        assert_eq!(port, ps2, "GetSpeedStat({b12},{b1e},{boost}): port={port:#x} ps2={ps2:#x}");
    }

    // 7. Boarder_Wipeout 0x11d830
    set32(&mut r, &mut mem, BDR, VTBL);
    set16(&mut r, &mut mem, VTBL + 0x78, 4);
    set32(&mut r, &mut mem, VTBL + 0x7c, VCALL78_FN);
    set16(&mut r, &mut mem, VTBL + 0x88, 8);
    set32(&mut r, &mut mem, VTBL + 0x8c, VCALL88_FN);
    for off in (0..0x34u32).step_by(4) {
        set32(&mut r, &mut mem, HIT_INFO + off, 0x3f80_0000 + off);
    }
    setvec4(&mut r, &mut mem, HIT_INFO + 0x20, [3.0, 4.0, 0.0, 0.0]);
    for &(mult, f24, tricky, f1c) in &[
        (0.0f32, 1.0f32, 0u32, 0.9f32),
        (2.0, 0.0, 0, 0.9),
        (2.0, 1.0, 1, 0.9),
        (2.0, 1.0, 0, 0.9),
        (2.0, 1.0, 0, 0.2),
    ] {
        st.borrow_mut().mult_ret = mult;
        st.borrow_mut().tricky_ret = tricky;
        setf(&mut r, &mut mem, BDR + 0x24, f24);
        setf(&mut r, &mut mem, BDR + 0x1c, f1c);
        set32(&mut r, &mut mem, BDR + 0x5820 + 0x44, 0);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11d830, &[BDR, HIT_INFO]);
        boarder_wipeout(&mut mem, &mut h, BDR, HIT_INFO);
        assert_eq!(h.log, *log.borrow(), "Wipeout({mult},{f24},{tricky},{f1c}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[BDR + 0x1c, BDR + 0x24, BDR + 0x5820 + 0x44, HOLDER + 0x510, HOLDER + 0x540],
            "Wipeout mem",
        );
    }

    // 8. Boarder_IsFinishedAndStopped 0x11d998
    for &(f418, f428, done) in &[(-1i32, 6u32, 1u32), (100, 3, 1), (100, 6, 0), (100, 6, 7)] {
        set32(&mut r, &mut mem, BDR + 0x418, f418 as u32);
        set32(&mut r, &mut mem, BDR + 0x428, f428);
        st.borrow_mut().finish_done_ret = done;
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        let ps2 = call_u(&mut r, 0x11d998, &[BDR]);
        let port = boarder_is_finished_and_stopped(&mut mem, &mut h, BDR);
        assert_eq!(port, ps2, "IsFinishedAndStopped({f418},{f428},{done})");
        assert_eq!(h.log, *log.borrow());
    }

    // 9. Boarder_Finish 0x11da40
    for &(f418, mode, t14, pidx, g34, lesson_ptr, lstate) in &[
        (50i32, 0u32, 12.34f32, 0i32, 0u32, 0u32, 0i32),
        (-1, 3, 0.0, -1, 0, 0, 0),
        (-1, 5, 0.0, 0, 1, 0, 0),
        (-1, 0, 45.67, 1, 0, LESSON_OBJ, 5),
        (-1, 0, 45.67, 1, 0, LESSON_OBJ, 10),
        (-1, 0, 45.67, 0, 0, 0, 0),
    ] {
        set32(&mut r, &mut mem, BDR + 0x418, f418 as u32);
        set32(&mut r, &mut mem, BDR + 0x582c, 0);
        set32(&mut r, &mut mem, G_CAREER_EVENT_MODE, mode);
        setf(&mut r, &mut mem, TIMER_OBJ + 0x14, t14);
        set32(&mut r, &mut mem, BDR + 0x38, pidx as u32);
        set32(&mut r, &mut mem, GAME_OBJ + 0x34, g34);
        set32(&mut r, &mut mem, GAME_OBJ + 0x40, lesson_ptr);
        set32(&mut r, &mut mem, LESSON_OBJ + 0x20, lstate as u32);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11da40, &[BDR]);
        boarder_finish(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "Boarder_Finish log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x418, BDR + 0x582c], "Boarder_Finish mem");
    }

    // 10-16. ScoreCrash, ScoreKnockdown, EaseRecord_Init, AirPredict_ClearLandTime, AccumulateImpact, UpdateBroadphase, Translate
    for mode in [0u32, 1] {
        set32(&mut r, &mut mem, G_CAREER_EVENT_MODE, mode);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11e988, &[BDR]);
        boarder_score_crash(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "ScoreCrash({mode})");
    }

    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x11e9a0, &[BDR]);
    boarder_score_knockdown(&mut mem, &mut h, BDR);
    assert_eq!(h.log, *log.borrow(), "ScoreKnockdown");

    r.cpu.fpr[12] = 3.25f32.to_bits();
    set32(&mut r, &mut mem, VEC_TMP + 4, 99);
    call_u(&mut r, 0x1230e0, &[VEC_TMP]);
    ease_record_init(&mut mem, VEC_TMP, 3.25);
    assert_eq_words(&mut r, &mem, &[VEC_TMP, VEC_TMP + 4, VEC_TMP + 8], "EaseRecord_Init");

    set32(&mut r, &mut mem, VEC_TMP + 0x44, 0x4200_0000);
    call_u(&mut r, 0x123f00, &[VEC_TMP]);
    air_predict_clear_land_time(&mut mem, VEC_TMP);
    assert_eq_words(&mut r, &mem, &[VEC_TMP + 0x44], "AirPredict_ClearLandTime");

    for (n, prev) in [([0.0f32, 1.0, 0.0, 0.0], [0.0, 0.5, 0.0, 0.0]), ([0.0, -1.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0])] {
        setvec4(&mut r, &mut mem, VEC_TMP, n);
        setvec4(&mut r, &mut mem, BDR + 0x2f0, prev);
        setf(&mut r, &mut mem, BDR + 0x2e4, 2.5);
        call_u(&mut r, 0x125c48, &[BDR, VEC_TMP]);
        boarder_accumulate_impact(&mut mem, BDR, VEC_TMP);
        assert_eq_words(&mut r, &mem, &[BDR + 0x2e4, BDR + 0x2f0, BDR + 0x2f4, BDR + 0x2f8], "AccumulateImpact");
    }

    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x126748, &[BDR]);
    boarder_update_broadphase(&mut mem, &mut h, BDR);
    assert_eq!(h.log, *log.borrow(), "UpdateBroadphase");

    setvec4(&mut r, &mut mem, VEC_TMP, [1.0, -2.0, 3.0, 0.0]);
    setvec4(&mut r, &mut mem, BDR + 0x2a0, [0.0, 1.0, 0.0, 0.0]);
    for mot in [1u32, 2] {
        set32(&mut r, &mut mem, BDR + 0x424, mot);
        setvec4(&mut r, &mut mem, BDR + 0x6e0, [10.0, 20.0, 30.0, 1.0]);
        setvec4(&mut r, &mut mem, BDR + 0x6f0, [40.0, 50.0, 60.0, 1.0]);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x1267a0, &[BDR, VEC_TMP]);
        boarder_translate(&mut mem, &mut h, BDR, VEC_TMP);
        assert_eq!(h.log, *log.borrow(), "Translate({mot}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[BDR + 0x6e0, BDR + 0x6e4, BDR + 0x6e8, BDR + 0x6f0, BDR + 0x6f4, BDR + 0x6f8],
            "Translate mem",
        );
    }
}

#[test]
fn x3w_change_control_state_and_landing_align() {
    let st = Rc::new(RefCell::new(MockState::default()));
    let Some((mut r, log)) = make_runner(st.clone()) else {
        return;
    };
    let mut mem = TestMem::new();

    // Unhook 0x11c7d8? Runner hooks can't be removed, so use a fresh Runner for Boarder_ChangeControlState 0x11c7d8
    {
        let Some(mut r2) = Runner::from_env() else { return };
        r2.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
        let log2: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let l = log2.clone();
            r2.hook(0x11c840, move |cpu, _| {
                l.borrow_mut().push(format!("exit_ctrl({:#x})", cpu.gpr[4] as u32));
                true
            });
        }
        {
            let l = log2.clone();
            r2.hook(0x11c8e8, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "enter_ctrl({:#x},{:#x})",
                    cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
                true
            });
        }
        set32(&mut r2, &mut mem, HOLDER, BDR);
        set32(&mut r2, &mut mem, BDR + 0x428, 3);
        for new_st in [3u32, 0x0c] {
            log2.borrow_mut().clear();
            let mut h = LogHooks::new(st.borrow().clone());
            call_u(&mut r2, 0x11c7d8, &[HOLDER, new_st]);
            boarder_change_control_state(&mut mem, &mut h, HOLDER, new_st);
            assert_eq!(h.log, *log2.borrow(), "ChangeControlState({new_st}) log");
            assert_eq_words(&mut r2, &mem, &[BDR + 0x428], "ChangeControlState mem");
        }
    }

    // SpinControl_CalcLandingAlign 0x11db00
    // 1) early exit for surf_type 6 and 10
    for stype in [6u32, 10] {
        set32(&mut r, &mut mem, BDR + 0x57f0, stype);
        set32(&mut r, &mut mem, OUT_ANG, 0x1234_5678);
        call_u(&mut r, 0x11db00, &[BDR, OUT_AXIS, OUT_ANG]);
        let mut h = LogHooks::new(st.borrow().clone());
        spin_control_calc_landing_align(&mut mem, &mut h, BDR, OUT_AXIS, OUT_ANG);
        assert_eq_words(&mut r, &mem, &[OUT_ANG], "CalcLandingAlign early");
    }

    // 2) full paths: char_type 2 (skier) and 0 (boarder), sin_a > eps (dot >= 0 & dot < 0) and sin_a <= eps (aligned & anti-aligned)
    set32(&mut r, &mut mem, BDR + 0x57f0, 0);
    setvec4(&mut r, &mut mem, BDR + 0x57e0, [0.1, 0.2, 0.9, 0.0]);
    for &(ct, qrot, fwd, bq) in &[
        (2u32, [0.98f32, 0.1, -0.1, 0.1], [0.6f32, 0.8, 0.0, 0.0], [0.9f32, 0.2, 0.3, 0.2]),
        (0, [0.98, 0.1, -0.1, 0.1], [0.6, 0.8, 0.0, 0.0], [0.9, 0.2, 0.3, 0.2]),
        (0, [0.98, 0.1, -0.1, 0.1], [0.6, -0.8, 0.0, 0.0], [-0.8, 0.3, 0.4, 0.3]),
        (0, [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.7, 0.0, 0.0, 0.7]),
        (0, [1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.7, 0.0, 0.0, 0.7]),
    ] {
        set32(&mut r, &mut mem, BDR + 0x420, ct);
        setvec4(&mut r, &mut mem, BDR + 0x180, fwd);
        setvec4(&mut r, &mut mem, BDR + 0x170, bq);
        st.borrow_mut().qrot_ret = qrot;
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11db00, &[BDR, OUT_AXIS, OUT_ANG]);
        spin_control_calc_landing_align(&mut mem, &mut h, BDR, OUT_AXIS, OUT_ANG);
        assert_eq!(h.log, *log.borrow(), "CalcLandingAlign(ct={ct},fwd={fwd:?}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[OUT_ANG, OUT_AXIS, OUT_AXIS + 4, OUT_AXIS + 8, OUT_AXIS + 12],
            &format!("CalcLandingAlign(ct={ct},fwd={fwd:?}) mem"),
        );
    }
}

#[test]
fn x3w_anim_clips_and_emotions() {
    let st = Rc::new(RefCell::new(MockState::default()));
    let Some((mut r, log)) = make_runner(st.clone()) else {
        return;
    };
    let mut mem = TestMem::new();
    set32(&mut r, &mut mem, G_SFX_SYS, 0x0195_3333);
    set32(&mut r, &mut mem, G_APP, APP_OBJ);
    set32(&mut r, &mut mem, APP_OBJ + 0x730, GAME_OBJ);
    set32(&mut r, &mut mem, GAME_OBJ + 0x1c, TIMER_OBJ);
    set32(&mut r, &mut mem, BDR + 0x44d8, 1);
    set32(&mut r, &mut mem, BDR + 0x79c + 0x394 + 0x3b4, 2);

    // Takeoff_PlayLaunchClip 0x126fc0
    for clip in [0x218u32, 0x219, 0x21a, 0x21b, 0x21c, 0x21d, 0x21e, 0x21f, 0x220, 0x230, 0x262, 0x263, 0x264, 0x265, 0x266, 0x267, 0x268, 0x269, 0x26a, 0x26b, 0x26c, 0x26d, 0x26e] {
        st.borrow_mut().clip_ret = clip;
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x126fc0, &[BDR]);
        takeoff_play_launch_clip(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "Takeoff_PlayLaunchClip({clip:#x})");
    }

    // Boarder_PlayTakeoffClip 0x127298
    for mode in [0u32, 3, 4] {
        set32(&mut r, &mut mem, BDR + 0x1dc, mode);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x127298, &[BDR]);
        boarder_play_takeoff_clip(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "Boarder_PlayTakeoffClip({mode})");
    }

    // Boarder_UpdateLeanAnim 0x127918
    for &(ctype, stance, side, fwd) in &[
        (0u32, 0u32, 0.0f32, 0.0f32),
        (0x15, 0, 1.0, 0.0),
        (8, 0, 0.1, 1.0),
        (8, 0, 0.1, -1.0),
        (8, 0, 1.0, 0.0),
        (8, 1, 1.0, 0.0),
        (8, 0, -1.0, 0.0),
        (8, 1, -1.0, 0.0),
        (8, 0, 0.5, -0.5),
        (8, 0, -0.5, -0.5),
    ] {
        st.borrow_mut().clip_type_ret = ctype;
        set32(&mut r, &mut mem, BDR + 0x1b4, stance);
        r.cpu.fpr[12] = side.to_bits();
        r.cpu.fpr[13] = fwd.to_bits();
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x127918, &[BDR]);
        boarder_update_lean_anim(&mut mem, &mut h, BDR, side, fwd);
        assert_eq!(h.log, *log.borrow(), "UpdateLeanAnim({ctype},{stance},{side},{fwd}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x1e0, BDR + 0x46c0 + 0x1c], "UpdateLeanAnim mem");
    }

    // Boarder_PlayWindUpMasked 0x127d08
    for ctype in [0u32, 8] {
        st.borrow_mut().clip_type_ret = ctype;
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x127d08, &[BDR]);
        boarder_play_wind_up_masked(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "PlayWindUpMasked({ctype})");
        assert_eq_words(&mut r, &mem, &[BDR + 0x46c0 + 0x1c], "PlayWindUpMasked mem");
    }

    // Boarder_PlayDisappointed 0x127e80
    set32(&mut r, &mut mem, TIMER_OBJ + 0x18, 500);
    for &(tick, ctype, clip, st428) in &[
        (-1i32, 8u32, 0x1ffu32, 3u32),
        (400, 0, 0x1ff, 3),
        (400, 8, 0x100, 3),
        (400, 8, 0x1ff, 3),
        (400, 8, 0x2ef, 6),
        (100, 8, 0x1ff, 3), // elapsed 400 >= 0x168
    ] {
        set32(&mut r, &mut mem, BDR + 0x30, tick as u32);
        st.borrow_mut().clip_type_ret = ctype;
        st.borrow_mut().clip_ret = clip;
        set32(&mut r, &mut mem, BDR + 0x428, st428);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x127e80, &[BDR]);
        boarder_play_disappointed(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "PlayDisappointed({tick},{ctype},{clip:#x},{st428}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x30, BDR + 0x46c0 + 0x1c], "PlayDisappointed mem");
    }

    // Boarder_PlayCelebrate 0x128150
    setf(&mut r, &mut mem, BDR + 0x34, 0.85);
    for &(tick, ctype) in &[(-1i32, 8u32), (400, 0), (400, 8), (100, 8)] {
        set32(&mut r, &mut mem, BDR + 0x2c, tick as u32);
        st.borrow_mut().clip_type_ret = ctype;
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x128150, &[BDR]);
        boarder_play_celebrate(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "PlayCelebrate({tick},{ctype}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x2c, BDR + 0x46c0 + 0x1c], "PlayCelebrate mem");
    }
}
