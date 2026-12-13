//! Bit-for-bit runner tests for `X3u`: first 25 of 98 remaining `ported`
//! `boarder` functions (`0x1000b8..0x108110`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::boarder_x3u_check::*;
use tricky_game::libsnd_dsp::SndMem;

const HEAP_BASE: u32 = 0x0190_0000;
const HEAP_LEN: usize = 0x0008_0000;

const BDR: u32 = 0x0191_0000;
const CTRL: u32 = 0x0192_0000;
const STATS: u32 = 0x0192_1000;
const VTBL: u32 = 0x0192_2000;
const VCALL_FN: u32 = 0x0192_2400;
const APP_OBJ: u32 = 0x0192_3000;
const GAME_OBJ: u32 = 0x0192_4000;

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

#[derive(Default)]
struct LogHooks {
    log: Vec<String>,
    clip_ret: u32,
}

impl BoarderX3uHooks for LogHooks {
    fn boarder_update_boost(&mut self, _mem: &mut dyn SndMem, bdr: u32, a1: u32, a2: u32) {
        self.log.push(format!("boost({bdr:#x},{a1:#x},{a2:#x})"));
    }
    fn boarder_rotate_about_axis(&mut self, _mem: &mut dyn SndMem, bdr: u32, axis: u32, angle: f32) {
        self.log.push(format!("rot({bdr:#x},{axis:#x},{:#x})", angle.to_bits()));
    }
    fn boarder_set_brake_target(&mut self, _mem: &mut dyn SndMem, bdr: u32, target: f32) {
        self.log.push(format!("brake({bdr:#x},{:#x})", target.to_bits()));
    }
    fn anim_ctl_get_clip(&mut self, _mem: &mut dyn SndMem, anim: u32, layer: u32) -> u32 {
        self.log.push(format!("get_clip({anim:#x},{layer:#x})"));
        self.clip_ret
    }
    fn anim_ctl_play_clip(
        &mut self,
        _mem: &mut dyn SndMem,
        anim: u32,
        clip: u32,
        a2: u32,
        a3: u32,
    ) {
        self.log.push(format!("play({anim:#x},{clip:#x},{a2:#x},{a3:#x})"));
    }
    fn anim_ctl_blend_out_all(&mut self, _mem: &mut dyn SndMem, anim: u32) {
        self.log.push(format!("blend_out({anim:#x})"));
    }
    fn anim_ctl_turn_all_layers(&mut self, _mem: &mut dyn SndMem, anim: u32, angle: f32) {
        self.log.push(format!("turn({anim:#x},{:#x})", angle.to_bits()));
    }
    fn anim_ctl_set_all_layers_stance(&mut self, _mem: &mut dyn SndMem, anim: u32, stance: u32) {
        self.log.push(format!("set_stance({anim:#x},{stance:#x})"));
    }
    fn score_update_spin(&mut self, _mem: &mut dyn SndMem, score: u32, spin: u32) {
        self.log.push(format!("spin({score:#x},{spin:#x})"));
    }
    fn cam_script_start(&mut self, _mem: &mut dyn SndMem, cam: u32, name: u32, a2: u32) {
        self.log.push(format!("cam({cam:#x},{name:#x},{a2:#x})"));
    }
    fn hud_hide_item(&mut self, _mem: &mut dyn SndMem, hud: u32, item: u32, player: u32) {
        self.log.push(format!("hud_hide({hud:#x},{item:#x},{player:#x})"));
    }
    fn vcall_98(&mut self, _mem: &mut dyn SndMem, fp: u32, this: u32) {
        self.log.push(format!("vcall98({fp:#x},{this:#x})"));
    }
}

fn make_runner_with_hooks(clip_ret: Rc<RefCell<u32>>) -> Option<(Runner, Rc<RefCell<Vec<String>>>)> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    r.allow(0x102f50); // Vec4_Scale
    r.allow(0x106dc0); // Boarder_OnClipQueued
    r.allow(0x107628); // RailSlideControl_PlayQueuedClip
    r.allow(0x107fc8); // RailSlideControl_SwitchStance
    let log: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let l = log.clone();
        r.hook(0x11d038, move |cpu, _| {
            l.borrow_mut().push(format!(
                "boost({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x128e90, move |cpu, _| {
            l.borrow_mut().push(format!(
                "rot({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32,
                cpu.gpr[5] as u32,
                cpu.fpr[12]
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x126c78, move |cpu, _| {
            l.borrow_mut().push(format!(
                "brake({:#x},{:#x})",
                cpu.gpr[4] as u32,
                cpu.fpr[12]
            ));
            true
        });
    }
    {
        let l = log.clone();
        let cr = clip_ret.clone();
        r.hook(0x15fdd0, move |cpu, _| {
            l.borrow_mut().push(format!(
                "get_clip({:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32
            ));
            cpu.gpr[2] = (*cr.borrow()) as u128;
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x15fcf8, move |cpu, _| {
            l.borrow_mut().push(format!(
                "play({:#x},{:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32, cpu.gpr[7] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x15f050, move |cpu, _| {
            l.borrow_mut()
                .push(format!("blend_out({:#x})", cpu.gpr[4] as u32));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x15eef8, move |cpu, _| {
            l.borrow_mut().push(format!(
                "turn({:#x},{:#x})",
                cpu.gpr[4] as u32,
                cpu.fpr[12]
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x15ef48, move |cpu, _| {
            l.borrow_mut().push(format!(
                "set_stance({:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x155e00, move |cpu, _| {
            l.borrow_mut().push(format!(
                "spin({:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x175de0, move |cpu, _| {
            l.borrow_mut().push(format!(
                "cam({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x1a7860, move |cpu, _| {
            l.borrow_mut().push(format!(
                "hud_hide({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32
            ));
            true
        });
    }
    {
        let l = log.clone();
        r.hook(VCALL_FN, move |cpu, _| {
            l.borrow_mut()
                .push(format!("vcall98({:#x},{:#x})", VCALL_FN, cpu.gpr[4] as u32));
            true
        });
    }

    Some((r, log))
}

fn call_u(r: &mut Runner, addr: u32, args: &[u32]) {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.gpr[4 + i] = a as u128;
    }
    r.call(addr).expect("runner call failed");
}

#[test]
fn x3u_simple_controls_and_exits() {
    let clip_ret = Rc::new(RefCell::new(0u32));
    let Some((mut r, log)) = make_runner_with_hooks(clip_ret) else {
        return;
    };
    let mut mem = TestMem::new();

    // 1. NaturalAirControl_Enter 0x1000b8
    set32(&mut r, &mut mem, CTRL + 0x0c, BDR);
    set32(&mut r, &mut mem, BDR + 0x200, 0xdead_beef);
    set32(&mut r, &mut mem, BDR + 0x204, 0x1234_5678);
    setf(&mut r, &mut mem, BDR + 0x214, -1.75);
    call_u(&mut r, 0x1000b8, &[CTRL]);
    natural_air_control_enter(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[BDR + 0x200, BDR + 0x204, CTRL + 8], "NaturalAirControl_Enter");

    // 2. CruiseControl_Enter 0x102fb0 & CruiseControl_Exit 0x1033c0
    set32(&mut r, &mut mem, CTRL + 0x14, BDR);
    set32(&mut r, &mut mem, CTRL + 0x10, 7);
    set32(&mut r, &mut mem, CTRL + 8, 8);
    set32(&mut r, &mut mem, CTRL + 0x0c, 9);
    set32(&mut r, &mut mem, BDR + 0x1dc, 4);
    call_u(&mut r, 0x102fb0, &[CTRL]);
    cruise_control_enter(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[CTRL + 0x10, CTRL + 8, CTRL + 0x0c, BDR + 0x1dc], "CruiseControl_Enter");

    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x1033c0, &[CTRL]);
    cruise_control_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "CruiseControl_Exit");

    // 3. ChangeFakieControl_Exit 0x104178
    set32(&mut r, &mut mem, CTRL, BDR);
    for off in [0x1fc, 0x200, 0x204] {
        set32(&mut r, &mut mem, BDR + off, 0x1111_2222);
    }
    call_u(&mut r, 0x104178, &[CTRL]);
    change_fakie_control_exit(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[BDR + 0x1fc, BDR + 0x200, BDR + 0x204], "ChangeFakieControl_Exit");

    // 4. BumpControl_Enter 0x104190 & BumpControl_Exit 0x104388
    set32(&mut r, &mut mem, CTRL + 0x10, BDR);
    set32(&mut r, &mut mem, BDR + 0x26c, 99);
    set32(&mut r, &mut mem, BDR + 0x270, 99);
    call_u(&mut r, 0x104190, &[CTRL]);
    bump_control_enter(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[BDR + 0x26c, BDR + 0x270], "BumpControl_Enter");

    for off in [0x1fc, 0x200, 0x204, 0x208, 0x20c, 0x210] {
        set32(&mut r, &mut mem, BDR + off, 0xaaaa_bbbb);
    }
    set32(&mut r, &mut mem, CTRL + 8, 5);
    set32(&mut r, &mut mem, CTRL + 0x0c, 6);
    call_u(&mut r, 0x104388, &[CTRL]);
    bump_control_exit(&mut mem, CTRL);
    assert_eq_words(
        &mut r,
        &mem,
        &[BDR + 0x1fc, BDR + 0x200, BDR + 0x204, BDR + 0x208, BDR + 0x20c, BDR + 0x210, CTRL + 8, CTRL + 0x0c],
        "BumpControl_Exit",
    );

    // 5. FakieCruiseControl_Exit 0x104688
    set32(&mut r, &mut mem, CTRL, BDR);
    for off in [0x1fc, 0x200, 0x204, 0x208, 0x20c, 0x210] {
        set32(&mut r, &mut mem, BDR + off, 0x3333_4444);
    }
    call_u(&mut r, 0x104688, &[CTRL]);
    fakie_cruise_control_exit(&mut mem, CTRL);
    assert_eq_words(
        &mut r,
        &mem,
        &[BDR + 0x1fc, BDR + 0x200, BDR + 0x204, BDR + 0x208, BDR + 0x20c, BDR + 0x210],
        "FakieCruiseControl_Exit",
    );

    // 6. LandHardControl_Exit 0x104790, LandNormalControl_Exit 0x104e38, WipeOutControl_Enter 0x108110
    set32(&mut r, &mut mem, BDR, VTBL);
    set16(&mut r, &mut mem, VTBL + 0x98, 0x0010);
    set32(&mut r, &mut mem, VTBL + 0x9c, VCALL_FN);
    set32(&mut r, &mut mem, CTRL, BDR);
    set32(&mut r, &mut mem, CTRL + 0x0c, BDR);
    for off in [0x1fc, 0x200, 0x204, 0x208, 0x20c, 0x210, 0x268, 0x26c, 0x270] {
        set32(&mut r, &mut mem, BDR + off, 0x5555_6666);
    }
    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x104790, &[CTRL]);
    land_hard_control_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "LandHardControl_Exit log");
    assert_eq_words(
        &mut r,
        &mem,
        &[
            BDR + 0x1fc, BDR + 0x200, BDR + 0x204,
            BDR + 0x208, BDR + 0x20c, BDR + 0x210,
            BDR + 0x268, BDR + 0x26c, BDR + 0x270,
        ],
        "LandHardControl_Exit mem",
    );

    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x104e38, &[CTRL]);
    land_normal_control_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "LandNormalControl_Exit");

    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x108110, &[CTRL]);
    wipeout_control_enter(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "WipeOutControl_Enter");

    // 7. AirMotion_SetFallScale 0x1049a0
    for &fv in &[0.0f32, -100.0, -555.0, -1200.0, -2500.0, 500.0] {
        r.cpu.fpr[12] = fv.to_bits();
        call_u(&mut r, 0x1049a0, &[CTRL]);
        air_motion_set_fall_scale(&mut mem, CTRL, fv);
        assert_eq_words(&mut r, &mem, &[CTRL + 8], &format!("AirMotion_SetFallScale({fv})"));
    }

    // 8. PrewindControl_Enter 0x105070 & PrewindControl_Exit 0x1055a8
    set32(&mut r, &mut mem, CTRL + 0x0c, BDR);
    set32(&mut r, &mut mem, CTRL + 8, 42);
    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x105070, &[CTRL]);
    prewind_control_enter(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "PrewindControl_Enter log");
    assert_eq_words(
        &mut r,
        &mem,
        &[BDR + 0x218, BDR + 0x21c, BDR + 0x26c, BDR + 0x270, BDR + 0x200, BDR + 0x204, CTRL + 8],
        "PrewindControl_Enter mem",
    );

    for off in [0x1fc, 0x200, 0x204] {
        set32(&mut r, &mut mem, BDR + off, 0x7777_8888);
    }
    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x1055a8, &[CTRL]);
    prewind_control_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "PrewindControl_Exit log");
    assert_eq_words(&mut r, &mem, &[BDR + 0x1fc, BDR + 0x200, BDR + 0x204], "PrewindControl_Exit mem");

    // 9. Gate2BaseControl_Enter 0x105d80
    set32(&mut r, &mut mem, G_APP, APP_OBJ);
    set32(&mut r, &mut mem, APP_OBJ + 0x730, GAME_OBJ);
    set32(&mut r, &mut mem, GAME_OBJ + 0x80 + 0xa0, 0x0195_0001);
    set32(&mut r, &mut mem, CTRL, BDR);
    for &pidx in &[-1i32, 0, 1] {
        set32(&mut r, &mut mem, BDR + 0x38, pidx as u32);
        log.borrow_mut().clear();
        let mut h = LogHooks::default();
        call_u(&mut r, 0x105d80, &[CTRL]);
        gate2base_control_enter(&mut mem, &mut h, CTRL);
        assert_eq!(h.log, *log.borrow(), "Gate2BaseControl_Enter({pidx})");
    }

    // 10. FinishLineControl_Enter 0x106600
    set32(&mut r, &mut mem, CTRL + 0x10, BDR);
    for vel in [[100.0, 0.0, 0.0, 0.0], [300.0, 400.0, 0.0, 0.0], [277.0, 0.0, 0.0, 0.0]] {
        setvec4(&mut r, &mut mem, BDR + 0x150, vel);
        set32(&mut r, &mut mem, CTRL + 8, 99);
        set32(&mut r, &mut mem, CTRL + 0x0c, 99);
        call_u(&mut r, 0x106600, &[CTRL]);
        finish_line_control_enter(&mut mem, CTRL);
        assert_eq_words(&mut r, &mem, &[CTRL + 8, CTRL + 0x0c], "FinishLineControl_Enter");
    }

    // 11. ResetWaitControl_Exit 0x106a48
    set32(&mut r, &mut mem, GAME_OBJ + 0x38, 0x0196_0002);
    set32(&mut r, &mut mem, CTRL + 0x18, BDR);
    for &pidx in &[-1i32, 0, 2] {
        set32(&mut r, &mut mem, BDR + 0x38, pidx as u32);
        set32(&mut r, &mut mem, BDR + 0x448, 0);
        set32(&mut r, &mut mem, BDR + 0x44c, 99);
        log.borrow_mut().clear();
        let mut h = LogHooks::default();
        call_u(&mut r, 0x106a48, &[CTRL]);
        reset_wait_control_exit(&mut mem, &mut h, CTRL);
        assert_eq!(h.log, *log.borrow(), "ResetWaitControl_Exit({pidx}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x448, BDR + 0x44c], "ResetWaitControl_Exit mem");
    }

    // 12. Boarder_OnClipQueued 0x106dc0
    call_u(&mut r, 0x106dc0, &[BDR]);
    boarder_on_clip_queued(&mut mem, BDR);
}

#[test]
fn x3u_spin_exit_fakie_and_land_normal() {
    let clip_ret = Rc::new(RefCell::new(0u32));
    let Some((mut r, log)) = make_runner_with_hooks(clip_ret.clone()) else {
        return;
    };
    let mut mem = TestMem::new();

    // 13. SpinState_PlayExitClip 0x102800 (all clips in 0x225..=0x278 + stat bytes)
    set32(&mut r, &mut mem, CTRL + 0x70, BDR);
    set32(&mut r, &mut mem, BDR + 0x464, STATS);
    for &(stat_b, clip) in &[
        (0u8, 0x225u32),
        (10, 0x226),
        (42, 0x227),
        (80, 0x228),
        (100, 0x229),
        (127, 0x22a),
        (150, 0x22b),
        (180, 0x22c),
        (200, 0x22d),
        (210, 0x22e),
        (220, 0x22f),
        (230, 0x230),
        (235, 0x231),
        (240, 0x232),
        (245, 0x233),
        (250, 0x234),
        (255, 0x235),
        (12, 0x240),
        (33, 0x270),
        (44, 0x271),
        (55, 0x272),
        (66, 0x273),
        (77, 0x274),
        (88, 0x275),
        (99, 0x276),
        (111, 0x277),
        (123, 0x278),
    ] {
        set8(&mut r, &mut mem, STATS + 0x1a, stat_b);
        *clip_ret.borrow_mut() = clip;
        log.borrow_mut().clear();
        let mut h = LogHooks {
            log: Vec::new(),
            clip_ret: clip,
        };
        call_u(&mut r, 0x102800, &[CTRL]);
        spin_state_play_exit_clip(&mut mem, &mut h, CTRL);
        assert_eq!(h.log, *log.borrow(), "SpinState_PlayExitClip({stat_b},{clip:#x}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[BDR + 0x46c0 + 0x18, BDR + 0x46d8],
            &format!("SpinState_PlayExitClip({stat_b},{clip:#x}) mem"),
        );
    }

    // 14. ChangeFakieControl_Enter 0x103eb8
    set32(&mut r, &mut mem, CTRL, BDR);
    set32(&mut r, &mut mem, BDR + 0x464, STATS);
    for &(char_type, goofy, stance0) in &[
        (1u32, 0u32, 0u32),
        (1, 0, 1),
        (2, 0, 0),
        (2, 0, 1),
        (2, 1, 0),
        (2, 1, 1),
    ] {
        set32(&mut r, &mut mem, BDR + 0x420, char_type);
        set32(&mut r, &mut mem, STATS + 0x40, goofy);
        set32(&mut r, &mut mem, BDR + 0x1b4, stance0);
        setf(&mut r, &mut mem, BDR + 0x214, 1.25);
        setf(&mut r, &mut mem, BDR + 0x244, -0.5);
        set32(&mut r, &mut mem, BDR + 0x46c0 + 0x14, 7);
        log.borrow_mut().clear();
        let mut h = LogHooks::default();
        call_u(&mut r, 0x103eb8, &[CTRL]);
        change_fakie_control_enter(&mut mem, &mut h, CTRL);
        assert_eq!(
            h.log,
            *log.borrow(),
            "ChangeFakieControl_Enter({char_type},{goofy},{stance0}) log"
        );
        assert_eq_words(
            &mut r,
            &mem,
            &[
                BDR + 0x1b4,
                BDR + 0x214,
                BDR + 0x244,
                BDR + 0x26c,
                BDR + 0x270,
                BDR + 0x46c0 + 0x14,
                BDR + 0x46c0 + 0x20,
            ],
            "ChangeFakieControl_Enter mem",
        );
    }

    // 15. LandNormalControl_Enter 0x1049f8
    set32(&mut r, &mut mem, CTRL + 0x0c, BDR);
    // Early return (scale <= 0.25)
    setf(&mut r, &mut mem, CTRL + 8, 0.25);
    set32(&mut r, &mut mem, BDR + 0x46dc, 0x1234_5678);
    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x1049f8, &[CTRL]);
    land_normal_control_enter(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "LandNormalControl_Enter early log");
    assert_eq_words(&mut r, &mem, &[BDR + 0x46dc], "LandNormalControl_Enter early mem");

    // Active paths: fwd clip (0x20c), right clip (0x20d), left clip (0x20e), with idx -1 and idx 1
    setf(&mut r, &mut mem, CTRL + 8, 0.75);
    setvec4(&mut r, &mut mem, BDR + 0x1a0, [0.0, 0.0, 1.0, 0.0]); // up
    setvec4(&mut r, &mut mem, BDR + 0x180, [0.0, 1.0, 0.0, 0.0]); // fwd
    setvec4(&mut r, &mut mem, BDR + 0x190, [1.0, 0.0, 0.0, 0.0]); // right
    for &(idx, stance, vel) in &[
        (-1i32, 0u32, [0.0f32, 100.0, -20.0, 0.0]),
        (1, 0, [100.0, 10.0, -30.0, 0.0]),
        (1, 1, [100.0, 10.0, -30.0, 0.0]),
        (0, 0, [-100.0, 10.0, -30.0, 0.0]),
    ] {
        set32(&mut r, &mut mem, BDR + 0x44d8, idx as u32);
        if idx >= 0 {
            let slot = BDR + 0x79c + (idx as u32) * 0x394;
            set32(&mut r, &mut mem, slot + 0x3b4, 2);
        }
        set32(&mut r, &mut mem, BDR + 0x1b4, stance);
        setvec4(&mut r, &mut mem, BDR + 0x150, vel);
        log.borrow_mut().clear();
        let mut h = LogHooks::default();
        call_u(&mut r, 0x1049f8, &[CTRL]);
        land_normal_control_enter(&mut mem, &mut h, CTRL);
        assert_eq!(h.log, *log.borrow(), "LandNormalControl_Enter({idx},{stance}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x46dc], "LandNormalControl_Enter mem");
    }
}

#[test]
fn x3u_rail_slide_controls() {
    let clip_ret = Rc::new(RefCell::new(0u32));
    let Some((mut r, log)) = make_runner_with_hooks(clip_ret) else {
        return;
    };
    let mut mem = TestMem::new();

    set32(&mut r, &mut mem, CTRL + 0x14, BDR);
    set32(&mut r, &mut mem, BDR + 0x464, STATS);

    // 16. RailSlideControl_SwitchStance 0x107fc8
    for stance0 in [0u32, 1] {
        set32(&mut r, &mut mem, BDR + 0x1b4, stance0);
        setf(&mut r, &mut mem, BDR + 0x214, 1.5);
        setf(&mut r, &mut mem, BDR + 0x244, -2.5);
        setf(&mut r, &mut mem, BDR + 0x27c, 0.25);
        setf(&mut r, &mut mem, BDR + 0x280, -0.75);
        log.borrow_mut().clear();
        let mut h = LogHooks::default();
        call_u(&mut r, 0x107fc8, &[CTRL]);
        rail_slide_control_switch_stance(&mut mem, &mut h, CTRL);
        assert_eq!(h.log, *log.borrow(), "SwitchStance({stance0}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[BDR + 0x1b4, BDR + 0x214, BDR + 0x244, BDR + 0x27c, BDR + 0x280, BDR + 0x46d4],
            "SwitchStance mem",
        );
    }

    // 17. RailSlideControl_Enter 0x106dc8 (all 4 modes x char_type/goofy x stance)
    for mode in [1u32, 2, 3, 4] {
        for &(char_type, goofy) in &[(1u32, 0u32), (2, 0), (2, 1)] {
            for stance0 in [0u32, 1] {
                set32(&mut r, &mut mem, BDR + 0x1dc, mode);
                set32(&mut r, &mut mem, BDR + 0x420, char_type);
                set32(&mut r, &mut mem, STATS + 0x40, goofy);
                set32(&mut r, &mut mem, BDR + 0x1b4, stance0);
                set32(&mut r, &mut mem, BDR + 0x46d4, 9);
                setf(&mut r, &mut mem, BDR + 0x46e0, 99.0);
                set32(&mut r, &mut mem, CTRL + 8, 5);
                set32(&mut r, &mut mem, CTRL + 0x0c, 6);
                set32(&mut r, &mut mem, CTRL + 0x10, 7);
                log.borrow_mut().clear();
                let mut h = LogHooks::default();
                call_u(&mut r, 0x106dc8, &[CTRL]);
                rail_slide_control_enter(&mut mem, &mut h, CTRL);
                let ctx = format!("RailEnter(m={mode},ct={char_type},g={goofy},s={stance0})");
                assert_eq!(h.log, *log.borrow(), "{ctx} log");
                assert_eq_words(
                    &mut r,
                    &mem,
                    &[
                        CTRL + 8,
                        CTRL + 0x0c,
                        CTRL + 0x10,
                        BDR + 0x1b4,
                        BDR + 0x1dc,
                        BDR + 0x1f4,
                        BDR + 0x1f8,
                        BDR + 0x46d4,
                        BDR + 0x46e0,
                    ],
                    &ctx,
                );
            }
        }
    }

    // 18. RailSlideControl_PlayQueuedClip 0x107628 & RailSlideControl_Exit 0x1075f0
    for queued in [0u32, 1, 2, 3, 4, 5] {
        for &(char_type, goofy) in &[(1u32, 0u32), (2, 0), (2, 1)] {
            set32(&mut r, &mut mem, CTRL + 8, queued);
            set32(&mut r, &mut mem, BDR + 0x420, char_type);
            set32(&mut r, &mut mem, STATS + 0x40, goofy);
            set32(&mut r, &mut mem, BDR + 0x1b4, 9);
            set32(&mut r, &mut mem, BDR + 0x1dc, 9);
            set32(&mut r, &mut mem, BDR + 0x46d4, 9);
            log.borrow_mut().clear();
            let mut h = LogHooks::default();
            call_u(&mut r, 0x107628, &[CTRL]);
            rail_slide_control_play_queued_clip(&mut mem, &mut h, CTRL);
            let ctx = format!("PlayQueued(q={queued},ct={char_type},g={goofy})");
            assert_eq!(h.log, *log.borrow(), "{ctx} log");
            assert_eq_words(&mut r, &mem, &[CTRL + 8, BDR + 0x1b4, BDR + 0x1dc, BDR + 0x46d4], &ctx);
        }
    }
    // RailSlideControl_Exit
    set32(&mut r, &mut mem, CTRL + 8, 2);
    log.borrow_mut().clear();
    let mut h = LogHooks::default();
    call_u(&mut r, 0x1075f0, &[CTRL]);
    rail_slide_control_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "RailSlideControl_Exit log");
    assert_eq_words(&mut r, &mem, &[CTRL + 8, BDR + 0x1dc], "RailSlideControl_Exit mem");

    // 19. RailSlideControl_CommitQuarterTurn 0x107730
    for mode in [0u32, 1, 2, 3, 4, 5] {
        for dir in [0u32, 1] {
            for &(char_type, goofy) in &[(1u32, 0u32), (2, 0), (2, 1)] {
                set32(&mut r, &mut mem, BDR + 0x1dc, mode);
                set32(&mut r, &mut mem, BDR + 0x420, char_type);
                set32(&mut r, &mut mem, STATS + 0x40, goofy);
                set32(&mut r, &mut mem, BDR + 0x1b4, 7);
                set32(&mut r, &mut mem, BDR + 0x46d4, 7);
                setf(&mut r, &mut mem, BDR + 0x46e0, 99.0);
                set32(&mut r, &mut mem, CTRL + 8, 99);
                set32(&mut r, &mut mem, CTRL + 0x0c, 180);
                log.borrow_mut().clear();
                let mut h = LogHooks::default();
                call_u(&mut r, 0x107730, &[CTRL, dir]);
                rail_slide_control_commit_quarter_turn(&mut mem, &mut h, CTRL, dir);
                let ctx = format!("CommitQT(m={mode},d={dir},ct={char_type},g={goofy})");
                assert_eq!(h.log, *log.borrow(), "{ctx} log");
                assert_eq_words(
                    &mut r,
                    &mem,
                    &[CTRL + 8, CTRL + 0x0c, BDR + 0x1b4, BDR + 0x46d4, BDR + 0x46e0],
                    &ctx,
                );
            }
        }
    }
}
