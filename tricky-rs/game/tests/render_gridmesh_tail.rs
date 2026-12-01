//! Function-runner check for row G7x (all 8 remaining `render` `cPS2GridMesh` functions:
//! `PS2GridMesh_Init` 0x1e64d8, `cPS2GridMesh::vf2_1e66e8`, `vf3_1e6820`, `vf4_1e6950`, `vf5_1e6ad8`,
//! `vf7_1e6e28`, `PS2GridMesh_SplitBatches` 0x1e7298, `PS2GridMesh_BuildPacket` 0x1e74e8).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::pf::Mem;
use tricky_game::rendertail::{self as rt, RenderEnv};

const BASE: u32 = 0x0140_0000;
const FAKE_GFX_1E4: u32 = 0x002f_fa00;
const FAKE_GFX_1F4: u32 = 0x002f_fa10;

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
        0x1e7298, // PS2GridMesh_SplitBatches
        0x1e74e8, // PS2GridMesh_BuildPacket
        0x1e7cf8, // GridMesh_PackUV
        0x1e7d38, // GridMesh_PackNormal
        0x1e7da0, // Vec3_PackShort
        0x2cc808, // EAMem_Set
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

fn fresh_mem(r: &mut Runner) -> Mem {
    let z = vec![0u8; 0x40000];
    r.mem.write(BASE, &z);
    Mem {
        regions: vec![(BASE, vec![0u8; 0x40000])],
    }
}

fn copy_out(r: &mut Runner, at: u32, len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    r.mem.read(at, &mut b).unwrap();
    b
}

fn mem_slice(m: &Mem, at: u32, len: usize) -> Vec<u8> {
    (0..len).map(|i| m.r8(at + i as u32)).collect()
}

#[derive(Default)]
struct EnvState {
    calls: Vec<(u32, Vec<u32>)>,
    alloc_ret: u32,
}

struct TestEnv(Rc<RefCell<EnvState>>);

impl RenderEnv for TestEnv {
    fn call(&mut self, _m: &mut Mem, target: u32, args: &[u32]) -> u32 {
        let mut s = self.0.borrow_mut();
        s.calls.push((target, args.to_vec()));
        match target {
            rt::MEMPOOL_ALLOC | rt::EAMEM_ALLOC => s.alloc_ret,
            _ => 0,
        }
    }
}

fn install_stubs(r: &mut Runner, state: Rc<RefCell<EnvState>>) {
    let stubs: &[(u32, usize)] = &[
        (rt::MEMPOOL_ALLOC, 6),
        (rt::EAMEM_ALLOC, 3),
        (rt::PS2DRAW_SELECT_MATRIX_SET, 1),
        (rt::PS2DRAW_SELECT_VIEWPORT, 2),
        (rt::PS2_RENDER_SUBMIT, 4),
        (FAKE_GFX_1E4, 2),
        (FAKE_GFX_1F4, 3),
    ];
    for &(addr, nargs) in stubs {
        let st = state.clone();
        r.stub(addr, move |cpu, _mem| {
            let mut args = Vec::with_capacity(nargs);
            for k in 0..nargs {
                args.push(cpu.gpr(4 + k) as u32);
            }
            let mut s = st.borrow_mut();
            s.calls.push((addr, args));
            let rv = match addr {
                rt::MEMPOOL_ALLOC | rt::EAMEM_ALLOC => s.alloc_ret,
                _ => 0,
            };
            cpu.set_gpr(2, rv as i32 as i64 as u64);
        });
    }
}

#[test]
fn g7x_split_build_and_init_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());

    let mesh = BASE + 0x100;
    let strip_tbl = BASE + 0x400;
    let pkt_buf = BASE + 0x1000;

    // 1. PS2GridMesh_SplitBatches (0x1e7298) + PS2GridMesh_BuildPacket (0x1e74e8)
    for &(strips, strip_verts) in &[
        (1u32, 4u32),
        (2, 6),
        (3, 8),
        (4, 10),
        (5, 16), // splits into 2 batches (4 + 1)
        (7, 16), // splits into 2 batches (4 + 3)
        (8, 12), // splits into 2 batches (5 + 3)
    ] {
        let mut m = fresh_mem(&mut r);
        let got_sz = rt::ps2_grid_mesh_split_batches(&mut m, mesh, strips, strip_verts);
        let want_sz = call_fn(&mut r, 0x1e7298, &[mesh, strips, strip_verts]);
        assert_eq!(got_sz, want_sz, "SplitBatches size ({strips},{strip_verts})");
        assert_eq!(mem_slice(&m, mesh, 0x58), copy_out(&mut r, mesh, 0x58));

        // Seed packet buffer with non-zero bytes to verify EAMem_Set zeroing.
        for i in 0..(want_sz + 0x40) {
            m.w8(pkt_buf + i, 0xaa);
            r.mem.write(pkt_buf + i, &[0xaa]);
        }
        rt::ps2_grid_mesh_build_packet(&mut m, mesh, strips, strip_verts, strip_tbl, pkt_buf);
        call_fn(&mut r, 0x1e74e8, &[mesh, strips, strip_verts, strip_tbl, pkt_buf]);
        assert_eq!(
            mem_slice(&m, pkt_buf, (want_sz + 0x40) as usize),
            copy_out(&mut r, pkt_buf, (want_sz + 0x40) as usize),
            "BuildPacket pkt ({strips},{strip_verts})"
        );
        assert_eq!(
            mem_slice(&m, strip_tbl, (strips * 16 + 16) as usize),
            copy_out(&mut r, strip_tbl, (strips * 16 + 16) as usize),
            "BuildPacket strip_tbl ({strips},{strip_verts})"
        );
    }

    // 2. PS2GridMesh_Init (0x1e64d8)
    let gfx = BASE + 0x800;
    let alloc_buf = BASE + 0x4000;
    for &(cols, rows, flags, alloc_ret) in &[
        (3u32, 3u32, 0x0000_0010u32, alloc_buf),
        (5, 4, 0x8000_0020, alloc_buf),
        (8, 8, 0x4000_0008, alloc_buf), // 7 strips * 16 verts -> 2 batches
        (4, 3, 0xc000_0004, 0),         // null alloc failure
    ] {
        let mut m = fresh_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();
        rstate.borrow_mut().alloc_ret = alloc_ret;
        ostate.borrow_mut().alloc_ret = alloc_ret;

        let got = rt::ps2_grid_mesh_init(&mut m, &mut env, mesh, cols, rows, gfx, flags);
        let want = call_fn(&mut r, 0x1e64d8, &[mesh, cols, rows, gfx, flags]);
        assert_eq!(got, want, "PS2GridMesh_Init ret ({cols},{rows},{flags:#x})");
        assert_eq!(ostate.borrow().calls, rstate.borrow().calls);
        assert_eq!(mem_slice(&m, mesh, 0x58), copy_out(&mut r, mesh, 0x58));
        if alloc_ret != 0 {
            assert_eq!(
                mem_slice(&m, alloc_ret, 0x4000),
                copy_out(&mut r, alloc_ret, 0x4000),
                "PS2GridMesh_Init buffer ({cols},{rows},{flags:#x})"
            );
        }
    }
}

#[test]
fn g7x_pack_and_draw_virtuals_match_runner() {
    let Some(mut r) = runner() else { return };
    let rstate = Rc::new(RefCell::new(EnvState::default()));
    let ostate = Rc::new(RefCell::new(EnvState::default()));
    install_stubs(&mut r, rstate.clone());
    let mut env = TestEnv(ostate.clone());
    let mut rng = Rng(0x7777_1e64_cafe_babe);

    let mesh = BASE + 0x100;
    let gfx = BASE + 0x1000;
    let gfx_vt = BASE + 0x3000;
    let cur_mat = BASE + 0x3400;
    let st_blk = BASE + 0x3500;
    let node = BASE + 0x3600;
    let pkt_out = BASE + 0x3800;
    let mat_arg = BASE + 0x3a00;
    let light_arg = BASE + 0x3b00;
    let pos_arr = BASE + 0x4000;
    let norm_arr = BASE + 0x5000;
    let uv_arr = BASE + 0x6000;
    let alloc_buf = BASE + 0x8000;

    // 1. vf2 (0x1e66e8), vf3 (0x1e6820), vf4 (0x1e6950), vf5 (0x1e6ad8)
    for &(cols, rows) in &[(4u32, 3u32), (8, 8)] {
        for &init_cur in &[0xffff_ffffu32, 0, 1] {
            for mode in 0..4u32 {
                let mut m = fresh_mem(&mut r);
                rstate.borrow_mut().alloc_ret = alloc_buf;
                ostate.borrow_mut().alloc_ret = alloc_buf;
                rt::ps2_grid_mesh_init(&mut m, &mut env, mesh, cols, rows, gfx, 0x8000_0000);
                call_fn(&mut r, 0x1e64d8, &[mesh, cols, rows, gfx, 0x8000_0000]);

                let nverts = (cols * rows) as usize;
                for i in 0..nverts {
                    for c in 0..3u32 {
                        let pv = rng.f(-0.9, 0.9).to_bits();
                        let nv = rng.f(-0.9, 0.9).to_bits();
                        let pa = pos_arr + (i as u32) * 12 + c * 4;
                        let na = norm_arr + (i as u32) * 12 + c * 4;
                        m.w32(pa, pv);
                        r.mem.write(pa, &pv.to_le_bytes());
                        m.w32(na, nv);
                        r.mem.write(na, &nv.to_le_bytes());
                    }
                    for c in 0..2u32 {
                        let uv = rng.f(-4.0, 4.0).to_bits();
                        let ua = uv_arr + (i as u32) * 8 + c * 4;
                        m.w32(ua, uv);
                        r.mem.write(ua, &uv.to_le_bytes());
                    }
                }
                m.w32(mesh + 0x28, init_cur);
                r.mem.write(mesh + 0x28, &init_cur.to_le_bytes());
                m.w32(mesh + 0x2c, 0);
                r.mem.write(mesh + 0x2c, &0u32.to_le_bytes());

                match mode {
                    0 => {
                        rt::ps2_grid_mesh_set_positions(&mut m, mesh, pos_arr);
                        call_fn(&mut r, 0x1e66e8, &[mesh, pos_arr]);
                    }
                    1 => {
                        rt::ps2_grid_mesh_set_uvs(&mut m, mesh, uv_arr);
                        call_fn(&mut r, 0x1e6820, &[mesh, uv_arr]);
                    }
                    2 => {
                        rt::ps2_grid_mesh_set_pos_norm(&mut m, mesh, pos_arr, norm_arr);
                        call_fn(&mut r, 0x1e6950, &[mesh, pos_arr, norm_arr]);
                    }
                    _ => {
                        rt::ps2_grid_mesh_set_all(&mut m, mesh, pos_arr, norm_arr, uv_arr);
                        call_fn(&mut r, 0x1e6ad8, &[mesh, pos_arr, norm_arr, uv_arr]);
                    }
                }
                assert_eq!(
                    mem_slice(&m, mesh, 0x58),
                    copy_out(&mut r, mesh, 0x58),
                    "pack mode={mode} ({cols},{rows}) cur={init_cur:#x} mesh"
                );
                assert_eq!(
                    mem_slice(&m, alloc_buf, 0x4000),
                    copy_out(&mut r, alloc_buf, 0x4000),
                    "pack mode={mode} ({cols},{rows}) cur={init_cur:#x} buf"
                );
            }
        }
    }

    // 2. cPS2GridMesh::vf7_1e6e28 (0x1e6e28)
    for case in 0..8u32 {
        let mut m = fresh_mem(&mut r);
        rstate.borrow_mut().calls.clear();
        ostate.borrow_mut().calls.clear();

        let dirty_buf = case & 1;
        let cur_buf = (case >> 1) & 1;
        let mat_valid = (case >> 2) & 1;
        let st_mode = if case % 3 == 0 { 5u8 } else { 2u8 };
        let st_w0 = if case % 4 == 0 { 0u32 } else { 7u32 };

        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        let w16_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u16| {
            m.w16(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };

        // Mesh fields
        w32_both(&mut m, &mut r, mesh + 0x28, cur_buf);
        w32_both(&mut m, &mut r, mesh + 0x2c, dirty_buf);
        w32_both(&mut m, &mut r, mesh + 0x34, BASE + 0x10000);
        w32_both(&mut m, &mut r, mesh + 0x38, BASE + 0x12000);
        w32_both(&mut m, &mut r, mesh + 0x4c, gfx);
        w32_both(&mut m, &mut r, mesh + 0x54, node);

        // Gfx fields + vtable
        w32_both(&mut m, &mut r, gfx + 0x10, gfx_vt);
        w16_both(&mut m, &mut r, gfx_vt + 0x1e0, 4);
        w32_both(&mut m, &mut r, gfx_vt + 0x1e4, FAKE_GFX_1E4);
        w16_both(&mut m, &mut r, gfx_vt + 0x1f0, 8);
        w32_both(&mut m, &mut r, gfx_vt + 0x1f4, FAKE_GFX_1F4);
        w32_both(&mut m, &mut r, gfx + 0x3f4, cur_mat);
        w32_both(&mut m, &mut r, gfx + 0x470, st_blk);
        w32_both(&mut m, &mut r, gfx + 0x480, BASE + 0x14000);
        w32_both(&mut m, &mut r, gfx + 0x680, pkt_out);
        w32_both(&mut m, &mut r, gfx + 0x6c4, 0x1234_5678 + case);
        w32_both(&mut m, &mut r, gfx + 0x17d0, mat_valid);

        // State block
        w32_both(&mut m, &mut r, st_blk, st_w0);
        m.w8(st_blk + 0x10, st_mode);
        r.mem.write(st_blk + 0x10, &[st_mode]);

        // Matrices (cur_mat, gfx+0x4d0, gfx+0x570, gfx+0x1730)
        for &base_m in &[cur_mat, gfx + 0x4d0, gfx + 0x570, gfx + 0x1730] {
            for k in 0..16u32 {
                let v = rng.f(-4.0, 4.0).to_bits();
                w32_both(&mut m, &mut r, base_m + k * 4, v);
            }
        }
        // mat_arg (0x40 bytes) & light_arg (0x80 bytes)
        for k in 0..16u32 {
            let v = rng.next();
            w32_both(&mut m, &mut r, mat_arg + k * 4, v);
        }
        for k in 0..32u32 {
            let v = rng.next();
            w32_both(&mut m, &mut r, light_arg + k * 4, v);
        }

        let tex_id = 0x40 + case;
        rt::ps2_grid_mesh_draw(&mut m, &mut env, mesh, mat_arg, tex_id, light_arg);
        call_fn(&mut r, 0x1e6e28, &[mesh, mat_arg, tex_id, light_arg]);

        assert_eq!(ostate.borrow().calls, rstate.borrow().calls, "vf7 case {case} calls");
        assert_eq!(mem_slice(&m, mesh, 0x58), copy_out(&mut r, mesh, 0x58), "vf7 case {case} mesh");
        assert_eq!(mem_slice(&m, node, 0x20), copy_out(&mut r, node, 0x20), "vf7 case {case} node");
        assert_eq!(mem_slice(&m, st_blk, 0x20), copy_out(&mut r, st_blk, 0x20), "vf7 case {case} st");
        assert_eq!(mem_slice(&m, gfx, 0x1800), copy_out(&mut r, gfx, 0x1800), "vf7 case {case} gfx");
        assert_eq!(mem_slice(&m, pkt_out, 0x100), copy_out(&mut r, pkt_out, 0x100), "vf7 case {case} pkt");
    }
}
