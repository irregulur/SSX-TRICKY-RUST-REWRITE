//! Bit-for-bit runner tests for `X3r`: all 22 remaining `ported` functions
//! across `tutorial` (9), `animation` (6), `scoring` (4), `wipeout` (2), and
//! `replay` (1) (`0x10ed68..0x236830`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::libsnd_dsp::SndMem;
use tricky_game::small_sys_x3r_check::*;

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

fn r_u32(m: &mut Mem, addr: u32) -> u32 {
    let mut b = [0u8; 4];
    m.read(addr, &mut b).unwrap();
    u32::from_le_bytes(b)
}

fn r_vec4(m: &mut Mem, addr: u32) -> [u32; 4] {
    [
        r_u32(m, addr),
        r_u32(m, addr + 4),
        r_u32(m, addr + 8),
        r_u32(m, addr + 12),
    ]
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

fn set_vec4(r: &mut Runner, mem: &mut TestMem, addr: u32, v: [f32; 4]) {
    for (i, &x) in v.iter().enumerate() {
        set32(r, mem, addr + (i as u32) * 4, x.to_bits());
    }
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
    collide_ret: (u32, [f32; 4], [f32; 4]),
    main_path_ret: u32,
    path0_ret: u32,
    focus_ret: u32,
    rand_ret: u32,
}

impl SmallSysX3rHost for LogHost {
    fn collide_boarder_sph_tree(
        &mut self,
        _mem: &mut dyn SndMem,
        roller_sph: u32,
        boarder_sph: u32,
    ) -> (u32, [f32; 4], [f32; 4]) {
        self.log
            .push(format!("collide({roller_sph:#x},{boarder_sph:#x})"));
        self.collide_ret
    }
    fn rigid_body_add_impulse(
        &mut self,
        _mem: &mut dyn SndMem,
        body: u32,
        r: [f32; 4],
        impulse: [f32; 4],
    ) {
        self.log.push(format!(
            "imp({body:#x},{:08x},{:08x},{:08x},{:08x}|{:08x},{:08x},{:08x},{:08x})",
            r[0].to_bits(),
            r[1].to_bits(),
            r[2].to_bits(),
            r[3].to_bits(),
            impulse[0].to_bits(),
            impulse[1].to_bits(),
            impulse[2].to_bits(),
            impulse[3].to_bits(),
        ));
    }
    fn roller_on_hit(&mut self, _mem: &mut dyn SndMem, roller: u32, arg: u32) {
        self.log.push(format!("roller_hit({roller:#x},{arg})"));
    }
    fn lesson_man_set_state(&mut self, _mem: &mut dyn SndMem, this: u32, state: u32) {
        self.log.push(format!("set_state({this:#x},{state})"));
    }
    fn pad_save_state(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, dst: u32) {
        self.log
            .push(format!("pad_save({fn_ptr:#x},{this:#x},{dst:#x})"));
    }
    fn pad_load_state(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, src: &[u8; 32]) {
        self.log
            .push(format!("pad_load({fn_ptr:#x},{this:#x},{src:02x?})"));
    }
    fn pad_restore_state(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, src: u32) {
        self.log
            .push(format!("pad_restore({fn_ptr:#x},{this:#x},{src:#x})"));
    }
    fn bx_list_delete_all(&mut self, _mem: &mut dyn SndMem, mgr: u32, list_id: u32) {
        self.log.push(format!("bx_del({mgr:#x},{list_id})"));
    }
    fn hud_hide_item(&mut self, _mem: &mut dyn SndMem, hud: u32, item: u32, arg2: u32) {
        self.log.push(format!("hud_hide({hud:#x},{item},{arg2})"));
    }
    fn camera_reset(&mut self, _mem: &mut dyn SndMem, cam: u32) {
        self.log.push(format!("cam_reset({cam:#x})"));
    }
    fn boarder_render_reset(&mut self, _mem: &mut dyn SndMem, render: u32) {
        self.log.push(format!("brender_reset({render:#x})"));
    }
    fn game_reset_world(&mut self, _mem: &mut dyn SndMem, world: u32) {
        self.log.push(format!("world_reset({world:#x})"));
    }
    fn lesson_restart_rider(&mut self, _mem: &mut dyn SndMem, lesson: u32) {
        self.log.push(format!("lesson_restart({lesson:#x})"));
    }
    fn camera_cut(&mut self, _mem: &mut dyn SndMem, cam: u32) {
        self.log.push(format!("cam_cut({cam:#x})"));
    }
    fn camera_force_cut_fade(&mut self, _mem: &mut dyn SndMem) {
        self.log.push("cam_fade()".to_string());
    }
    fn ai_path_set_get_main_path(&mut self, _mem: &mut dyn SndMem, set: u32) -> u32 {
        self.log.push(format!("main_path({set:#x})"));
        self.main_path_ret
    }
    fn ai_path_set_get_path(&mut self, _mem: &mut dyn SndMem, set: u32, idx: u32) -> u32 {
        self.log.push(format!("get_path({set:#x},{idx})"));
        self.path0_ret
    }
    fn boarder_set_restart_point(
        &mut self,
        _mem: &mut dyn SndMem,
        boarder: u32,
        main_path: u32,
        path0: u32,
    ) {
        self.log.push(format!(
            "set_restart({boarder:#x},{main_path:#x},{path0:#x})"
        ));
    }
    fn boarder_vcall_48(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) {
        self.log.push(format!("bv48({fn_ptr:#x},{this:#x})"));
    }
    fn boarder_start_lesson_wait(&mut self, _mem: &mut dyn SndMem, boarder: u32) {
        self.log.push(format!("lesson_wait({boarder:#x})"));
    }
    fn file_load_into(&mut self, _mem: &mut dyn SndMem, path: u32, dst: u32, len: u32) {
        self.log
            .push(format!("file_load({path:#x},{dst:#x},{len:#x})"));
    }
    fn score_reset(&mut self, _mem: &mut dyn SndMem, score: u32) {
        self.log.push(format!("score_reset({score:#x})"));
    }
    fn score_bank_points(&mut self, _mem: &mut dyn SndMem, score: u32) {
        self.log.push(format!("score_bank({score:#x})"));
    }
    fn game_is_lead_or_focus_rider(
        &mut self,
        _mem: &mut dyn SndMem,
        game: u32,
        rider_idx: u32,
    ) -> u32 {
        self.log.push(format!("is_focus({game:#x},{rider_idx})"));
        self.focus_ret
    }
    fn broadphase_move_box(&mut self, _mem: &mut dyn SndMem, bp: u32, box_ptr: u32) {
        self.log.push(format!("bp_move({bp:#x},{box_ptr:#x})"));
    }
    fn anim_node_tick_delay(&mut self, _mem: &mut dyn SndMem, node: u32) {
        self.log.push(format!("tick_delay({node:#x})"));
    }
    fn anim_object_node_update(&mut self, _mem: &mut dyn SndMem, node: u32) {
        self.log.push(format!("obj_upd({node:#x})"));
    }
    fn anim_combo_vcall_e0(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32) {
        self.log.push(format!("combo_e0({fn_ptr:#x},{this:#x})"));
    }
    fn anim_frame_vcall_10(&mut self, _mem: &mut dyn SndMem, fn_ptr: u32, this: u32, t: f32) {
        self.log.push(format!(
            "frame_v10({fn_ptr:#x},{this:#x},{:08x})",
            t.to_bits()
        ));
    }
    fn anim_frame_mul_matrix(&mut self, _mem: &mut dyn SndMem, frame: u32, mat: u32) {
        self.log.push(format!("frame_mul({frame:#x},{mat:#x})"));
    }
    fn mesh_anim_apply_frames(&mut self, _mem: &mut dyn SndMem, node: u32) {
        self.log.push(format!("mesh_apply({node:#x})"));
    }
    fn rand_fx(&mut self, _mem: &mut dyn SndMem) -> u32 {
        self.log.push("rand_fx()".to_string());
        self.rand_ret
    }
    fn tex_flip_set_frame(&mut self, _mem: &mut dyn SndMem, tex_flip: u32, frame: u32) {
        self.log
            .push(format!("texflip_set({tex_flip:#x},{frame})"));
    }
}

#[test]
fn wipeout_and_replay_match() {
    let Some(mut r) = make_runner() else { return };

    // 1. Ragdoll_HitRoller (0x10ed68)
    let ragdoll = HEAP_BASE + 0x100;
    let roller = HEAP_BASE + 0x400;
    let boarder = HEAP_BASE + 0x800;

    let cases: [(u32, [f32; 4], [f32; 4], [f32; 4]); 3] = [
        (0, [0.0, 1.0, 0.0, 0.0], [1.0, 2.0, 3.0, 0.0], [0.0, -5.0, 0.0, 0.0]),
        (1, [0.0, 2.0, 0.0, 0.0], [1.0, 2.0, 3.0, 0.0], [0.0, 5.0, 0.0, 0.0]),
        (1, [1.5, 2.0, -0.5, 0.0], [10.0, 4.0, -2.0, 0.0], [-6.0, -12.0, 3.0, 0.0]),
    ];

    for (case_idx, (hit, raw_n, pt, vel1)) in cases.into_iter().enumerate() {
        let mut mem = TestMem::new();
        set32(&mut r, &mut mem, ragdoll + 0x60, boarder);
        set32(&mut r, &mut mem, ragdoll + 0x78, 0.25_f32.to_bits());
        set32(&mut r, &mut mem, roller + 0x38, 0.125_f32.to_bits());
        let i1 = [0.2_f32, 0.01, -0.02, 0.01, 0.3, 0.03, -0.02, 0.03, 0.4];
        let i2 = [0.15_f32, -0.01, 0.02, -0.01, 0.25, 0.0, 0.02, 0.0, 0.35];
        for (k, &v) in i1.iter().enumerate() {
            set32(&mut r, &mut mem, ragdoll + 0x7c + (k as u32) * 4, v.to_bits());
        }
        for (k, &v) in i2.iter().enumerate() {
            set32(&mut r, &mut mem, roller + 0x3c + (k as u32) * 4, v.to_bits());
        }
        set_vec4(&mut r, &mut mem, ragdoll + 0xa0, [9.0, 3.0, -1.5, 0.0]);
        set_vec4(&mut r, &mut mem, ragdoll + 0xe0, vel1);
        set_vec4(&mut r, &mut mem, ragdoll + 0xf0, [0.5, -0.25, 0.75, 0.0]);
        set_vec4(&mut r, &mut mem, roller + 0x60, [11.0, 5.0, -2.5, 0.0]);
        set_vec4(&mut r, &mut mem, roller + 0xa0, [1.0, 2.0, -1.0, 0.0]);
        set_vec4(&mut r, &mut mem, roller + 0xb0, [-0.2, 0.4, -0.1, 0.0]);

        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let l = log_emu.clone();
            r.stub(0x2394a8, move |cpu, m| {
                let a0 = cpu.gpr[4] as u32;
                let a1 = cpu.gpr[5] as u32;
                let n_out = cpu.gpr[6] as u32;
                let p_out = cpu.gpr[7] as u32;
                l.borrow_mut().push(format!("collide({a0:#x},{a1:#x})"));
                for i in 0..4 {
                    m.write_u32(n_out + (i as u32) * 4, raw_n[i].to_bits());
                    m.write_u32(p_out + (i as u32) * 4, pt[i].to_bits());
                }
                cpu.gpr[2] = hit as u128;
            });
        }
        {
            let l = log_emu.clone();
            r.stub(0x154338, move |cpu, m| {
                let body = cpu.gpr[4] as u32;
                let rp = cpu.gpr[5] as u32;
                let ip = cpu.gpr[6] as u32;
                l.borrow_mut().push(format!(
                    "imp({body:#x},{:08x},{:08x},{:08x},{:08x}|{:08x},{:08x},{:08x},{:08x})",
                    r_u32(m, rp),
                    r_u32(m, rp + 4),
                    r_u32(m, rp + 8),
                    r_u32(m, rp + 12),
                    r_u32(m, ip),
                    r_u32(m, ip + 4),
                    r_u32(m, ip + 8),
                    r_u32(m, ip + 12),
                ));
            });
        }
        {
            let l = log_emu.clone();
            r.stub(0x13f448, move |cpu, _| {
                l.borrow_mut()
                    .push(format!("roller_hit({:#x},{})", cpu.gpr[4] as u32, cpu.gpr[5] as u32));
            });
        }
        r.stub(0x102f50, |cpu, m| {
            let dst = cpu.gpr[4] as u32;
            let src = cpu.gpr[5] as u32;
            let s = f32::from_bits(cpu.fpr[12]);
            for i in 0..4u32 {
                let v = f32::from_bits(r_u32(m, src + i * 4)) * s;
                m.write_u32(dst + i * 4, v.to_bits());
            }
            cpu.gpr[2] = dst as u128;
        });

        call_runner(&mut r, 0x10ed68, &[ragdoll, roller]);
        let mut host = LogHost {
            collide_ret: (hit, raw_n, pt),
            ..Default::default()
        };
        ragdoll_hit_roller(&mut mem, &mut host, ragdoll, roller);
        assert_eq!(host.log, *log_emu.borrow(), "Ragdoll_HitRoller case {case_idx}");
    }

    // 2. CollBody_GetActiveBounds (0x236830) — ZERO STUBS
    let body = HEAP_BASE + 0x1000;
    let min_out = HEAP_BASE + 0x1500;
    let max_out = HEAP_BASE + 0x1520;
    for (case_idx, (mask, count)) in [(0u32, 0i32), (0x5, 0), (0b1011, 4)].into_iter().enumerate() {
        let mut mem = TestMem::new();
        set_vec4(&mut r, &mut mem, body + 0x10, [10.0, -5.0, 20.0, 1.0]);
        set32(&mut r, &mut mem, body + 0x20, 3.5_f32.to_bits());
        set32(&mut r, &mut mem, body + 0x24, mask);
        set32(&mut r, &mut mem, body + 0x28, count as u32);
        for i in 0..4u32 {
            let cur = body + i * 0x20;
            set_vec4(
                &mut r,
                &mut mem,
                cur + 0x30,
                [(i as f32) * 10.0 - 15.0, (i as f32) * -4.0 + 3.0, (i as f32) * 7.0, 1.0],
            );
            let rad = 1.25_f32 + (i as f32) * 0.5;
            set32(&mut r, &mut mem, cur + 0x40, rad.to_bits());
        }
        call_runner(&mut r, 0x236830, &[body, min_out, max_out]);
        coll_body_get_active_bounds(&mut mem, body, min_out, max_out);
        let got_min = [mem.r32(min_out), mem.r32(min_out + 4), mem.r32(min_out + 8), mem.r32(min_out + 12)];
        let got_max = [mem.r32(max_out), mem.r32(max_out + 4), mem.r32(max_out + 8), mem.r32(max_out + 12)];
        assert_eq!(got_min, r_vec4(&mut r.mem, min_out), "CollBody min case {case_idx}");
        assert_eq!(got_max, r_vec4(&mut r.mem, max_out), "CollBody max case {case_idx}");
    }

    // 3. Replay_IsPlaying (0x21bfd0) — ZERO STUBS
    let app = HEAP_BASE + 0x2000;
    let game = HEAP_BASE + 0x3000;
    let replay = HEAP_BASE + 0x4000;
    for (has_replay, state) in [(false, 0i32), (true, 0), (true, 1), (true, 9), (true, 10), (true, -1)] {
        let mut mem = TestMem::new();
        set32(&mut r, &mut mem, G_APP, app);
        set32(&mut r, &mut mem, app + 0x730, game);
        let rp = if has_replay { replay } else { 0 };
        set32(&mut r, &mut mem, game + 0x40, rp);
        if has_replay {
            set32(&mut r, &mut mem, replay + 0x20, state as u32);
        }
        let emu = call_runner(&mut r, 0x21bfd0, &[]);
        let rust = replay_is_playing(&mem);
        assert_eq!(rust, emu, "Replay_IsPlaying ({has_replay}, {state})");
    }
}

#[test]
fn tutorial_and_scoring_match() {
    let Some(mut r) = make_runner() else { return };
    let mut mem = TestMem::new();

    let app = HEAP_BASE + 0x01000;
    let game = HEAP_BASE + 0x02000;
    let riders_mgr = HEAP_BASE + 0x03000;
    let r16 = HEAP_BASE + 0x04000;
    let boarder = HEAP_BASE + 0x06000;
    let pad_slot = HEAP_BASE + 0x0e000;
    let pad = HEAP_BASE + 0x0e100;
    let pad_vt = HEAP_BASE + 0x0e200;
    let lesson = HEAP_BASE + 0x10000;
    let rec = HEAP_BASE + 0x11000;

    set32(&mut r, &mut mem, G_APP, app);
    set32(&mut r, &mut mem, app + 0x730, game);
    set32(&mut r, &mut mem, game + 0x1c, riders_mgr);
    set32(&mut r, &mut mem, riders_mgr + 0x8c, r16);
    set32(&mut r, &mut mem, r16, boarder);
    set32(&mut r, &mut mem, r16 + 0x870, pad_slot);
    set32(&mut r, &mut mem, pad_slot, pad);
    set32(&mut r, &mut mem, pad + 0x38, pad_vt);
    set16(&mut r, &mut mem, pad_vt + 0x38, 4u16);
    set32(&mut r, &mut mem, pad_vt + 0x3c, 0x002f_0000);
    set16(&mut r, &mut mem, pad_vt + 0x40, 8u16);
    set32(&mut r, &mut mem, pad_vt + 0x44, 0x002f_0010);

    // 1. LessonMan_Reset (0x14b5a8)
    for off in (0..0xb0u32).step_by(4) {
        set32(&mut r, &mut mem, lesson + off, 0xdead_beef);
    }
    let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
    r.stub(0x2cc808, |cpu, m| {
        let dst = cpu.gpr[4] as u32;
        let val = cpu.gpr[5] as u8;
        let len = cpu.gpr[6] as u32;
        m.write(dst, &vec![val; len as usize]);
    });
    {
        let l = log_emu.clone();
        r.stub(0x14baa8, move |cpu, _| {
            l.borrow_mut()
                .push(format!("set_state({:#x},{})", cpu.gpr[4] as u32, cpu.gpr[5] as u32));
        });
    }
    call_runner(&mut r, 0x14b5a8, &[lesson]);
    let mut host = LogHost::default();
    lesson_man_reset(&mut mem, &mut host, lesson);
    assert_eq!(host.log, *log_emu.borrow(), "LessonMan_Reset log");
    for off in (0..0xb0u32).step_by(4) {
        assert_eq!(mem.r32(lesson + off), r_u32(&mut r.mem, lesson + off), "LessonMan_Reset +{off:#x}");
    }

    // 2. LessonMan_PreviewLoadPad (0x14b7c8)
    for st in [4u32, 5] {
        set32(&mut r, &mut mem, lesson + 0x0c, st);
        set32(&mut r, &mut mem, lesson + 0x46c, rec);
        set32(&mut r, &mut mem, rec, 2);
        for i in 0..32u32 {
            let a = rec + 2 * 0x2c + 0x24 + i;
            set8(&mut r, &mut mem, a, (0x30 + i) as u8);
        }
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let l = log_emu.clone();
            r.stub(0x002f_0000, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "pad_save({:#x},{:#x},{:#x})",
                    0x002f_0000u32, cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
            });
        }
        {
            let l = log_emu.clone();
            r.stub(0x002f_0010, move |cpu, m| {
                let src = cpu.gpr[5] as u32;
                let mut buf = [0u8; 32];
                m.read(src, &mut buf).unwrap();
                l.borrow_mut().push(format!(
                    "pad_load({:#x},{:#x},{buf:02x?})",
                    0x002f_0010u32, cpu.gpr[4] as u32
                ));
            });
        }
        call_runner(&mut r, 0x14b7c8, &[lesson]);
        let mut host = LogHost::default();
        lesson_man_preview_load_pad(&mut mem, &mut host, lesson);
        assert_eq!(host.log, *log_emu.borrow(), "LessonMan_PreviewLoadPad st={st}");
    }

    // 3. LessonMan_AdvanceAndRestorePad (0x14b8a8)
    for (st, cur, max) in [(4u32, 1u32, 5u32), (5, 2, 5), (5, 5, 5), (7, 3, 5), (7, 5, 5)] {
        set32(&mut r, &mut mem, lesson + 0x0c, st);
        set32(&mut r, &mut mem, lesson + 0x46c, rec);
        set32(&mut r, &mut mem, rec, cur);
        set32(&mut r, &mut mem, rec + 4, max);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let l = log_emu.clone();
            r.stub(0x002f_0010, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "pad_restore({:#x},{:#x},{:#x})",
                    0x002f_0010u32, cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
            });
        }
        call_runner(&mut r, 0x14b8a8, &[lesson]);
        let mut host = LogHost::default();
        lesson_man_advance_and_restore_pad(&mut mem, &mut host, lesson);
        assert_eq!(host.log, *log_emu.borrow(), "LessonMan_AdvanceAndRestorePad ({st},{cur},{max})");
        assert_eq!(mem.r32(rec), r_u32(&mut r.mem, rec));
    }

    // 4. LessonMan_RestorePad (0x14b958)
    for st in [4u32, 5] {
        set32(&mut r, &mut mem, lesson + 0x0c, st);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let l = log_emu.clone();
            r.stub(0x002f_0010, move |cpu, _| {
                l.borrow_mut().push(format!(
                    "pad_restore({:#x},{:#x},{:#x})",
                    0x002f_0010u32, cpu.gpr[4] as u32, cpu.gpr[5] as u32
                ));
            });
        }
        call_runner(&mut r, 0x14b958, &[lesson]);
        let mut host = LogHost::default();
        lesson_man_restore_pad(&mut mem, &mut host, lesson);
        assert_eq!(host.log, *log_emu.borrow(), "LessonMan_RestorePad st={st}");
    }

    // 5. Lesson_SetTrickSeen (0x14c2a8), Lesson_OnBoarderEvent (0x14d928), Lesson_SetAttemptDone (0x14d930)
    set32(&mut r, &mut mem, lesson + 0x64, 0);
    call_runner(&mut r, 0x14c2a8, &[lesson]);
    lesson_set_trick_seen(&mut mem, lesson);
    assert_eq!(mem.r32(lesson + 0x64), r_u32(&mut r.mem, lesson + 0x64));

    call_runner(&mut r, 0x14d928, &[]);
    lesson_on_boarder_event();

    for init in [0u32, 7] {
        set32(&mut r, &mut mem, lesson + 0x54, init);
        call_runner(&mut r, 0x14d930, &[lesson]);
        lesson_set_attempt_done(&mut mem, lesson);
        assert_eq!(mem.r32(lesson + 0x54), r_u32(&mut r.mem, lesson + 0x54));
    }

    // 6. Lesson_ResetScene (0x14d7d0)
    set32(&mut r, &mut mem, game + 0x38, 0x0196_0001);
    set32(&mut r, &mut mem, game + 0xa0, 0x0196_0002);
    set32(&mut r, &mut mem, game + 0x14, 0x0196_0003);
    set32(&mut r, &mut mem, game + 0x34, 0x0196_0004);
    set32(&mut r, &mut mem, boarder + 0x5ae0, 0x0196_0005);
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x17da50, move |c, _| l1.borrow_mut().push(format!("bx_del({:#x},{})", c.gpr[4] as u32, c.gpr[5] as u32)));
        let l2 = log_emu.clone();
        r.stub(0x1a7860, move |c, _| l2.borrow_mut().push(format!("hud_hide({:#x},{},{})", c.gpr[4] as u32, c.gpr[5] as u32, c.gpr[6] as u32)));
        let l3 = log_emu.clone();
        r.stub(0x173a98, move |c, _| l3.borrow_mut().push(format!("cam_reset({:#x})", c.gpr[4] as u32)));
        let l4 = log_emu.clone();
        r.stub(0x136ea0, move |c, _| l4.borrow_mut().push(format!("brender_reset({:#x})", c.gpr[4] as u32)));
        let l5 = log_emu.clone();
        r.stub(0x115dc0, move |c, _| l5.borrow_mut().push(format!("world_reset({:#x})", c.gpr[4] as u32)));
        let l6 = log_emu.clone();
        r.stub(0x14d898, move |c, _| l6.borrow_mut().push(format!("lesson_restart({:#x})", c.gpr[4] as u32)));
        let l7 = log_emu.clone();
        r.stub(0x177db0, move |c, _| l7.borrow_mut().push(format!("cam_cut({:#x})", c.gpr[4] as u32)));
        let l8 = log_emu.clone();
        r.stub(0x174c48, move |_, _| l8.borrow_mut().push("cam_fade()".to_string()));
        call_runner(&mut r, 0x14d7d0, &[]);
        let mut host = LogHost::default();
        lesson_reset_scene(&mut mem, &mut host);
        assert_eq!(host.log, *log_emu.borrow(), "Lesson_ResetScene");
    }

    // 7. Lesson_RestartRider (0x14d898) — fresh runner so 0x14d898 is not stubbed
    let mut r = make_runner().unwrap();
    set32(&mut r, &mut mem, G_APP, app);
    set32(&mut r, &mut mem, app + 0x730, game);
    set32(&mut r, &mut mem, game + 0x1c, riders_mgr);
    set32(&mut r, &mut mem, riders_mgr + 0x8c, r16);
    set32(&mut r, &mut mem, r16, boarder);
    let b_vt = HEAP_BASE + 0x0f000;
    set32(&mut r, &mut mem, boarder, b_vt);
    set16(&mut r, &mut mem, b_vt + 0x48, 0x10u16);
    set32(&mut r, &mut mem, b_vt + 0x4c, 0x002f_0020);
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x197ef0, move |c, _| {
            l1.borrow_mut().push(format!("main_path({:#x})", c.gpr[4] as u32));
            c.gpr[2] = 0x0197_0100;
        });
        let l2 = log_emu.clone();
        r.stub(0x197ef8, move |c, _| {
            l2.borrow_mut().push(format!("get_path({:#x},{})", c.gpr[4] as u32, c.gpr[5] as u32));
            c.gpr[2] = 0x0197_0200;
        });
        let l3 = log_emu.clone();
        r.stub(0x118068, move |c, _| {
            l3.borrow_mut().push(format!(
                "set_restart({:#x},{:#x},{:#x})",
                c.gpr[4] as u32, c.gpr[5] as u32, c.gpr[6] as u32
            ));
        });
        let l4 = log_emu.clone();
        r.stub(0x002f_0020, move |c, _| {
            l4.borrow_mut().push(format!("bv48({:#x},{:#x})", 0x002f_0020u32, c.gpr[4] as u32));
        });
        let l5 = log_emu.clone();
        r.stub(0x11afe8, move |c, _| {
            l5.borrow_mut().push(format!("lesson_wait({:#x})", c.gpr[4] as u32));
        });
        call_runner(&mut r, 0x14d898, &[]);
        let mut host = LogHost {
            main_path_ret: 0x0197_0100,
            path0_ret: 0x0197_0200,
            ..Default::default()
        };
        lesson_restart_rider(&mut mem, &mut host);
        assert_eq!(host.log, *log_emu.borrow(), "Lesson_RestartRider");
    }

    // 8. TrickDef_Load (0x154580) & TrickDef_Unload (0x1545b8)
    {
        set32(&mut r, &mut mem, G_TRICK_DEF_LOADED, 0);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l = log_emu.clone();
        r.stub(0x2c82f0, move |c, _| {
            l.borrow_mut().push(format!(
                "file_load({:#x},{:#x},{:#x})",
                c.gpr[4] as u32, c.gpr[5] as u32, c.gpr[6] as u32
            ));
        });
        call_runner(&mut r, 0x154580, &[]);
        let mut host = LogHost::default();
        trick_def_load(&mut mem, &mut host);
        assert_eq!(host.log, *log_emu.borrow(), "TrickDef_Load");
        assert_eq!(mem.r32(G_TRICK_DEF_LOADED), r_u32(&mut r.mem, G_TRICK_DEF_LOADED));

        call_runner(&mut r, 0x1545b8, &[]);
        trick_def_unload(&mut mem);
        assert_eq!(mem.r32(G_TRICK_DEF_LOADED), r_u32(&mut r.mem, G_TRICK_DEF_LOADED));
    }

    // 9. Score_Init (0x1553a8)
    let score = HEAP_BASE + 0x12000;
    for off in (0x15c..0x250u32).step_by(4) {
        set32(&mut r, &mut mem, score + off, 0x1234_5678);
    }
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x155a20, move |c, _| l1.borrow_mut().push(format!("score_reset({:#x})", c.gpr[4] as u32)));
        let l2 = log_emu.clone();
        r.stub(0x155aa8, move |c, _| l2.borrow_mut().push(format!("score_bank({:#x})", c.gpr[4] as u32)));
        let emu = call_runner(&mut r, 0x1553a8, &[score]);
        let mut host = LogHost::default();
        let rust = score_init(&mut mem, &mut host, score);
        assert_eq!(rust, emu);
        assert_eq!(host.log, *log_emu.borrow(), "Score_Init");
        for off in (0x15c..0x250u32).step_by(4) {
            assert_eq!(mem.r32(score + off), r_u32(&mut r.mem, score + off));
        }
    }

    // 10. Score_IsFocusPlayer (0x157c50)
    set32(&mut r, &mut mem, score + 0x24c, boarder);
    set32(&mut r, &mut mem, boarder + 0x460, 3);
    for (focus_ret, b418) in [(0u32, -1i32), (1, 0), (1, 5), (1, -1)] {
        set32(&mut r, &mut mem, boarder + 0x418, b418 as u32);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l = log_emu.clone();
        r.stub(0x17f1f0, move |c, _| {
            l.borrow_mut()
                .push(format!("is_focus({:#x},{})", c.gpr[4] as u32, c.gpr[5] as u32));
            c.gpr[2] = focus_ret as u128;
        });
        let emu = call_runner(&mut r, 0x157c50, &[score]);
        let mut host = LogHost {
            focus_ret,
            ..Default::default()
        };
        let rust = score_is_focus_player(&mut mem, &mut host, score);
        assert_eq!(rust, emu, "Score_IsFocusPlayer ({focus_ret}, {b418})");
        assert_eq!(host.log, *log_emu.borrow());
    }
}

#[test]
fn animation_all_6_match() {
    let Some(mut r) = make_runner() else { return };
    let mut mem = TestMem::new();

    let app = HEAP_BASE + 0x01000;
    let game = HEAP_BASE + 0x02000;
    let bp = HEAP_BASE + 0x03000;
    let node = HEAP_BASE + 0x10000;
    let obj = HEAP_BASE + 0x11000;

    set32(&mut r, &mut mem, G_APP, app);
    set32(&mut r, &mut mem, app + 0x730, game);
    set32(&mut r, &mut mem, game + 0x30, bp);

    // 1. AnimObjectNode_RefitBox (0x198fc0)
    set32(&mut r, &mut mem, node + 0x64, obj);
    set_vec4(&mut r, &mut mem, obj, [10.0, 20.0, -5.0, 1.0]);
    set_vec4(&mut r, &mut mem, obj + 0x10, [2.5, 3.5, 4.5, 0.0]);
    {
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l = log_emu.clone();
        r.stub(0x14fe68, move |c, _| {
            l.borrow_mut()
                .push(format!("bp_move({:#x},{:#x})", c.gpr[4] as u32, c.gpr[5] as u32));
        });
        call_runner(&mut r, 0x198fc0, &[node]);
        let mut host = LogHost::default();
        anim_object_node_refit_box(&mut mem, &mut host, node);
        assert_eq!(host.log, *log_emu.borrow());
        for off in [0x20u32, 0x30] {
            let got = [
                mem.r32(obj + off),
                mem.r32(obj + off + 4),
                mem.r32(obj + off + 8),
                mem.r32(obj + off + 12),
            ];
            assert_eq!(got, r_vec4(&mut r.mem, obj + off));
        }
    }

    // 2. cAnimComboNode::Update (0x19a218)
    let vt = HEAP_BASE + 0x12000;
    set32(&mut r, &mut mem, node + 0x54, vt);
    set16(&mut r, &mut mem, vt + 0xe0, 4u16);
    set32(&mut r, &mut mem, vt + 0xe4, 0x002f_0030);
    for (f19, f18, f1a, t, dt, tmax) in [
        (1u8, 1u8, 0u8, 0.5_f32, 0.1_f32, 1.0_f32),
        (0, 0, 0, 0.5, 0.1, 1.0),
        (0, 1, 0, 0.5, 0.25, 1.0),
        (0, 1, 0, 0.9, 0.25, 1.0),
        (0, 1, 1, 0.9, 0.25, 1.0),
    ] {
        set8(&mut r, &mut mem, node + 0x19, f19);
        set8(&mut r, &mut mem, node + 0x18, f18);
        set8(&mut r, &mut mem, node + 0x1a, f1a);
        set32(&mut r, &mut mem, node + 0x0c, t.to_bits());
        set32(&mut r, &mut mem, node + 0x08, dt.to_bits());
        set32(&mut r, &mut mem, node + 0x14, tmax.to_bits());
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x199030, move |c, _| l1.borrow_mut().push(format!("tick_delay({:#x})", c.gpr[4] as u32)));
        let l2 = log_emu.clone();
        r.stub(0x199058, move |c, _| l2.borrow_mut().push(format!("obj_upd({:#x})", c.gpr[4] as u32)));
        let l3 = log_emu.clone();
        r.stub(0x002f_0030, move |c, _| {
            l3.borrow_mut().push(format!("combo_e0({:#x},{:#x})", 0x002f_0030u32, c.gpr[4] as u32));
        });
        call_runner(&mut r, 0x19a218, &[node]);
        let mut host = LogHost::default();
        c_anim_combo_node_update(&mut mem, &mut host, node);
        assert_eq!(host.log, *log_emu.borrow());
        assert_eq!(mem.r32(node + 0x0c), r_u32(&mut r.mem, node + 0x0c));
        assert_eq!(mem.r8(node + 0x18), r_u8(&mut r.mem, node + 0x18));
        assert_eq!(mem.r8(node + 0x19), r_u8(&mut r.mem, node + 0x19));
    }

    // 3. AnimComboNode_ApplyFrames (0x19a478)
    let frames = HEAP_BASE + 0x13000;
    let fvt = HEAP_BASE + 0x14000;
    let owner = HEAP_BASE + 0x15000;
    let desc = HEAP_BASE + 0x15200;
    let entries = HEAP_BASE + 0x15300;
    let mats = HEAP_BASE + 0x16000;
    set16(&mut r, &mut mem, fvt + 0x10, 0u16);
    set32(&mut r, &mut mem, fvt + 0x14, 0x002f_0040);
    for i in 0..2u32 {
        set32(&mut r, &mut mem, frames + i * 0xd0 + 0x8c, fvt);
    }
    set32(&mut r, &mut mem, node + 0x74, owner);
    set32(&mut r, &mut mem, owner + 0xc0, desc);
    set32(&mut r, &mut mem, desc + 4, 3);
    set32(&mut r, &mut mem, desc + 8, entries);
    set32(&mut r, &mut mem, entries + 0x10, 1);
    set32(&mut r, &mut mem, entries + 0x18 + 0x10, 0);
    set32(&mut r, &mut mem, entries + 0x30 + 0x10, 1);
    set32(&mut r, &mut mem, node + 0x78, 2);
    set32(&mut r, &mut mem, node + 0x84, mats);
    set32(&mut r, &mut mem, node + 0x0c, 0.75_f32.to_bits());
    for (has_frames, f18, f1b, f19) in [(false, 1u8, 0u8, 0u8), (true, 0, 0, 1), (true, 0, 1, 0), (true, 0, 1, 1), (true, 1, 0, 0)] {
        set32(&mut r, &mut mem, node + 0x7c, if has_frames { frames } else { 0 });
        set8(&mut r, &mut mem, node + 0x18, f18);
        set8(&mut r, &mut mem, node + 0x1b, f1b);
        set8(&mut r, &mut mem, node + 0x19, f19);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x002f_0040, move |c, _| {
            l1.borrow_mut().push(format!(
                "frame_v10({:#x},{:#x},{:08x})",
                0x002f_0040u32, c.gpr[4] as u32, c.fpr[12]
            ));
        });
        let l2 = log_emu.clone();
        r.stub(0x1cb658, move |c, _| {
            l2.borrow_mut().push(format!("frame_mul({:#x},{:#x})", c.gpr[4] as u32, c.gpr[5] as u32));
        });
        let l3 = log_emu.clone();
        r.stub(0x199258, move |c, _| {
            l3.borrow_mut().push(format!("mesh_apply({:#x})", c.gpr[4] as u32));
        });
        call_runner(&mut r, 0x19a478, &[node]);
        let mut host = LogHost::default();
        anim_combo_node_apply_frames(&mut mem, &mut host, node);
        assert_eq!(host.log, *log_emu.borrow(), "AnimComboNode_ApplyFrames ({has_frames},{f18},{f1b},{f19})");
    }

    // 4. cAnimTexFlipNode::Update (0x19a778)
    for (rate, acc, rnd_mode, count, cur_frame, rnd_val) in [
        (0.0_f32, 0.5_f32, 0u32, 4u32, 1u32, 0u32),
        (0.25, 0.5, 0, 4, 1, 0),
        (0.6, 0.5, 0, 4, 2, 0),
        (0.6, 0.5, 0, 4, 3, 0),
        (0.6, 0.5, 1, 1, 0, 0x1234_5678),
        (0.6, 0.5, 1, 6, 0, 0x0000_0000),
        (0.6, 0.5, 1, 6, 0, 0x0040_0000),
        (0.6, 0.5, 1, 6, 0, 0x007f_ffff),
    ] {
        set32(&mut r, &mut mem, node + 0x0c, rate.to_bits());
        set32(&mut r, &mut mem, node + 0x08, acc.to_bits());
        set32(&mut r, &mut mem, node + 0x14, rnd_mode);
        set32(&mut r, &mut mem, node + 0x10, cur_frame);
        set32(&mut r, &mut mem, node + 0x80 + 0x0c, count);
        let log_emu = Rc::new(RefCell::new(Vec::<String>::new()));
        let l1 = log_emu.clone();
        r.stub(0x23d4a8, move |c, _| {
            l1.borrow_mut().push("rand_fx()".to_string());
            c.gpr[2] = rnd_val as u128;
        });
        let l2 = log_emu.clone();
        r.stub(0x142c78, move |c, _| {
            l2.borrow_mut().push(format!("texflip_set({:#x},{})", c.gpr[4] as u32, c.gpr[5] as u32));
        });
        let l3 = log_emu.clone();
        r.stub(0x199058, move |c, _| {
            l3.borrow_mut().push(format!("obj_upd({:#x})", c.gpr[4] as u32));
        });
        call_runner(&mut r, 0x19a778, &[node]);
        let mut host = LogHost {
            rand_ret: rnd_val,
            ..Default::default()
        };
        c_anim_tex_flip_node_update(&mut mem, &mut host, node);
        assert_eq!(host.log, *log_emu.borrow());
        assert_eq!(mem.r32(node + 0x08), r_u32(&mut r.mem, node + 0x08));
        assert_eq!(mem.r32(node + 0x10), r_u32(&mut r.mem, node + 0x10));
    }

    // 5. AnimCurve_FindSegment (0x1cb770) & 6. cAnimFrame::vf1_1cb300 (0x1cb300) — ZERO STUBS
    let curve0 = HEAP_BASE + 0x20000;
    let segs0 = HEAP_BASE + 0x20100;
    let curve1 = HEAP_BASE + 0x20400;
    let segs1 = HEAP_BASE + 0x20500;
    let idx_ptr = HEAP_BASE + 0x20900;

    let write_seg = |r: &mut Runner, mem: &mut TestMem, addr: u32, c: [f32; 4], t0: f32, t1: f32| {
        for (i, &x) in c.iter().enumerate() {
            set32(r, mem, addr + (i as u32) * 4, x.to_bits());
        }
        set32(r, mem, addr + 0x10, t0.to_bits());
        set32(r, mem, addr + 0x14, t1.to_bits());
    };
    set32(&mut r, &mut mem, curve0, 3);
    set32(&mut r, &mut mem, curve0 + 4, segs0);
    write_seg(&mut r, &mut mem, segs0, [0.1, -0.2, 0.3, 1.0], 0.0, 1.0);
    write_seg(&mut r, &mut mem, segs0 + 0x18, [-0.5, 0.4, 0.2, 2.0], 1.0, 2.5);
    write_seg(&mut r, &mut mem, segs0 + 0x30, [0.25, 0.0, -0.1, 3.0], 2.5, 4.0);

    for (start_idx, t) in [(0u32, 1.5_f32), (0, 0.2), (1, 3.0), (2, 5.0), (0, -1.0)] {
        set32(&mut r, &mut mem, idx_ptr, start_idx);
        r.cpu.fpr[12] = t.to_bits();
        let emu = call_runner(&mut r, 0x1cb770, &[curve0, idx_ptr]);
        let rust = anim_curve_find_segment(&mut mem, curve0, idx_ptr, t);
        assert_eq!(rust, emu, "AnimCurve_FindSegment ({start_idx}, {t})");
        assert_eq!(mem.r32(idx_ptr), r_u32(&mut r.mem, idx_ptr));
    }

    // cAnimFrame::vf1_1cb300
    set32(&mut r, &mut mem, curve1, 1);
    set32(&mut r, &mut mem, curve1 + 4, segs1);
    write_seg(&mut r, &mut mem, segs1, [1.0, 2.0, 3.0, 4.0], 0.5, 1.5);

    let frame = HEAP_BASE + 0x30000;
    let fdesc = HEAP_BASE + 0x30200;
    let curve_ptrs = HEAP_BASE + 0x30300;
    set32(&mut r, &mut mem, frame + 0x48, fdesc);
    set32(&mut r, &mut mem, fdesc + 0x18, 0b0000_0000_0001_0001); // bits 0 and 4
    set32(&mut r, &mut mem, fdesc + 0x20, curve_ptrs);
    set32(&mut r, &mut mem, curve_ptrs, curve0);
    set32(&mut r, &mut mem, curve_ptrs + 4, curve1);

    for t in [-0.5_f32, 0.5, 1.75, 3.5, 10.0] {
        set32(&mut r, &mut mem, frame + 0x08, 0);
        set32(&mut r, &mut mem, frame + 0x0c, 0);
        r.cpu.fpr[12] = t.to_bits();
        call_runner(&mut r, 0x1cb300, &[frame]);
        c_anim_frame_vf1_1cb300(&mut mem, frame, t);
        assert_eq!(mem.r32(frame + 0x4c), r_u32(&mut r.mem, frame + 0x4c), "vf1_1cb300 ch0 t={t}");
        assert_eq!(mem.r32(frame + 0x5c), r_u32(&mut r.mem, frame + 0x5c), "vf1_1cb300 ch4 t={t}");
        assert_eq!(mem.r32(frame + 0x08), r_u32(&mut r.mem, frame + 0x08), "vf1_1cb300 idx0 t={t}");
        assert_eq!(mem.r32(frame + 0x0c), r_u32(&mut r.mem, frame + 0x0c), "vf1_1cb300 idx1 t={t}");
    }
}
