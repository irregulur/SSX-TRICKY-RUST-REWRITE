//! Bit-for-bit runner tests for `X3x`: final 23 remaining `ported`
//! `boarder` functions (`0x128e20..0x2575b0`, `SLUS_203.26`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use r5900::{Mem, Runner};
use tricky_game::boarder_x3x_check::*;
use tricky_game::libsnd_dsp::SndMem;

const BDR: u32 = 0x0191_0000;
const RENDER: u32 = 0x0191_8000;
const SKEL_HOLDER: u32 = 0x0191_9000;
const SKEL_MATS: u32 = 0x0191_9400;
const PROF: u32 = 0x0191_a000;
const PLAYER: u32 = 0x0191_b000;
const VIB: u32 = 0x0191_c000;
const PAD: u32 = 0x0191_c200;
const PAD_VT: u32 = 0x0191_c400;
const APP_OBJ: u32 = 0x0191_d000;
const RACE_OBJ: u32 = 0x0191_d800;
const LESSON_OBJ: u32 = 0x0191_dc00;
const SURF_TBL: u32 = 0x0191_e000;
const GFX_OBJ: u32 = 0x0191_f000;
const GFX_VT: u32 = 0x0191_f400;
const TEX_TBL: u32 = 0x0191_f800;
const CAM_MAT: u32 = 0x0191_fa00;
const PM_OBJ: u32 = 0x0191_fc00;
const PM_NODE0: u32 = 0x0191_fd00;
const PM_NODE1: u32 = 0x0191_fe00;

const FAN: u32 = 0x0192_0000;
const TRAIL: u32 = 0x0192_4000;
const TRACK: u32 = 0x0192_c000;
const VBUF_RUST: u32 = 0x0193_4000;
const SCRATCH: u32 = 0x0193_c000;
const RAIL_NODE: u32 = 0x0194_0000;
const RAIL_MAN: u32 = 0x0194_0200;
const RAIL_OBJ: u32 = 0x0194_0400;
const CAM_CTRL: u32 = 0x0194_0600;
const LOADER: u32 = 0x0194_0800;
const REQ: u32 = 0x0194_0900;
const SKIN_SLOTS: u32 = 0x0194_1000;
const SPLINE: u32 = 0x0194_0a00;
const SPLINE_IN: u32 = 0x0194_0b00;
const SPLINE_LIST: u32 = 0x0194_0c00;
const SPLINE_N0: u32 = 0x0194_0d00;
const SPLINE_N1: u32 = 0x0194_0e00;
const SPLINE_N2: u32 = 0x0194_0f00;

const VCALL_CAM: u32 = 0x0194_2000;
const VCALL_DRAW: u32 = 0x0194_2040;
const VCALL_PAD: u32 = 0x0194_2080;
const VCALL_BUSY: u32 = 0x0194_20c0;

struct TestMem {
    pages: BTreeMap<u32, [u8; 4096]>,
}

impl TestMem {
    fn new() -> Self {
        Self { pages: BTreeMap::new() }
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
    m.read(addr, &mut b);
    u32::from_le_bytes(b)
}

fn w_u32(m: &mut Mem, addr: u32, v: u32) {
    m.write(addr, &v.to_le_bytes());
}

fn w_u16(m: &mut Mem, addr: u32, v: u16) {
    m.write(addr, &v.to_le_bytes());
}

fn w_f32(m: &mut Mem, addr: u32, v: f32) {
    w_u32(m, addr, v.to_bits());
}

fn w_vec4_both(rm: &mut Mem, tm: &mut TestMem, addr: u32, v: [f32; 4]) {
    for (k, &x) in v.iter().enumerate() {
        let a = addr + (k as u32) * 4;
        w_f32(rm, a, x);
        tm.w32(a, x.to_bits());
    }
}

fn w32_both(rm: &mut Mem, tm: &mut TestMem, addr: u32, v: u32) {
    w_u32(rm, addr, v);
    tm.w32(addr, v);
}

fn w16_both(rm: &mut Mem, tm: &mut TestMem, addr: u32, v: u16) {
    w_u16(rm, addr, v);
    tm.w16(addr, v);
}

fn wf32_both(rm: &mut Mem, tm: &mut TestMem, addr: u32, v: f32) {
    w32_both(rm, tm, addr, v.to_bits());
}

fn new_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    for a in [0x102f50, 0x102f80, 0x137108, 0x137140] {
        r.allow(a);
    }
    Some(r)
}

fn call_fn(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (k, &v) in args.iter().enumerate() {
        r.cpu.gpr[4 + k] = v as u128;
    }
    r.call(addr).unwrap();
    r.cpu.gpr[2] as u32
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CallRec {
    addr: u32,
    a: [u32; 4],
    f_bits: [u32; 4],
    extra: Vec<u32>,
}

struct MockState {
    calls: Vec<CallRec>,
    rand_seq: Vec<u32>,
    rand_idx: usize,
    paused_ret: u32,
    busy_seq: Vec<u32>,
    busy_idx: usize,
    pm_create_next: u32,
    cos_ret: f32,
}

impl MockState {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            rand_seq: vec![0x1234_5678, 0x9abc_def0, 0x0055_aa33, 0x7711_ccdd, 0x3344_5566],
            rand_idx: 0,
            paused_ret: 0,
            busy_seq: vec![0, 1],
            busy_idx: 0,
            pm_create_next: 7,
            cos_ret: 0.5,
        }
    }
    fn next_rand(&mut self) -> u32 {
        let v = self.rand_seq[self.rand_idx % self.rand_seq.len()];
        self.rand_idx += 1;
        v
    }
}

struct RustHooks<'a>(&'a mut MockState);

impl BoarderX3xHooks for RustHooks<'_> {
    fn call(&mut self, mem: &mut dyn SndMem, addr: u32, a: [u32; 4], f: [f32; 4]) -> (u32, f32) {
        let mut extra = Vec::new();
        let ret = match addr {
            0x23d4a8 => (self.0.next_rand(), 0.0),
            0x250c10 => {
                let s = f[0].sin();
                let c = f[0].cos();
                mem.w32(a[0], s.to_bits());
                mem.w32(a[1], c.to_bits());
                (0, 0.0)
            }
            0x2609b0 => (RAIL_OBJ, 0.0),
            0x250e98 => (0, self.0.cos_ret),
            0x17f078 => (self.0.paused_ret, 0.0),
            0x1d9060 => {
                // Capture emitted descriptor words
                for k in 0..(0xd0 / 4) {
                    extra.push(mem.r32(a[1].wrapping_add(k * 4)));
                }
                let h = self.0.pm_create_next;
                self.0.pm_create_next += 1;
                (h, 0.0)
            }
            0x1d9108 => (if a[1] == 7 { PM_NODE0 } else { PM_NODE1 }, 0.0),
            0x1d9208 => {
                for k in 0..4u32 {
                    extra.push(mem.r32(a[2].wrapping_add(k * 4)));
                }
                for k in 0..4u32 {
                    extra.push(mem.r32(a[3].wrapping_add(k * 4)));
                }
                (0, 0.0)
            }
            0x128e90 => {
                for k in 0..4u32 {
                    extra.push(mem.r32(a[1].wrapping_add(k * 4)));
                }
                (0, 0.0)
            }
            VCALL_CAM => (CAM_MAT, 0.0),
            VCALL_DRAW => {
                for k in 0..a[1] {
                    let base = a[2].wrapping_add(k * 0x30);
                    for w in 0..12u32 {
                        if w == 3 { continue; } // padding word
                        extra.push(mem.r32(base.wrapping_add(w * 4)));
                    }
                }
                (0, 0.0)
            }
            VCALL_BUSY => {
                let v = self.0.busy_seq[self.0.busy_idx % self.0.busy_seq.len()];
                self.0.busy_idx += 1;
                (v, 0.0)
            }
            _ => (0, 0.0),
        };
        let norm_a = match addr {
            0x128e90 => [a[0], 0, 0, 0],
            0x250c10 => [0, 0, 0, 0],
            0x1d9060 => [a[0], 0, 0, 0],
            0x1d9208 => [a[0], a[1], 0, 0],
            VCALL_DRAW => [a[0], a[1], 0, a[3]],
            0x208468 => [0, a[1], 0, 0],
            0x201118 => [a[0], a[1], a[2], 0],
            _ => a,
        };
        self.0.calls.push(CallRec {
            addr,
            a: norm_a,
            f_bits: f.map(f32::to_bits),
            extra,
        });
        ret
    }
    fn call6(&mut self, mem: &mut dyn SndMem, addr: u32, a: [u32; 6], f: [f32; 4]) -> (u32, f32) {
        let mut extra = Vec::new();
        if addr == 0x12c4d0 {
            for &p in &[a[3], a[4], a[5]] {
                for k in 0..4u32 {
                    extra.push(mem.r32(p.wrapping_add(k * 4)));
                }
            }
            self.0.calls.push(CallRec {
                addr,
                a: [a[0], a[1], a[2], 0],
                f_bits: f.map(f32::to_bits),
                extra,
            });
            return (0, 0.0);
        }
        if addr == 0x135258 {
            extra.push(a[4]);
        }
        self.0.calls.push(CallRec {
            addr,
            a: [a[0], a[1], a[2], a[3]],
            f_bits: f.map(f32::to_bits),
            extra,
        });
        (0, 0.0)
    }
}

fn install_stubs(r: &mut Runner, st: Rc<RefCell<MockState>>, addrs: &[u32]) {
    for &addr in addrs {
        let s = st.clone();
        r.hook(addr, move |cpu, mem| {
            let a = [cpu.gpr[4] as u32, cpu.gpr[5] as u32, cpu.gpr[6] as u32, cpu.gpr[7] as u32];
            let f = [
                f32::from_bits(cpu.fpr[12]),
                f32::from_bits(cpu.fpr[13]),
                f32::from_bits(cpu.fpr[14]),
                f32::from_bits(cpu.fpr[15]),
            ];
            let mut st = s.borrow_mut();
            let mut extra = Vec::new();
            let (v0, f0) = match addr {
                0x23d4a8 => (st.next_rand(), 0.0f32),
                0x250c10 => {
                    let sv = f[0].sin();
                    let cv = f[0].cos();
                    w_f32(mem, a[0], sv);
                    w_f32(mem, a[1], cv);
                    (0, 0.0)
                }
                0x2609b0 => (RAIL_OBJ, 0.0),
                0x250e98 => (0, st.cos_ret),
                0x17f078 => (st.paused_ret, 0.0),
                0x1d9060 => {
                    for k in 0..(0xd0 / 4) {
                        extra.push(r_u32(mem, a[1].wrapping_add(k * 4)));
                    }
                    let h = st.pm_create_next;
                    st.pm_create_next += 1;
                    (h, 0.0)
                }
                0x1d9108 => (if a[1] == 7 { PM_NODE0 } else { PM_NODE1 }, 0.0),
                0x1d9208 => {
                    for k in 0..4u32 {
                        extra.push(r_u32(mem, a[2].wrapping_add(k * 4)));
                    }
                    for k in 0..4u32 {
                        extra.push(r_u32(mem, a[3].wrapping_add(k * 4)));
                    }
                    (0, 0.0)
                }
                0x128e90 => {
                    for k in 0..4u32 {
                        extra.push(r_u32(mem, a[1].wrapping_add(k * 4)));
                    }
                    (0, 0.0)
                }
                0x12c4d0 => {
                    let t0 = cpu.gpr[8] as u32;
                    let t1 = cpu.gpr[9] as u32;
                    for &p in &[a[3], t0, t1] {
                        for k in 0..4u32 {
                            extra.push(r_u32(mem, p.wrapping_add(k * 4)));
                        }
                    }
                    (0, 0.0)
                }
                0x135258 => {
                    extra.push(cpu.gpr[8] as u32);
                    (0, 0.0)
                }
                VCALL_CAM => (CAM_MAT, 0.0),
                VCALL_DRAW => {
                    for k in 0..a[1] {
                        let base = a[2].wrapping_add(k * 0x30);
                        for w in 0..12u32 {
                            if w == 3 { continue; }
                            extra.push(r_u32(mem, base.wrapping_add(w * 4)));
                        }
                    }
                    (0, 0.0)
                }
                VCALL_BUSY => {
                    let v = st.busy_seq[st.busy_idx % st.busy_seq.len()];
                    st.busy_idx += 1;
                    (v, 0.0)
                }
                _ => (0, 0.0),
            };
            let norm_a = match addr {
                0x23d4a8 | 0x1782d0 | 0x250c10 | 0x250e98 => [0, 0, 0, 0],
                0x10c120 | 0x128e90 | 0x106dc0 | 0x11cff0 | 0x117198 | 0x150d18
                | 0x17cf50 | 0x173a88 | 0x204068 | 0x1c8c70 | 0x135eb8 | 0x17f078
                | 0x136148 | 0x117170 | 0x208220 | VCALL_CAM | VCALL_BUSY => [a[0], 0, 0, 0],
                0x11f608 | 0x135268 | 0x2609b0 | 0x1350c0 | 0x133940 | 0x1343d0
                | 0x23d5d0 | 0x1d9138 | 0x1d9108 | 0x1d9208 | 0x207b58 | 0x206d68
                | 0x2082b8 | 0x2042e8 | 0x2043f8 | 0x208328 | 0x207198 => [a[0], a[1], 0, 0],
                0x1d9060 => [a[0], 0, 0, 0],
                0x12c4d0 | VCALL_PAD => [a[0], a[1], a[2], 0],
                VCALL_DRAW => [a[0], a[1], 0, a[3]],
                0x208468 => [0, a[1], 0, 0],
                0x201118 => [a[0], a[1], a[2], 0],
                _ => a,
            };
            let used_f = match addr {
                0x10c120 => f,
                0x128e90 | 0x250c10 | 0x250e98 | 0x11cff0 | 0x207198 | 0x208220 => [f[0], 0.0, 0.0, 0.0],
                0x12c4d0 => f,
                _ => [0.0; 4],
            };
            st.calls.push(CallRec {
                addr,
                a: norm_a,
                f_bits: used_f.map(f32::to_bits),
                extra,
            });
            cpu.gpr[2] = v0 as i32 as i64 as u64 as u128;
            cpu.fpr[0] = f0.to_bits();
            true
        });
    }
}

fn check_words(r: &mut Runner, tm: &TestMem, base: u32, count: u32, label: &str) {
    for k in 0..count {
        let a = base + k * 4;
        let orig = r_u32(&mut r.mem, a);
        let ours = tm.r32(a);
        assert_eq!(orig, ours, "{label} mismatch at +{:#x} (addr {:#x}): orig={:#010x} ours={:#010x}", k * 4, a, orig, ours);
    }
}

#[test]
fn x3x_small_and_rail_and_rumble_match_original() {
    if new_runner().is_none() { return; }
    let stubs = &[
        0x10c120, 0x128e90, 0x11f608, 0x106dc0, 0x135258, 0x135268, 0x2609b0,
        0x250e98, 0x11cff0, 0x117198, 0x150d18, 0x17cf50, 0x173a88, 0x1782d0,
        0x204068, 0x1c8c70, VCALL_PAD,
    ];

    // 1. Boarder_ResetOrientation 0x128e20
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        call_fn(&mut r, 0x128e20, &[BDR]);
        boarder_reset_orientation(&mut tm, &mut RustHooks(&mut os), BDR, SCRATCH);
        assert_eq!(rs.borrow().calls, os.calls, "Boarder_ResetOrientation calls");
    }

    // 2. Takeoff_Setup 0x12bee0 (all 4 branches)
    for &(ctl, state, st420, p40) in &[
        (0xfu32, 3u32, 2u32, 1u32),
        (0xf, 4, 2, 0),
        (0x1, 3, 1, 1),
        (0x1, 2, 2, 1),
    ] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, BDR + 0x428, ctl);
        w32_both(&mut r.mem, &mut tm, BDR + 0x1dc, state);
        w32_both(&mut r.mem, &mut tm, BDR + 0x420, st420);
        w32_both(&mut r.mem, &mut tm, BDR + 0x464, PROF);
        w32_both(&mut r.mem, &mut tm, PROF + 0x40, p40);
        w32_both(&mut r.mem, &mut tm, BDR + 0x46e0, 0xdead_beef);
        call_fn(&mut r, 0x12bee0, &[BDR]);
        takeoff_setup(&mut tm, &mut RustHooks(&mut os), BDR);
        assert_eq!(rs.borrow().calls, os.calls, "Takeoff_Setup calls");
        check_words(&mut r, &tm, BDR + 0x46e0, 1, "Takeoff_Setup +0x46e0");
    }

    // 3. Fx_BoardTrack_GetLight 0x1325b8
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x400, [0.0, 0.25, 0.35, 0.45]);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x410, [0.0, 0.5, 0.6, 0.7]);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x420, [0.0, 0.2, 0.3, 0.4]);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x430, [0.0, 0.8, 0.1, 0.2]);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x440, [0.0, 0.0, 1.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x450, [0.0, 0.0, -1.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x460, [0.6, 0.0, 0.8, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, SCRATCH, [0.5, 0.25, 0.75, 0.0]);
        call_fn(&mut r, 0x1325b8, &[TRACK, RENDER, SCRATCH]);
        let orig = r.cpu.fpr[0];
        let ours = fx_board_track_get_light(&tm, TRACK, RENDER, SCRATCH).to_bits();
        assert_eq!(orig, ours, "Fx_BoardTrack_GetLight");
    }

    // 4 & 5. Boarder_EmitBrakeSpray 0x136e70 & Boarder_SpawnLandingPuffs 0x136e90
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, RENDER, BDR);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3e0, FAN);
        call_fn(&mut r, 0x136e70, &[RENDER, 11, 22, 33]);
        boarder_emit_brake_spray(&mut tm, &mut RustHooks(&mut os), RENDER, 11, 22, 33);
        call_fn(&mut r, 0x136e90, &[RENDER]);
        boarder_spawn_landing_puffs(&mut tm, &mut RustHooks(&mut os), RENDER);
        assert_eq!(rs.borrow().calls, os.calls, "EmitBrakeSpray + SpawnLandingPuffs");
    }

    // 6 & 7. RailNode_Enable 0x1403c0 & RailNode_Disable 0x140400
    for &(idx, init_flags) in &[(u32::MAX, 0u32), (5, 0x10), (7, 0x11)] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, RAIL_NODE + 0x34, idx);
        w32_both(&mut r.mem, &mut tm, RAIL_OBJ + 0x18, init_flags);
        call_fn(&mut r, 0x1403c0, &[RAIL_NODE]);
        rail_node_enable(&mut tm, &mut RustHooks(&mut os), RAIL_NODE);
        check_words(&mut r, &tm, RAIL_OBJ + 0x18, 1, "RailNode_Enable");
        call_fn(&mut r, 0x140400, &[RAIL_NODE]);
        rail_node_disable(&mut tm, &mut RustHooks(&mut os), RAIL_NODE);
        check_words(&mut r, &tm, RAIL_OBJ + 0x18, 1, "RailNode_Disable");
        assert_eq!(rs.borrow().calls, os.calls, "RailNode Enable/Disable calls");
    }

    // 8. RailMan_ApplyRailState 0x148ed8
    for &on in &[1u16, 0u16] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w16_both(&mut r.mem, &mut tm, RAIL_MAN + 0x28 + 8, 19);
        w16_both(&mut r.mem, &mut tm, RAIL_MAN + 0x28 + 10, on);
        w32_both(&mut r.mem, &mut tm, RAIL_OBJ + 0x18, 0x20 | u32::from(on == 0));
        call_fn(&mut r, 0x148ed8, &[RAIL_MAN, 2]);
        rail_man_apply_rail_state(&mut tm, &mut RustHooks(&mut os), RAIL_MAN, 2);
        assert_eq!(rs.borrow().calls, os.calls, "RailMan_ApplyRailState calls");
        check_words(&mut r, &tm, RAIL_OBJ + 0x18, 1, "RailMan_ApplyRailState flags");
    }

    // 9. Vibration_Construct 0x150a70
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        w32_both(&mut r.mem, &mut tm, VIB + 4, 0xdead_beef);
        let orig = call_fn(&mut r, 0x150a70, &[VIB, PAD]);
        let ours = vibration_construct(&mut tm, VIB, PAD);
        assert_eq!(orig, ours, "Vibration_Construct ret");
        check_words(&mut r, &tm, VIB, 2, "Vibration_Construct mem");
    }

    // 10. Rumble_Impact 0x150a80
    for &(vel_z, lesson, step, cur_lvl) in &[
        (-1.0f32, 0u32, 0u32, 0.1f32),
        (-0.1, 0, 0, 0.5),
        (-2.5, LESSON_OBJ, 5, 0.0),
        (-2.5, LESSON_OBJ, 12, 0.0),
    ] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, G_APP, APP_OBJ);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x730, RACE_OBJ);
        w32_both(&mut r.mem, &mut tm, RACE_OBJ + 0x40, lesson);
        if lesson != 0 {
            w32_both(&mut r.mem, &mut tm, LESSON_OBJ + 0x20, step);
        }
        w32_both(&mut r.mem, &mut tm, VIB, PAD);
        wf32_both(&mut r.mem, &mut tm, VIB + 4, cur_lvl);
        w32_both(&mut r.mem, &mut tm, PAD + 0x38, PAD_VT);
        w16_both(&mut r.mem, &mut tm, PAD_VT + 0x20, 4);
        w32_both(&mut r.mem, &mut tm, PAD_VT + 0x24, VCALL_PAD);
        w_vec4_both(&mut r.mem, &mut tm, SCRATCH, [0.0, 0.0, vel_z, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, SCRATCH + 0x10, [0.0, 0.0, 1.0, 0.0]);
        call_fn(&mut r, 0x150a80, &[VIB, SCRATCH, SCRATCH + 0x10]);
        rumble_impact(&mut tm, &mut RustHooks(&mut os), VIB, SCRATCH, SCRATCH + 0x10);
        assert_eq!(rs.borrow().calls, os.calls, "Rumble_Impact calls");
        check_words(&mut r, &tm, VIB, 2, "Rumble_Impact mem");
    }

    // 11. Boarder_UpdateSlopeTimeScale 0x153130
    for &(idx, cos_ret, rec0, thresh) in &[
        (-1i32, 0.5f32, 100.0f32, 200.0f32),
        (1, 0.4, 150.0, 100.0),
        (2, 0.8, 200.0, 100.0),
    ] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        rs.borrow_mut().cos_ret = cos_ret;
        let mut os = MockState::new();
        os.cos_ret = cos_ret;
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, PLAYER, BDR);
        w32_both(&mut r.mem, &mut tm, BDR + 0x100, idx as u32);
        wf32_both(&mut r.mem, &mut tm, BDR + 0x104, thresh);
        wf32_both(&mut r.mem, &mut tm, BDR + 0x370, 0.35);
        if idx >= 0 {
            let rec = BDR + 0x40 + ((idx as u32) << 5);
            wf32_both(&mut r.mem, &mut tm, rec, rec0);
            wf32_both(&mut r.mem, &mut tm, rec + 4, 1.25);
        }
        call_fn(&mut r, 0x153130, &[PLAYER]);
        boarder_update_slope_time_scale(&mut tm, &mut RustHooks(&mut os), PLAYER);
        assert_eq!(rs.borrow().calls, os.calls, "Boarder_UpdateSlopeTimeScale calls");
    }

    // 12. cPlayer::vf7_153390 0x153390
    for &(lesson, step) in &[(0u32, 0u32), (LESSON_OBJ, 0), (LESSON_OBJ, 5), (LESSON_OBJ, 10)] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, G_APP, APP_OBJ);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x730, RACE_OBJ);
        w32_both(&mut r.mem, &mut tm, RACE_OBJ + 0x40, lesson);
        if lesson != 0 {
            w32_both(&mut r.mem, &mut tm, LESSON_OBJ + 0x20, step);
        }
        w32_both(&mut r.mem, &mut tm, PLAYER, BDR);
        w32_both(&mut r.mem, &mut tm, PLAYER + 0x874, VIB);
        call_fn(&mut r, 0x153390, &[PLAYER]);
        player_vf7(&mut tm, &mut RustHooks(&mut os), PLAYER);
        assert_eq!(rs.borrow().calls, os.calls, "cPlayer::vf7_153390 calls");
    }

    // 13. cCamControl::cCamControl 0x1781c0
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        let orig = call_fn(&mut r, 0x1781c0, &[CAM_CTRL]);
        let ours = cam_control_construct(&mut tm, &mut RustHooks(&mut os), CAM_CTRL);
        assert_eq!(orig, ours, "cCamControl::cCamControl ret");
        assert_eq!(rs.borrow().calls, os.calls, "cCamControl::cCamControl calls");
        check_words(&mut r, &tm, CAM_CTRL + 8, 1, "cCamControl vtable");
        for &a in &[G_CAM_STATE_68A0, G_CAM_STATE_7770, G_CAM_STATE_7774, G_CAM_STATE_7778, G_CAM_STATE_777C, G_CAM_STATE_7780] {
            check_words(&mut r, &tm, a, 1, "cCamControl globals");
        }
    }

    // 14. BdrLoad_LoadRider 0x2010c8
    for &with_render in &[0u32, 1u32] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), stubs);
        w32_both(&mut r.mem, &mut tm, BDR + 0x5ae0, RENDER);
        w32_both(&mut r.mem, &mut tm, RENDER + 8, 0x0199_1234);
        call_fn(&mut r, 0x2010c8, &[LOADER, BDR, with_render]);
        bdr_load_load_rider(&mut tm, &mut RustHooks(&mut os), LOADER, BDR, with_render);
        assert_eq!(rs.borrow().calls, os.calls, "BdrLoad_LoadRider calls");
    }

    // 15. Spline_GetLength 0x251968
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        w32_both(&mut r.mem, &mut tm, SPLINE + 0xc, SPLINE_IN);
        w32_both(&mut r.mem, &mut tm, SPLINE_IN + 0x58, SPLINE_LIST);
        w32_both(&mut r.mem, &mut tm, SPLINE_LIST + 0x1c, 3);
        w32_both(&mut r.mem, &mut tm, SPLINE_LIST + 0x20, SPLINE_N0);
        wf32_both(&mut r.mem, &mut tm, SPLINE_N0 + 0x74, 12.5);
        w32_both(&mut r.mem, &mut tm, SPLINE_N0 + 0x54, SPLINE_N1);
        wf32_both(&mut r.mem, &mut tm, SPLINE_N1 + 0x74, 33.25);
        w32_both(&mut r.mem, &mut tm, SPLINE_N1 + 0x54, SPLINE_N2);
        wf32_both(&mut r.mem, &mut tm, SPLINE_N2 + 0x74, 4.75);
        call_fn(&mut r, 0x251968, &[SPLINE]);
        let orig = r.cpu.fpr[0];
        let ours = spline_get_length(&tm, SPLINE).to_bits();
        assert_eq!(orig, ours, "Spline_GetLength");
    }

    // 16. SurfaceTable_Destruct 0x2575b0
    {
        let mut r = new_runner().unwrap();
        call_fn(&mut r, 0x2575b0, &[SURF_TBL]);
        surface_table_destruct();
    }
}

#[test]
fn x3x_fx_brake_trail_and_track_match_original() {
    if new_runner().is_none() { return; }

    // 17. Fx_BrakeFan_Emit 0x12c4d0
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), &[0x23d4a8, 0x250c10]);
        let ring = FAN + 0x20;
        w32_both(&mut r.mem, &mut tm, ring + 0x3b4, 6);
        let up_p = SCRATCH + 0x100;
        let fwd_p = SCRATCH + 0x110;
        let side_p = SCRATCH + 0x120;
        let bdir_p = SCRATCH + 0x130;
        w_vec4_both(&mut r.mem, &mut tm, up_p, [0.0, 0.0, 1.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, fwd_p, [0.6, 0.8, 0.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, side_p, [0.8, -0.6, 0.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, bdir_p, [0.3, 0.95, 0.0, 0.0]);
        r.cpu.fpr[12] = (250.0_f32).to_bits();
        r.cpu.fpr[13] = (80.0_f32).to_bits();
        r.cpu.fpr[14] = (0.4_f32).to_bits();
        r.cpu.fpr[15] = (0.4_f32).to_bits();
        call_fn(&mut r, 0x12c4d0, &[FAN, ring, up_p, fwd_p, side_p, bdir_p]);
        fx_brake_fan_emit(&mut tm, &mut RustHooks(&mut os), FAN, ring, up_p, fwd_p, side_p, bdir_p, 250.0, 80.0, 0.4, 0.4, SCRATCH);
        assert_eq!(rs.borrow().calls, os.calls, "Fx_BrakeFan_Emit calls");
        check_words(&mut r, &tm, ring, 0x3b8 / 4, "Fx_BrakeFan_Emit ring");
    }

    // 18. Fx_BrakeFan_Update 0x12d108 (emit + advance + expire)
    for &(timer, count, age0) in &[(0.0f32, 0u32, 0.0f32), (0.2, 2, 0.1), (0.0, 2, 0.99)] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), &[0x12c4d0, 0x23d4a8]);
        w32_both(&mut r.mem, &mut tm, G_APP, APP_OBJ);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x730, RACE_OBJ);
        w32_both(&mut r.mem, &mut tm, RACE_OBJ + 0x24, SURF_TBL);
        wf32_both(&mut r.mem, &mut tm, SURF_TBL + 2 * 0x64 + 0x58, 0.75);
        wf32_both(&mut r.mem, &mut tm, FAN + 0x10, 0.9);
        wf32_both(&mut r.mem, &mut tm, FAN + 0x14, timer);
        w32_both(&mut r.mem, &mut tm, FAN + 0x18, count);
        w32_both(&mut r.mem, &mut tm, FAN + 0x1c, 1);
        for s in 0..5u32 {
            let rg = FAN + 0x20 + s * 0x3c0;
            wf32_both(&mut r.mem, &mut tm, rg + 0x3b8, age0);
            w_vec4_both(&mut r.mem, &mut tm, rg + 0x320, [10.0, 20.0, 30.0, 0.0]);
            w_vec4_both(&mut r.mem, &mut tm, rg + 0x330, [100.0, -50.0, 25.0, 0.0]);
        }
        w32_both(&mut r.mem, &mut tm, BDR + 0x2e0, 0);
        wf32_both(&mut r.mem, &mut tm, BDR + 0x1fc, -0.9);
        w32_both(&mut r.mem, &mut tm, BDR + 0x424, 2);
        w32_both(&mut r.mem, &mut tm, BDR + 0x290, 2);
        w_vec4_both(&mut r.mem, &mut tm, BDR + 0x150, [600.0, 400.0, -50.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, BDR + 0x2a0, [0.0, 0.0, 1.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, BDR + 0x2d0, [100.0, 200.0, 300.0, 1.0]);
        w_vec4_both(&mut r.mem, &mut tm, BDR + 0x4a60, [-0.5, 0.8, 0.1, 0.0]);
        w32_both(&mut r.mem, &mut tm, BDR + 0x5ae0, RENDER);
        w_vec4_both(&mut r.mem, &mut tm, RENDER + 0x470, [0.9, 0.8, 0.7, 1.0]);

        call_fn(&mut r, 0x12d108, &[FAN, BDR]);
        fx_brake_fan_update(&mut tm, &mut RustHooks(&mut os), FAN, BDR, SCRATCH);
        assert_eq!(rs.borrow().calls, os.calls, "Fx_BrakeFan_Update calls");
        check_words(&mut r, &tm, FAN, (0x20 + 5 * 0x3c0) / 4, "Fx_BrakeFan_Update mem");
    }

    // 19. Fx_BoardTrail_SetPoint 0x1306b0
    {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        wf32_both(&mut r.mem, &mut tm, TRAIL + 0x30, 0.15);
        w32_both(&mut r.mem, &mut tm, TRAIL + 0x54, 2);
        let entry = TRAIL + 0x60 + 2 * 0xa0;
        w_vec4_both(&mut r.mem, &mut tm, entry + 0x80, [0.5, -0.2, 1.5, 0.7]);
        let pos_p = SCRATCH;
        let nrm_p = SCRATCH + 0x10;
        let dir_p = SCRATCH + 0x20;
        let vel_p = SCRATCH + 0x30;
        w_vec4_both(&mut r.mem, &mut tm, pos_p, [100.0, 200.0, 300.0, 1.0]);
        w_vec4_both(&mut r.mem, &mut tm, nrm_p, [0.0, 0.0, 1.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, dir_p, [0.6, 0.8, 0.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, vel_p, [300.0, 400.0, 0.0, 0.0]);
        r.cpu.fpr[12] = (40.0_f32).to_bits();
        r.cpu.fpr[13] = (0.85_f32).to_bits();
        call_fn(&mut r, 0x1306b0, &[TRAIL, pos_p, nrm_p, dir_p, vel_p]);
        fx_board_trail_set_point(&mut tm, TRAIL, pos_p, nrm_p, dir_p, vel_p, 40.0, 0.85);
        check_words(&mut r, &tm, TRAIL + 0x20, 4, "Fx_BoardTrail_SetPoint +0x20");
        check_words(&mut r, &tm, entry, 0xa0 / 4, "Fx_BoardTrail_SetPoint entry");
    }

    // 20. Fx_BoardTrail_Push 0x130960
    for &(j0, cnt, head, step) in &[(0.28f32, 3u32, 0u32, 10u32), (-0.29, 0x4b, 5, 300)] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), &[0x23d4a8]);
        w32_both(&mut r.mem, &mut tm, TRAIL + 4, step);
        wf32_both(&mut r.mem, &mut tm, TRAIL + 0x30, j0);
        w32_both(&mut r.mem, &mut tm, TRAIL + 0x50, cnt);
        w32_both(&mut r.mem, &mut tm, TRAIL + 0x54, head);
        w_vec4_both(&mut r.mem, &mut tm, SCRATCH, [0.8, 0.2, 0.5, 0.9]);
        call_fn(&mut r, 0x130960, &[TRAIL, SCRATCH, 1]);
        fx_board_trail_push(&mut tm, &mut RustHooks(&mut os), TRAIL, SCRATCH, 1);
        assert_eq!(rs.borrow().calls, os.calls, "Fx_BoardTrail_Push calls");
        check_words(&mut r, &tm, TRAIL, 0x60 / 4, "Fx_BoardTrail_Push header");
        let new_head = tm.r32(TRAIL + 0x54);
        check_words(&mut r, &tm, TRAIL + 0x60 + new_head * 0xa0, 0xa0 / 4, "Fx_BoardTrail_Push entry");
    }

    // 21. Fx_BoardTrack_DrawStrip 0x1333c0
    for &(use_full, has_cur) in &[(1u32, 1u32), (0, 1), (1, 0)] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), &[VCALL_CAM, VCALL_DRAW]);
        w32_both(&mut r.mem, &mut tm, G_APP, APP_OBJ);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x724, GFX_OBJ);
        w32_both(&mut r.mem, &mut tm, GFX_OBJ + 0x10, GFX_VT);
        w16_both(&mut r.mem, &mut tm, GFX_VT + 0xf8, 0);
        w32_both(&mut r.mem, &mut tm, GFX_VT + 0xfc, VCALL_CAM);
        w16_both(&mut r.mem, &mut tm, GFX_VT + 0x220, 0);
        w32_both(&mut r.mem, &mut tm, GFX_VT + 0x224, VCALL_DRAW);
        w_vec4_both(&mut r.mem, &mut tm, CAM_MAT + 0x20, [0.0, 0.0, 1.0, 0.0]);

        w32_both(&mut r.mem, &mut tm, TRACK + 0x1950, has_cur);
        w_vec4_both(&mut r.mem, &mut tm, TRACK, [10.0, 20.0, 30.0, 1.0]);
        w_vec4_both(&mut r.mem, &mut tm, TRACK + 0x10, [15.0, 20.0, 30.0, 1.0]);
        wf32_both(&mut r.mem, &mut tm, TRACK + 0x2c, 0.8);
        wf32_both(&mut r.mem, &mut tm, TRACK + 0x30, 0.2);
        wf32_both(&mut r.mem, &mut tm, TRACK + 0x3c, 1.5);

        w32_both(&mut r.mem, &mut tm, TRACK + 0x1940, 2);
        w32_both(&mut r.mem, &mut tm, TRACK + 0x1944, 4);
        for idx in [1u32, 0, 99] {
            let e = TRACK + (idx << 6);
            w_vec4_both(&mut r.mem, &mut tm, e + 0x40, [10.0 + idx as f32, 0.0, 5.0, 1.0]);
            w_vec4_both(&mut r.mem, &mut tm, e + 0x50, [14.0 + idx as f32, 0.0, 5.0, 1.0]);
            wf32_both(&mut r.mem, &mut tm, e + 0x6c, if idx == 0 { 0.1 } else { 0.7 });
            wf32_both(&mut r.mem, &mut tm, e + 0x70, if idx == 0 { 0.9 } else { 0.2 });
            w32_both(&mut r.mem, &mut tm, e + 0x78, u32::from(idx == 0));
            wf32_both(&mut r.mem, &mut tm, e + 0x7c, 1.0);
        }

        call_fn(&mut r, 0x1333c0, &[TRACK, use_full]);
        fx_board_track_draw_strip(&mut tm, &mut RustHooks(&mut os), TRACK, use_full, VBUF_RUST);
        assert_eq!(rs.borrow().calls, os.calls, "Fx_BoardTrack_DrawStrip calls");
    }
}

#[test]
fn x3x_render_vf7_and_build_skin_match_original() {
    if new_runner().is_none() { return; }

    // 22. cBoarderRender::vf7_1356f8 0x1356f8
    let vf7_stubs = &[
        0x135eb8, 0x1d9060, 0x23d5d0, 0x1d9138, 0x17f078,
        0x1350c0, 0x136148, 0x1d9108, 0x1d9208, 0x133940, 0x1343d0,
    ];
    for &(spin_boost, active, paused, x41c) in &[
        (1u32, 0u32, 0u32, 1u32),
        (1, 1, 0, 0),
        (0, 1, 1, 1),
        (0, 0, 0, 0),
    ] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        rs.borrow_mut().paused_ret = paused;
        let mut os = MockState::new();
        os.paused_ret = paused;
        install_stubs(&mut r, rs.clone(), vf7_stubs);

        w32_both(&mut r.mem, &mut tm, G_APP, APP_OBJ);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x30, TEX_TBL);
        w32_both(&mut r.mem, &mut tm, TEX_TBL + 0x50, 0x0000_002a);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x730, RACE_OBJ);
        w32_both(&mut r.mem, &mut tm, RACE_OBJ + 0x80, PM_OBJ);

        w32_both(&mut r.mem, &mut tm, RENDER, BDR);
        wf32_both(&mut r.mem, &mut tm, RENDER + 0xc, 0.75);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3e0, FAN);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3e4, TRACK);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3e8, TRAIL);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3ec, active);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3f0, 7);
        w32_both(&mut r.mem, &mut tm, RENDER + 0x3f4, 8);

        w32_both(&mut r.mem, &mut tm, BDR + 0x13c, spin_boost);
        w32_both(&mut r.mem, &mut tm, BDR + 0x41c, x41c);
        w32_both(&mut r.mem, &mut tm, BDR + 0x4494, SKEL_HOLDER);
        w32_both(&mut r.mem, &mut tm, SKEL_HOLDER + 4, SKEL_MATS);
        w_vec4_both(&mut r.mem, &mut tm, BDR + 0x150, [120.0, -60.0, 30.0, 0.0]);
        w_vec4_both(&mut r.mem, &mut tm, SKEL_MATS + 0x330, [10.0, 20.0, 30.0, 1.0]);
        w_vec4_both(&mut r.mem, &mut tm, SKEL_MATS + 0x2f0, [7.0, 16.0, 30.0, 1.0]);
        w_vec4_both(&mut r.mem, &mut tm, SKEL_MATS + 0x230, [-10.0, 25.0, 35.0, 1.0]);
        w_vec4_both(&mut r.mem, &mut tm, SKEL_MATS + 0x1f0, [-10.0, 21.0, 32.0, 1.0]);

        call_fn(&mut r, 0x1356f8, &[RENDER]);
        boarder_render_vf7(&mut tm, &mut RustHooks(&mut os), RENDER, SCRATCH);
        assert_eq!(rs.borrow().calls, os.calls, "cBoarderRender::vf7_1356f8 calls");
        check_words(&mut r, &tm, RENDER + 0x3ec, 3, "cBoarderRender::vf7_1356f8 handles");
        check_words(&mut r, &tm, PM_NODE0 + 0xd0, 1, "PM_NODE0 +0xd0");
        check_words(&mut r, &tm, PM_NODE1 + 0xd0, 1, "PM_NODE1 +0xd0");
    }

    // 23. BdrLoad_BuildSkin 0x201138
    let skin_stubs = &[
        VCALL_BUSY, 0x117170, 0x208468, 0x207b58, 0x206d68, 0x201118,
        0x2082b8, 0x2042e8, 0x1c8c70, 0x2043f8, 0x208328, 0x207198, 0x208220,
    ];
    for &(flags, mode) in &[
        (0x109u32, 0u32), // bit 8 + lods 0,3 + mode 0
        (0x205, 1),       // bit 9 + lods 0,2 + mode 1
        (0x800, 0),       // bit 11 only
        (0x000, 0),       // none
    ] {
        let mut r = new_runner().unwrap();
        let mut tm = TestMem::new();
        let rs = Rc::new(RefCell::new(MockState::new()));
        let mut os = MockState::new();
        install_stubs(&mut r, rs.clone(), skin_stubs);

        // Copy the ROM lookup tables at 0x341318..0x341b00 into TestMem
        for off in (0..0x800u32).step_by(4) {
            let a = G_BDR_TBL_1318 + off;
            let v = r_u32(&mut r.mem, a);
            tm.w32(a, v);
        }

        w32_both(&mut r.mem, &mut tm, G_APP, APP_OBJ);
        w32_both(&mut r.mem, &mut tm, APP_OBJ + 0x724, GFX_OBJ);
        w32_both(&mut r.mem, &mut tm, GFX_OBJ + 0x10, GFX_VT);
        w16_both(&mut r.mem, &mut tm, GFX_VT + 0x78, 0);
        w32_both(&mut r.mem, &mut tm, GFX_VT + 0x7c, VCALL_BUSY);

        w32_both(&mut r.mem, &mut tm, LOADER, 1);
        w32_both(&mut r.mem, &mut tm, REQ + 4, BDR);
        w32_both(&mut r.mem, &mut tm, REQ + 8, mode);
        w32_both(&mut r.mem, &mut tm, REQ + 0xc, flags);
        w32_both(&mut r.mem, &mut tm, REQ + 0x1c, 0x1111);
        w32_both(&mut r.mem, &mut tm, REQ + 0x20, 0x2222);
        w32_both(&mut r.mem, &mut tm, REQ + 0x24, 0x3333);
        w32_both(&mut r.mem, &mut tm, REQ + 0x3c, 0xaaaa);
        w32_both(&mut r.mem, &mut tm, REQ + 0x44, 0xbbbb);

        w32_both(&mut r.mem, &mut tm, BDR + 0x464, PROF);
        w32_both(&mut r.mem, &mut tm, BDR + 0x79c + 0x3f18, SKIN_SLOTS);
        w32_both(&mut r.mem, &mut tm, BDR + 0x5ae0, RENDER);
        w32_both(&mut r.mem, &mut tm, RENDER + 8, 0x7777);
        w32_both(&mut r.mem, &mut tm, PROF + 0x40, 1);
        w32_both(&mut r.mem, &mut tm, PROF + 0x44, 2);
        w32_both(&mut r.mem, &mut tm, PROF + 0x50, 1);
        w32_both(&mut r.mem, &mut tm, PROF + 0x58, 1);
        wf32_both(&mut r.mem, &mut tm, PROF + 0x60, 1.05);

        call_fn(&mut r, 0x201138, &[LOADER, REQ]);
        bdr_load_build_skin(&mut tm, &mut RustHooks(&mut os), LOADER, REQ, SCRATCH);
        assert_eq!(rs.borrow().calls, os.calls, "BdrLoad_BuildSkin calls (flags={flags:#x})");
        check_words(&mut r, &tm, BDR + 0x79c + 0x3f14, 4, "BdrLoad_BuildSkin skin hdr");
    }
}
