//! Board tracks in the snow on the game's own code (board row G7f3b): each rider's strip is `Fx_BoardTrack` 0x132648
//! (`tricky_game::boardtrack::board_track`: up to 100 points on snow, powder and ice, a point every 110 cm or sooner
//! when the board turns or its width across the track changes, the strip's fade-in and the oldest points' fade-out,
//! the side the board is lit from) and is drawn as `Fx_BoardTrack_Draw` 0x1331a8 draws it (`board_track_draw`: the
//! strip twice, the shade on the side away from the light at −0x40 in blend state 4, the lit side at 0x80 in state
//! 8), here a darkening mesh and an additive one, the strips' weights as their alpha.
//!
//! What the strip reads of the rider: the surface, motion and hit kind, the board's corners (`pose::board_corners`
//! on `Rider::board_bone_frame`), the velocity, the ground's normal and the brake and steer. `Fx_BoardTrack_Draw`
//! binds `EffectsLoader` slot 23 (`gApp[0x30] + 0x5c` = `"tral"` from `data/textures/particle.ssh`, row X1d) with
//! `Vertex`'s `(u, v)` coordinates. For wipe-out motions (5 and 6), `Fx_BoardTrack` 0x132648 reads bones 12 and 8
//! (`+0x330` and `+0x230` of `*(bdr+0x4494)+4`, `body_world_mats[12][3]` and `body_world_mats[8][3]`, row X1f).
//! STANDIN: the ground point is the rider's place on the snow, and without a disc the strip falls back to untextured
//! strips with the lit pass at a fifth.

use crate::rider::Rider;
use crate::{ui, Mode, Opponents, RiderRes};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use tricky_game::boardtrack::{self, DrawEnv, Lights, TrackIn, Trail, Vertex};

/// `EffectsLoader` slot for `Fx_BoardTrack_Draw` 0x1331a8 (`*(gApp[0x30] + 0x5c)` = index `0x5c / 4 = 23`, `"tral"`).
const TRACK_TEX_SLOT: usize = 0x5c / 4;

type V4 = [f32; 4];

#[derive(Component)]
pub struct TrackMesh;

#[derive(Resource)]
pub struct Tracks { trails: Vec<Trail>, dark: Handle<Mesh>, light: Handle<Mesh>, textured: bool }

pub fn setup_tracks(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let (dark, light) = (meshes.add(empty()), meshes.add(empty()));
    let tex = crate::particles::sheet(&mut images)
        .get(TRACK_TEX_SLOT)
        .and_then(|h| h.as_ref())
        .and_then(|h| images.get(h).cloned())
        .map(|mut img| {
            img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
            images.add(img)
        });
    let textured = tex.is_some();
    let base = StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: tex,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    };
    // the shaded side: black at the strip's weight; the lit side: added on
    let dark_mat = materials.add(StandardMaterial { alpha_mode: AlphaMode::Blend, ..base.clone() });
    let light_mat = materials.add(StandardMaterial { alpha_mode: AlphaMode::Add, ..base });
    for (mesh, mat) in [(dark.clone(), dark_mat), (light.clone(), light_mat)] {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::IDENTITY, bevy::render::view::NoFrustumCulling, TrackMesh));
    }
    commands.insert_resource(Tracks { trails: Vec::new(), dark, light, textured });
}

fn empty() -> Mesh {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3]);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; 3]);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3]);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3]);
    m.insert_indices(Indices::U32(vec![0, 1, 2]));
    m
}

/// A port position (m, y up) in the game's (cm, z up)
fn game(v: Vec3, w: f32) -> V4 {
    [v.x * 100.0, -v.z * 100.0, v.y * 100.0, w]
}
fn game_dir(v: Vec3) -> V4 {
    [v.x, -v.z, v.y, 0.0]
}

/// The rider's light set (+0x5ae0) its last draw left (`riderlight::Sets`, row G8w): the ambient at +0x404, the lights'
/// colours at +0x414 and their directions at +0x440
fn light_set(sets: &crate::riderlight::Sets, slot: usize) -> Lights {
    let Some(l) = sets.get(slot) else { return sun() };
    let rgb = |a: [f32; 4]| [a[1], a[2], a[3]];
    Lights { ambient: rgb(l.ambient), weights: l.colours.map(rgb), dirs: l.dirs }
}

/// STANDIN: a fixed sun for the rider's light set (+0x5ae0) when its draw has not lit it yet (a level not from the
/// disc, or the first tick): an ambient and one light from up and to one side
fn sun() -> Lights {
    let d = { let v = [0.45f32, 0.3, 0.84]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); [v[0] / l, v[1] / l, v[2] / l, 0.0] };
    Lights { ambient: [0.25; 3], weights: [[0.5; 3], [0.0; 3], [0.0; 3]], dirs: [d, [0.0; 4], [0.0; 4]] }
}

/// What `Fx_BoardTrack` reads of a rider
fn track_in(r: &Rider, lights: Lights) -> TrackIn {
    let motion = if r.crashed > 0.0 { 5 } else if r.rail.is_some() { 3 } else if r.grounded { 2 } else { 1 };
    let m = tricky_game::pose::board_corners(r.board_bone_frame(), r.stats.kind as u32, r.data.goofy as u32, r.stats.scale);
    // `Fx_BoardTrack` 0x132648 (0x132824..0x132840): `*(bdr+0x4494)+4` bone 12 (`+0x330`) and bone 8 (`+0x230`)
    let table = r
        .anim
        .as_ref()
        .and_then(|a| a.pose_snapshot())
        .and_then(|s| Some([s.body_world_mats.get(12)?[3], s.body_world_mats.get(8)?[3]]))
        .unwrap_or([m[1], m[2]]);
    TrackIn {
        surface: r.surface as u32,
        motion,
        hit: r.hit_kind,
        m,
        table,
        pos: game(r.vel, 0.0),
        up: game_dir(r.normal),
        ground: game(r.pos, 1.0),
        f1fc: r.brake_v,
        f214: r.steer,
        lights,
    }
}

/// The renderer `Fx_BoardTrack_Draw` calls: the blend state it sets picks the mesh, the strips go into it
struct Collect<'a> { origin: V4, pass: u32, textured: bool, dark: &'a mut Strips, light: &'a mut Strips }

#[derive(Default)]
struct Strips { pos: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, col: Vec<[f32; 4]>, idx: Vec<u32> }

impl DrawEnv for Collect<'_> {
    fn vcall(&mut self, off: u32, a1: Option<u32>, _a2: Option<u32>, _f12: Option<f32>) -> u32 {
        if off == 0x1e0 {
            self.pass = a1.unwrap_or(0);
        }
        0
    }
    fn view_word(&mut self) -> u32 {
        TRACK_TEX_SLOT as u32
    }
    fn origin_quad(&mut self) -> V4 {
        // (the draw takes ten times this from every point: the strip comes out relative to the player)
        self.origin.map(|x| x * 0.1)
    }
    fn draw_strip(&mut self, verts: &[Vertex]) {
        // With `"tral"` from `particle.ssh`, modulate at full vertex brightness (`rgb = 0x80` -> 1.0) on the lit
        // pass; without a disc (STANDIN), fall back to untextured lit strips at a fifth.
        let lit_rgb = if self.textured { 1.0 } else { 0.2 };
        let (s, rgb) = if self.pass == 4 { (&mut *self.dark, 0.0) } else { (&mut *self.light, lit_rgb) };
        let base = s.pos.len() as u32;
        for v in verts {
            // the game's cm, z up, relative to the player, as the port's metres
            s.pos.push([v.pos[0] * 0.01, v.pos[2] * 0.01, -v.pos[1] * 0.01]);
            s.uv.push([v.u, v.v]);
            s.col.push([rgb, rgb, rgb, (v.w as i32).clamp(0, 0x80) as f32 / 128.0]);
        }
        for i in 0..verts.len().saturating_sub(2) as u32 {
            s.idx.extend_from_slice(&[base + i, base + i + 1, base + i + 2]);
        }
    }
}

/// The board's track in the snow, every rider's (`Fx_BoardTrack` 0x132648, `Fx_BoardTrack_Draw` 0x1331a8).
pub fn tracks(
    rider: Res<RiderRes>, opponents: Res<Opponents>, game_ui: Res<ui::Game>, mode: Res<Mode>,
    mut tracks: ResMut<Tracks>, mut meshes: ResMut<Assets<Mesh>>, mut place: Query<&mut Transform, With<TrackMesh>>,
    sets: Res<crate::riderlight::Sets>,
) {
    if game_ui.screen == ui::Screen::Paused || *mode != Mode::Ride { return; }
    let n = 1 + opponents.0.len();
    if tracks.trails.len() != n { tracks.trails = (0..n).map(|_| Trail::default()).collect(); }
    if game_ui.screen == ui::Screen::Menu { for t in tracks.trails.iter_mut() { *t = Trail::default(); } }
    else {
        boardtrack::board_track(&mut tracks.trails[0], &track_in(&rider.0, light_set(&sets, 0)));
        for (i, o) in opponents.0.iter().enumerate() { boardtrack::board_track(&mut tracks.trails[i + 1], &track_in(&o.rider, light_set(&sets, i + 1))); }
    }
    // the meshes sit at the player (vertices relative to it) so they sort after the see-through terrain they lie on
    let origin = rider.0.pos;
    for mut tf in place.iter_mut() { tf.translation = origin; }
    let (mut dark, mut light) = (Strips::default(), Strips::default());
    for t in &tracks.trails {
        let mut env = Collect { origin: game(origin, 0.0), pass: 0, textured: tracks.textured, dark: &mut dark, light: &mut light };
        boardtrack::board_track_draw(t, &mut env);
    }
    if std::env::var("TRICKY_TRACKDBG").is_ok() {
        let t = &tracks.trails[0];
        let maxa = |s: &Strips| s.col.iter().map(|c| c[3]).fold(0.0f32, f32::max);
        println!("track: points {} head {} fade {:.2} open {} | dark {} verts max alpha {:.2} | light {} verts max alpha {:.2} | surface {} grounded {}",
            t.w[0x1944 / 4], t.w[0x1940 / 4], f32::from_bits(t.w[0x1948 / 4]), t.w[0x1950 / 4], dark.pos.len(), maxa(&dark), light.pos.len(), maxa(&light), rider.0.surface, rider.0.grounded);
    }
    for (handle, mut s) in [(tracks.dark.clone(), dark), (tracks.light.clone(), light)] {
        if let Some(m) = meshes.get_mut(&handle) {
            if s.idx.is_empty() { s.pos = vec![[0.0; 3]; 3]; s.uv = vec![[0.0; 2]; 3]; s.col = vec![[0.0; 4]; 3]; s.idx = vec![0, 1, 2]; }
            m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; s.pos.len()]);
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, s.pos);
            m.insert_attribute(Mesh::ATTRIBUTE_UV_0, s.uv);
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, s.col);
            m.insert_indices(Indices::U32(s.idx));
        }
    }
}
