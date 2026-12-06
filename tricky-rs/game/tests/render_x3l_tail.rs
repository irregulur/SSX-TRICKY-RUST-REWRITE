//! Bit-for-bit runner verification for the first 20 of 37 `ported` `render` functions
//! (`0x135258..0x1d5180`, row X3l).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::libsnd_dsp::SndMem;
use tricky_game::render_x3_check::{
    boarder_render_emit_brake_spray, boarder_render_update_lighting, gfx_init_state_pools,
    mesh_anim_apply_frames, mesh_anim_node_get_frame_matrix, mesh_anim_node_start,
    parse_find_section, parse_is_section_end, parse_skip_line, parse_skip_space,
    particle_sys_randomize_factors, ps2_device_ctor, ps2_device_vf1, ps2_device_vf2,
    ps2_device_vf9, ps2_draw_select_matrix_set, ps2_draw_select_viewport, snow_fall_man_dtor,
    tex_flip_ctor, text_box_destruct, RenderX3Env, GLOBAL_APP_PTR, RO_END_MARKER, RO_OPEN_BRACE,
};

const OBJ_ADDR: u32 = 0x0190_0000;
const RIDER_ADDR: u32 = 0x0191_0000;
const EXTRA_ADDR: u32 = 0x0192_0000;
const APP_ADDR: u32 = 0x0193_0000;
const GAME_ADDR: u32 = 0x0193_1000;
const LIGHT_ADDR: u32 = 0x0193_2000;
const INFO_ADDR: u32 = 0x0193_3000;
const CURSOR_ADDR: u32 = 0x0194_0000;
const TEXT_ADDR: u32 = 0x0194_1000;
const NAME_ADDR: u32 = 0x0194_2000;
const DEV_ADDR: u32 = 0x0195_0000;
const ANIM_ADDR: u32 = 0x0196_0000;
const NODES_ADDR: u32 = 0x0196_1000;
const NODE_VT: u32 = 0x0196_2000;
const DRAW_ADDR: u32 = 0x0197_0000;
const MAT_ADDR: u32 = 0x0199_0000;
const VP_ADDR: u32 = 0x0199_1000;
const PART_ADDR: u32 = 0x0199_2000;
const SCRATCH: u32 = 0x0199_3000;
const HEAP_BASE: u32 = 0x01a0_0000;
const VFN_APPLY: u32 = 0x007f_7000;

#[derive(Default, Clone)]
struct Sm(HashMap<u32, u8>);
impl SndMem for Sm {
    fn r8(&self, a: u32) -> u8 {
        *self.0.get(&a).unwrap_or(&0)
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.0.insert(a, v);
    }
}

fn w8_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u8) {
    r.mem.write(a, &[v]).unwrap();
    sm.w8(a, v);
}

fn w16_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u16) {
    r.mem.write(a, &v.to_le_bytes()).unwrap();
    sm.w16(a, v);
}

fn w32_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u32) {
    r.mem.write_u32(a, v);
    sm.w32(a, v);
}

fn wf32_both(r: &mut Runner, sm: &mut Sm, a: u32, v: f32) {
    w32_both(r, sm, a, v.to_bits());
}

fn write_bytes_both(r: &mut Runner, sm: &mut Sm, a: u32, bytes: &[u8]) {
    for (i, &b) in bytes.iter().enumerate() {
        w8_both(r, sm, a + i as u32, b);
    }
    w8_both(r, sm, a + bytes.len() as u32, 0);
}

fn r32_runner(m: &mut r5900::Mem, a: u32) -> u32 {
    m.read_u32(a)
}

fn run_call(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a as i32 as i64 as u64);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as u32
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct MockState {
    calls: Vec<(u32, Vec<u32>)>,
    rng: u32,
    alloc_cursor: u32,
}

impl MockState {
    fn next_rand(&mut self) -> u32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        self.rng
    }
    fn next_alloc(&mut self, sz: u32) -> u32 {
        let p = self.alloc_cursor;
        self.alloc_cursor = self.alloc_cursor.wrapping_add((sz + 0x3f) & !0x3f);
        p
    }
}

struct MockEnv(Rc<RefCell<MockState>>);

impl RenderX3Env for MockEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32 {
        let mut st = self.0.borrow_mut();
        match target {
            0x0023_d4a8 => st.next_rand(),
            0x002c_cf70 => {
                st.calls.push((target, args.to_vec()));
                st.next_alloc(args[1])
            }
            0x0025_a160 => {
                // World_SampleLight(world, pos_ptr, out_amb, out_lights, out_dirs)
                st.calls.push((target, vec![args[0], args[2], args[3], args[4]]));
                mem.w32(args[2], 1.0f32.to_bits());
                mem.w32(args[2] + 4, 0.25f32.to_bits());
                mem.w32(args[2] + 8, 0.5f32.to_bits());
                mem.w32(args[2] + 12, 0.75f32.to_bits());
                for k in 0..3u32 {
                    let b = args[3] + k * 16;
                    mem.w32(b, (0.1f32 * (k + 1) as f32).to_bits());
                    mem.w32(b + 4, (0.2f32 * (k + 1) as f32).to_bits());
                    mem.w32(b + 8, (0.3f32 * (k + 1) as f32).to_bits());
                    mem.w32(b + 12, (0.4f32 * (k + 1) as f32).to_bits());
                }
                0
            }
            0x0010_2f80 => {
                // Vec3_Scale(out_dst, src_vec, f12_scale)
                let scale = f32::from_bits(args[2]);
                for i in 0..3u32 {
                    let v = f32::from_bits(mem.r32(args[1] + i * 4)) * scale;
                    mem.w32(args[0] + i * 4, v.to_bits());
                }
                st.calls.push((target, vec![args[2]]));
                0
            }
            0x002f_d260 => {
                let mut n = 0u32;
                while mem.r8(args[0].wrapping_add(n)) != 0 {
                    n += 1;
                }
                n
            }
            0x002f_d478 => {
                let (a, b, n) = (args[0], args[1], args[2]);
                for i in 0..n {
                    let ca = mem.r8(a.wrapping_add(i));
                    let cb = mem.r8(b.wrapping_add(i));
                    if ca != cb {
                        return (ca as i32 - cb as i32) as u32;
                    }
                    if ca == 0 {
                        return 0;
                    }
                }
                0
            }
            _ => {
                st.calls.push((target, args.to_vec()));
                0
            }
        }
    }
}

fn setup_runner(st: &Rc<RefCell<MockState>>) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.allow(0x0017_a148);
    r.allow(0x0017_a208);

    // 1-arg targets
    for t in [
        0x0011_4f80u32,
        0x0017_aa08,
        0x0017_ad68,
        0x001c_41a0,
    ] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            s.borrow_mut().calls.push((t, vec![c.gpr(4) as u32]));
            c.set_gpr(2, 0);
        });
    }

    // 2-arg target: 0x17cfe0
    {
        let s = st.clone();
        r.stub(0x0017_cfe0, move |c, _| {
            s.borrow_mut()
                .calls
                .push((0x0017_cfe0, vec![c.gpr(4) as u32, c.gpr(5) as u32]));
            c.set_gpr(2, 0);
        });
    }

    // 3-arg targets: 0x12e008, 0x2cc808
    for t in [0x0012_e008u32, 0x002c_c808] {
        let s = st.clone();
        r.stub(t, move |c, _| {
            s.borrow_mut()
                .calls
                .push((t, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
            c.set_gpr(2, 0);
        });
    }

    // VFN_APPLY(node, f12)
    {
        let s = st.clone();
        r.stub(VFN_APPLY, move |c, _| {
            s.borrow_mut()
                .calls
                .push((VFN_APPLY, vec![c.gpr(4) as u32, c.f(12).to_bits()]));
            c.set_gpr(2, 0);
        });
    }

    // 0x23d4a8 rand
    {
        let s = st.clone();
        r.stub(0x0023_d4a8, move |c, _| {
            let v = s.borrow_mut().next_rand();
            c.set_gpr(2, v as i32 as i64 as u64);
        });
    }

    // 0x2ccf70 EA_Alloc
    {
        let s = st.clone();
        r.stub(0x002c_cf70, move |c, _| {
            let mut m = s.borrow_mut();
            let a0 = c.gpr(4) as u32;
            let a1 = c.gpr(5) as u32;
            let a2 = c.gpr(6) as u32;
            m.calls.push((0x002c_cf70, vec![a0, a1, a2]));
            let p = m.next_alloc(a1);
            c.set_gpr(2, p as i32 as i64 as u64);
        });
    }

    // 0x25a160 World_SampleLight
    {
        let s = st.clone();
        r.stub(0x0025_a160, move |c, m| {
            let a0 = c.gpr(4) as u32;
            let a2 = c.gpr(6) as u32;
            let a3 = c.gpr(7) as u32;
            let t0 = c.gpr(8) as u32;
            s.borrow_mut().calls.push((0x0025_a160, vec![a0, a2, a3, t0]));
            m.write_u32(a2, 1.0f32.to_bits());
            m.write_u32(a2 + 4, 0.25f32.to_bits());
            m.write_u32(a2 + 8, 0.5f32.to_bits());
            m.write_u32(a2 + 12, 0.75f32.to_bits());
            for k in 0..3u32 {
                let b = a3 + k * 16;
                m.write_u32(b, (0.1f32 * (k + 1) as f32).to_bits());
                m.write_u32(b + 4, (0.2f32 * (k + 1) as f32).to_bits());
                m.write_u32(b + 8, (0.3f32 * (k + 1) as f32).to_bits());
                m.write_u32(b + 12, (0.4f32 * (k + 1) as f32).to_bits());
            }
            c.set_gpr(2, 0);
        });
    }

    // 0x102f80 Vec3_Scale(out_dst, src_vec, f12)
    {
        let s = st.clone();
        r.stub(0x0010_2f80, move |c, m| {
            let dst = c.gpr(4) as u32;
            let src = c.gpr(5) as u32;
            let scale = c.f(12);
            for i in 0..3u32 {
                let v = f32::from_bits(m.read_u32(src + i * 4)) * scale;
                m.write_u32(dst + i * 4, v.to_bits());
            }
            s.borrow_mut()
                .calls
                .push((0x0010_2f80, vec![scale.to_bits()]));
            c.set_gpr(2, 0);
        });
    }

    // 0x2fd260 strlen
    r.stub(0x002f_d260, |c, m| {
        let a = c.gpr(4) as u32;
        let mut n = 0u32;
        loop {
            let mut b = [0u8];
            m.read(a + n, &mut b).unwrap();
            if b[0] == 0 {
                break;
            }
            n += 1;
        }
        c.set_gpr(2, n as u64);
    });

    // 0x2fd478 strncmp
    r.stub(0x002f_d478, |c, m| {
        let (a, b, n) = (c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32);
        let mut res = 0i32;
        for i in 0..n {
            let (mut ba, mut bb) = ([0u8], [0u8]);
            m.read(a + i, &mut ba).unwrap();
            m.read(b + i, &mut bb).unwrap();
            if ba[0] != bb[0] {
                res = ba[0] as i32 - bb[0] as i32;
                break;
            }
            if ba[0] == 0 {
                break;
            }
        }
        c.set_gpr(2, res as i64 as u64);
    });

    Some(r)
}

#[test]
fn check_boarder_mesh_and_parse_render_fns() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // 1. BoarderRender_EmitBrakeSpray (0x135258)
    run_call(&mut r, 0x0013_5258, &[RIDER_ADDR, 1, 2]);
    boarder_render_emit_brake_spray(&mut sm, &mut env, RIDER_ADDR, 1, 2);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    // 2. BoarderRender_UpdateLighting (0x135eb8)
    w32_both(&mut r, &mut sm, OBJ_ADDR, RIDER_ADDR);
    w32_both(&mut r, &mut sm, OBJ_ADDR + 0x3e0, EXTRA_ADDR);
    w32_both(&mut r, &mut sm, GLOBAL_APP_PTR, APP_ADDR);
    w32_both(&mut r, &mut sm, APP_ADDR + 0x730, GAME_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0x2c, LIGHT_ADDR);
    wf32_both(&mut r, &mut sm, LIGHT_ADDR + 0x80, 0.25);
    wf32_both(&mut r, &mut sm, LIGHT_ADDR + 0x84, 0.8);
    wf32_both(&mut r, &mut sm, LIGHT_ADDR + 0x88, 0.6);
    wf32_both(&mut r, &mut sm, LIGHT_ADDR + 0x8c, 0.4);
    wf32_both(&mut r, &mut sm, LIGHT_ADDR + 0x90, 0.5);
    for i in 0..4u32 {
        wf32_both(&mut r, &mut sm, EXTRA_ADDR + 0x4b84 + i * 4, 0.1 * (i + 1) as f32);
    }
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0013_5eb8, &[OBJ_ADDR]);
    boarder_render_update_lighting(&mut sm, &mut env, OBJ_ADDR, SCRATCH);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    for off in (0x400..0x480u32).step_by(4) {
        assert_eq!(
            r32_runner(&mut r.mem, OBJ_ADDR + off),
            sm.r32(OBJ_ADDR + off),
            "light +{off:#x}"
        );
    }

    // 3..4. cTexFlip::cTexFlip (0x142ac8) & TextBox_Destruct (0x14f390)
    let orig = run_call(&mut r, 0x0014_2ac8, &[OBJ_ADDR]);
    assert_eq!(orig, tex_flip_ctor(&mut sm, OBJ_ADDR));
    for &off in &[0u32, 4, 8, 0x0c, 0x274] {
        assert_eq!(r32_runner(&mut r.mem, OBJ_ADDR + off), sm.r32(OBJ_ADDR + off));
    }
    for flags in [0u32, 1, 2, 3] {
        for st in [&st_r, &st_o] {
            st.borrow_mut().calls.clear();
        }
        run_call(&mut r, 0x0014_f390, &[OBJ_ADDR, flags]);
        text_box_destruct(&mut sm, &mut env, OBJ_ADDR, flags);
        assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    }

    // 5. MeshAnimNode_Start (0x146f40)
    w32_both(&mut r, &mut sm, OBJ_ADDR + 0x28, GAME_ADDR);
    w32_both(&mut r, &mut sm, GAME_ADDR + 0xc0, INFO_ADDR);
    w32_both(&mut r, &mut sm, INFO_ADDR + 4, 3);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3a0, 12.0);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3a4, 18.0);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3a8, 24.0);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3b0, 1.0);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3b4, 2.0);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3b8, 3.0);
    wf32_both(&mut r, &mut sm, OBJ_ADDR + 0x3bc, 0.0);
    for st in [&st_r, &st_o] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        m.rng = 0x1234_5678;
    }
    run_call(&mut r, 0x0014_6f40, &[OBJ_ADDR]);
    mesh_anim_node_start(&mut sm, &mut env, OBJ_ADDR);
    assert_eq!(r32_runner(&mut r.mem, OBJ_ADDR + 0x6cc), sm.r32(OBJ_ADDR + 0x6cc));
    for i in 0..3u32 {
        assert_eq!(
            r32_runner(&mut r.mem, OBJ_ADDR + 0x340 + i * 4),
            sm.r32(OBJ_ADDR + 0x340 + i * 4)
        );
        for c in 0..4u32 {
            let a1 = OBJ_ADDR + 0x1c0 + i * 16 + c * 4;
            assert_eq!(r32_runner(&mut r.mem, a1), sm.r32(a1), "axis {i}.{c}");
            let a2 = OBJ_ADDR + 0x540 + i * 16 + c * 4;
            assert_eq!(r32_runner(&mut r.mem, a2), sm.r32(a2), "vel {i}.{c}");
        }
    }

    // 6..9. Parse_SkipSpace, Parse_SkipLine, Parse_FindSection, Parse_IsSectionEnd
    // Copy ROM markers from r.mem into sm
    for base in [RO_OPEN_BRACE, RO_END_MARKER] {
        for i in 0..4u32 {
            let mut b = [0u8];
            r.mem.read(base + i, &mut b).unwrap();
            sm.w8(base + i, b[0]);
        }
    }
    let mut open_ch = [0u8; 2];
    r.mem.read(RO_OPEN_BRACE, &mut open_ch).unwrap();
    let mut end_ch = [0u8; 2];
    r.mem.read(RO_END_MARKER, &mut end_ch).unwrap();
    let mut doc = Vec::new();
    doc.extend_from_slice(b"   \tFOO\n");
    doc.push(open_ch[0]);
    doc.extend_from_slice(b"\n  hello\n  ");
    doc.extend_from_slice(&end_ch);
    doc.extend_from_slice(b"\n");
    write_bytes_both(&mut r, &mut sm, TEXT_ADDR, &doc);
    write_bytes_both(&mut r, &mut sm, NAME_ADDR, b"FOO");
    w32_both(&mut r, &mut sm, CURSOR_ADDR, TEXT_ADDR);
    w32_both(&mut r, &mut sm, CURSOR_ADDR + 4, doc.len() as u32);

    assert_eq!(
        run_call(&mut r, 0x0017_9d98, &[CURSOR_ADDR, NAME_ADDR]),
        parse_find_section(&mut sm, &mut env, CURSOR_ADDR, NAME_ADDR)
    );
    assert_eq!(r32_runner(&mut r.mem, CURSOR_ADDR), sm.r32(CURSOR_ADDR));
    assert_eq!(r32_runner(&mut r.mem, CURSOR_ADDR + 4), sm.r32(CURSOR_ADDR + 4));

    assert_eq!(
        run_call(&mut r, 0x0017_a1a8, &[CURSOR_ADDR]),
        parse_is_section_end(&mut sm, &mut env, CURSOR_ADDR)
    );
    assert_eq!(
        run_call(&mut r, 0x0017_a208, &[CURSOR_ADDR]),
        parse_skip_line(&mut sm, CURSOR_ADDR)
    );
    assert_eq!(
        run_call(&mut r, 0x0017_a1a8, &[CURSOR_ADDR]),
        parse_is_section_end(&mut sm, &mut env, CURSOR_ADDR)
    );
    assert_eq!(
        run_call(&mut r, 0x0017_a148, &[CURSOR_ADDR]),
        parse_skip_space(&mut sm, CURSOR_ADDR)
    );
}

#[test]
fn check_device_anim_gfx_and_particles() {
    let st_r = Rc::new(RefCell::new(MockState::default()));
    let Some(mut r) = setup_runner(&st_r) else {
        return;
    };
    let st_o = Rc::new(RefCell::new(MockState::default()));
    let mut env = MockEnv(st_o.clone());
    let mut sm = Sm::default();

    // 10..13. cPS2Device::{cPS2Device, vf9, vf1, vf2}
    let orig = run_call(&mut r, 0x0017_ac40, &[DEV_ADDR, 1, 2, 3, 4]);
    let ours = ps2_device_ctor(&mut sm, &mut env, DEV_ADDR, 1, 2, 3, 4);
    assert_eq!(orig, ours);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    for off in (0..0x8cu32).step_by(4) {
        assert_eq!(r32_runner(&mut r.mem, DEV_ADDR + off), sm.r32(DEV_ADDR + off));
    }

    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0017_b270, &[DEV_ADDR]);
    ps2_device_vf9(&mut sm, &mut env, DEV_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    for &(en, btn) in &[(0u32, 0u32), (1, 0), (1, 7), (1, 8), (1, 13), (1, 14)] {
        w32_both(&mut r, &mut sm, DEV_ADDR + 0x4c, en);
        assert_eq!(
            run_call(&mut r, 0x0017_b610, &[DEV_ADDR, btn]),
            ps2_device_vf1(&sm, DEV_ADDR, btn)
        );
    }

    for idx in 0..4u32 {
        w8_both(&mut r, &mut sm, DEV_ADDR + 0x68 + idx, (idx * 63) as u8);
        run_call(&mut r, 0x0017_b640, &[DEV_ADDR, idx]);
        assert_eq!(
            r.cpu.f(0).to_bits(),
            ps2_device_vf2(&sm, DEV_ADDR, idx).to_bits()
        );
    }

    // 14..15. MeshAnim_ApplyFrames & MeshAnimNode_GetFrameMatrix
    w32_both(&mut r, &mut sm, ANIM_ADDR + 0x60, NODES_ADDR);
    w32_both(&mut r, &mut sm, ANIM_ADDR + 0x5c, 2);
    wf32_both(&mut r, &mut sm, ANIM_ADDR + 0x24, 1.25);
    w16_both(&mut r, &mut sm, NODE_VT + 0x10, 0);
    w32_both(&mut r, &mut sm, NODE_VT + 0x14, VFN_APPLY);
    for i in 0..2u32 {
        w32_both(&mut r, &mut sm, NODES_ADDR + i * 0xd0 + 0x8c, NODE_VT);
    }
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x0019_9258, &[ANIM_ADDR]);
    mesh_anim_apply_frames(&mut sm, &mut env, ANIM_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    for idx in 0..3u32 {
        assert_eq!(
            run_call(&mut r, 0x0019_98d0, &[ANIM_ADDR, idx]),
            mesh_anim_node_get_frame_matrix(&sm, ANIM_ADDR, idx)
        );
    }
    w32_both(&mut r, &mut sm, ANIM_ADDR + 0x60, 0);
    assert_eq!(
        run_call(&mut r, 0x0019_98d0, &[ANIM_ADDR, 1]),
        mesh_anim_node_get_frame_matrix(&sm, ANIM_ADDR, 1)
    );

    // 16. Gfx_InitStatePools (0x1c4088)
    for st in [&st_r, &st_o] {
        let mut m = st.borrow_mut();
        m.calls.clear();
        m.alloc_cursor = HEAP_BASE;
    }
    run_call(&mut r, 0x001c_4088, &[DRAW_ADDR]);
    gfx_init_state_pools(&mut sm, &mut env, DRAW_ADDR);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);
    for off in (0..0x10u32).step_by(4) {
        assert_eq!(r32_runner(&mut r.mem, DRAW_ADDR + off), sm.r32(DRAW_ADDR + off));
    }
    let p2 = sm.r32(DRAW_ADDR + 0x0c);
    assert_eq!(r32_runner(&mut r.mem, p2 + 0x18), sm.r32(p2 + 0x18));
    assert_eq!(
        r32_runner(&mut r.mem, p2 + (0xfff << 6) + 0x18),
        sm.r32(p2 + (0xfff << 6) + 0x18)
    );

    // 17..18. PS2Draw_SelectMatrixSet & PS2Draw_SelectViewport
    w32_both(&mut r, &mut sm, DRAW_ADDR + 0x10, 0);
    for i in 0..(0x180u32 / 4) {
        wf32_both(&mut r, &mut sm, MAT_ADDR + i * 4, (i as f32) * 0.25);
    }
    for _ in 0..2 {
        // First call inserts, second call hits cache
        run_call(&mut r, 0x001c_4650, &[DRAW_ADDR, MAT_ADDR]);
        ps2_draw_select_matrix_set(&mut sm, DRAW_ADDR, MAT_ADDR);
        assert_eq!(r32_runner(&mut r.mem, DRAW_ADDR + 0x10), sm.r32(DRAW_ADDR + 0x10));
        assert_eq!(
            r32_runner(&mut r.mem, DRAW_ADDR + 0xfa5c),
            sm.r32(DRAW_ADDR + 0xfa5c)
        );
        assert_eq!(
            r32_runner(&mut r.mem, DRAW_ADDR + 0xfa54),
            sm.r32(DRAW_ADDR + 0xfa54)
        );
    }

    w32_both(&mut r, &mut sm, DRAW_ADDR + 0x3020, 0);
    w16_both(&mut r, &mut sm, VP_ADDR, 10);
    w16_both(&mut r, &mut sm, VP_ADDR + 2, 20);
    w16_both(&mut r, &mut sm, VP_ADDR + 4, 640);
    w16_both(&mut r, &mut sm, VP_ADDR + 6, 448);
    for _ in 0..2 {
        run_call(&mut r, 0x001c_4c38, &[DRAW_ADDR, VP_ADDR]);
        ps2_draw_select_viewport(&mut sm, DRAW_ADDR, VP_ADDR);
        assert_eq!(r32_runner(&mut r.mem, DRAW_ADDR + 0x3020), sm.r32(DRAW_ADDR + 0x3020));
        assert_eq!(
            r32_runner(&mut r.mem, DRAW_ADDR + 0xfa60),
            sm.r32(DRAW_ADDR + 0xfa60)
        );
    }

    // 19..20. cSnowFallMan::~cSnowFallMan & ParticleSys_RandomizeFactors
    for st in [&st_r, &st_o] {
        st.borrow_mut().calls.clear();
    }
    run_call(&mut r, 0x001c_9ae8, &[PART_ADDR, 3]);
    snow_fall_man_dtor(&mut sm, &mut env, PART_ADDR, 3);
    assert_eq!(st_r.borrow().calls, st_o.borrow().calls);

    for st in [&st_r, &st_o] {
        st.borrow_mut().rng = 0xdead_beef;
    }
    run_call(&mut r, 0x001d_5180, &[PART_ADDR]);
    particle_sys_randomize_factors(&mut sm, &mut env, PART_ADDR);
    for &off in &[0x28u32, 0x2c, 0x30, 0x34, 0x38, 0x40, 0x44, 0x48, 0x4c] {
        assert_eq!(
            r32_runner(&mut r.mem, PART_ADDR + off),
            sm.r32(PART_ADDR + off)
        );
    }
}
