//! Function-runner check for row G7z3 (`PS2Render_ClipLine` 0x1e50d8).

use r5900::ps2float::Rules;
use r5900::Runner;
use tricky_game::pf::Mem;
use tricky_game::rendertail as rt;

const BASE: u32 = 0x0140_0000;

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
    Some(r)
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
    let z = vec![0u8; 0x8000];
    r.mem.write(BASE, &z);
    Mem {
        regions: vec![(BASE, vec![0u8; 0x8000])],
    }
}

fn compute_code(s: [f32; 4], min_x: f32, max_x: f32, min_y: f32, max_y: f32, near_z: f32, far_z: f32) -> u32 {
    let mut c = 0u32;
    if s[0] < min_x {
        c |= 2;
    }
    if max_x < s[0] {
        c |= 1;
    }
    if s[1] < min_y {
        c |= 8;
    }
    if max_y < s[1] {
        c |= 4;
    }
    if s[3] < 0.0 {
        c ^= 0x2f;
    } else {
        if near_z < s[2] {
            c |= 0x20;
        }
        if s[2] < far_z {
            c |= 0x10;
        }
    }
    c
}

#[test]
fn g7z3_ps2_render_clip_line_matches_runner() {
    let Some(mut r) = runner() else { return };
    let mut rng = Rng(0x7777_1e50_dead_cafe);

    let gfx = BASE + 0x100;
    let verts = BASE + 0x2000;
    let scr = BASE + 0x2100;
    let codes = BASE + 0x2200;

    let min_x = -10.0f32;
    let max_x = 10.0f32;
    let min_y = -8.0f32;
    let max_y = 8.0f32;
    let near_z = 100.0f32;
    let near_w = 1.0f32;
    let far_z = 1.0f32;
    let far_w = 0.01f32;

    // Explicit cases hitting every plane (Near, Far, Top, Bottom, Left, Right), multi-plane clips,
    // trivial rejects after Near/Far/Top/Bottom, and both ascending & descending color channels.
    let mut pairs: Vec<([f32; 4], [f32; 4])> = vec![
        ([0.0, 0.0, 50.0, 0.5], [2.0, -2.0, 40.0, 0.4]),              // already inside
        ([-20.0, 0.0, 50.0, 0.5], [20.0, 0.0, 50.0, 0.5]),            // left + right
        ([0.0, -20.0, 50.0, 0.5], [0.0, 20.0, 50.0, 0.5]),            // top + bottom
        ([-15.0, -15.0, 120.0, 1.5], [15.0, 15.0, 0.5, 0.005]),       // all 6 planes!
        ([15.0, -15.0, 0.5, 0.005], [-15.0, 15.0, 120.0, 1.5]),       // reversed all 6 planes!
        ([-20.0, 15.0, 50.0, 0.5], [-12.0, -15.0, 50.0, 0.5]),        // top/bottom clip -> reject on left
        ([-25.0, 0.0, 120.0, 1.5], [-20.0, 0.0, 50.0, 0.5]),          // near clip -> reject on left
        ([5.0, 5.0, 50.0, -0.5], [0.0, 0.0, 50.0, 0.5]),              // behind camera (w < 0) -> near clip
    ];
    for _ in 0..40 {
        let a = [rng.f(-25.0, 25.0), rng.f(-20.0, 20.0), rng.f(-10.0, 130.0), rng.f(-0.5, 1.5)];
        let b = [rng.f(-25.0, 25.0), rng.f(-20.0, 20.0), rng.f(-10.0, 130.0), rng.f(-0.5, 1.5)];
        let ca = compute_code(a, min_x, max_x, min_y, max_y, near_z, far_z);
        let cb = compute_code(b, min_x, max_x, min_y, max_y, near_z, far_z);
        if (ca & cb) == 0 && (a[0] - b[0]).abs() > 0.1 && (a[1] - b[1]).abs() > 0.1 && (a[3] - b[3]).abs() > 0.05 {
            pairs.push((a, b));
        }
    }

    for (case, &(s0, s1)) in pairs.iter().enumerate() {
        let mut m = make_mem(&mut r);
        let w32_both = |m: &mut Mem, r: &mut Runner, a: u32, v: u32| {
            m.w32(a, v);
            r.mem.write(a, &v.to_le_bytes());
        };
        w32_both(&mut m, &mut r, gfx + 0x17b0, min_x.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17b4, min_y.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17b8, near_z.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17bc, near_w.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c0, max_x.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c4, max_y.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17c8, far_z.to_bits());
        w32_both(&mut m, &mut r, gfx + 0x17cc, far_w.to_bits());

        for (i, s) in [s0, s1].iter().enumerate() {
            let v = verts + (i as u32) * 0x30;
            w32_both(&mut m, &mut r, v, rng.f(0.0, 1.0).to_bits());
            w32_both(&mut m, &mut r, v + 4, rng.f(0.0, 1.0).to_bits());
            // Mix ascending and descending color values to test unsigned-sub wrap behavior too.
            for c in 0..4u32 {
                let cv = if (case + c as usize) % 2 == 0 {
                    if i == 0 { 20 + c * 10 } else { 100 + c * 15 }
                } else {
                    if i == 0 { 110 + c * 10 } else { 30 + c * 5 }
                };
                w32_both(&mut m, &mut r, v + 0x10 + c * 4, cv);
            }
            for k in 0..4u32 {
                w32_both(&mut m, &mut r, scr + (i as u32) * 0x10 + k * 4, s[k as usize].to_bits());
            }
        }
        let c0 = compute_code(s0, min_x, max_x, min_y, max_y, near_z, far_z);
        let c1 = compute_code(s1, min_x, max_x, min_y, max_y, near_z, far_z);
        w32_both(&mut m, &mut r, codes, c0);
        w32_both(&mut m, &mut r, codes + 4, c1);

        let got = rt::ps2_render_clip_line(&mut m, gfx, verts, scr, codes);
        r.cpu.set_gpr(4, gfx as u64);
        r.cpu.set_gpr(5, verts as u64);
        r.cpu.set_gpr(6, scr as u64);
        r.cpu.set_gpr(7, codes as u64);
        r.call(0x1e50d8).unwrap();
        let want = r.cpu.gpr(2) as u32;

        assert_eq!(got, want, "ClipLine case {case} ret (c0={c0:#x}, c1={c1:#x})");
        assert_eq!(mem_slice(&m, codes, 8), copy_out(&mut r, codes, 8), "ClipLine case {case} codes");
        assert_eq!(mem_slice(&m, scr, 0x20), copy_out(&mut r, scr, 0x20), "ClipLine case {case} scr");
        assert_eq!(mem_slice(&m, verts, 0x60), copy_out(&mut r, verts, 0x60), "ClipLine case {case} verts");
    }
}
