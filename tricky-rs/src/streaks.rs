//! Boost/Tricky hand streaks and air-spin board streaks (`BoarderRender_RecordStreaks` 0x136148,
//! `BoarderRender_GetHandStreakPoints` 0x136c48, `Streak_Draw` 0x1f08d0, row X1g).
//!
//! Proven from `SLUS_203.26`:
//! - `0x136f04..0x136f84` initializes the streak RGB colours:
//!   - low boost (`<= 0.33362994`): `[1.0, 0.9645, 0.0]` (`0x3bc230`)
//!   - mid boost (`<= 0.66599226`): `[1.0, 0.4746, 0.0]` (`0x3bc240`)
//!   - high boost / Tricky:         `[1.0, 0.0758, 0.0]` (`0x3bc250`)
//!   - board spin streak (`0x10`):  `[0.8, 0.8, 0.9]`    (`0x3bc220`)
//! - `BoarderRender_RecordStreaks` 0x136148 samples hand streak points every 3rd race frame while
//!   boosting (`rider+0x130 > 0`) or Tricky (`rider+0x134 > 0`), and decays `count` otherwise;
//!   board streak points are sampled every frame while in `SPIN` (`rider+0x428 == 0x10`).
//! - `BoarderRender_GetHandStreakPoints` 0x136c48 computes two `(tip, elbow)` pairs from
//!   `body_world_mats`: bones `(8, 7, 6)` and `(12, 11, 10)`, extending each hand `15.0157` cm
//!   (`0x4170040e`) along the forearm.
//! - `Streak_Draw` 0x1f08d0 sets `cPS2GraphicsMan::vf(0x1e4, 3)` (GS `0x44` standard alpha blend),
//!   binds `"blnk"` (`gApp+0x30 → +0x74`), and emits two triangle strips per ring using the fade table
//!   at `0x33f398` (`0.65 * 0.7^k`, then `0.0`) on the inner edge and `0.0` alpha on the outer edge.

use crate::rider::Rider;
use crate::{ui, Mode, Opponents, RaceRes, RiderRes};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};

type V3 = [f32; 3];

/// `0x3bc230` (low boost), `0x3bc240` (mid boost), `0x3bc250` (high boost / Tricky), `0x3bc220` (board spin)
const COLOR_LOW: [f32; 3] = [1.0, f32::from_bits(0x3f76_e979), 0.0];
const COLOR_MID: [f32; 3] = [1.0, f32::from_bits(0x3ef2_fec5), 0.0];
const COLOR_HIGH: [f32; 3] = [1.0, f32::from_bits(0x3d9b_3d08), 0.0];
const COLOR_BOARD: [f32; 3] = [
    f32::from_bits(0x3f4c_cccd),
    f32::from_bits(0x3f4c_cccd),
    f32::from_bits(0x3f66_6666),
];

/// `FADE` 0x33f398: `0.65 * 0.7^k` for `k = 0..7`, then `0.0`.
const FADE: [f32; 8] = [
    0.65,
    0.455,
    0.3185,
    0.22295,
    0.156065,
    0.1092455,
    0.07647185,
    0.0,
];

/// `BoarderRender_GetHandStreakPoints` 0x136c48 reach along forearm (cm).
const HAND_REACH_CM: f32 = f32::from_bits(0x4170_040e);

#[derive(Default, Clone)]
struct Ring {
    entries: [[V3; 4]; 7],
    head: usize,
    count: usize,
    color: [f32; 3],
}

impl Ring {
    fn push(&mut self, pts: [V3; 4], color: [f32; 3]) {
        self.color = color;
        self.entries[self.head] = pts;
        self.head = (self.head + 1) % 7;
        if self.count < 7 {
            self.count += 1;
        }
    }
    fn decay(&mut self) {
        if self.count > 0 {
            self.count -= 1;
        }
    }
    fn clear(&mut self) {
        self.head = 0;
        self.count = 0;
    }
}

#[derive(Default)]
struct RiderStreaks {
    hand: Ring,
    board: Ring,
}

#[derive(Component)]
pub struct StreakMesh;

#[derive(Resource)]
pub struct Streaks {
    riders: Vec<RiderStreaks>,
    mesh: Handle<Mesh>,
    last_frame: i32,
}

pub fn setup_streaks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(empty_mesh());
    let mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat),
        Transform::IDENTITY,
        bevy::render::view::NoFrustumCulling,
        StreakMesh,
    ));
    commands.insert_resource(Streaks {
        riders: Vec::new(),
        mesh,
        last_frame: -1,
    });
}

fn empty_mesh() -> Mesh {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3]);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; 3]);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3]);
    m.insert_indices(Indices::U32(vec![0, 1, 2]));
    m
}

/// Game cm (Z-up) to Bevy metres (Y-up, Z flipped).
#[inline]
fn to_bevy(p: [f32; 4]) -> V3 {
    [p[0] * 0.01, p[2] * 0.01, -p[1] * 0.01]
}

/// `BoarderRender_GetHandStreakPoints` 0x136c48: returns `[left_tip, left_elbow, right_tip, right_elbow]` in Bevy space.
fn hand_streak_points(r: &Rider) -> Option<[V3; 4]> {
    let snap = r.anim.as_ref()?.pose_snapshot()?;
    let mats = &snap.body_world_mats;
    if mats.len() <= 12 {
        return None;
    }
    let mut out = [[0.0f32; 3]; 4];
    for (k, (hand_i, arm_i, elbow_i)) in [(8usize, 7usize, 6usize), (12, 11, 10)].into_iter().enumerate() {
        let a = mats[hand_i][3];
        let b = mats[arm_i][3];
        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + d[3] * d[3]).sqrt();
        let tip = if len > 1e-6 {
            let s = HAND_REACH_CM / len;
            [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s, 1.0]
        } else {
            a
        };
        out[k * 2] = to_bevy(tip);
        out[k * 2 + 1] = to_bevy(mats[elbow_i][3]);
    }
    Some(out)
}

/// Board streak points (`BoarderRender_CopyMatrix` 0x136bc0): the 4 board corners in Bevy space.
fn board_streak_points(r: &Rider) -> [V3; 4] {
    let m = tricky_game::pose::board_corners(
        r.board_bone_frame(),
        r.stats.kind as u32,
        r.data.goofy as u32,
        r.stats.scale,
    );
    [to_bevy(m[0]), to_bevy(m[1]), to_bevy(m[2]), to_bevy(m[3])]
}

/// `Streak_Draw` 0x1f08d0: emit both strips of `ring` starting at live `live_pts`.
fn emit_ring(
    ring: &Ring,
    live_pts: [V3; 4],
    pos: &mut Vec<V3>,
    nrm: &mut Vec<V3>,
    col: &mut Vec<[f32; 4]>,
    idx: &mut Vec<u32>,
) {
    if ring.count == 0 {
        return;
    }
    // `0x136f04..0x136f84` stores PS2 sRGB framebuffer RGB; Bevy vertex colors are linear RGBA.
    let lin = Color::srgb(ring.color[0], ring.color[1], ring.color[2]).to_linear();
    let (cr, cg, cb) = (lin.red, lin.green, lin.blue);
    let fade_start = 7 - ring.count;
    for strip in 0..2 {
        let base = pos.len() as u32;
        let p0 = live_pts[strip * 2];
        let p1 = live_pts[strip * 2 + 1];
        pos.push(p0);
        nrm.push([0.0, 1.0, 0.0]);
        col.push([cr, cg, cb, FADE[fade_start]]);
        pos.push(p1);
        nrm.push([0.0, 1.0, 0.0]);
        col.push([cr, cg, cb, 0.0]);

        let mut at = (ring.head + 6) % 7;
        for k in 0..ring.count {
            let e = &ring.entries[at];
            let a = FADE[(fade_start + k).min(7)];
            pos.push(e[strip * 2]);
            nrm.push([0.0, 1.0, 0.0]);
            col.push([cr, cg, cb, a]);
            pos.push(e[strip * 2 + 1]);
            nrm.push([0.0, 1.0, 0.0]);
            col.push([cr, cg, cb, 0.0]);
            at = (at + 6) % 7;
        }
        let n_verts = 2 + 2 * ring.count as u32;
        for v in 0..(n_verts - 2) {
            if v % 2 == 0 {
                idx.extend_from_slice(&[base + v, base + v + 1, base + v + 2]);
            } else {
                idx.extend_from_slice(&[base + v + 1, base + v, base + v + 2]);
            }
        }
    }
}

pub fn streaks(
    mut st: ResMut<Streaks>,
    rider: Res<RiderRes>,
    opponents: Res<Opponents>,
    race: Res<RaceRes>,
    game: Res<ui::Game>,
    mode: Res<Mode>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if *mode != Mode::Ride || game.screen != ui::Screen::Playing {
        if st.riders.iter().any(|r| r.hand.count > 0 || r.board.count > 0) {
            for r in &mut st.riders {
                r.hand.clear();
                r.board.clear();
            }
            if let Some(m) = meshes.get_mut(&st.mesh) {
                *m = empty_mesh();
            }
        }
        st.last_frame = -1;
        return;
    }

    let n = 1 + opponents.0.len();
    if st.riders.len() != n {
        st.riders.resize_with(n, RiderStreaks::default);
    }

    let frame = (race.0.time * 60.0).round() as i32;
    let stepped = frame != st.last_frame;
    if stepped {
        st.last_frame = frame;
    }

    let mut pos: Vec<V3> = Vec::new();
    let mut nrm: Vec<V3> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();

    for slot in 0..n {
        let r: &Rider = if slot == 0 { &rider.0 } else { &opponents.0[slot - 1].rider };
        let hand_pts = hand_streak_points(r);
        let board_pts = board_streak_points(r);

        if stepped {
            if r.crashed > 0.0 {
                st.riders[slot].hand.clear();
                st.riders[slot].board.clear();
            } else {
                if frame % 3 == 0 {
                    // `BoarderRender_RecordStreaks` 0x136148: `rider+0x130` (active boost level) or
                    // `rider+0x134` (gold SpeedBoost pickup timer `r.speed_timer`, NOT Tricky).
                    let boost_lv = if r.boosting { r.boost_level() } else { 0.0 };
                    let speed_boost = r.speed_timer > 0.0;
                    if boost_lv > 0.0 || speed_boost {
                        let color = if speed_boost || boost_lv > f32::from_bits(0x3f2a_7e78) {
                            COLOR_HIGH
                        } else if boost_lv > f32::from_bits(0x3eaa_d18b) {
                            COLOR_MID
                        } else {
                            COLOR_LOW
                        };
                        if let Some(pts) = hand_pts {
                            st.riders[slot].hand.push(pts, color);
                        }
                    } else {
                        st.riders[slot].hand.decay();
                    }
                }
                if r.ctl == tricky_game::rider::control_tick::SPIN {
                    st.riders[slot].board.push(board_pts, COLOR_BOARD);
                } else {
                    st.riders[slot].board.decay();
                }
            }
        }

        if let Some(pts) = hand_pts {
            emit_ring(&st.riders[slot].hand, pts, &mut pos, &mut nrm, &mut col, &mut idx);
        }
        emit_ring(&st.riders[slot].board, board_pts, &mut pos, &mut nrm, &mut col, &mut idx);
    }

    if let Some(m) = meshes.get_mut(&st.mesh) {
        if idx.is_empty() {
            *m = empty_mesh();
        } else {
            let mut next = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
            next.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
            next.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
            next.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
            next.insert_indices(Indices::U32(idx));
            *m = next;
        }
    }
}
