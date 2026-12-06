//! The computer rider's riding modes on the port's rider (board row G4e1): each tick the rider's place on its AI path
//! moves on (`Boarder_UpdatePathAhead` 0x118090, [`aipath::update_path_ahead`]), an [`aicomp::Ai`] is filled from the
//! port's [`Rider`] (the game's units: cm, z up), the current mode runs (`AIComputer_RideLine` 0x1375c8,
//! `_RideToJump` 0x137858, `_RideNearRider` 0x137dc0, `_RideAtRival` 0x137a18) with the course queries on the path's
//! events (`AIComputer_FindJumpMarker` 0x1392a8, `AIComputer_FindSpeedHint` 0x1393e0), and the pad word it gives is
//! read the way the cruise control reads a pad (`CruiseControl_Update` 0x102fc8, `control.rs`) into the port's
//! [`Input`].

use crate::aicomp::{self, Ai, GrudgeOf, Mode, ModeCall, PathEvent};
use crate::aipath::{self, Chooser, Follow, Path};
use crate::rider::{ground_tick::game_dir, Input, Rider};
use glam::Vec3;

type V4 = [f32; 4];

/// A stick field of the pad word: six signed bits at `shl` from the top, over 31 (as `control.rs` reads it)
fn stick(pad: u32, shl: u32) -> f32 {
    ((pad << shl) as i32 >> 26) as f32 / 31.0
}

/// The pad word of `cComputer::GetControls` 0x1384b8 as the port's input: bit 1 the jump, bit 3 the boost
/// (`Boarder_UpdateBoost`'s first button), the steer (bits 5..10), crouch (11..16) and brake (17..22) sticks.
/// The game's steer is the port's negated (`GroundEnv`: `g.steer = -self.steer`).
pub fn input_of(pad: u32) -> Input {
    let c = stick(pad, 0xf);
    let b = stick(pad, 9);
    Input {
        steer: -stick(pad, 0x15),
        tuck: c > 0.0,
        brake: b > 0.0,
        crouch: Some(c),
        brake_amt: Some(b),
        jump: pad & 2 != 0,
        boost: pad & 8 != 0,
        ..Default::default()
    }
}

/// `cComputer::vf13` 0x138460: probability (0..1) that `Boarder_ChoosePathAhead` keeps its computed path preference
/// instead of falling back to 50. Returns 0.0 when `difficulty == 0` (`0x32dea4`), 1.0 when `skill == 1.0`, else
/// `skill / 1.1039999` (`0x3f8d_4fdf`).
pub fn path_keep(difficulty: u32, skill: f32) -> f32 {
    if difficulty == 0 {
        0.0
    } else if skill == 1.0 {
        1.0
    } else {
        skill / f32::from_bits(0x3f8d_4fdf)
    }
}

/// The `.aip`'s start-gate AI path indices (`AIP_LoadAIPaths` 0x198518, `cAI::vf14` 0x111108).
pub fn start_paths_of(ai: &tricky_data::level::AiFile) -> Vec<usize> {
    ai.aip.as_ref().map_or_else(Vec::new, |a| a.start_positions.iter().map(|&i| i as usize).collect())
}

/// A course's AI paths as the game keeps them, from the level's form of its `.aip` (`level::AiFile`, folder or disc):
/// each point's offset as a unit direction and length, each event's file code as its place in the event table
/// (`aip::EVENT_TYPES`). STANDIN: the directions renormalised from the folder form's offsets, for the `.aip`'s own
/// (row G4e3 may keep the `.aip`).
pub fn paths_of(ai: &tricky_data::level::AiFile) -> Vec<Path> {
    ai.ai_paths.iter().map(|p| path_of(p.path_pos, &p.path_points, &p.path_events, p.u3 as u32, p.respawnable as u32)).collect()
}

/// A course's race lines as the game keeps them (`aipath::RaceLines`: the lines, each one's distance to the finish,
/// the main one): the `.aip`'s own when the level has it ([`aipath::RaceLines::from_aip`]); none when the course has
/// no race lines. STANDIN: a level folder's (no `.aip`) from its offsets as [`paths_of`], the first line the main one.
pub fn race_lines_of(ai: &tricky_data::level::AiFile) -> Option<aipath::RaceLines> {
    if let Some(a) = &ai.aip {
        return (!a.event_paths.is_empty()).then(|| aipath::RaceLines::from_aip(a));
    }
    if ai.race_lines.is_empty() {
        return None;
    }
    Some(aipath::RaceLines {
        lines: ai.race_lines.iter().map(|p| path_of(p.path_pos, &p.path_points, &p.path_events, 0, 0)).collect(),
        to_finish: ai.race_lines.iter().map(|p| p.distance_to_finish).collect(),
        main: 0,
    })
}

fn path_of(start: [f32; 3], offsets: &[[f32; 3]], events: &[tricky_data::level::PathEvent], u3: u32, respawnable: u32) -> Path {
    let mut p = Path {
        start,
        min: [0.0; 3],
        max: [0.0; 3],
        points: offsets.iter().map(|o| { let l = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt(); (if l == 0.0 { [0.0; 3] } else { [o[0] / l, o[1] / l, o[2] / l] }, l) }).collect(),
        u3,
        respawnable,
        events: events.iter().map(|e| (tricky_data::aip::EVENT_TYPES.iter().position(|t| *t == e.event_type).unwrap_or(0) as u32, e.event_value as u32, e.event_start, e.event_end)).collect(),
    };
    bounds(&mut p);
    p
}

/// The path's box (`cPath` +0x1c, +0x28) round its points
fn bounds(p: &mut Path) {
    let mut at = p.start;
    let (mut lo, mut hi) = (at, at);
    for (d, l) in &p.points {
        for k in 0..3 {
            at[k] += d[k] * l;
            lo[k] = lo[k].min(at[k]);
            hi[k] = hi[k].max(at[k]);
        }
    }
    p.min = lo;
    p.max = hi;
}

/// A port position (m, y up) as the game's (cm, z up)
fn game_pos(v: Vec3) -> V4 {
    [v.x * 100.0, -v.z * 100.0, v.y * 100.0, 1.0]
}

/// Where a reset puts a rider on its path (row G20c3b5): `ResetState_PlaceRider` 0x119220 with no spread (as
/// `ResetState_Update` calls it), the respawn point on `f`'s path at its place there (`ResetState_GetRespawnPos`) and
/// the game's heading (the inline atan2 of the path's direction there); the point in the port's units
pub fn reset_place(paths: &[Path], f: &Follow) -> Option<(Vec3, f32)> {
    let mut f = *f;
    let mut r = aipath::RacePlace { line: 0, to_finish: 0.0, best: 0.0, cache: aipath::Cache::default() };
    let mut out = Vec::new();
    // without the spread no race line, other rider or ray is read
    aipath::place_rider(paths, &aipath::RaceLines::default(), &mut f, &mut r, 0, false, 0.0, &[], &mut |_, _| -1.0, &mut out);
    let p = out.first()?;
    Some((Vec3::new(p.pos[0], p.pos[2], -p.pos[1]) * 0.01, p.heading))
}

/// The start gate's place of race rider `k` of `riders` (gate order): `cAI::vf14` 0x111108 gives it the start path
/// `k + (6 − riders) / 2` (`AIPathSet_GetPath` 0x197ef8, the `.aip`'s start positions; `Boarder_SetRestartPoint`
/// 0x118068 keeps it at +0x57a4), and the rider's reset `cBoarder::vf8` 0x116ab8 puts it there (0x116c5c..0x116d88):
/// the path's direction at distance 0 (`AIP_GetDirectionAtDistance` 0x197738), its heading by the inline atan2 of
/// `Boarder_UpdateOrientation`, and the path's start moved along that direction by `Boarder_StartLineOffset` 0x11ea00
/// (the body scale stats+0x60 × 90 − 90 cm: a smaller rider stands further back, so its hands reach the gate), handed
/// to `Boarder_PlaceAt` 0x11cae8 with no normal. The place in the port's units and the port's yaw for that heading.
pub fn gate_place(paths: &[Path], start_paths: &[usize], k: usize, riders: usize, scale: f32) -> Option<(Vec3, f32)> {
    use crate::ps2f::F;
    let slot = k + 6usize.saturating_sub(riders) / 2;
    let path = paths.get(*start_paths.get(slot)?)?;
    let dir = path.direction_at(0.0);
    let heading = crate::jump::atan2_inline(dir[1], dir[0]);
    let off = F(scale) * F(90.0) - F(90.0);
    let p = [0, 1, 2].map(|i| (F(path.start[i]) + F(dir[i]) * off).0);
    let yaw = crate::rider::wrap(heading - std::f32::consts::FRAC_PI_2);
    Some((Vec3::new(p[0], p[2], -p[1]) * 0.01, yaw))
}

/// Starting [`Follow`] for a rider (`cAI::vf14` 0x111108 -> `Boarder_SetRestartPoint` 0x118068 -> `cBoarder::vf8`
/// 0x116ab8): uses `start_path` when valid and within 50 m of `pos` (so `TRICKY_SPAWN` or mid-course snaps fall back
/// to the nearest path), else the nearest AI path via `AIP_SortLinesByDistance`, projected from its start.
pub fn follow_start(paths: &[Path], start_path: Option<usize>, pos: Vec3) -> Option<Follow> {
    if paths.is_empty() {
        return None;
    }
    let p = game_pos(pos);
    let pick = |path: usize| -> Follow {
        let mut f = Follow { path, last: 0.0, along: 0.0, off: 0.0, near: [0.0; 4], ahead: [0.0; 4], heading: 0.0, cache: aipath::Cache::default() };
        let (d, off) = paths[path].project_from(p, &mut f.near, &mut f.cache);
        f.along = d;
        f.last = d;
        f.off = off;
        f.ahead = paths[path].position_at(d + 800.0).0;
        f.heading = crate::jump::atan2_inline(f.ahead[1] - f.near[1], f.ahead[0] - f.near[0]);
        f
    };
    if let Some(k) = start_path.filter(|&k| k < paths.len()) {
        let f = pick(k);
        if f.off <= 5000.0 {
            return Some(f);
        }
    }
    let path = *aipath::sort_by_distance(paths, p, 1, false).first()?;
    Some(pick(path))
}

/// `Boarder_UpdatePathAhead` 0x118090 for a local player (`x41c == 1`, row E1b2g7d3b4h2a): projects the rider's
/// position onto its path each 60 Hz tick and switches paths when > 500 cm off (every 60th tick), within 200 cm of
/// the path end, or past a fork marker. With `x41c == 1`, `choose_path_ahead` never draws from `Rand_Game`.
pub fn update_player_follow(paths: &[Path], f: &mut Follow, r: &Rider, place: i32, tick: i32) {
    if f.path >= paths.len() {
        return;
    }
    let c = Chooser {
        pos: game_pos(r.pos),
        vel: game_dir(r.vel * 100.0),
        x41c: 1,
        class: r.stats.kind as u32,
        place,
        meter: r.boost,
        keep: 1.0,
    };
    aipath::update_path_ahead(paths, f, r.fin.is_none(), tick, &c, &mut || 0);
}

/// Advances a rider's tracked [`Follow`] in place when `ResetState_Update` 0x106a90 places the rider:
/// `Boarder_AdvanceOnPath` 0x118c08 by `advance` cm followed by `ResetState_PlaceRider` 0x119220's
/// `ResetState_GetRespawnPos` 0x196758 update of `along` / `near`.
pub fn advance_reset_follow(paths: &[Path], f: &mut Follow, advance: f32) {
    if f.path >= paths.len() {
        return;
    }
    aipath::advance_on_path(paths, f, advance);
    let (along, at) = paths[f.path].respawn_at(f.along);
    f.along = along;
    f.last = along;
    f.near = at;
    f.ahead = paths[f.path].position_at(along + 800.0).0;
    f.heading = crate::jump::atan2_inline(f.ahead[1] - f.near[1], f.ahead[0] - f.near[0]);
}

/// Where the reset state places a rider (row E1b2g7d3b4h): `ResetState_Update` 0x106a90's `Boarder_AdvanceOnPath`
/// 0x118c08 by the state's +0x10 (cm) on a copy of `f`, then [`reset_place`]
pub fn reset_spot(paths: &[Path], f: &Follow, advance: f32) -> Option<(Vec3, f32)> {
    let mut f = *f;
    aipath::advance_on_path(paths, &mut f, advance);
    reset_place(paths, &f)
}

/// `AIP_CanResetAt` 0x196858 on the rider's path (+0x344) at its place there, as `Boarder_RequestReset` 0x118f10 asks
pub fn can_reset(paths: &[Path], f: &Follow) -> bool {
    paths.get(f.path).is_none_or(|p| p.can_reset_at(f.along))
}

/// A computer rider's AI: the computer's mode and target (cComputer +0x868 speed, +0x86c skill, +0x890 target,
/// +0x89c mode) and the rider's place on its path.
#[derive(Clone, Debug)]
pub struct AiRider {
    pub skill: f32,
    /// race difficulty (`0x32dea4`), read by `cComputer::vf13` 0x138460 for fork preference keep probability
    pub difficulty: u32,
    pub speed: f32,
    pub target: i32,
    pub mode: Mode,
    pub follow: Follow,
    /// the calls the last tick's mode made (`AIComputer_PlanJumpTrick`, not ported here: row G4e3)
    pub calls: Vec<ModeCall>,
}

/// What a tick reads of the race: the riders' positions (+0x140) and velocities (+0x150) in the game's units, the
/// pair records of this rider (distance, bearing; `hit::pair_distances`), the race's tick, knockdown practice, the
/// rider's grudge (rider+0x118..+0x128, `rivals::Grudge::of`) and its place in the race (+0x110, 0 for first; row G4e5).
pub struct RaceView<'a> {
    pub grudge: GrudgeOf,
    pub place: i32,
    pub me: i32,
    pub others: &'a [(V4, V4)],
    pub recs: &'a [[f32; 2]],
    pub tick: i32,
    pub practice: bool,
}

impl AiRider {
    /// On the path nearest `pos` (`AIP_SortLinesByDistance`), projected from its start, riding the line.
    pub fn new(paths: &[Path], pos: Vec3, skill: f32) -> AiRider {
        Self::with_start_path(paths, None, pos, skill)
    }

    /// On the rider's start-gate path (`cAI::vf14` 0x111108 -> `Boarder_SetRestartPoint` 0x118068) when valid and
    /// within 50 m of `pos`, else the nearest AI path (`AIP_SortLinesByDistance`), riding the line.
    pub fn with_start_path(paths: &[Path], start_path: Option<usize>, pos: Vec3, skill: f32) -> AiRider {
        let follow = follow_start(paths, start_path, pos).unwrap_or(Follow {
            path: 0,
            last: 0.0,
            along: 0.0,
            off: 0.0,
            near: [0.0; 4],
            ahead: [0.0; 4],
            heading: 0.0,
            cache: aipath::Cache::default(),
        });
        AiRider { skill, difficulty: 0, speed: 0.0, target: -1, mode: Mode::Line, follow, calls: Vec::new() }
    }

    /// One 60 Hz tick: the place on the path, then the mode's pad word as the port's input.
    pub fn tick(&mut self, r: &Rider, paths: &[Path], race: &RaceView, rand: &mut dyn FnMut() -> i32) -> Input {
        let pos = game_pos(r.pos);
        let vel = game_dir(r.vel * 100.0);
        let c = Chooser { pos, vel, x41c: 0, class: r.stats.kind as u32, place: race.place, meter: r.boost, keep: path_keep(self.difficulty, self.skill) };
        aipath::update_path_ahead(paths, &mut self.follow, true, race.tick, &c, rand);
        let up = game_dir(r.normal);
        let fwd0 = game_dir(crate::rider::heading(r.yaw));
        let h = aicomp_dot(fwd0, up);
        let fwd = norm([fwd0[0] - up[0] * h, fwd0[1] - up[1] * h, fwd0[2] - up[2] * h, 0.0]);
        // the board's x = y × z (forward × up), its right
        let right = [fwd[1] * up[2] - fwd[2] * up[1], fwd[2] * up[0] - fwd[0] * up[2], fwd[0] * up[1] - fwd[1] * up[0], 0.0];
        let mut ai = Ai {
            skill: self.skill,
            speed: self.speed,
            target: self.target,
            mode: self.mode,
            // the frame's rows as `Boarder_UpdatePose` 0x129628 builds them: the board's x (its right), y (its nose), z;
            // `aicomp::Frame` names the first two fwd and side, and `steer_towards` is 0 for a point along the second
            frame: aicomp::Frame { pos, fwd: right, side: fwd, up },
            vel,
            line: self.follow.ahead,
            travel: self.follow.heading,
            heading: crate::rider::ground_tick::game_yaw(r.yaw),
            x348: self.follow.off,
            meter: r.boost,
            me: race.me,
            recs: race.recs.to_vec(),
            grudge: race.grudge,
        };
        let events: Vec<PathEvent> = paths[self.follow.path].events.iter().map(|&(kind, value, start, end)| PathEvent { kind, value, start, end }).collect();
        let (from, at) = (self.follow.last, self.follow.along);
        let mut jump = |s: &mut f32| aicomp::find_jump_marker(&events, from, at, s);
        let mut hint = |s: &mut f32| aicomp::find_speed_hint(&events, from, at, s);
        let others = race.others;
        let other = |i: i32| others.get(i as usize).copied().unwrap_or(([0.0; 4], [0.0; 4]));
        let mut w = aicomp::World { jump_marker: &mut jump, speed_hint: &mut hint, other: &other, tick: race.tick, n: others.len() as i32, practice: race.practice };
        self.calls.clear();
        let pad = ai.ride(&mut w, 0, &mut self.calls);
        self.speed = ai.speed;
        self.target = ai.target;
        self.mode = ai.mode;
        input_of(pad)
    }
}

fn aicomp_dot(a: V4, b: V4) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(v: V4) -> V4 {
    let l = aicomp_dot(v, v).sqrt();
    if l == 0.0 { v } else { [v[0] / l, v[1] / l, v[2] / l, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_word_reads_as_the_cruise_control_does() {
        // steer full one way (31 in bits 5..10), crouch full (bits 11..16), the jump and boost bits
        let pad = 31 << 5 | 31 << 11 | 2 | 8;
        let i = input_of(pad);
        assert_eq!(i.steer, -1.0);
        assert!(i.tuck && i.jump && i.boost && !i.brake);
        let i = input_of(0x3e_0000 | ((-31i32 as u32) & 0x3f) << 5);
        assert_eq!(i.steer, 1.0);
        assert!(i.brake && !i.tuck);
    }
}
