//! The riders' lights (row G8t): the world's lights at the rider (`World_GetLightsAt` 0x25a160, ported and checked in
//! `tricky_game::lights`) made the rider's as `BoarderRender_UpdateLighting` 0x135eb8 does (the ambient drawn toward
//! the course's, all scaled; `tricky_game::courses::RIDER_LIGHT`), then × 128 (`Lights_Build` 0x1ce140). The skinned
//! draw (VU1 program 8, chain 0x318080) colours a vertex ambient + Σ colour × max(0, n · dir), clamped to 255, alpha
//! 0x80 (checked on the original program in `game/tests/vu1mpf.rs`): `crate::model_vertex_colour`.
use bevy::prelude::*;
use tricky_game::pf::Mem;

/// STANDIN: our place for the course's grid and lights in memory, for where the game's loader puts them
const BASE: u32 = 0x0100_0000;
const LIGHT_SIZE: u32 = 0x5c;

/// The course's grid (`.ltg`) with its lights (`.pbd`) as `World_GetLightsAt` reads them, and the course
pub struct LightWorld {
    mem: Mem,
    world: u32,
    scratch: u32,
    course: usize,
}

#[derive(Resource, Default)]
pub struct Lights(pub Option<LightWorld>);

impl LightWorld {
    /// STANDIN: the grid resolved by us (pointers in place of the file's offsets and light numbers), for
    /// `cCourseResolve_Common::ResolveTGroupHeader` 0x252470 and its TGroup and INode walks (run, not ported:
    /// `game/tests/ltg.rs`). Only what `World_GetLightsAt` reads: the header's table (+0x4c), each TGroup's INodes
    /// (+0x38), each INode's crossing lights (+0x44, a run of its TGroup's list at +0x4c), those lists' entries.
    pub fn new(pbd: &[u8], ltg: &[u8], course: usize) -> Option<LightWorld> {
        let grid = tricky_data::ltg::Ltg::parse(ltg)?;
        let lights = tricky_data::pbd::Pbd::parse(pbd)?.lights;
        let mut buf = ltg.to_vec();
        let pad = |b: &mut Vec<u8>| b.resize(b.len().div_ceil(16) * 16, 0);
        pad(&mut buf);
        let lights_at = BASE + buf.len() as u32;
        for l in &lights {
            for w in l { buf.extend_from_slice(&w.to_le_bytes()); }
        }
        pad(&mut buf);
        let world = BASE + buf.len() as u32;
        buf.extend_from_slice(&BASE.to_le_bytes());
        pad(&mut buf);
        let scratch = BASE + buf.len() as u32;
        buf.resize(buf.len() + 0x100, 0);
        let mut mem = Mem { regions: vec![(BASE, buf)] };
        mem.w32(BASE + 0x4c, BASE + grid.entry_offset);
        for (k, t) in grid.tgroups.iter().enumerate() {
            let at = BASE + grid.entry_offset + 4 * k as u32;
            let Some((off, t)) = t else { continue };
            let tg = BASE + off;
            mem.w32(at, tg);
            mem.w32(tg + 0x38, tg + t.inodes_offset);
            for (i, node) in t.inodes.iter().enumerate() {
                let p = tg + t.inodes_offset + 0x4c * i as u32;
                if node.offsets[4] != 0 { mem.w32(p + 0x44, tg + node.offsets[4]); }
            }
            if t.offsets[4] != 0 {
                for (i, n) in t.lights_crossing.iter().enumerate() {
                    mem.w32(tg + t.offsets[4] + 4 * i as u32, lights_at + LIGHT_SIZE * n);
                }
            }
        }
        Some(LightWorld { mem, world, scratch, course })
    }

    /// The rider's light block at `pos` (game cm), as the skinned draw takes it: the ambient and three lights
    /// (direction, game axes; colour), the colours × 128. `BoarderRender_UpdateLighting` 0x135eb8: the world's
    /// lights at the rider's box centre (+0x4ad0), the ambient a + (course's − a) × blend, the ambient and the
    /// lights' colours × the scale, the ambient + the effects' +0x4b84 (`tint`, the ground spray's, lanes 0, r, g, b:
    /// `spray::Spray::light_tint`).
    pub fn rider(&mut self, pos: [f32; 3], tint: [f32; 4]) -> (Vec3, [(Vec3, Vec3); 3]) {
        let (m, s) = (&mut self.mem, self.scratch);
        for (k, v) in pos.iter().enumerate() { m.w32(s + 4 * k as u32, v.to_bits()); }
        m.w32(s + 12, 1f32.to_bits());
        let (amb, cols, dirs) = (s + 0x10, s + 0x20, s + 0x50);
        tricky_game::lights::get_lights_at(m, self.world, s, amb, cols, dirs);
        let f = |m: &Mem, a: u32| f32::from_bits(m.r32(a));
        let v = |m: &Mem, a: u32| Vec3::new(f(m, a), f(m, a + 4), f(m, a + 8));
        let rl = tricky_game::courses::RIDER_LIGHT[self.course.min(12)].map(f32::from_bits);
        let (blend, target, scale) = (rl[0], Vec3::new(rl[1], rl[2], rl[3]), rl[4]);
        let a = v(m, amb + 4);
        let d = (target - a) * blend;
        let ambient = (a + d) * scale + Vec3::new(tint[1], tint[2], tint[3]);
        let lights = [0u32, 1, 2].map(|k| (v(m, dirs + 0x10 * k), v(m, cols + 0x10 * k + 4) * scale * 128.0));
        (ambient * 128.0, lights)
    }
}
