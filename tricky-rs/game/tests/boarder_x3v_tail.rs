//! Bit-for-bit runner tests for `X3v`: next 25 of 73 remaining `ported`
//! `boarder` functions (`0x108280..0x11c648`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::boarder_x3v_check::*;
use tricky_game::libsnd_dsp::SndMem;

const HEAP_BASE: u32 = 0x0190_0000;
const HEAP_LEN: usize = 0x0008_0000;

const BDR: u32 = 0x0191_0000;
const CTRL: u32 = 0x0192_0000;
const STATS: u32 = 0x0192_1000;
const VTBL: u32 = 0x0192_2000;
const VCALL70_FN: u32 = 0x0192_2400;
const APP_OBJ: u32 = 0x0192_3000;
const GAME_OBJ: u32 = 0x0192_4000;
const CFG_OBJ: u32 = 0x0192_5000;
const RENDER_OBJ: u32 = 0x0192_6000;
const SKEL_HOLDER: u32 = 0x0192_7000;
const PATH_MAIN: u32 = 0x0192_8000;
const PATH_CUR: u32 = 0x0192_8100;
const PATH_ALT1: u32 = 0x0192_8200;
const PATH_ALT2: u32 = 0x0192_8300;
const PATH_ARR: u32 = 0x0192_9000;
const EVENT_OBJ: u32 = 0x0192_9400;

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
    dir_ret: [f32; 4],
    start_off_ret: f32,
    event_ret_idx: i32,
    rand_fx_ret: u32,
    rand_game_ret: u32,
    vcall70_ret: f32,
    can_reset_ret: u32,
    sorted_lines: Vec<u32>,
    proj_map: BTreeMap<u32, (f32, [f32; 4])>,
    len_map: BTreeMap<u32, f32>,
    pos_at_dist_map: BTreeMap<u32, [f32; 4]>,
    proj_from_ret: f32,
    main_path_ret: u32,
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

impl BoarderX3vHooks for LogHooks {
    fn boarder_start_disappointed(&mut self, _mem: &mut dyn SndMem, bdr: u32, flag: u32) {
        self.log.push(format!("disapp({bdr:#x},{flag:#x})"));
    }
    fn boarder_start_celebrate(&mut self, _mem: &mut dyn SndMem, bdr: u32, flag: u32, delay: f32) {
        self.log.push(format!("celeb({bdr:#x},{flag:#x},{:#x})", delay.to_bits()));
    }
    fn air_predict_at_takeoff(&mut self, _mem: &mut dyn SndMem, ap: u32) {
        self.log.push(format!("ap_takeoff({ap:#x})"));
    }
    fn air_predict_init(&mut self, _mem: &mut dyn SndMem, ap: u32) {
        self.log.push(format!("ap_init({ap:#x})"));
    }
    fn air_predict_reset(&mut self, _mem: &mut dyn SndMem, ap: u32) {
        self.log.push(format!("ap_reset({ap:#x})"));
    }
    fn sfx_on_air_enter(&mut self, _mem: &mut dyn SndMem, sfx: u32, bdr: u32, is_13: u32) {
        self.log.push(format!("sfx_air({sfx:#x},{bdr:#x},{is_13:#x})"));
    }
    fn sfx_unmute_rider_loops(&mut self, _mem: &mut dyn SndMem, sfx: u32, bdr: u32) {
        self.log.push(format!("sfx_unmute({sfx:#x},{bdr:#x})"));
    }
    fn boarder_probe_ground(&mut self, _mem: &mut dyn SndMem, bdr: u32) {
        self.log.push(format!("probe_gnd({bdr:#x})"));
    }
    fn boarder_init_ease_records(&mut self, _mem: &mut dyn SndMem, base: u32) {
        self.log.push(format!("init_ease({base:#x})"));
    }
    fn coll_body_construct(&mut self, _mem: &mut dyn SndMem, cb: u32) {
        self.log.push(format!("cb_ctor({cb:#x})"));
    }
    fn coll_body_set_skeleton(&mut self, _mem: &mut dyn SndMem, cb: u32, skel: u32) {
        self.log.push(format!("cb_skel({cb:#x},{skel:#x})"));
    }
    fn coll_body_init_rider(&mut self, _mem: &mut dyn SndMem, cb: u32, mass: f32) {
        self.log.push(format!("cb_init({cb:#x},{:#x})", mass.to_bits()));
    }
    fn broadphase_proxy_init(&mut self, _mem: &mut dyn SndMem, bp: u32) {
        self.log.push(format!("bp_init({bp:#x})"));
    }
    fn rider_skin_init(&mut self, _mem: &mut dyn SndMem, skin: u32) {
        self.log.push(format!("skin_init({skin:#x})"));
    }
    fn rider_skin_reset(&mut self, _mem: &mut dyn SndMem, skin: u32) {
        self.log.push(format!("skin_reset({skin:#x})"));
    }
    fn rider_skin_init_mem(&mut self, _mem: &mut dyn SndMem, skin: u32, a1: u32, a2: u32) {
        self.log.push(format!("skin_mem({skin:#x},{a1:#x},{a2:#x})"));
    }
    fn anim_ctl_construct(&mut self, _mem: &mut dyn SndMem, anim: u32) {
        self.log.push(format!("anim_ctor({anim:#x})"));
    }
    fn anim_ctl_reset(&mut self, _mem: &mut dyn SndMem, anim: u32) {
        self.log.push(format!("anim_reset({anim:#x})"));
    }
    fn anim_ctl_update_layers(&mut self, _mem: &mut dyn SndMem, anim: u32, dt: f32) {
        self.log.push(format!("anim_upd({anim:#x},{:#x})", dt.to_bits()));
    }
    fn anim_ctl_flush_ended_clips(&mut self, _mem: &mut dyn SndMem, anim: u32) {
        self.log.push(format!("anim_flush({anim:#x})"));
    }
    fn bdr_load_construct_shape_list(&mut self, _mem: &mut dyn SndMem, sl: u32) {
        self.log.push(format!("shape_list({sl:#x})"));
    }
    fn score_init(&mut self, _mem: &mut dyn SndMem, sc: u32) {
        self.log.push(format!("score_init({sc:#x})"));
    }
    fn score_bank_points(&mut self, _mem: &mut dyn SndMem, sc: u32) {
        self.log.push(format!("score_bank({sc:#x})"));
    }
    fn score_reset(&mut self, _mem: &mut dyn SndMem, sc: u32) {
        self.log.push(format!("score_reset({sc:#x})"));
    }
    fn aip_get_direction_at_distance(&mut self, _mem: &mut dyn SndMem, path: u32, dist: f32) -> [f32; 4] {
        self.log.push(format!("aip_dir({path:#x},{:#x})", dist.to_bits()));
        self.st.dir_ret
    }
    fn math_atan(&mut self, x: f32) -> f32 {
        self.log.push(format!("atan({:#x})", x.to_bits()));
        x.atan()
    }
    fn boarder_start_line_offset(&mut self, _mem: &mut dyn SndMem, bdr: u32) -> f32 {
        self.log.push(format!("start_off({bdr:#x})"));
        self.st.start_off_ret
    }
    fn boarder_place_at(
        &mut self,
        _mem: &mut dyn SndMem,
        bdr: u32,
        pos: [f32; 4],
        vel: [f32; 4],
        a3: u32,
        yaw: f32,
        f13: f32,
    ) {
        self.log.push(format!(
            "place_at({bdr:#x},[{:#x},{:#x},{:#x},{:#x}],[{:#x},{:#x},{:#x},{:#x}],{a3:#x},{:#x},{:#x})",
            pos[0].to_bits(), pos[1].to_bits(), pos[2].to_bits(), pos[3].to_bits(),
            vel[0].to_bits(), vel[1].to_bits(), vel[2].to_bits(), vel[3].to_bits(),
            yaw.to_bits(), f13.to_bits()
        ));
    }
    fn boarder_update_pose(&mut self, _mem: &mut dyn SndMem, bdr: u32) {
        self.log.push(format!("upd_pose({bdr:#x})"));
    }
    fn boarder_set_motion(&mut self, _mem: &mut dyn SndMem, bdr: u32, motion: u32) {
        self.log.push(format!("set_motion({bdr:#x},{motion:#x})"));
    }
    fn boarder_set_state(&mut self, _mem: &mut dyn SndMem, bdr: u32, state: u32) {
        self.log.push(format!("set_state({bdr:#x},{state:#x})"));
    }
    fn aipath_find_event(&mut self, _mem: &mut dyn SndMem, path: u32, kind: u32) -> u32 {
        self.log.push(format!("find_ev({path:#x},{kind:#x})"));
        if self.st.event_ret_idx >= 0 && path == PATH_ARR + (self.st.event_ret_idx as u32) * 0x3c {
            EVENT_OBJ
        } else {
            0
        }
    }
    fn boarder_update_race_line_progress(&mut self, _mem: &mut dyn SndMem, bdr: u32) {
        self.log.push(format!("upd_prog({bdr:#x})"));
    }
    fn aipath_set_get_main_path(&mut self, _mem: &mut dyn SndMem, set: u32) -> u32 {
        self.log.push(format!("get_main_path({set:#x})"));
        self.st.main_path_ret
    }
    fn rand_fx(&mut self) -> u32 {
        self.log.push("rand_fx()".into());
        self.st.rand_fx_ret
    }
    fn rand_game(&mut self) -> u32 {
        self.log.push("rand_game()".into());
        self.st.rand_game_ret
    }
    fn vcall_70(&mut self, _mem: &mut dyn SndMem, fp: u32, this: u32) -> f32 {
        self.log.push(format!("vcall70({fp:#x},{this:#x})"));
        self.st.vcall70_ret
    }
    fn aip_sort_lines_by_distance(
        &mut self,
        _mem: &mut dyn SndMem,
        set: u32,
        pos: [f32; 4],
        max: u32,
        t0: u32,
    ) -> Vec<u32> {
        self.log.push(format!(
            "sort_lines({set:#x},[{:#x},{:#x},{:#x},{:#x}],{max:#x},{t0:#x})",
            pos[0].to_bits(), pos[1].to_bits(), pos[2].to_bits(), pos[3].to_bits()
        ));
        self.st.sorted_lines.clone()
    }
    fn aip_project_onto_path(
        &mut self,
        _mem: &mut dyn SndMem,
        line: u32,
        pos: [f32; 4],
    ) -> (f32, [f32; 4]) {
        self.log.push(format!(
            "proj({line:#x},[{:#x},{:#x},{:#x},{:#x}])",
            pos[0].to_bits(), pos[1].to_bits(), pos[2].to_bits(), pos[3].to_bits()
        ));
        self.st.proj_map.get(&line).copied().unwrap_or((0.0, [0.0; 4]))
    }
    fn aip_get_path_length(&mut self, _mem: &mut dyn SndMem, line: u32) -> f32 {
        self.log.push(format!("path_len({line:#x})"));
        self.st.len_map.get(&line).copied().unwrap_or(0.0)
    }
    fn aip_get_position_at_distance(
        &mut self,
        _mem: &mut dyn SndMem,
        line: u32,
        dist: f32,
        a2: u32,
    ) -> [f32; 4] {
        self.log.push(format!("pos_at({line:#x},{:#x},{a2:#x})", dist.to_bits()));
        self.st.pos_at_dist_map.get(&line).copied().unwrap_or([0.0; 4])
    }
    fn aip_project_onto_path_from(
        &mut self,
        _mem: &mut dyn SndMem,
        line: u32,
        pos_ptr: u32,
        out_pt: u32,
        out_seg: u32,
        hint_ptr: u32,
    ) -> f32 {
        self.log.push(format!(
            "proj_from({line:#x},{pos_ptr:#x},{out_pt:#x},{out_seg:#x},{hint_ptr:#x})"
        ));
        self.st.proj_from_ret
    }
    fn aip_can_reset_at(&mut self, _mem: &mut dyn SndMem, path: u32, dist: f32) -> u32 {
        self.log.push(format!("can_reset({path:#x},{:#x})", dist.to_bits()));
        self.st.can_reset_ret
    }
    fn boarder_emit_brake_spray(&mut self, _mem: &mut dyn SndMem, render: u32) {
        self.log.push(format!("emit_spray({render:#x})"));
    }
    fn boarder_render_reset(&mut self, _mem: &mut dyn SndMem, render: u32) {
        self.log.push(format!("render_reset({render:#x})"));
    }
    fn boarder_place_at_start(&mut self, _mem: &mut dyn SndMem, bdr: u32, a1: u32) {
        self.log.push(format!("place_start({bdr:#x},{a1:#x})"));
    }
    fn boarder_exit_motion_state(&mut self, _mem: &mut dyn SndMem, ctrl_holder: u32) {
        self.log.push(format!("exit_mot({ctrl_holder:#x})"));
    }
    fn boarder_enter_motion_state(&mut self, _mem: &mut dyn SndMem, ctrl_holder: u32, prev: u32) {
        self.log.push(format!("enter_mot({ctrl_holder:#x},{prev:#x})"));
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

fn write_vec4_runner(mem: &mut Mem, addr: u32, v: [f32; 4]) {
    for (i, &c) in v.iter().enumerate() {
        mem.write_u32(addr + (i as u32) * 4, c.to_bits());
    }
}

fn make_runner(st: Rc<RefCell<MockState>>) -> Option<(Runner, Rc<RefCell<Vec<String>>>)> {
    let mut r = Runner::from_env()?;
    r.mem.write(HEAP_BASE, &vec![0u8; HEAP_LEN]);
    r.allow(0x102f50); // Vec4_Scale
    r.allow(0x2f79a8); // __fixunssfsi
    r.allow(0x2f7018); // __unpack_f
    let log: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    macro_rules! hook_void {
        ($addr:expr, $fmt:expr, $($idx:expr),*) => {{
            let l = log.clone();
            r.hook($addr, move |cpu, _| {
                l.borrow_mut().push(format!($fmt, $(cpu.gpr[$idx] as u32),*));
                true
            });
        }};
    }

    hook_void!(0x11f3f8, "disapp({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        r.hook(0x11f3b8, move |cpu, _| {
            l.borrow_mut().push(format!(
                "celeb({:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.fpr[12]
            ));
            true
        });
    }
    hook_void!(0x123b10, "ap_takeoff({:#x})", 4);
    hook_void!(0x123a88, "ap_init({:#x})", 4);
    hook_void!(0x123ab8, "ap_reset({:#x})", 4);
    hook_void!(0x2174f8, "sfx_air({:#x},{:#x},{:#x})", 4, 5, 6);
    hook_void!(0x218b68, "sfx_unmute({:#x},{:#x})", 4, 5);
    hook_void!(0x128ae8, "probe_gnd({:#x})", 4);
    hook_void!(0x122f10, "init_ease({:#x})", 4);
    hook_void!(0x235fc8, "cb_ctor({:#x})", 4);
    hook_void!(0x236128, "cb_skel({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        r.hook(0x236050, move |cpu, _| {
            l.borrow_mut()
                .push(format!("cb_init({:#x},{:#x})", cpu.gpr[4] as u32, cpu.fpr[12]));
            true
        });
    }
    hook_void!(0x150670, "bp_init({:#x})", 4);
    hook_void!(0x206f80, "skin_init({:#x})", 4);
    hook_void!(0x2070a8, "skin_reset({:#x})", 4);
    hook_void!(0x123060, "skin_mem({:#x},{:#x},{:#x})", 4, 5, 6);
    hook_void!(0x15ed68, "anim_ctor({:#x})", 4);
    hook_void!(0x15ee30, "anim_reset({:#x})", 4);
    {
        let l = log.clone();
        r.hook(0x15f390, move |cpu, _| {
            l.borrow_mut()
                .push(format!("anim_upd({:#x},{:#x})", cpu.gpr[4] as u32, cpu.fpr[12]));
            true
        });
    }
    hook_void!(0x15f700, "anim_flush({:#x})", 4);
    hook_void!(0x203fd0, "shape_list({:#x})", 4);
    hook_void!(0x1553a8, "score_init({:#x})", 4);
    hook_void!(0x155aa8, "score_bank({:#x})", 4);
    hook_void!(0x155a20, "score_reset({:#x})", 4);
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x197738, move |cpu, mem| {
            let out = cpu.gpr[4] as u32;
            let path = cpu.gpr[5] as u32;
            l.borrow_mut().push(format!("aip_dir({path:#x},{:#x})", cpu.fpr[12]));
            write_vec4_runner(mem, out, s.borrow().dir_ret);
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x2510f8, move |cpu, _| {
            let x = f32::from_bits(cpu.fpr[12]);
            l.borrow_mut().push(format!("atan({:#x})", cpu.fpr[12]));
            cpu.fpr[0] = x.atan().to_bits();
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x11ea00, move |cpu, _| {
            l.borrow_mut().push(format!("start_off({:#x})", cpu.gpr[4] as u32));
            cpu.fpr[0] = s.borrow().start_off_ret.to_bits();
            true
        });
    }
    {
        let l = log.clone();
        r.hook(0x11cae8, move |cpu, mem| {
            let bdr = cpu.gpr[4] as u32;
            let pos = read_vec4_runner(mem, cpu.gpr[5] as u32);
            let vel = read_vec4_runner(mem, cpu.gpr[6] as u32);
            let a3 = cpu.gpr[7] as u32;
            l.borrow_mut().push(format!(
                "place_at({bdr:#x},[{:#x},{:#x},{:#x},{:#x}],[{:#x},{:#x},{:#x},{:#x}],{a3:#x},{:#x},{:#x})",
                pos[0], pos[1], pos[2], pos[3],
                vel[0], vel[1], vel[2], vel[3],
                cpu.fpr[12], cpu.fpr[13]
            ));
            true
        });
    }
    hook_void!(0x129628, "upd_pose({:#x})", 4);
    hook_void!(0x11f610, "set_motion({:#x},{:#x})", 4, 5);
    hook_void!(0x11f608, "set_state({:#x},{:#x})", 4, 5);
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x1977f0, move |cpu, _| {
            let path = cpu.gpr[4] as u32;
            let kind = cpu.gpr[5] as u32;
            l.borrow_mut().push(format!("find_ev({path:#x},{kind:#x})"));
            let idx = s.borrow().event_ret_idx;
            let ret = if idx >= 0 && path == PATH_ARR + (idx as u32) * 0x3c {
                EVENT_OBJ
            } else {
                0
            };
            cpu.gpr[2] = ret as u128;
            true
        });
    }
    hook_void!(0x118298, "upd_prog({:#x})", 4);
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x197ef0, move |cpu, _| {
            l.borrow_mut()
                .push(format!("get_main_path({:#x})", cpu.gpr[4] as u32));
            cpu.gpr[2] = s.borrow().main_path_ret as u128;
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x23d4a8, move |cpu, _| {
            l.borrow_mut().push("rand_fx()".into());
            cpu.gpr[2] = s.borrow().rand_fx_ret as u128;
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x23d4d8, move |cpu, _| {
            l.borrow_mut().push("rand_game()".into());
            cpu.gpr[2] = s.borrow().rand_game_ret as u128;
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(VCALL70_FN, move |cpu, _| {
            l.borrow_mut()
                .push(format!("vcall70({:#x},{:#x})", VCALL70_FN, cpu.gpr[4] as u32));
            cpu.fpr[0] = s.borrow().vcall70_ret.to_bits();
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x197f28, move |cpu, mem| {
            let set = cpu.gpr[4] as u32;
            let pos = read_vec4_runner(mem, cpu.gpr[5] as u32);
            let out_arr = cpu.gpr[6] as u32;
            let max = cpu.gpr[7] as u32;
            let t0 = cpu.gpr[8] as u32;
            l.borrow_mut().push(format!(
                "sort_lines({set:#x},[{:#x},{:#x},{:#x},{:#x}],{max:#x},{t0:#x})",
                pos[0], pos[1], pos[2], pos[3]
            ));
            let lines = s.borrow().sorted_lines.clone();
            for (i, &ln) in lines.iter().enumerate() {
                mem.write_u32(out_arr + (i as u32) * 4, ln);
            }
            cpu.gpr[2] = lines.len() as u128;
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x197250, move |cpu, mem| {
            let line = cpu.gpr[4] as u32;
            let pos = read_vec4_runner(mem, cpu.gpr[5] as u32);
            let out_proj = cpu.gpr[6] as u32;
            l.borrow_mut().push(format!(
                "proj({line:#x},[{:#x},{:#x},{:#x},{:#x}])",
                pos[0], pos[1], pos[2], pos[3]
            ));
            let (d, pt) = s.borrow().proj_map.get(&line).copied().unwrap_or((0.0, [0.0; 4]));
            write_vec4_runner(mem, out_proj, pt);
            cpu.fpr[0] = d.to_bits();
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x197b50, move |cpu, _| {
            let line = cpu.gpr[4] as u32;
            l.borrow_mut().push(format!("path_len({line:#x})"));
            let len = s.borrow().len_map.get(&line).copied().unwrap_or(0.0);
            cpu.fpr[0] = len.to_bits();
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x1979f8, move |cpu, mem| {
            let out = cpu.gpr[4] as u32;
            let line = cpu.gpr[5] as u32;
            let a2 = cpu.gpr[6] as u32;
            l.borrow_mut()
                .push(format!("pos_at({line:#x},{:#x},{a2:#x})", cpu.fpr[12]));
            let pt = s.borrow().pos_at_dist_map.get(&line).copied().unwrap_or([0.0; 4]);
            write_vec4_runner(mem, out, pt);
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x197478, move |cpu, _| {
            l.borrow_mut().push(format!(
                "proj_from({:#x},{:#x},{:#x},{:#x},{:#x})",
                cpu.gpr[4] as u32,
                cpu.gpr[5] as u32,
                cpu.gpr[6] as u32,
                cpu.gpr[7] as u32,
                cpu.gpr[8] as u32
            ));
            cpu.fpr[0] = s.borrow().proj_from_ret.to_bits();
            true
        });
    }
    {
        let l = log.clone();
        let s = st.clone();
        r.hook(0x196858, move |cpu, _| {
            l.borrow_mut()
                .push(format!("can_reset({:#x},{:#x})", cpu.gpr[4] as u32, cpu.fpr[12]));
            cpu.gpr[2] = s.borrow().can_reset_ret as u128;
            true
        });
    }
    hook_void!(0x136e70, "emit_spray({:#x})", 4);
    hook_void!(0x136ea0, "render_reset({:#x})", 4);
    hook_void!(0x11a840, "place_start({:#x},{:#x})", 4, 5);
    hook_void!(0x11c6b0, "exit_mot({:#x})", 4);
    hook_void!(0x11c710, "enter_mot({:#x},{:#x})", 4, 5);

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
fn x3v_motions_and_boarder_helpers() {
    let st = Rc::new(RefCell::new(MockState::default()));
    let Some((mut r, log)) = make_runner(st.clone()) else {
        return;
    };
    let mut mem = TestMem::new();
    set32(&mut r, &mut mem, G_SFX_SYS, 0x0195_1111);

    // 1. WipeOutRecoverControl_Exit 0x108280
    set32(&mut r, &mut mem, CTRL, BDR);
    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x108280, &[CTRL]);
    wipeout_recover_control_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "WipeOutRecoverControl_Exit");

    // 2. AirMotion_Enter 0x108310 & AirMotion_Exit 0x108368
    set32(&mut r, &mut mem, CTRL + 0x20, BDR);
    for st428 in [0u32, 0x0d] {
        set32(&mut r, &mut mem, BDR + 0x428, st428);
        set32(&mut r, &mut mem, BDR + 0x1e4, 0);
        set32(&mut r, &mut mem, BDR + 0x1e8, 9);
        set32(&mut r, &mut mem, BDR + 0x1ec, 9);
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x108310, &[CTRL]);
        air_motion_enter(&mut mem, &mut h, CTRL);
        assert_eq!(h.log, *log.borrow(), "AirMotion_Enter({st428}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x1e4, BDR + 0x1e8, BDR + 0x1ec], "AirMotion_Enter mem");
    }
    set32(&mut r, &mut mem, BDR + 0x138, 123);
    set32(&mut r, &mut mem, BDR + 0x13c, 456);
    call_u(&mut r, 0x108368, &[CTRL]);
    air_motion_exit(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[BDR + 0x138, BDR + 0x13c], "AirMotion_Exit");

    // 3. GroundMotion_Enter 0x109858 & GroundMotion_Exit 0x10aec8
    set32(&mut r, &mut mem, CTRL + 0x0c, BDR);
    set32(&mut r, &mut mem, CTRL + 8, 55);
    set32(&mut r, &mut mem, BDR + 0x1dc, 3);
    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x109858, &[CTRL]);
    ground_motion_enter(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "GroundMotion_Enter log");
    assert_eq_words(&mut r, &mem, &[CTRL + 8, BDR + 0x1dc], "GroundMotion_Enter mem");

    set32(&mut r, &mut mem, BDR + 0x1cc, 99);
    call_u(&mut r, 0x10aec8, &[CTRL]);
    ground_motion_exit(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[BDR + 0x1cc], "GroundMotion_Exit");

    // 4. RailSlideMotion_Enter 0x10b068 & RailSlideMotion_Exit 0x10b090
    set32(&mut r, &mut mem, CTRL + 0x10, BDR);
    set32(&mut r, &mut mem, CTRL + 8, 7);
    set32(&mut r, &mut mem, CTRL + 0x0c, 8);
    call_u(&mut r, 0x10b068, &[CTRL]);
    rail_slide_motion_enter(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[CTRL + 8, CTRL + 0x0c, BDR + 0x288, BDR + 0x28c], "RailSlideMotion_Enter");

    call_u(&mut r, 0x10b090, &[CTRL]);
    rail_slide_motion_exit(&mut mem, CTRL);
    assert_eq_words(&mut r, &mem, &[BDR + 0x284, BDR + 0x288, BDR + 0x28c], "RailSlideMotion_Exit");

    // 5. WipeOutRecoverMotion_Enter 0x110260 & Exit 0x110290
    set32(&mut r, &mut mem, CTRL + 0x0c, BDR);
    set32(&mut r, &mut mem, CTRL + 8, 77);
    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x110260, &[CTRL]);
    wipeout_recover_motion_enter(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "WipeOutRecoverMotion_Enter log");
    assert_eq_words(&mut r, &mem, &[CTRL + 8], "WipeOutRecoverMotion_Enter mem");

    set32(&mut r, &mut mem, CTRL + 8, 88);
    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x110290, &[CTRL]);
    wipeout_recover_motion_exit(&mut mem, &mut h, CTRL);
    assert_eq!(h.log, *log.borrow(), "WipeOutRecoverMotion_Exit log");
    assert_eq_words(&mut r, &mem, &[CTRL + 8], "WipeOutRecoverMotion_Exit mem");

    // 6. cBoarder::cBoarder 0x116828
    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    let ret_ps2 = call_u(&mut r, 0x116828, &[BDR]);
    let ret_port = boarder_construct(&mut mem, &mut h, BDR);
    assert_eq!(ret_port, ret_ps2, "cBoarder::cBoarder ret");
    assert_eq!(h.log, *log.borrow(), "cBoarder::cBoarder log");
    assert_eq_words(
        &mut r,
        &mem,
        &[
            BDR,
            BDR + 0x38,
            BDR + 0x3c,
            BDR + 0x140,
            BDR + 0x14c,
            BDR + 0x150,
            BDR + 0x15c,
            BDR + 0x1c8,
            BDR + 0x448,
            BDR + 0x44c,
            BDR + 0x5810,
            BDR + 0x5ae4,
            BDR + 0x5ae8,
            BDR + 0x5af0,
        ],
        "cBoarder::cBoarder mem",
    );

    // 7. Boarder_ResetSkin 0x116a18
    for flag in [0u32, 1] {
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x116a18, &[BDR, flag]);
        boarder_reset_skin(&mut mem, &mut h, BDR, flag);
        assert_eq!(h.log, *log.borrow(), "Boarder_ResetSkin({flag})");
    }

    // 8. Boarder_SetRiderInfo 0x116a68
    set32(&mut r, &mut mem, STATS + 0x40, 1);
    set32(&mut r, &mut mem, STATS + 0x44, 2);
    call_u(&mut r, 0x116a68, &[BDR, 0x42, STATS]);
    boarder_set_rider_info(&mut mem, BDR, 0x42, STATS);
    assert_eq_words(&mut r, &mem, &[BDR + 0x1b8, BDR + 0x460, BDR + 0x420, BDR + 0x464], "Boarder_SetRiderInfo");

    // 9. Boarder_InitSkinMem 0x116a88
    for small in [0u32, 1] {
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x116a88, &[BDR, small]);
        boarder_init_skin_mem(&mut mem, &mut h, BDR, small);
        assert_eq!(h.log, *log.borrow(), "Boarder_InitSkinMem({small})");
    }

    // 10. Boarder_ResetAnim 0x117170, Boarder_UpdateAnimLayers 0x117180, Boarder_FlushEndedClips 0x117190
    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x117170, &[BDR]);
    boarder_reset_anim(&mut mem, &mut h, BDR);
    assert_eq!(h.log, *log.borrow(), "Boarder_ResetAnim log");
    assert_eq_words(&mut r, &mem, &[BDR + 0x46e4], "Boarder_ResetAnim mem");

    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x117180, &[BDR]);
    boarder_update_anim_layers(&mut mem, &mut h, BDR);
    assert_eq!(h.log, *log.borrow(), "Boarder_UpdateAnimLayers");

    log.borrow_mut().clear();
    let mut h = LogHooks::new(st.borrow().clone());
    call_u(&mut r, 0x117190, &[BDR]);
    boarder_flush_ended_clips(&mut mem, &mut h, BDR);
    assert_eq!(h.log, *log.borrow(), "Boarder_FlushEndedClips");

    // 11. Boarder_SetRestartPoint 0x118068
    call_u(&mut r, 0x118068, &[BDR, PATH_MAIN, PATH_CUR]);
    boarder_set_restart_point(&mut mem, BDR, PATH_MAIN, PATH_CUR);
    assert_eq_words(
        &mut r,
        &mem,
        &[BDR + 0x57a0, BDR + 0x3c4, BDR + 0x57a4, BDR + 0x344, BDR + 0x340, BDR + 0x348, BDR + 0x3a4],
        "Boarder_SetRestartPoint",
    );

    // 12. Boarder_StartReset 0x119be0
    set32(&mut r, &mut mem, BDR + 0x5ae0, RENDER_OBJ);
    set32(&mut r, &mut mem, BDR + 0x57a4, PATH_CUR);
    setf(&mut r, &mut mem, BDR + 0x344, 123.5);
    for &(f418, can_r, delay, fade) in &[
        (0i32, 1u32, 0.5f32, 1.0f32),
        (-1, 0, 0.5, 1.0),
        (-1, 1, -2.0, 0.75),
        (-1, 1, 1.25, 0.5),
    ] {
        set32(&mut r, &mut mem, BDR + 0x418, f418 as u32);
        st.borrow_mut().can_reset_ret = can_r;
        set32(&mut r, &mut mem, RENDER_OBJ + 0x81c, 0);
        set32(&mut r, &mut mem, RENDER_OBJ + 0x820, 0);
        set32(&mut r, &mut mem, RENDER_OBJ + 0x824, 0);
        r.cpu.fpr[12] = delay.to_bits();
        r.cpu.fpr[13] = fade.to_bits();
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x119be0, &[BDR]);
        boarder_start_reset(&mut mem, &mut h, BDR, delay, fade);
        assert_eq!(h.log, *log.borrow(), "Boarder_StartReset({f418},{can_r},{delay}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[RENDER_OBJ + 0x81c, RENDER_OBJ + 0x820, RENDER_OBJ + 0x824],
            "Boarder_StartReset mem",
        );
    }

    // 13. cBoarder::EmitBrakeSpray 0x11a798, Boarder_ResetRender 0x11a7a8, Boarder_Freeze 0x11afa8, Boarder_StartLessonWait 0x11afe8
    for (addr, label) in [
        (0x11a798u32, "EmitBrakeSpray"),
        (0x11a7a8, "ResetRender"),
        (0x11afa8, "Freeze"),
        (0x11afe8, "StartLessonWait"),
    ] {
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, addr, &[BDR]);
        match addr {
            0x11a798 => boarder_emit_brake_spray(&mut mem, &mut h, BDR),
            0x11a7a8 => boarder_reset_render(&mut mem, &mut h, BDR),
            0x11afa8 => boarder_freeze(&mut mem, &mut h, BDR),
            0x11afe8 => boarder_start_lesson_wait(&mut mem, &mut h, BDR),
            _ => unreachable!(),
        }
        assert_eq!(h.log, *log.borrow(), "{label}");
    }

    // 14. Boarder_ChangeMotionState 0x11c648
    set32(&mut r, &mut mem, CTRL, BDR);
    set32(&mut r, &mut mem, BDR + 0x424, 2);
    for new_m in [2u32, 5] {
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x11c648, &[CTRL, new_m]);
        boarder_change_motion_state(&mut mem, &mut h, CTRL, new_m);
        assert_eq!(h.log, *log.borrow(), "Boarder_ChangeMotionState({new_m}) log");
        assert_eq_words(&mut r, &mem, &[BDR + 0x424], "Boarder_ChangeMotionState mem");
    }
}

#[test]
fn x3v_vf8_reset_for_race_and_choose_path() {
    let st = Rc::new(RefCell::new(MockState::default()));
    let Some((mut r, log)) = make_runner(st.clone()) else {
        return;
    };
    let mut mem = TestMem::new();

    // Setup globals for cBoarder::vf8_116ab8
    set32(&mut r, &mut mem, G_APP, APP_OBJ);
    set32(&mut r, &mut mem, APP_OBJ + 0x730, GAME_OBJ);
    setf(&mut r, &mut mem, GAME_OBJ + 0x78, 12.5);
    set32(&mut r, &mut mem, GAME_OBJ + 0x24, CFG_OBJ);
    setf(&mut r, &mut mem, CFG_OBJ + 0x64 + 0x1c, 0.85);
    setf(&mut r, &mut mem, CFG_OBJ + 0x64 + 0x20, 1.35);

    for j in 0..16u32 {
        set32(&mut r, &mut mem, G_MAT_IDENTITY + j * 4, 0x3f80_0000 + j);
    }

    set32(&mut r, &mut mem, BDR + 0x464, STATS);
    setf(&mut r, &mut mem, STATS + 0x60, 72.5);
    setf(&mut r, &mut mem, STATS + 0x70, 0.42);
    set32(&mut r, &mut mem, STATS + 0x40, 1);
    for i in 0..24u32 {
        set8(&mut r, &mut mem, STATS + 0x20 + i, (i as u8).wrapping_mul(7).wrapping_add(3));
    }
    set32(&mut r, &mut mem, BDR + 0x4494, SKEL_HOLDER);
    set32(&mut r, &mut mem, SKEL_HOLDER + 4, 0x0195_9999);
    set32(&mut r, &mut mem, BDR + 0x57a0, PATH_MAIN);
    set32(&mut r, &mut mem, BDR + 0x57a4, PATH_CUR);
    setf(&mut r, &mut mem, PATH_MAIN + 0x38, 5000.0);
    setf(&mut r, &mut mem, PATH_CUR + 0x0c, 10.0);
    setf(&mut r, &mut mem, PATH_CUR + 0x10, 20.0);
    setf(&mut r, &mut mem, PATH_CUR + 0x14, 30.0);
    setvec4(&mut r, &mut mem, BDR + 0x140, [100.0, 200.0, 300.0, 1.0]);
    set32(&mut r, &mut mem, BDR + 0x79c + 0x3f14, 1);

    // Course 8 path array & event
    set32(&mut r, &mut mem, G_AIPATH_SET + 8, 2);
    set32(&mut r, &mut mem, G_AIPATH_SET + 0x0c, PATH_ARR);
    setf(&mut r, &mut mem, PATH_ARR + 0x3c + 0x38, 4200.0);
    setf(&mut r, &mut mem, EVENT_OBJ + 8, 1200.0);

    for &(course, dir, has_skel) in &[
        (0u32, [0.0f32, 0.0, 0.0, 0.0], true),
        (0, [0.0, 1.0, 0.0, 0.0], false),
        (0, [0.0, -1.0, 0.0, 0.0], true),
        (8, [1.0, 2.0, 0.0, 0.0], true),
        (8, [-1.0, 2.0, 0.0, 0.0], true),
        (8, [-1.0, -2.0, 0.0, 0.0], true),
    ] {
        set32(&mut r, &mut mem, G_CAREER_COURSE, course);
        set32(&mut r, &mut mem, BDR + 0x4494, if has_skel { SKEL_HOLDER } else { 0 });
        {
            let mut s = st.borrow_mut();
            s.dir_ret = dir;
            s.start_off_ret = 15.0;
            s.event_ret_idx = 1;
            s.main_path_ret = PATH_MAIN;
            s.rand_fx_ret = 0x1237;
        }
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x116ab8, &[BDR]);
        boarder_vf8_reset_for_race(&mut mem, &mut h, BDR);
        assert_eq!(h.log, *log.borrow(), "vf8_116ab8(c={course},dir={dir:?}) log");
        assert_eq_words(
            &mut r,
            &mem,
            &[
                BDR + 0x18, BDR + 0x1c, BDR + 0x20, BDR + 0x24, BDR + 0x28,
                BDR + 0x40, BDR + 0x50, BDR + 0x54, BDR + 0xf0,
                BDR + 0x100, BDR + 0x114, BDR + 0x12c, BDR + 0x1b4, BDR + 0x1dc,
                BDR + 0x284, BDR + 0x290, BDR + 0x294, BDR + 0x298,
                BDR + 0x350, BDR + 0x35c, BDR + 0x374, BDR + 0x378, BDR + 0x37c, BDR + 0x380,
                BDR + 0x430, BDR + 0x440, BDR + 0x450, BDR + 0x454, BDR + 0x458,
                BDR + 0x4ae0, BDR + 0x4ae0 + 49 * 0x40 + 60,
                BDR + 0x5820 + 0x24c,
            ],
            "vf8_116ab8 mem",
        );
    }

    // Boarder_ChoosePathAhead 0x118830
    set32(&mut r, &mut mem, BDR, VTBL);
    set16(&mut r, &mut mem, VTBL + 0x70, 0x0008);
    set32(&mut r, &mut mem, VTBL + 0x74, VCALL70_FN);
    setvec4(&mut r, &mut mem, BDR + 0x140, [10.0, 20.0, 30.0, 0.0]);
    setvec4(&mut r, &mut mem, BDR + 0x150, [0.0, 500.0, 0.0, 0.0]);
    set32(&mut r, &mut mem, PATH_CUR + 0x38, 50);
    set32(&mut r, &mut mem, PATH_ALT1 + 0x38, 95);
    set32(&mut r, &mut mem, PATH_ALT2 + 0x38, 5);

    {
        let mut s = st.borrow_mut();
        s.sorted_lines = vec![PATH_CUR, PATH_ALT1, PATH_ALT2];
        s.proj_map.insert(PATH_CUR, (100.0, [10.0, 25.0, 30.0, 0.0]));
        s.proj_map.insert(PATH_ALT1, (150.0, [20.0, 25.0, 30.0, 0.0]));
        s.proj_map.insert(PATH_ALT2, (900.0, [30.0, 25.0, 30.0, 0.0])); // too close to end
        s.len_map.insert(PATH_CUR, 2000.0);
        s.len_map.insert(PATH_ALT1, 2000.0);
        s.len_map.insert(PATH_ALT2, 1000.0); // 1000 - 200 = 800 < 900 -> skipped
        s.pos_at_dist_map.insert(PATH_CUR, [10.0, 820.0, 30.0, 0.0]);
        s.pos_at_dist_map.insert(PATH_ALT1, [15.0, 825.0, 30.0, 0.0]);
        s.proj_from_ret = 222.5;
    }

    for &(is_human, char_type, f110, f1c, force_sw, skill, rnd) in &[
        (1u32, 0u32, 0u32, 0.5f32, 0u32, 0.5f32, 10u32),
        (1, 0, 0, 0.5, 1, 0.5, 10),
        (0, 2, 0, 0.5, 0, 0.9, 10),
        (0, 2, 1, -0.1, 0, 0.9, 10),
        (0, 0, 2, 0.05, 0, 0.9, 10),
        (0, 0, 2, 0.5, 0, 0.9, 10),
        (0, 1, 3, 0.2, 0, 0.9, 10),
        (0, 1, 3, 0.5, 0, 0.2, 80), // thresh < rnd -> pref = 50
    ] {
        set32(&mut r, &mut mem, BDR + 0x57a4, PATH_CUR);
        set32(&mut r, &mut mem, BDR + 0x3a4, 7);
        setf(&mut r, &mut mem, BDR + 0x344, 0.0);
        setf(&mut r, &mut mem, BDR + 0x340, 0.0);
        setvec4(&mut r, &mut mem, BDR + 0x360, [0.0; 4]);
        set32(&mut r, &mut mem, BDR + 0x41c, is_human);
        set32(&mut r, &mut mem, BDR + 0x420, char_type);
        set32(&mut r, &mut mem, BDR + 0x110, f110);
        setf(&mut r, &mut mem, BDR + 0x1c, f1c);
        {
            let mut s = st.borrow_mut();
            s.vcall70_ret = skill;
            s.rand_game_ret = rnd;
        }
        log.borrow_mut().clear();
        let mut h = LogHooks::new(st.borrow().clone());
        call_u(&mut r, 0x118830, &[BDR, force_sw]);
        boarder_choose_path_ahead(&mut mem, &mut h, BDR, force_sw);
        let ctx = format!("ChoosePath(h={is_human},ct={char_type},f110={f110},sw={force_sw},rnd={rnd})");
        assert_eq!(h.log, *log.borrow(), "{ctx} log");
        assert_eq_words(
            &mut r,
            &mem,
            &[
                BDR + 0x57a4, BDR + 0x3a4, BDR + 0x344, BDR + 0x340,
                BDR + 0x360, BDR + 0x364, BDR + 0x368, BDR + 0x36c,
            ],
            &ctx,
        );
    }
}
