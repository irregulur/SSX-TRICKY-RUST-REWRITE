//! tricky-rs, stage 2: load an extracted SSX Tricky level project and ride it.
//!
//!   tricky-rs [path/to/level/project]        (default: levels/gari)
//!
//! Ride:  A/D or arrows steer, W/Up tuck (and push off), S/Down brake, hold Space to crouch and
//!        release to jump, steer in the air to spin. Backspace: back to last safe spot. Enter: restart.
//!        Gamepad: left stick, A/Cross jump, right trigger tuck, X/Square brake.
//! Tab switches to the free camera: click to look, WASD, Space/Ctrl up/down, Shift fast, +/- speed.
//! R rails overlay, F1 help.

// Bevy systems take their resources and queries as arguments, and queries are spelled as types: long
// argument lists and complex types are how Bevy code reads (Bevy itself allows these two lints).
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use tricky_data::{character, course, intro, level, logic};
use tricky_game::{collide, props, rails, trickdata};
mod ui;
mod loc;
mod sound;
mod spray;
mod tracks;
mod streaks;
mod book;
mod particles;
mod snow;
mod boardsound;
mod gamehud;
mod hudsprites;
mod worldsound;
mod sfnfont;
mod coursemusic;
mod pathmusic;
mod panned;
mod racespeech;
mod padhost;
mod tutorial;
mod editor;
use tricky_game::rivals;
mod rider;
mod worldanim;
mod patchmat;
mod riderlight;
mod movie;
mod bootfilms;
mod startscreen;

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{CursorGrabMode, PrimaryWindow};
use character::{AnimSet, CharModel, Pose, Sample};
use collide::CollisionWorld;
use level::*;
use props::{Kind, Pickup, Prop};
use rails::{Rail, Rails};
use rider::{heading, AiDriver, ChaseCam, Hook, Input, Race, RaceState, Rider};
use tricky_game::score::ScoreCall;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Game units per metre-ish. The world root scales everything down by this.
const WORLD_SCALE: f32 = 0.01;
/// Subdivisions per patch edge.
const PATCH_SEGS: usize = 8;

#[derive(Resource)]
struct LevelRes(Level);
#[derive(Resource, Default)]
struct Overlay { rails: bool, help: bool }
#[derive(Component)]
struct FlyCam { yaw: f32, pitch: f32, speed: f32 }
#[derive(Component)]
struct SkyRoot;
#[derive(Component)]
struct HelpText;
#[derive(Component)]
struct CamLabel;
#[derive(Resource)]
struct Shot { path: String, frame: u32 }
#[derive(Resource)]
struct World(CollisionWorld);
#[derive(Resource)]
struct RiderRes(Rider, DrawLerp);

/// Row G21: the rider drawn between its last two ticks. The game runs one 60 Hz tick per frame on a 60 Hz screen;
/// here a frame runs zero, one or two ticks, so a rider drawn where its last tick left it moves in steps while the
/// camera's filters move every frame, and it looks to stutter back and forth. STANDIN: our frame pacing for a
/// screen that is not the PS2's (the host's, no counterpart in the game): the model and the camera follow the
/// place `alpha` of a tick on from the place before the last tick. Row G21a: every rider (the computer riders keep
/// theirs in `Opponent::draw`, with the player's `alpha`), and the heading too. A move over 3 m or a turn over a
/// radian in one tick (a reset, a scene's spot) is drawn at once.
#[derive(Default, Clone, Copy)]
struct DrawLerp { prev: Vec3, prev_yaw: f32, prev_frame: Option<(Quat, Vec3)>, alpha: f32 }
impl DrawLerp {
    fn at(&self, pos: Vec3) -> Vec3 { if (pos - self.prev).length() > 3.0 { pos } else { self.prev.lerp(pos, self.alpha) } }
    fn yaw(&self, yaw: f32) -> f32 {
        let d = rider::wrap(yaw - self.prev_yaw);
        if d.abs() > 1.0 { yaw } else { yaw - d * (1.0 - self.alpha) }
    }
    fn frame_of(r: &Rider, snap: &tricky_game::animhost::PoseSnapshot) -> Option<(Quat, Vec3)> {
        let g = tricky_game::rider::ground_tick::port_dir;
        let (ff, fu) = (g(snap.board_frame_raw[1]), g(snap.board_frame_raw[2]));
        if ff.length_squared() <= 1e-6 || fu.length_squared() <= 1e-6 {
            return None;
        }
        let rot = Transform::IDENTITY.looking_to(ff, fu).rotation;
        let p = tricky_game::rider::ground_tick::to_game(r.pos, 100.0, 1.0);
        let o = snap.board_frame_raw[3];
        let off = g([o[0] - p[0], o[1] - p[1], o[2] - p[2], 0.0]) * 0.01;
        Some((rot, off))
    }
    fn frame(&self, rot: Quat, off: Vec3) -> (Quat, Vec3) {
        let Some((pr, po)) = self.prev_frame else { return (rot, off) };
        let r = if pr.angle_between(rot) > 1.5 { rot } else { pr.slerp(rot, self.alpha) };
        let o = if (off - po).length() > 3.0 { off } else { po.lerp(off, self.alpha) };
        (r, o)
    }
    /// before a tick: where it leaves from
    fn mark(&mut self, r: &Rider) {
        (self.prev, self.prev_yaw) = (r.pos, r.yaw);
        self.prev_frame = r.anim.as_ref().and_then(|a| a.pose_snapshot()).and_then(|s| Self::frame_of(r, &s));
    }
}
/// The exact game chase camera (`ExactCam`, row E11d) and whether it currently owns the listener view matrix
/// (`race +0xc0`, `Game_UpdateCameras` 0x17f390; false during menu orbit, intro director shots, free cam, or
/// `TRICKY_ORBIT`/`TRICKY_CAM` overrides).
#[derive(Resource, Default)]
pub struct CamRes(pub ChaseCam, pub bool);
/// Replay camera tracks (`ReplayCamTrack_*` 0x194cc0..0x1953c8, `Replay_GenerateCameraTracks` 0x190d40; row E11o).
#[derive(Resource, Default)]
pub struct ReplayCamRes(pub tricky_game::camera_host::ReplayCamTracks);
#[derive(Resource)]
struct RailsRes(Rails);
#[derive(Resource)]
struct RaceRes(Race);
/// Every level project found next to the one we were started with.
#[derive(Resource)]
struct LevelList { dirs: Vec<PathBuf>, current: usize }
/// Everything spawned for the current level, so it can be swapped out.
#[derive(Component)]
struct LevelEntity;

/// Knockable objects of the current level, and the entity drawing each.
#[derive(Resource, Default)]
struct Props(Vec<Prop>);
#[derive(Component)]
struct PropVisual(usize);

/// Computer-controlled opponents.
struct Opponent { rider: Rider, driver: AiDriver, character: usize,
    /// its place in the start gate (the race's rider index; the player has the one left over)
    gate: usize,
    /// board index (0..12), from `Career_SetupAIRider` (`0x16ae68`, row E1b2r1)
    board: usize,
    /// outfit index (0..6), from `Career_SetupAIRider` (`0x16ae68`, row X1a)
    outfit: usize,
    /// exact 16 stat bytes from `Career_SetupAIRider` (`0x16ae68`, row E1b2r1) when prepared from `SLUS_203.26`
    stat_bytes: Option<[u8; 16]>,
    /// starting attitude byte against the player from `Rivals_InitPairs` (`0x167ea0`) / `Rivals_InitPairsCircuit`
    init_attitude: Option<u8>,
    /// its grudge against the player (made once the characters are known)
    grudge: Option<rivals::Grudge>,
    /// the ported computer rider driving it on the snow (row G4e3)
    port: rider::PortAi,
    /// drawn between its last two ticks (row G21a)
    draw: DrawLerp }
#[derive(Resource, Default)]
struct Opponents(Vec<Opponent>);

// STANDIN: fallback opponent lineup when `TRICKY_DISC` is absent (no `/SLUS_203.26` for `Career_PrepareRace`)
fn make_opponents(start: Vec3, yaw: f32, player_char: usize, n_chars: usize, count: usize, round: usize) -> Opponents {
    if n_chars == 0 { return Opponents::default(); }
    let side = Vec3::new(-yaw.cos(), 0.0, yaw.sin());
    Opponents((0..count).map(|i| {
        // lined up either side of the player, each on its own lane, each a different character;
        // later heats have better riders
        let lane = [-1.0f32, 1.0, -2.0, 2.0, -3.0, 3.0][i % 6];
        let skill = ([0.84f32, 0.76, 0.68, 0.60, 0.52, 0.5][i % 6] + round as f32 * 0.08).min(0.98);
        Opponent {
            rider: { let mut r = Rider::new(start + side * lane * 1.5 + Vec3::Y * 0.5, yaw); r.ai = true; r.slot = i as u32 + 1; r },
            driver: AiDriver::new(lane * 1.5, skill),
            character: (player_char + 1 + i * if n_chars > 6 { 2 } else { 1 }) % n_chars,
            gate: i + 1,
            board: 0, outfit: 0, stat_bytes: None, init_attitude: None,
            grudge: None, port: Default::default(), draw: DrawLerp::default(),
        }
    }).collect())
}

/// Prepare the career race roster (`Career_PrepareRace` `0x163980` -> `Career_SetupRidersForMode` `0x165558`,
/// row E1b2r1; or consume the heat 1/2 roster already built by `Circuit_AdvanceEvent` `0x16c3b0` ->
/// `Circuit_SetupEventRiders` `0x16d300`, row C12a) and build `Opponents` from the non-human rows in gate order;
/// falls back to `make_opponents` when `SLUS_203.26` tables were not loaded.
fn prepare_lineup(
    start: Vec3, yaw: f32, lib: &CharLib, game: &ui::Game, list: &LevelList,
    career: &mut ui::CareerRes, roster: &mut ui::RosterRes,
) -> Opponents {
    let me = lib.chars.get(lib.player).map(|c| c.name.as_str()).unwrap_or("mac");
    let outfit = game.flow.choices.outfit[0] as usize;
    let rows = if roster.heat_ready && roster.data.is_some() {
        roster.heat_ready = false;
        Some(career.0.race_roster())
    } else {
        career.prepare_race_with(
            roster, game.event, game.round, &ui::track_key(list), me, outfit, game.board, game.difficulty, game.master,
            &game.cheats, &mut tricky_game::rand::rand_fx,
        )
    };
    let Some(rows) = rows else {
        let mut out = make_opponents(start, yaw, lib.player, lib.chars.len(), game.opponents(), game.round);
        if game.master {
            for o in &mut out.0 { o.board = 11; }
        }
        return out;
    };
    let player_gate = roster.player_gate;
    let side = Vec3::new(-yaw.cos(), 0.0, yaw.sin());
    let mut out = Vec::new();
    for (gate, row) in rows.iter().enumerate() {
        if row.is_human() { continue; }
        let ai_idx = out.len();
        let lane = gate as f32 - player_gate as f32;
        let skill = ([0.84f32, 0.76, 0.68, 0.60, 0.52, 0.5][ai_idx % 6] + game.round as f32 * 0.08).min(0.98);
        let rname = tricky_game::rivals::NAMES.get(row.character as usize).copied().unwrap_or("");
        let character = lib.chars.iter().position(|c| c.name.eq_ignore_ascii_case(rname))
            .unwrap_or_else(|| if lib.chars.is_empty() { row.character as usize } else { row.character as usize % lib.chars.len() });
        out.push(Opponent {
            rider: { let mut r = Rider::new(start + side * lane * 1.5 + Vec3::Y * 0.5, yaw); r.ai = true; r.slot = ai_idx as u32 + 1; r },
            driver: AiDriver::new(lane * 1.5, skill),
            character,
            gate,
            board: row.board_index(),
            outfit: row.outfit_index(),
            stat_bytes: Some(row.stat_bytes),
            init_attitude: Some(row.relations[player_gate.min(5)].0),
            grudge: None, port: Default::default(), draw: DrawLerp::default(),
        });
    }
    Opponents(out)
}

/// Going after the player (`AIComputer_AttackTarget`): ahead of us, steer for a spot 3 m along
/// their way and tuck (and boost when lined up); behind us and close, ease off to let them come.
/// STANDIN: our own chase, for `AIComputer_RideAtRival` 0x137a18; used only with TRICKY_OLDAI (row G4e5).
/// A rider's pair records (rider+0x40 + 0x20 × k) as `rider::RaceSeat` keeps them, from `hit::pair_distances`'s row
fn seat_pairs(row: &[[f32; 2]]) -> [[f32; 2]; 8] {
    std::array::from_fn(|k| row.get(k).copied().unwrap_or_default())
}

fn attack(mut ai: Input, me: &Rider, them: &Rider) -> Input {
    if !me.grounded || me.rail.is_some() || them.crashed > 0.0 { return ai; }
    let to = them.pos - me.pos;
    let flat = Vec3::new(to.x, 0.0, to.z);
    if flat.length() > 40.0 || to.y.abs() > 6.0 { return ai; }
    let fwd = heading(me.yaw);
    let right = Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin());
    if flat.dot(fwd) > 0.0 {
        let v = Vec3::new(them.vel.x, 0.0, them.vel.z).normalize_or_zero();
        let aim = (flat + v * 3.0).normalize_or_zero();
        let ang = aim.dot(right).atan2(aim.dot(fwd));
        ai.steer = (ang * 3.0).clamp(-1.0, 1.0);
        ai.wind = Some(0.0);
        let a = ang.abs().to_degrees();
        ai.tuck = a < 50.0;
        ai.boost = a < 15.0 && me.boost > 0.0;
        ai.brake = false;
    } else if flat.length() > 2.0 && me.vel.length() > them.vel.length() {
        ai.tuck = false;
        ai.boost = false;
        ai.brake = true;
    }
    ai
}

/// "mac" -> "Mac"
fn proper(name: &str) -> String { let mut c = name.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }

/// Everyone in finishing order: (name, time if finished, is the player).
fn standings(race: &Race, opponents: &[Opponent], lib: &CharLib, me: &str) -> Vec<(String, Option<f32>, bool)> {
    // the original sorts the riders still going by distance to the finish along the race lines
    let by_lines = race.to_finish(0).is_some();
    let mine = if by_lines { -race.to_finish(0).unwrap_or(0.0) } else { race.progress() };
    let mut all: Vec<(String, Option<f32>, bool, f32)> = vec![(me.to_string(), (race.state == RaceState::Finished).then_some(race.time), true, mine)];
    for (k, o) in opponents.iter().enumerate() {
        let name = lib.chars.get(o.character).map(|c| proper(&c.name)).unwrap_or_else(|| "Rider".into());
        all.push((name, o.driver.finished, false, if by_lines { -race.to_finish(k + 1).unwrap_or(f32::MAX) } else { o.driver.progress(&race.line) }));
    }
    all.sort_by(|a, b| match (a.1, b.1) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b.3.total_cmp(&a.3),
    });
    all.into_iter().map(|a| (a.0, a.1, a.2)).collect()
}

/// Whose body a visual shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Who { Player, Ai(usize) }
/// One character: model plus a material per texture.
struct CharEntry { name: String, model: CharModel, mats: HashMap<String, Handle<StandardMaterial>>,
    /// per-outfit (`0..6` = disc `1..=6`) `suit` and `boot` materials (row X1a)
    outfits: Vec<HashMap<String, Handle<StandardMaterial>>>,
    /// the uber tricks for each board type: BX, freestyle, alpine (each has its own, and the
    /// signature uber is in the rider's own board type's set)
    ubers: [Option<AnimSet>; 3],
    /// the twelve board graphics, and this rider's row in the game's tables
    boards: Vec<Handle<StandardMaterial>>, data: usize }
/// Every character found in the `chars` folder, and the board they all share.
#[derive(Resource, Default)]
struct CharLib { chars: Vec<CharEntry>, board: Option<CharModel>,
    /// board shapes: BX, freestyle, alpine, each regular then goofy
    shapes: Vec<Option<CharModel>>, player: usize, anims: Option<AnimSet>,
    /// the pre-race scene clips (scrSG_*, scrGAT_*), if exported
    scenes: Option<AnimSet>,
    /// the freestyle (fr) and alpine (ex) boards' own riding sets, and the shared wipe-out set (cm)
    fr: Option<AnimSet>, ex: Option<AnimSet>, cm: Option<AnimSet>,
    /// `/SLUS_203.26` bytes and `TRICKY_DISC` path for live `AnimHost` (`AnimCtl` + `PoseBlend`, rows G5d1–G5d3)
    disc_elf: Option<(Vec<u8>, String)>,
    /// Clip length & marker table read from `.afl` headers (`AnimClip_Advance` 0x15a030, row E8t)
    clip_markers: Option<std::sync::Arc<tricky_data::afl::ClipMarkerBank>>,
    /// where the characters were found (the trick book lives there too)
    dir: PathBuf }
/// Root of a rider's body. Holds the smoothed pose so it moves fluidly.
#[derive(Component)]
struct RiderVisual { who: Who, character: usize, board: usize, outfit: usize, shape: usize, pose: Pose, roll: f32, base: Quat, anim: AnimState }
/// Where a rider's body is in its animations.
#[derive(Default)]
struct AnimState { cur: Option<Sample>, cycle: f32, was_on_snow: bool, land: f32, air: f32, grab: u8, grab_frame: f32, rot: f32, tweak: f32, done: f32,
    /// seconds since a tumbling body last hit the snow (the impact clip, cmI_*), and whether it was down
    impact: f32, was_down: bool }
/// One textured piece of a body, re-skinned every frame.
#[derive(Component)]
struct BodyPart { part: usize, board: bool }

/// A level and everything derived from it that the game needs.
struct Loaded { level: Level, world: CollisionWorld, rails: Rails, line: Vec<Vec3>, start: Vec3, yaw: f32, course: rider::AiCourse, paths: course::AiPaths, tube: Option<props::Tube>, cml: Option<std::sync::Arc<intro::Cml>>, stage: Option<(Vec3, Quat)>, finish_area: Option<(Vec3, Quat)>, lights: Option<riderlight::LightWorld> }

fn open_level(dir: &Path) -> Result<Loaded, String> {
    // the level from the player's disc (TRICKY_DISC, row E3a4: the course's .pbd, .ssf, .aip and sky as the game
    // loads them, and its textures, row E3a7), else the level folder; the folder, when there is one, still gives the
    // scripts (STANDIN, see `Level::from_disc`)
    let from_disc = std::env::var("TRICKY_DISC").ok().and_then(|p| {
        let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&p).ok()?);
        let folder = dir.file_name()?.to_string_lossy().to_string();
        let level = Level::from_disc(&mut files, &folder, Some(dir)).map_err(|e| eprintln!("level {folder} from the disc: {e}")).ok()?;
        // the course's own collision, for the casts (row E7c3): its .pbd, .ltg and .ssf as `World_RayCast` 0x25aff8 reads them
        let name = tricky_data::aip::big_name(&folder)?;
        let mut get = |ext: &str| files.load(&format!("|data/models/{name}.{ext}")).ok().flatten();
        let (pbd, ltg) = (get("pbd"), get("ltg"));
        let course = match (&pbd, &ltg, get("ssf")) {
            (Some(p), Some(l), Some(s)) => tricky_game::course_ground::CourseGround::new(p, l, &s),
            _ => None,
        };
        if course.is_none() { eprintln!("{folder}: the course's collision did not load; the ground is the drawn mesh's"); }
        // the course's lights, for the riders' (row G8t)
        let number = tricky_game::courses::by_file(&name).map_or(0, |c| c.number as usize);
        let lights = match (&pbd, &ltg) { (Some(p), Some(l)) => riderlight::LightWorld::new(p, l, number), _ => None };
        Some((level, (course, lights)))
    });
    let from_disc_ok = from_disc.is_some();
    let (mut level, (course, lights)) = match from_disc { Some((l, c)) => { println!("level from the disc"); (l, c) } None => (Level::load(dir)?, (None, None)) };
    // the course's AI paths and race lines from the player's disc (TRICKY_DISC, row E3d: its .aip as
    // `AIP_LoadPathsFromFile` reads it), else the level folder's AIP.json
    if let Some(ai) = std::env::var("TRICKY_DISC").ok().filter(|_| !from_disc_ok).and_then(|p| {
        let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&p).ok()?);
        tricky_data::aip::from_disc(&mut files, &dir.file_name()?.to_string_lossy(), "aip")
    }) {
        println!("AI paths from the disc: {} paths, {} race lines", ai.ai_paths.len(), ai.event_paths.len());
        level.ai = tricky_data::level::AiFile::from_aip(&ai);
    }
    let mut world = build_collision(&level);
    world.course = course.map(std::sync::Arc::new);
    if world.course.is_none() {
        world.pose_course();
    }
    let mut rails = Rails(level.splines.iter().enumerate().filter_map(|(si, sp)| {
        let mut pts: Vec<Vec3> = Vec::new();
        for seg in sp.segments.iter().filter(|s| s.points.len() >= 4) {
            for i in 0..=8 {
                let p = g2b(cubic(&seg.points, i as f32 / 8.0));
                if pts.last().is_none_or(|l| l.distance(p) > 0.01) { pts.push(p); }
            }
        }
        Rail::new(pts).map(|mut r| { r.spline = si; r })
    }).collect(), level.logic.rails.clone());
    let _ = &mut rails;
    let line: Vec<Vec3> = level.main_line().into_iter().map(g2b).collect();
    let (start, yaw) = match (line.first(), line.get(3)) {
        (Some(&a), Some(&b)) => (a, f32::atan2(-(b - a).x, -(b - a).z)),
        _ => { let (p, d) = level.start(); (g2b(p), { let d = g2b(d); f32::atan2(-d.x, -d.z) }) }
    };
    println!("{}: {} patches, {} instances, {} models, {} rails, {} collision triangles", dir.display(),
        level.patches.len(), level.instances.len(), level.world.models.len(), rails.0.len(), world.len());
    let events: Vec<(Vec3, Vec3, i32, i32)> = level.ai_events().into_iter().map(|(a, b, t, v)| (g2b(a), g2b(b), t, v)).collect();
    let course = rider::AiCourse::build(&line, &events);
    let paths = level.ai_paths();
    let tube = props::Tube::find(&level);
    println!("level scripts: {} objects switched by event, {} script resets, {} spline riders, {} boost pads, {} teleports, {} pickups, {} doors, {} glass pieces",
        level.switchable.len(), level.logic.resets.len(), level.logic.movers.len(), world.pads.iter().filter(|p| matches!(p.kind, collide::PadKind::Boost { .. })).count(), level.logic.teleports.len(), world.pads.iter().filter(|p| matches!(p.kind, collide::PadKind::Pickup { .. })).count(), world.gates.len(), level.glass().len());
    // the course's camera files from the player's disc (TRICKY_DISC, row E5c), else the level folder's copies
    let from_disc = std::env::var("TRICKY_DISC").ok().and_then(|p| {
        let course = intro::course_of_folder(&dir.file_name()?.to_string_lossy())?;
        let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&p).ok()?);
        intro::Cml::from_disc(&mut files, course)
    });
    let cml = from_disc.or_else(|| intro::Cml::load(dir)).map(std::sync::Arc::new);
    let stage = level.instances.iter().find(|i| i.instance_name.starts_with("Mdl_StageArea_Start")).map(|i| (Vec3::from(i.location), level::quat4(i.rotation)));
    let finish_area = level.instances.iter().find(|i| i.instance_name.starts_with("Mdl_StageArea_Finish")).map(|i| (Vec3::from(i.location), level::quat4(i.rotation)));
    Ok(Loaded { level, world, rails, line, start, yaw, course, paths, tube, cml, stage, finish_area, lights })
}
/// One game tick, 1/60 s: the race clock counts 60 a second (race+0x18; row E1a1).
pub(crate) const TICK: f32 = 1.0 / 60.0;

/// The game's ticks this frame (rows E1a1, E1a2). The game moves its world on once a 1/60 s tick, whatever the
/// screen does: the frame time is banked and run as whole ticks (at most 0.1 s of them after a hitch), what is
/// left carried to the next frame. Every system that moves the game on (the riders, the race, the props, the
/// world's animations, scripts and controllers, the particles, the spray, the snowfall, the cameras) runs `n`
/// ticks a frame; nothing moves the game by the frame's time.
///
/// STANDIN: drawing between ticks is ours (the PS2 draws once a tick): what is drawn is where things were
/// `1 − alpha` of a tick before their last tick, between the last two (`DrawLerp` for the riders, `back` for the
/// rest), so a screen faster than 60 Hz sees smooth motion.
#[derive(Resource, Default)]
pub(crate) struct GameTick {
    bank: f32,
    /// the ticks run this frame
    pub n: u32,
    /// how far into the next tick the frame is, 0..1
    pub alpha: f32,
    /// the frame's time (at most 0.1 s), for what is ours and not the game's (menus, flashes)
    pub frame_dt: f32,
    /// the ticks of the last frame that ran any, and where the props and the objects' clocks were before them
    last_n: u32,
    props: Vec<(Vec3, Quat)>,
    anim_t: Vec<f32>,
}
impl GameTick {
    /// the game time run this frame: `n` ticks
    pub fn dt(&self) -> f32 { self.n as f32 * TICK }
    /// how far back of the last tick things are drawn, as a fraction of the last frame's ticks
    pub fn back(&self) -> f32 { if self.last_n == 0 { 0.0 } else { (1.0 - self.alpha) / self.last_n as f32 } }
    /// a value drawn between ticks: `now` taken `back` of the way to where it was before the last frame's ticks
    pub fn drawn(&self, now: f32, before: f32) -> f32 { now + (before - now) * self.back() }
}

/// Banks the frame time and counts the game's ticks this frame (`GameTick`); before any run, notes where the
/// drawn things leave from.
fn game_tick(time: Res<SmoothDt>, mut t: ResMut<GameTick>, props: Res<Props>, anims: Res<AnimObjects>) {
    t.frame_dt = time.dt.min(0.1);
    t.bank = (t.bank + t.frame_dt).min(0.1 + TICK);
    t.n = 0;
    while t.bank >= TICK * (1.0 - 1e-3) {
        t.bank -= TICK;
        t.n += 1;
    }
    t.alpha = (t.bank / TICK).clamp(0.0, 1.0);
    if t.n > 0 {
        t.last_n = t.n;
        t.props = props.0.iter().map(|p| (p.pos, p.rot)).collect();
        t.anim_t = anims.0.iter().map(|o| o.t).collect();
    }
}

/// Frame time averaged over the last few frames. The display refreshes at a steady rate but the
/// measured time between frames jitters by a few milliseconds; moving the rider and camera by the
/// raw value makes fast motion look juddery even at a solid 60 fps.
#[derive(Resource, Default)]
struct SmoothDt { recent: Vec<f32>, dt: f32, worst_ms: f32, worst_acc: f32, clock: f32 }

fn smooth_dt(time: Res<Time>, mut s: ResMut<SmoothDt>) {
    let raw = time.delta_secs();
    // a real hitch (loading, alt-tab) should not be averaged in
    if raw < 0.1 { s.recent.push(raw); }
    if s.recent.len() > 12 { s.recent.remove(0); }
    s.dt = if s.recent.is_empty() { raw.min(0.05) } else { s.recent.iter().sum::<f32>() / s.recent.len() as f32 };
    s.worst_acc = s.worst_acc.max(raw * 1000.0);
    s.clock += raw;
    if s.clock >= 1.0 { s.worst_ms = s.worst_acc; s.worst_acc = 0.0; s.clock = 0.0; }
}
#[derive(Resource, PartialEq, Clone, Copy)]
enum Mode { Ride, Fly }
#[derive(Component)]
struct RiderModel;

/// Game coordinates (X/Y ground, Z up, centimetres) to Bevy (Y up, metres).
fn g2b(v: Vec3) -> Vec3 { Vec3::new(v.x, v.z, -v.y) * WORLD_SCALE }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = match args.first() {
        Some(a) => PathBuf::from(a),
        None => {
            // look next to the working directory and next to the executable
            let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
            [PathBuf::from("levels/gari"), PathBuf::from("../levels/gari"), exe.join("levels/gari"), exe.join("../levels/gari")]
                .into_iter().find(|p| p.join("Patches.json").exists()).unwrap_or_else(|| PathBuf::from("levels/gari"))
        }
    };
    let mut loaded = match open_level(&dir) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Could not load level project: {e}\nUsage: tricky-rs <folder containing Patches.json>");
            if cfg!(windows) { eprintln!("(closing in 15 seconds)"); std::thread::sleep(std::time::Duration::from_secs(15)); }
            std::process::exit(1);
        }
    };
    if std::env::var("TRICKY_PROPTEST").is_ok() {
        // ride straight into a marker standing 12 m down the start line and watch where it goes
        let dir = heading(loaded.yaw);
        let mut at = loaded.start + dir * 12.0;
        if let Some(h) = loaded.world.ground(at + Vec3::Y * 3.0, 0.0, 30.0) { at.y = h.y; }
        let mut prop = Prop::new(at, Quat::IDENTITY, Vec3::Y * 0.5, 0.5);
        let mut r = Rider::new(loaded.start + Vec3::Y * 0.5, loaded.yaw);
        let (mut t, dt, mut hit_at, mut top) = (0.0f32, 1.0 / 120.0, None, at.y);
        while t < 12.0 {
            r.step(&loaded.world, &loaded.rails, Input { tuck: true, boost: true, ..Input::default() }, dt);
            r.boost = 1.0;
            let speed = r.vel.length();
            if prop.hit_by(&mut r) && hit_at.is_none() { hit_at = Some(t); println!("hit at {t:.2} s: rider {:.0} -> {:.0} km/h", speed * 3.6, r.vel.length() * 3.6); }
            prop.step(&loaded.world, dt);
            top = top.max(prop.pos.y);
            t += dt;
            if hit_at.is_some() && !prop.moving { break; }
        }
        // the same run through a pane of glass with two broken pieces and a x3 pickup behind it
        let mut props = [
            Prop::with_box(Kind::Touch { pieces: vec![1, 2], pickup: Pickup::None }, at, Quat::IDENTITY, Vec3::new(-2.0, 0.0, -0.1), Vec3::new(2.0, 3.0, 0.1)),
            Prop::with_box(Kind::Piece, at, Quat::IDENTITY, Vec3::splat(-0.3), Vec3::splat(0.3)),
            Prop::with_box(Kind::Piece, at + Vec3::Y, Quat::IDENTITY, Vec3::splat(-0.3), Vec3::splat(0.3)),
            Prop::with_box(Kind::Touch { pieces: vec![], pickup: Pickup::Multiplier(3) }, at + dir * 6.0, Quat::IDENTITY, Vec3::splat(-0.5), Vec3::splat(0.5)),
        ];
        let mut r2 = Rider::new(loaded.start + Vec3::Y * 0.5, loaded.yaw);
        let (mut t2, mut broke) = (0.0f32, None);
        while t2 < 6.0 {
            r2.step(&loaded.world, &loaded.rails, Input { tuck: true, ..Input::default() }, dt);
            let mut thrown = Vec::new();
            for p in props.iter_mut() { if let Some(list) = p.touched_by(&mut r2) { thrown.extend(list); if broke.is_none() { broke = Some((t2, r2.vel.length())); } } p.step(&loaded.world, dt); }
            props::throw_all(&mut props, &thrown.iter().map(|&i| (i, r2.vel)).collect::<Vec<_>>());
            t2 += dt;
        }
        println!("glass: {} ; pane hidden {}, pieces shown {} and moved {:.1} m / {:.1} m, pickup taken {}, rider multiplier x{}",
            broke.map_or("never reached".into(), |(t, v)| format!("broke at {t:.2} s at {:.0} km/h", v * 3.6)), props[0].hidden, !props[1].hidden && !props[2].hidden,
            (props[1].pos - at).length(), (props[2].pos - at - Vec3::Y).length(), props[3].hidden, r2.multiplier);
        match hit_at {
            Some(h) => println!("marker flew {:.1} m, rose {:.1} m, {} after {:.1} s", (prop.pos - at).length(), top - at.y, if prop.moving { "still moving" } else { "came to rest" }, t - h),
            None => println!("rider never reached the marker"),
        }
        return;
    }
    if std::env::var("TRICKY_GATETEST").is_ok() {
        // line six riders up as a race does and see who gets away
        let mut field = make_opponents(loaded.start, loaded.yaw, 0, 12, 5, 0);
        field.0.push(Opponent { rider: Rider::new(loaded.start + Vec3::Y * 0.5, loaded.yaw), driver: AiDriver::new(0.0, 0.9), character: 0, gate: 1, board: 0, outfit: 0, stat_bytes: None, init_attitude: None, grudge: None, port: Default::default(), draw: DrawLerp::default() });
        println!("start {:.1?} yaw {:.2} line[0] {:.1?} line[1] {:.1?}", loaded.start, loaded.yaw, loaded.line[0], loaded.line[1]);
        let from: Vec<Vec3> = field.0.iter().map(|o| o.rider.pos).collect();
        let (mut t, dt) = (0.0f32, 1.0 / 120.0);
        while t < 8.0 {
            for o in field.0.iter_mut() {
                let input = o.driver.drive(&mut o.rider, &loaded.world, &loaded.line, &loaded.course, dt);
                o.rider.step(&loaded.world, &loaded.rails, input, dt);
            }
            t += dt;
        }
        for (o, f) in field.0.iter().zip(&from) {
            println!("lane {:5.1}: went {:5.1} m, now at {:.1?}, speed {:.1}, grounded {}", o.driver.offset, (o.rider.pos - *f).length(), o.rider.pos, o.rider.vel.length(), o.rider.grounded);
            if (o.rider.pos - *f).length() < 20.0 { loaded.world.explain(o.rider.pos + Vec3::Y * 0.8, 0.6); }
        }
        return;
    }
    if let Ok(secs) = std::env::var("TRICKY_SIM") {
        let (race_lines, course_no) = race_lines_of(&loaded.level);
        // Attach live `AnimHost` (`Boarder_UpdatePose` 0x129628 + `CollBody_UpdateFromBones` 0x2361b0, row E7c3j)
        // when `TRICKY_DISC` is set unless `TRICKY_NOANIM` asks for the bind-pose fallback.
        let anim = if std::env::var("TRICKY_NOANIM").is_err() {
            std::env::var("TRICKY_DISC").ok().and_then(|p| {
                let mut raw = tricky_data::disc::Disc::open(&p).ok()?;
                let elf = raw.read_path("/SLUS_203.26").ok()??;
                let mut files = tricky_data::big::Files::new(raw);
                files.mount_game_archives().ok()?;
                let body = tricky_data::character::CharModel::rider_from_disc(&mut files, "eddie").ok()?;
                let board = tricky_data::character::CharModel::board_from_disc(&mut files, Some("Bx")).ok()?;
                let body_bones = body.slot_raw_bones(0);
                let board_bones = board.slot_raw_bones(1);
                if body_bones.is_empty() || board_bones.is_empty() { return None; }
                let roster = [tricky_game::animhost::RosterEntry { character: 0, board_class: 0, load_uber: true }];
                let mut host = tricky_game::animhost::AnimHost::from_disc(&elf, &mut files, &roster).ok()?;
                let slot = host.add_rider(0, 0, 1.0, &[(0, &body_bones), (1, &board_bones)]);
                if !board.ik_points.is_empty() {
                    host.set_board_ik_points(slot, &board.ik_points);
                }
                Some(tricky_game::animhost::RiderAnim::new(std::sync::Arc::new(std::sync::Mutex::new(host)), slot))
            })
        } else {
            None
        };
        rider::self_test(&mut loaded.world, &loaded.rails, &loaded.line, &loaded.course, race_lines.as_ref(), course_no, &loaded.paths, &tricky_game::aiglue::paths_of(&loaded.level.ai), loaded.tube.as_ref(), loaded.yaw, secs.parse().unwrap_or(300.0), anim);
        return;
    }
    // TRICKY_CAM=x,y,z,yaw,pitch flies; x,y,z,tx,ty,tz is a fixed camera while the race runs (chase_camera)
    let mode = if std::env::var("TRICKY_CAM").is_ok_and(|v| v.split(',').count() != 6) { Mode::Fly } else { Mode::Ride };
    // the other level projects sitting next to this one
    let full = std::fs::canonicalize(&dir).unwrap_or(dir.clone());
    let mut dirs: Vec<PathBuf> = full.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten()
        .map(|e| e.path()).filter(|p| p.join("Patches.json").exists()).collect();
    // with the disc, every course, whether there is a folder for it or not (row E3a7)
    if std::env::var("TRICKY_DISC").is_ok() {
        for c in ["alaska", "aloha", "elysium", "gari", "megaplex", "merqury", "mesablanca", "pipedream", "snowdream", "trick", "untracked"] {
            let p = full.parent().map_or_else(|| PathBuf::from(c), |d| d.join(c));
            if !dirs.contains(&p) { dirs.push(p); }
        }
    }
    dirs.sort();
    if dirs.is_empty() { dirs.push(full.clone()); }
    let mut current = dirs.iter().position(|d| *d == full).unwrap_or(0);
    if matches!(std::env::var("TRICKY_SCREEN").as_deref(), Ok("tutorial"))
        || matches!(std::env::var("TRICKY_EVENT").as_deref(), Ok("tutorial"))
    {
        if let Some(i) = dirs.iter().position(|d| d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("trick"))) {
            current = i;
        }
    }
    let Loaded { level, world, rails, line, start, yaw: start_yaw, course, paths, tube, cml, stage, finish_area, lights } = loaded;
    let ai_paths = tricky_game::aiglue::paths_of(&level.ai);
    let ai_start_paths = tricky_game::aiglue::start_paths_of(&level.ai);
    let (race_lines, course_no) = race_lines_of(&level);
    // TRICKY_SPAWN=x,y,z,yaw (Bevy metres, radians): start the run there instead (for checks)
    let (start, start_yaw) = std::env::var("TRICKY_SPAWN").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>())
        .filter(|v| v.len() == 4).map_or((start, start_yaw), |v| (Vec3::new(v[0], v[1], v[2]), v[3]));

    // the sound manager's levels and the career, whose profile sets them (`Profile_ApplyAudioSettings` 0x161a98)
    let mut levels = ui::AudioLevels::default();
    let career = ui::CareerRes::load(&mut levels);
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window { title: "tricky-rs".into(), resolution: (1280.0_f32, 720.0_f32).into(), ..default() }),
        ..default()
    }))
    .insert_resource(ClearColor(Color::srgb(0.55, 0.70, 0.90)))
    .insert_resource(LevelRes(level))
    .insert_resource(Overlay { rails: false, help: true })
    .insert_resource(World(world))
    .insert_resource(riderlight::Lights(lights)).init_resource::<riderlight::Sets>()
    .insert_resource(RiderRes(Rider::new(start + Vec3::Y * 0.5, start_yaw), DrawLerp::default()))
    .insert_resource(mode)
    .insert_resource(RailsRes(rails))
    .insert_resource(RaceRes(Race { ai_paths, ai_start_paths, course, paths, tube, cml, stage, finish_area, race_lines, course_no, ..Race::new(line) }))
    .insert_resource(LevelList { dirs, current })
    .init_resource::<CamRes>()
    .init_resource::<ReplayCamRes>()
    .init_resource::<editor::Editor>()
    .init_resource::<editor::Reload>()
    .insert_resource(career)
    .init_resource::<ui::RosterRes>()
    .insert_resource(levels)
    .insert_resource(padhost::PadHost::load())
    .init_resource::<tutorial::TutorialHost>()
    .init_resource::<book::Book>()
    .init_resource::<boardsound::RiderLoops>()
    .init_resource::<hudsprites::HudSprites>()
    .init_resource::<gamehud::GameHud>()
    .init_resource::<sfnfont::SfnFonts>()
    .init_resource::<coursemusic::CourseMusic>()
    .add_plugins(pathmusic::plugin)
    .add_plugins(panned::plugin)
    .add_plugins(patchmat::plugin)
    .add_plugins(racespeech::plugin)
    .add_plugins(movie::plugin)
    .add_plugins(bootfilms::plugin)
    .add_plugins(startscreen::plugin)
    .insert_resource({
        let text = loc::GameText::load();
        match std::env::var("TRICKY_SCREEN").as_deref() {
            Ok("play") => ui::Game { screen: ui::Screen::Playing, text, ..default() },
            Ok("free") => ui::Game { screen: ui::Screen::Playing, event: ui::Event::FreeRide, text, ..default() },
            Ok("tutorial") => ui::Game { screen: ui::Screen::Playing, event: ui::Event::Tutorial, text, ..default() },
            Ok("results") => { let mut g = ui::Game { screen: ui::Screen::Playing, text, ..default() }; g.finish(vec![("Elise".into(), Some(151.2), false), ("You".into(), Some(153.9), true), ("Mac".into(), None, false)]); g }
            _ => ui::Game { text, ..default() },
        }
    })
    .init_resource::<SmoothDt>()
    .init_resource::<GameTick>()
    .add_systems(Startup, (setup, ui::setup_ui, sound::setup_sound, spray::setup_spray, tracks::setup_tracks, streaks::setup_streaks, particles::setup_particles, snow::setup_snow, boardsound::setup_board_sound, editor::setup_editor, worldsound::setup_world_sound))
    .add_systems(Update, (
        (smooth_dt, game_tick).chain(),
        ui::menus,
        (trick_only_ramps, ride, rider_model, sync_visuals, animate_visuals, chase_camera, g21_camera).chain().run_if(|m: Res<Mode>| *m == Mode::Ride),
        fly_camera.run_if(|m: Res<Mode>| *m == Mode::Fly),
        (switch_level, move_movers, (worldanim::world_anim, animate_objects).chain(), move_props, sky_follow, draw_rails, toggles, ui::records, ui::trick_book, (ui::hud, hudsprites::hud_sprites, sfnfont::sfn_text, gamehud::game_hud, sfnfont::sfn_glyphs).chain(), (sound::course_music, coursemusic::course_music, pathmusic::path_music, racespeech::race_speech, sound::sound).chain(), boardsound::board_sound, (particles::particles, worldsound::world_sound).chain(), spray::spray, snow::snow, tracks::tracks, streaks::streaks, editor::editor, screenshot),
    ).chain());
    if let Ok(path) = std::env::var("TRICKY_SHOT") {
        app.insert_resource(Shot { path, frame: 0 });
    }
    app.run();
}

// ---------------------------------------------------------------- textures

struct Tex { handle: Handle<Image>, has_alpha: bool }

/// How a cache's images hold their colours
#[derive(Clone, Copy, PartialEq)]
enum TexMode {
    /// a folder's PNGs as they are (full range)
    Full,
    /// the stored colours as plain numbers (`Rgba8Unorm`, 0x80 = 1.0 in colour and alpha): the terrain's, blended
    /// in `patchmat`
    Stored,
    /// the stored colours as the picture's (sRGB) with the alpha doubled (0x80 = opaque): what the GS gives when the
    /// vertex colour is 0x80 (`ssh::Image::rgba_modulated`), for a draw whose vertex colours carry the rest of the
    /// modulate (the models, the sky)
    Modulated,
}

/// Loads PNGs once, builds a mip chain, and remembers whether they use transparency.
struct TexCache { dir: PathBuf, map: HashMap<String, Option<(Handle<Image>, bool)>>, disc: HashMap<String, image::RgbaImage>, mode: TexMode }
impl TexCache {
    fn new(dir: PathBuf) -> Self { Self { dir, map: HashMap::new(), disc: HashMap::new(), mode: TexMode::Full } }
    /// A folder's PNGs brought back to the modulated range (`TexMode::Modulated`): for a draw whose vertex colours
    /// are the model program's (the crowd's frames on the crowd boxes, row G8t)
    fn modulated(dir: PathBuf) -> Self { Self { mode: TexMode::Modulated, ..Self::new(dir) } }
    /// The textures of a folder of the level, the disc's when the level came from it (row E3a7), modulated (the
    /// models' and the sky's, row G8s)
    fn level(level: &Level, dir: PathBuf) -> Self {
        let disc = level.images.iter().filter(|(p, _)| p.parent() == Some(dir.as_path()))
            .filter_map(|(p, _)| Some((p.file_name()?.to_string_lossy().to_string(), level_image_modulated(level, p)?))).collect();
        Self { disc, mode: TexMode::Modulated, ..Self::new(dir) }
    }
    /// The same with the stored colours (0x80 = 1.0, colour and alpha), as `Rgba8Unorm` images: the terrain's
    /// (`patchmat`)
    fn level_raw(level: &Level, dir: PathBuf) -> Self {
        let disc = level.images.iter().filter(|(p, _)| p.parent() == Some(dir.as_path()))
            .filter_map(|(p, _)| Some((p.file_name()?.to_string_lossy().to_string(), level_image_raw(level, p)?))).collect();
        Self { disc, mode: TexMode::Stored, ..Self::new(dir) }
    }
    fn get(&mut self, name: &str, images: &mut Assets<Image>) -> Option<Tex> {
        let (dir, disc, mode) = (&self.dir, &mut self.disc, self.mode);
        self.map.entry(name.to_string()).or_insert_with(|| {
            let img = match disc.remove(name) {
                Some(i) => i,
                None => {
                    let i = image::open(dir.join(name)).ok()?.to_rgba8();
                    match mode { TexMode::Full => i, TexMode::Stored => stored_range(i), TexMode::Modulated => modulated_range(i) }
                }
            };
            let has_alpha = img.pixels().any(|p| p.0[3] < if mode == TexMode::Stored { 125 } else { 250 });
            Some((images.add(make_image(img, true, mode != TexMode::Stored)), has_alpha))
        }).clone().map(|(handle, has_alpha)| Tex { handle, has_alpha })
    }
}

/// A texture of the level by the path the folder has it at, modulated (`TexMode::Modulated`): the disc's
/// (`Level::images`, row E3a7) when the level came from it, else the folder's PNG brought back.
fn level_image_modulated(level: &Level, path: &Path) -> Option<image::RgbaImage> {
    match level.images.get(path) {
        Some(i) => image::RgbaImage::from_raw(i.width as u32, i.height as u32, i.rgba_modulated()),
        None => image::open(path).ok().map(|i| modulated_range(i.to_rgba8())),
    }
}

/// A full-range PNG brought back to the modulated range: colour × 128 / 255, the alpha as it is (the exports
/// doubled it already)
fn modulated_range(mut img: image::RgbaImage) -> image::RgbaImage {
    for p in img.pixels_mut() {
        for k in 0..3 { p.0[k] = ((p.0[k] as u32 * 128 + 127) / 255) as u8; }
    }
    img
}

/// The same with the stored colours (0x80 = 1.0, colour and alpha): the disc's bytes as they are, or a folder's
/// PNG (made full range) brought back by 128 / 255.
fn level_image_raw(level: &Level, path: &Path) -> Option<image::RgbaImage> {
    match level.images.get(path) {
        Some(i) => image::RgbaImage::from_raw(i.width as u32, i.height as u32, i.rgba.clone()),
        None => image::open(path).ok().map(|i| stored_range(i.to_rgba8())),
    }
}

/// A full-range PNG brought back to the stored range: colour × 128 / 255, alpha halved. STANDIN: the folder's
/// exports doubled the alpha capped at 255, so an alpha over 0x7f comes back as 0x7f or 0x80 only.
fn stored_range(mut img: image::RgbaImage) -> image::RgbaImage {
    for p in img.pixels_mut() {
        for k in 0..3 { p.0[k] = ((p.0[k] as u32 * 128 + 127) / 255) as u8; }
        p.0[3] = p.0[3].div_ceil(2);
    }
    img
}

/// `srgb`: the bytes are the picture's colours (the GPU makes them linear when sampled); else plain numbers
fn make_image(img: image::RgbaImage, repeat: bool, srgb: bool) -> Image {
    let (w, h) = img.dimensions();
    let mut data = img.as_raw().clone();
    let mut levels = 1;
    // box-filtered mip chain (textures are power-of-two)
    if w.is_power_of_two() && h.is_power_of_two() {
        let (mut cw, mut ch, mut cur) = (w as usize, h as usize, img.into_raw());
        while cw > 1 && ch > 1 {
            let (nw, nh) = (cw / 2, ch / 2);
            let mut next = vec![0u8; nw * nh * 4];
            for y in 0..nh {
                for x in 0..nw {
                    // weight colour by alpha so transparent texels don't bleed dark fringes
                    let mut acc = [0u32; 4];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let i = ((y * 2 + dy) * cw + x * 2 + dx) * 4;
                        let a = cur[i + 3] as u32;
                        for k in 0..3 { acc[k] += cur[i + k] as u32 * a.max(1); }
                        acc[3] += a.max(1);
                    }
                    let o = (y * nw + x) * 4;
                    for k in 0..3 { next[o + k] = (acc[k] / acc[3]) as u8; }
                    next[o + 3] = ((acc[3] + 2) / 4).min(255) as u8;
                }
            }
            data.extend_from_slice(&next);
            cur = next; cw = nw; ch = nh; levels += 1;
        }
    }
    let mut image = Image::new_fill(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2, &[0, 0, 0, 255], if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm }, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    let mode = if repeat { ImageAddressMode::Repeat } else { ImageAddressMode::ClampToEdge };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: mode, address_mode_v: mode,
        mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

/// Single-mip linear `Rgba8Unorm` image for terrain lightmap pages (no mipmaps so adjacent 8x8 patch squares never bleed).
fn make_lightmap_image(img: image::RgbaImage) -> Image {
    let (w, h) = img.dimensions();
    let mut image = Image::new_fill(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2, &[0, 0, 0, 128], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(img.into_raw());
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge, address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Nearest,
        ..default()
    });
    image
}

// ---------------------------------------------------------------- scene

#[derive(Default)]
struct MeshBuf { pos: Vec<[f32; 3]>, nrm: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, uv1: Vec<[f32; 2]>, col: Vec<[f32; 4]>, idx: Vec<u32> }
impl MeshBuf {
    fn build(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        if !self.uv1.is_empty() { m.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.uv1); }
        if !self.col.is_empty() { m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col); }
        if !self.idx.is_empty() { m.insert_indices(Indices::U32(self.idx)); }
        m
    }
    fn append(&mut self, o: MeshBuf) {
        let base = self.pos.len() as u32;
        self.idx.extend(o.idx.iter().map(|i| i + base));
        self.pos.extend(o.pos); self.nrm.extend(o.nrm); self.uv.extend(o.uv); self.uv1.extend(o.uv1); self.col.extend(o.col);
    }
}

/// Static geometry is merged into one mesh per texture per CHUNK x CHUNK metre square, already in
/// Bevy space. That keeps the number of draw calls in the hundreds and lets whole squares be
/// skipped when they are off screen.
const CHUNK: f32 = 160.0;
type Chunks<'a> = HashMap<(&'a str, bool, i32, i32), MeshBuf>;
fn chunk_of(p: Vec3) -> (i32, i32) { ((p.x / CHUNK).floor() as i32, (p.z / CHUNK).floor() as i32) }

fn spawn_chunks(
    commands: &mut Commands, label: &str, chunks: Chunks, tex: &mut TexCache,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>,
) -> usize { spawn_chunks_with(commands, label, chunks, tex, meshes, images, materials, ()) }
#[allow(clippy::too_many_arguments)]
fn spawn_chunks_with<B: Bundle + Clone>(
    commands: &mut Commands, label: &str, chunks: Chunks, tex: &mut TexCache,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>, extra: B,
) -> usize {
    let mut mats: HashMap<(String, bool), Handle<StandardMaterial>> = HashMap::new();
    let n = chunks.len();
    for ((name, cutout, cx, cz), buf) in chunks {
        let mat = mats.entry((name.to_string(), cutout)).or_insert_with(|| {
            let t = tex.get(name, images);
            materials.add(material(t.as_ref(), cutout))
        }).clone();
        commands.spawn((Name::new(format!("{label} {name} {cx},{cz}")), LevelEntity, Mesh3d(meshes.add(buf.build())), MeshMaterial3d(mat), extra.clone()));
    }
    n
}

fn material(tex: Option<&Tex>, cutout: bool) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: tex.map(|t| t.handle.clone()),
        unlit: true,
        cull_mode: None,
        double_sided: true,
        alpha_mode: if cutout && tex.is_some_and(|t| t.has_alpha) { AlphaMode::Mask(0.4) } else { AlphaMode::Opaque },
        ..default()
    }
}

fn setup(
    mut commands: Commands,
    level: Res<LevelRes>,
    rider: Res<RiderRes>,
    world: Res<World>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (game, list, mut career, mut roster): (Res<ui::Game>, Res<LevelList>, ResMut<ui::CareerRes>, ResMut<ui::RosterRes>),
) {
    let level = &level.0;
    // Game space is Z-up; rotate it into Bevy's Y-up and scale it down.
    let to_bevy = Transform { rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), scale: Vec3::splat(WORLD_SCALE), ..default() };
    spawn_level(&mut commands, level, &mut meshes, &mut images, &mut materials, ui::CareerRes::mode(game.event), world.0.course.is_some());

    // camera at the start of the first race line, looking down the course
    let (pos, dir) = level.start();
    let mut eye = to_bevy.transform_point(pos + Vec3::Z * 300.0);
    let mut fwd = (to_bevy.rotation * dir).normalize();
    let (mut yaw, mut pitch) = (f32::atan2(-fwd.x, -fwd.z), fwd.y.asin().clamp(-1.5, 1.5) - 0.15);
    if let Ok(s) = std::env::var("TRICKY_CAM") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() >= 5 { eye = Vec3::new(v[0], v[1], v[2]); yaw = v[3].to_radians(); pitch = v[4].to_radians(); }
    }
    fwd = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0) * Vec3::NEG_Z;
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { fov: 60f32.to_radians(), near: 0.2, far: 30_000.0, ..default() }),
        Tonemapping::None,
        Msaa::Sample4,
        Transform::from_translation(eye).looking_to(fwd, Vec3::Y),
        FlyCam { yaw, pitch, speed: 40.0 },
    ));
    // the real characters, if they have been extracted next to the levels
    let lib = load_chars(&level.dir, &mut images, &mut materials);
    let have_chars = !lib.chars.is_empty();
    if let Some((elf, _)) = &lib.disc_elf {
        *roster = ui::RosterRes::from_elf(elf);
    }
    commands.insert_resource(prepare_lineup(rider.0.spawn.0 - Vec3::Y * 0.5, rider.0.spawn.1, &lib, &game, &list, &mut career, &mut roster));
    commands.insert_resource(book::Book::load(&lib.dir));
    commands.insert_resource(lib);
    // otherwise a placeholder rider: a board with a body on it
    // STANDIN: boxes for a rider, when no character has been exported
    if !have_chars {
    let mut flat = |c: Color| materials.add(StandardMaterial { base_color: c, unlit: true, ..default() });
    let (board, jacket, skin) = (flat(Color::srgb(0.95, 0.35, 0.1)), flat(Color::srgb(0.15, 0.25, 0.75)), flat(Color::srgb(0.9, 0.72, 0.6)));
    commands.spawn((Name::new("Rider"), RiderModel, Transform::default(), Visibility::default())).with_children(|p| {
        p.spawn((Mesh3d(meshes.add(Cuboid::new(0.28, 0.04, 1.55))), MeshMaterial3d(board), Transform::from_xyz(0.0, 0.02, 0.0)));
        p.spawn((Mesh3d(meshes.add(Capsule3d::new(0.19, 0.75))), MeshMaterial3d(jacket), Transform::from_xyz(0.0, 0.78, 0.0)));
        p.spawn((Mesh3d(meshes.add(Sphere::new(0.14))), MeshMaterial3d(skin), Transform::from_xyz(0.0, 1.5, 0.0)));
    });
    }
    commands.spawn((
        Text::new("A/D steer   W crouch   S brake   Shift boost\nSpace: hold to crouch, release to jump\nwind up: hold A/D or Q/E while crouched\nair: A/D spin   Q/E flip   J L U O grabs   K tweak / uber\nrail: A/D balance   Shift+A/D turn the board   F shove\nEnter restart   Esc menu   Backspace unstick   Space skips the intro\nM music   N sound   C camera   Tab free camera   F1 hide this"),
        TextFont { font_size: 13.0, ..default() },
        Node { position_type: PositionType::Absolute, top: Val::Px(8.0), left: Val::Px(10.0), ..default() },
        HelpText,
    ));
    commands.spawn((
        Text::new(""),
        TextFont { font_size: 20.0, ..default() },
        Node { position_type: PositionType::Absolute, bottom: Val::Px(60.0), left: Val::Percent(44.0), ..default() },
        CamLabel,
    ));
}

/// `cGame::Init` 0x17e148's snow draws (`fxrand::game_init_snow`): after `ParticleMan_Init` and before
/// `Crowd_LoadTexturesRandomize` 0x1458e0 (the crowd's picks, made in `spawn_instances`), with the course record's
/// chance (`courses::SNOW_CHANCE`). `mode` is the game mode (`DAT_0032de8c`).
/// The result makes the snowfall (`snow::Snow`, row E1b2g5).
/// The AI's +0x7c (players) and +0x88 (entries, players and computer riders) are the app's: one player, and in a race
/// (mode 4, which draws no chance anyway) its heat of `ui::HEAT` riders, else the player alone.
/// The course's race lines as the game keeps them (`aiglue::race_lines_of`) and its number (`courses::COURSES`, by
/// the level folder; 0 when unknown), for the player's race-line progress (`Race`, row E1b2g7)
fn race_lines_of(level: &Level) -> (Option<tricky_game::aipath::RaceLines>, u32) {
    let course = level.dir.file_name().and_then(|f| ui::CareerRes::course(&f.to_string_lossy())).unwrap_or(0);
    (tricky_game::aiglue::race_lines_of(&level.ai), course)
}

fn snow_draws(level: &Level, mode: u32) -> tricky_game::fxrand::GameSnow {
    let entries = if mode == 4 { ui::HEAT as i32 } else { 1 };
    let course = level.dir.file_name().and_then(|f| ui::CareerRes::course(&f.to_string_lossy())).map_or(12, u64::from);
    let chance = f32::from_bits(tricky_game::courses::by_course(&tricky_game::courses::SNOW_CHANCE, course));
    tricky_game::fxrand::game_init_snow(&mut tricky_game::rand::rand_fx, mode as i32, 1, entries, chance)
}

fn spawn_level(
    commands: &mut Commands, level: &Level,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>, mode: u32, has_course: bool,
) {
    let t = spawn_terrain(commands, level, meshes, images);
    let snow = snow_draws(level, mode);
    println!("snow: {} (density {:.3})", if snow.on { "falls" } else { "none" }, snow.density);
    commands.insert_resource(snow::Snow::new(&snow));
    let mut wa = worldanim::WorldAnim::new(level);
    let o = spawn_instances(commands, level, meshes, images, materials, &mut wa);
    println!("draw batches: {t} terrain, {o} objects");
    spawn_sky(commands, level, meshes, images, materials);
    let props = spawn_props(commands, level, meshes, images, materials, &mut wa);
    let anims = spawn_animated(commands, level, meshes, images, materials, &props, has_course);
    println!("{}", wa.summary());
    commands.insert_resource(wa);
    commands.insert_resource(anims);
    commands.insert_resource(props);
}

/// Is this instance drawn as a keyframed object (its own entity per model part)?
fn animated(level: &Level, i: usize) -> bool {
    (level.logic.anims.contains_key(&i) || level.logic.anim_delta.contains_key(&i) || level.logic.anim_on.contains_key(&i))
        && !level.is_dynamic(i) && !level.switchable.contains(&i)
        && level.instances.get(i).and_then(|inst| level.world.models.get(inst.model_id.max(0) as usize).filter(|_| inst.model_id >= 0))
            .is_some_and(|m| m.model_objects.iter().any(|o| o.animation.is_some()))
}

/// A keyframed object at run time (`cAnimObjectNode`): its play settings, the model's length, its
/// clock and direction, and its parts (child entities) in model order. An AnimDelta clip
/// (`cAnimDeltaNode` 0x199db8) only runs while its budget (s, given by the scripts) lasts.
struct AnimInst { def: logic::AnimDef, model: usize, len: f32, t: f32, dir: f32, rate: f32, parts: Vec<Entity>, /** a prop turned whole (the gems) */ prop: Option<usize>, inst: usize, budget: Option<f32> }
#[derive(Resource, Default)]
struct AnimObjects(Vec<AnimInst>);

/// A keyframed object's clock as `cAnimObjectNode` 0x198810 builds it: the clip's length and start (seconds; the
/// files count 30 a second), the time it starts at (a random one between start and end when asked, a `Rand_Game`
/// draw) and its rate (the speed, or the speed ± a jitter of the same unit: a second draw), per 60 Hz tick.
fn anim_clock(def: &logic::AnimDef, model_end: f32) -> (f32, f32, f32) {
    let len = if def.end < 0.0 { model_end } else { def.end } / 30.0;
    let start = def.start.max(0.0) / 30.0;
    let mut g = tricky_game::rand::streams();
    let t = if def.random_start { g.game_range(start, len) } else if def.reverse { len } else { start };
    let rate = if def.rate2 == 0.0 { def.rate / 30.0 } else { g.game_jitter(def.rate / 30.0, def.rate2 / 30.0) };
    (len, t, rate)
}

/// A scene pick as the game makes it: a `Rand_Fx` draw, unsigned `% n` (`divu`).
fn fx_pick(n: u32) -> u32 { tricky_game::rand::rand_fx() % n }

fn spawn_animated(
    commands: &mut Commands, level: &Level,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>, props: &Props,
    has_course: bool,
) -> AnimObjects {
    let set = &level.world;
    let mut tex = TexCache::level(level, set.dir.join("Textures"));
    let mut mats: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let basis = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let mut out = AnimObjects::default();
    // With a disc course (`has_course`), `CellHost` constructs each `cAnimObjectNode` 0x198810 when its cell wakes
    // (row E7b2) and draws `Rand_Game` then; without a disc, the STANDIN fallback initializes clocks at load.
    let saved = tricky_game::rand::streams().game;
    if !has_course {
        tricky_game::rand::seed_game(tricky_game::rand::GAME_INIT_SEED);
    }
    for (i, inst) in level.instances.iter().enumerate() {
        if !inst.visable || !animated(level, i) { continue; }
        let Some(model) = set.models.get(inst.model_id as usize) else { continue };
        // an iris door's clip waits for its button (`worldanim` runs it with the door's collision)
        let (def, budget) = match (level.logic.anims.get(&i), level.logic.anim_delta.get(&i)) { (Some(d), _) => (*d, None), (None, Some(d)) => (*d, Some(0.0)), _ => (level.logic.anim_on[&i], Some(0.0)) };
        let rot_g = quat4(inst.rotation);
        let ambient = v3(inst.ambent_light_colour);
        let lights = [(v3(inst.light_vector1), v3(inst.light_colour1)), (v3(inst.light_vector2), v3(inst.light_colour2)), (v3(inst.light_vector3), v3(inst.light_colour3))];
        let pos = g2b(inst.location.into());
        let rot = basis * rot_g * basis.inverse();
        let root = commands.spawn((Name::new(inst.instance_name.clone()), LevelEntity, Transform { translation: pos, rotation: rot, scale: Vec3::from(inst.scale).abs() }, Visibility::Inherited)).id();
        let mut parts = Vec::new();
        for obj in &model.model_objects {
            // each part's mesh in its own frame (game axes -> Bevy, metres); lit as it rests
            let mut bufs: HashMap<String, MeshBuf> = HashMap::new();
            for part in obj.mesh_data.iter().flatten() {
                let Some(mat) = set.materials.get(part.material_id.max(0) as usize) else { continue };
                let src = level.mesh(&set.dir.join("Meshes").join(&part.mesh_path));
                let buf = bufs.entry(mat.texture_path.clone()).or_default();
                for ((p, n), uv) in src.positions.iter().zip(&src.normals).zip(&src.uvs) {
                    let n_world = (rot_g * Vec3::from(*n)).normalize_or(Vec3::Z);
                    let c = model_vertex_colour(ambient, &lights, n_world);
                    buf.pos.push(g2b(Vec3::from(*p)).into());
                    buf.nrm.push([n[0], n[2], -n[1]]);
                    buf.uv.push(*uv);
                    buf.col.push(c);
                }
            }
            let child = commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root))).with_children(|p| {
                for (name, buf) in bufs {
                    let mat = mats.entry(name.clone()).or_insert_with(|| materials.add(material(tex.get(&name, images).as_ref(), true))).clone();
                    p.spawn((Mesh3d(meshes.add(buf.build())), MeshMaterial3d(mat)));
                }
            }).id();
            parts.push(child);
        }
        // the clock (cAnimObjectNode): frames / 30; rate in frames a second / 30
        let (len, t, rate) = if has_course {
            let len = if def.end < 0.0 { model.anim_time } else { def.end } / 30.0;
            (len, def.start.max(0.0) / 30.0, def.rate / 30.0)
        } else {
            anim_clock(&def, model.anim_time)
        };
        out.0.push(AnimInst { def, model: inst.model_id as usize, len, t, dir: if def.reverse { -1.0 } else { 1.0 }, rate, parts, prop: None, inst: i, budget });
    }
    // props with a keyframed part (the spinning multiplier gems) turn whole with it
    for (pi, p) in props.0.iter().enumerate() {
        let Some(def) = level.logic.anims.get(&p.inst).copied() else { continue };
        let Some(inst) = level.instances.get(p.inst) else { continue };
        let Some(model) = set.models.get(inst.model_id.max(0) as usize) else { continue };
        if !model.model_objects.iter().any(|o| o.animation.is_some()) { continue; }
        let (len, t, rate) = if has_course {
            let len = if def.end < 0.0 { model.anim_time } else { def.end } / 30.0;
            (len, def.start.max(0.0) / 30.0, def.rate / 30.0)
        } else {
            anim_clock(&def, model.anim_time)
        };
        out.0.push(AnimInst { def, model: inst.model_id as usize, len, t, dir: 1.0, rate, parts: Vec::new(), prop: Some(pi), inst: p.inst, budget: None });
    }
    if !has_course {
        tricky_game::rand::streams().game = saved;
    }
    println!("keyframed objects: {}", out.0.len());
    out
}

/// Run each keyframed object's clock and pose its parts: world_i = world_parent * local_i(t).
fn animate_objects(tick: Res<GameTick>, game: Res<ui::Game>, level: Res<LevelRes>, mut objs: ResMut<AnimObjects>, mut q: Query<&mut Transform>, mut props: ResMut<Props>, mut coll: ResMut<World>) {
    if game.screen == ui::Screen::Paused { return; }
    let dt = tick.dt();
    // game (cm, Z up) -> Bevy (m, Y up) as a change of basis
    let a = Mat4::from_cols(Vec4::new(0.01, 0.0, 0.0, 0.0), Vec4::new(0.0, 0.0, -0.01, 0.0), Vec4::new(0.0, 0.01, 0.0, 0.0), Vec4::W);
    let a_inv = a.inverse();
    let course = coll.0.course.clone();
    for (j, o) in objs.0.iter_mut().enumerate() {
        let start = o.def.start.max(0.0) / 30.0;
        if let Some(ref cg) = course {
            // Live cell/controller clock (`CellHost`: `cAnimObjectNode` 0x199058 / `cAnimDeltaNode` 0x199db8, row E7b2);
            // `CourseGround` is already posed by `CellHost` via `meshanim::mesh_frame`.
            if let Some(t) = cg.anim_time(o.inst) {
                o.t = t;
            } else if o.budget.is_none() {
                o.t = start;
            }
        } else {
            let step = match o.budget.as_mut() {
                Some(b) if *b > 0.0 => { let s = (o.rate * dt).abs().min(*b); *b -= s; s }
                Some(_) => 0.0,
                None => o.rate * dt,
            };
            o.t += step * o.dir;
            match o.def.mode {
                0 => o.t = o.t.clamp(start, o.len.max(start)),
                2 => {
                    if o.t > o.len { o.t = 2.0 * o.len - o.t; o.dir = -o.dir; }
                    if o.t < start { o.t = 2.0 * start - o.t; o.dir = -o.dir; }
                }
                _ => { let span = (o.len - start).max(1e-3); if o.t > o.len || o.t < start { o.t = start + (o.t - start).rem_euclid(span); } }
            }
            // its collision (if it has any) goes where it is drawn
            if o.prop.is_none() { coll.0.set_mover_time(o.inst as u32, o.t); }
        }
        let Some(model) = level.0.world.models.get(o.model) else { continue };
        if let Some(pi) = o.prop {
            // turn the whole prop about its animated part's pivot, as that part moves from rest
            let Some((k, an)) = model.model_objects.iter().enumerate().find_map(|(k, ob)| ob.animation.as_ref().map(|a| (k, a))) else { continue };
            let _ = k;
            let (rest, now) = (an.local(0.0), an.local(o.t));
            let delta = now * rest.inverse();
            let pivot = Vec3::new(an.u1, an.u2, an.u3);
            let basis = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
            let (_, qg, _) = delta.to_scale_rotation_translation();
            let qb = basis * qg * basis.inverse();
            if let Some(p) = props.0.get_mut(pi) {
                if p.moving || p.hidden { continue; }
                let c = g2b(pivot);
                p.rot = p.home.1 * qb;
                p.pos = p.home.0 + p.home.1 * (c - qb * c);
                if std::env::var("TRICKY_ANIMDBG").is_ok() && pi % 20 == 0 { eprintln!("gem prop {pi} t {:.2} yaw {:.2} pos {:?}", o.t, p.rot.to_euler(EulerRot::YXZ).0, p.pos); }
            }
            continue;
        }
        // drawn between ticks (`GameTick`): the clock as it was, unless it wrapped or turned
        let t_draw = match tick.anim_t.get(j) {
            Some(&b) if (o.t - b) * o.dir >= 0.0 && (o.t - b).abs() <= o.rate.abs() * TICK * tick.last_n as f32 * 1.01 + 1e-5 => tick.drawn(o.t, b),
            _ => o.t,
        };
        let mut world: Vec<Mat4> = Vec::with_capacity(model.model_objects.len());
        for (k, obj) in model.model_objects.iter().enumerate() {
            let local = match &obj.animation {
                Some(an) => an.local(t_draw),
                None => Mat4::from_scale_rotation_translation(obj.scale.map(Vec3::from).unwrap_or(Vec3::ONE), obj.rotation.map(quat4).unwrap_or(Quat::IDENTITY), obj.position.map(Vec3::from).unwrap_or(Vec3::ZERO)),
            };
            let w = if obj.parent_id >= 0 && (obj.parent_id as usize) < k { world[obj.parent_id as usize] * local } else { local };
            world.push(w);
            if let Some(Ok(mut tf)) = o.parts.get(k).map(|e| q.get_mut(*e)) {
                *tf = Transform::from_matrix(a * w * a_inv);
                if std::env::var("TRICKY_ANIMDBG").is_ok() && obj.animation.is_some() { eprintln!("anim {} part {k} t {:.2} at {:?} rot {:?}", model.model_name, o.t, tf.translation, tf.rotation.to_euler(EulerRot::XYZ)); }
            }
        }
    }
}

/// Knockable objects get their own entity (and mesh in their own frame) so they can move.
fn spawn_props(
    commands: &mut Commands, level: &Level,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>, wa: &mut worldanim::WorldAnim,
) -> Props {
    let set = &level.world;
    let mut tex = TexCache::level(level, set.dir.join("Textures"));
    let mut mats: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let basis = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let mut props: Vec<Prop> = Vec::new();
    // instance index -> prop indices, so a broken thing can find all of its shards
    let mut prop_of: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut links: Vec<(usize, Vec<usize>)> = Vec::new();
    // the level scripts' spline riders: their splines in Bevy space
    let mut movers = Movers(Vec::new());
    let mut mover_of: HashMap<usize, usize> = HashMap::new();
    let mut defs: Vec<(&usize, &logic::MoverDef)> = level.logic.movers.iter().collect();
    defs.sort_by_key(|d| *d.0);
    for (inst, def) in defs {
        let Some(sp) = level.splines.get(def.spline) else { continue };
        let mut pts: Vec<Vec3> = Vec::new();
        for seg in sp.segments.iter().filter(|s| s.points.len() >= 4) {
            for i in 0..=8 {
                let p = g2b(cubic(&seg.points, i as f32 / 8.0));
                if pts.last().is_none_or(|l| l.distance(p) > 0.01) { pts.push(p); }
            }
        }
        if pts.len() < 2 { continue; }
        let mut cum = vec![0.0];
        for w in pts.windows(2) { cum.push(cum.last().unwrap() + (w[1] - w[0]).length()); }
        mover_of.insert(*inst, movers.0.len());
        movers.0.push(MoverRt { def: *def, pts, cum, t: 0.0 });
    }
    for (inst_index, inst) in level.instances.iter().enumerate() {
        let switchable = level.switchable.contains(&inst_index) && !level.is_dynamic(inst_index);
        if !(level.is_dynamic(inst_index) || switchable) || inst.model_id < 0 { continue; }
        let piece = level.pieces.contains(&inst_index);
        if !inst.visable && !piece { continue; }
        let name = &inst.instance_name;
        let kind = if switchable { Kind::Static } else if piece { Kind::Piece } else if level.touch.contains_key(&inst_index) || level.logic.pickups.contains_key(&inst_index) {
            let pickup = if let Some(&(mult, speed, spin)) = level.logic.pickups.get(&inst_index) {
                if let Some(m) = mult { Pickup::Multiplier(m.round().max(1.0) as u32) }
                else if speed.is_some() { Pickup::SpeedBoost }
                else if spin.is_some() { Pickup::TrickBoost }
                else { Pickup::None }
            } else if name.contains("MultiplierYellow") || name.contains("YellowX2") { Pickup::Multiplier(2) }
                else if name.contains("OrangeX3") { Pickup::Multiplier(3) }
                else if name.contains("RedX5") { Pickup::Multiplier(5) }
                else if name.contains("SpeedBoost") { Pickup::SpeedBoost }
                else if name.contains("TrickBoost") || name.contains("TrickB00st") { Pickup::TrickBoost }
                else { Pickup::None };
            Kind::Touch { pieces: Vec::new(), pickup }
        } else { Kind::Knock };
        let Some(model) = set.models.get(inst.model_id as usize) else { continue };
        let rot_g = quat4(inst.rotation);
        let ambient = v3(inst.ambent_light_colour);
        let lights = [(v3(inst.light_vector1), v3(inst.light_colour1)), (v3(inst.light_vector2), v3(inst.light_colour2)), (v3(inst.light_vector3), v3(inst.light_colour3))];
        // one mesh per texture (per material when its textures flip or scroll), in the object's
        // own frame (already in Bevy axes and metres)
        let own = wa.owns(level, inst_index);
        let pos = g2b(inst.location.into());
        let rot = basis * rot_g * basis.inverse();
        let hidden = kind == Kind::Piece;
        // glass is see-through, everything else keeps the hard cut-out
        let glassy = kind != Kind::Knock;
        let obj_mats = set.object_matrices(model);
        let mesh_objs = model.model_objects.iter().filter(|o| o.mesh_data.as_ref().is_some_and(|m| !m.is_empty())).count();
        // `cMeshAnimNode` (op 0 sub-type 20) throws each sub-object of a broken-piece model
        // independently (e.g. Garibaldi's 23-shard `Mdl_Lcd_ScreenLogoBroken_*` models).
        if kind == Kind::Piece && mesh_objs > 1 {
            for (obj, obj_m) in model.model_objects.iter().zip(obj_mats) {
                if obj.mesh_data.as_ref().is_none_or(|m| m.is_empty()) { continue; }
                let m = Mat4::from_scale(inst.scale.into()) * obj_m;
                let mut bufs: HashMap<(String, usize), MeshBuf> = HashMap::new();
                let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
                for part in obj.mesh_data.iter().flatten() {
                    let Some(mat) = set.materials.get(part.material_id.max(0) as usize) else { continue };
                    let src = level.mesh(&set.dir.join("Meshes").join(&part.mesh_path));
                    let buf = bufs.entry((mat.texture_path.clone(), if own { part.material_id.max(0) as usize } else { usize::MAX })).or_default();
                    for ((p, n), uv) in src.positions.iter().zip(&src.normals).zip(&src.uvs) {
                        let local = g2b(m.transform_point3(Vec3::from(*p)));
                        let n_world = (rot_g * (Mat3::from_mat4(m) * Vec3::from(*n))).normalize_or(Vec3::Z);
                        let c = model_vertex_colour(ambient, &lights, n_world);
                        lo = lo.min(local); hi = hi.max(local);
                        buf.pos.push(local.into());
                        buf.nrm.push([n[0], n[2], -n[1]]);
                        buf.uv.push(*uv);
                        buf.col.push(c);
                    }
                }
                if bufs.is_empty() { continue; }
                let pivot = (lo + hi) * 0.5;
                for buf in bufs.values_mut() {
                    for p in &mut buf.pos {
                        p[0] -= pivot.x; p[1] -= pivot.y; p[2] -= pivot.z;
                    }
                }
                let shard_pos = pos + rot * pivot;
                let parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>)> = bufs.into_iter().map(|((name, mid), buf)| {
                    let make = |tex: &mut TexCache, images: &mut Assets<Image>| {
                        let t = tex.get(&name, images);
                        let mut m = material(t.as_ref(), true);
                        if glassy && t.as_ref().is_some_and(|t| t.has_alpha) { m.alpha_mode = AlphaMode::Blend; }
                        m
                    };
                    let mat = if mid != usize::MAX {
                        let base = make(&mut tex, images);
                        wa.material(level, inst_index, mid, glassy, base, materials, &mut tex, images)
                    } else {
                        mats.entry(format!("{name}{glassy}")).or_insert_with(|| materials.add(make(&mut tex, images))).clone()
                    };
                    (meshes.add(buf.build()), mat)
                }).collect();
                let index = props.len();
                prop_of.entry(inst_index).or_default().push(index);
                let mut prop = Prop::with_box(Kind::Piece, shard_pos, rot, lo - pivot, hi - pivot);
                prop.inst = inst_index;
                prop.debris = level.logic.debris.get(&inst_index).copied();
                props.push(prop);
                commands.spawn((Name::new(inst.instance_name.clone()), LevelEntity, PropVisual(index),
                    Transform { translation: shard_pos, rotation: rot, ..default() }, Visibility::Hidden)).with_children(|p| {
                    for (mesh, mat) in &parts { p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()))); }
                });
            }
            continue;
        }
        let mut bufs: HashMap<(String, usize), MeshBuf> = HashMap::new();
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for (obj, obj_m) in model.model_objects.iter().zip(obj_mats) {
            let m = Mat4::from_scale(inst.scale.into()) * obj_m;
            for part in obj.mesh_data.iter().flatten() {
                let Some(mat) = set.materials.get(part.material_id.max(0) as usize) else { continue };
                let src = level.mesh(&set.dir.join("Meshes").join(&part.mesh_path));
                let buf = bufs.entry((mat.texture_path.clone(), if own { part.material_id.max(0) as usize } else { usize::MAX })).or_default();
                for ((p, n), uv) in src.positions.iter().zip(&src.normals).zip(&src.uvs) {
                    let local = g2b(m.transform_point3(Vec3::from(*p)));
                    let n_world = (rot_g * (Mat3::from_mat4(m) * Vec3::from(*n))).normalize_or(Vec3::Z);
                    let c = model_vertex_colour(ambient, &lights, n_world);
                    lo = lo.min(local); hi = hi.max(local);
                    buf.pos.push(local.into());
                    buf.nrm.push([n[0], n[2], -n[1]]);
                    buf.uv.push(*uv);
                    buf.col.push(c);
                }
            }
        }
        if bufs.is_empty() { continue; }
        let index = props.len();
        prop_of.entry(inst_index).or_default().push(index);
        if let (Kind::Touch { .. }, Some(linked)) = (&kind, level.touch.get(&inst_index)) { links.push((index, linked.clone())); }
        let parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>)> = bufs.into_iter().map(|((name, mid), buf)| {
            let make = |tex: &mut TexCache, images: &mut Assets<Image>| {
                let t = tex.get(&name, images);
                let mut m = material(t.as_ref(), true);
                if glassy && t.as_ref().is_some_and(|t| t.has_alpha) { m.alpha_mode = AlphaMode::Blend; }
                m
            };
            let mat = if mid != usize::MAX {
                let base = make(&mut tex, images);
                wa.material(level, inst_index, mid, glassy, base, materials, &mut tex, images)
            } else {
                mats.entry(format!("{name}{glassy}")).or_insert_with(|| materials.add(make(&mut tex, images))).clone()
            };
            (meshes.add(buf.build()), mat)
        }).collect();
        // a spline rider (cSplinePathNode) is drawn once per copy
        let mover = mover_of.get(&inst_index).copied();
        let copies = mover.map_or(1, |m| movers.0[m].def.count);
        for c in 0..copies {
            let index = props.len();
            let kind = match mover { Some(m) => Kind::Mover(m, c), None => kind.clone() };
                let mut prop = Prop::with_box(kind, pos, rot, lo, hi);
            prop.inst = inst_index;
            prop.debris = level.logic.debris.get(&inst_index).copied();
            prop.stays = level.logic.pickups.contains_key(&inst_index) && !level.logic.self_hide.contains(&inst_index);
            // cracked glass breaks when its script says so (worldanim), not on first touch
            prop.scripted = level.logic.cracks.contains_key(&inst_index);
            // path markers break into pieces that fly off (cMeshAnimNode); crash bags and cans roll
            if inst.instance_name.contains("PathMarker") { prop.ballistic = true; prop.mass = 0.0; }
            props.push(prop);
            commands.spawn((Name::new(inst.instance_name.clone()), LevelEntity, PropVisual(index),
                Transform { translation: pos, rotation: rot, ..default() }, if hidden { Visibility::Hidden } else { Visibility::Inherited })).with_children(|p| {
                for (mesh, mat) in &parts { p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()))); }
            });
        }
    }
    for (prop, linked) in links {
        let list: Vec<usize> = linked.iter().filter_map(|i| prop_of.get(i)).flatten().copied().filter(|p| props[*p].kind == Kind::Piece).collect();
        if let Kind::Touch { pieces, .. } = &mut props[prop].kind { *pieces = list; }
    }
    let count = |f: fn(&Kind) -> bool| props.iter().filter(|p| f(&p.kind)).count();
    println!("knockable objects: {}, breakable or pickups: {}, broken pieces: {}",
        count(|k| *k == Kind::Knock), count(|k| matches!(k, Kind::Touch { .. })), count(|k| *k == Kind::Piece));
    commands.insert_resource(movers);
    Props(props)
}

/// A spline rider at run time: its spline (Bevy space), the length along it, and how far it has gone.
struct MoverRt { def: logic::MoverDef, pts: Vec<Vec3>, cum: Vec<f32>, t: f32 }
#[derive(Resource, Default)]
struct Movers(Vec<MoverRt>);

/// Trains and lift chairs along their splines (`cSplinePathNode` update): distance += speed (m/s);
/// the copies spaced evenly; facing along the spline (yaw, and pitch in orientation 0).
fn move_movers(tick: Res<GameTick>, game: Res<ui::Game>, mut movers: ResMut<Movers>, mut props: ResMut<Props>, mut gizmos: Gizmos) {
    // ski lift cables
    for m in &movers.0 { if let Some(c) = m.def.cable { gizmos.linestrip(m.pts.iter().copied(), Color::srgb(c[0], c[1], c[2])); } }
    if game.screen == ui::Screen::Paused { return; }
    let dt = tick.dt();
    for m in movers.0.iter_mut() { m.t += m.def.speed * dt; }
    let basis = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    for p in props.0.iter_mut() {
        let props::Kind::Mover(mi, c) = p.kind else { continue };
        let Some(m) = movers.0.get(mi) else { continue };
        let len = *m.cum.last().unwrap();
        if len <= 0.0 { continue; }
        let raw = m.t + len * c as f32 / m.def.count as f32;
        let (d, back) = match m.def.mode {
            0 => (raw.min(len), false),
            2 => { let k = raw.rem_euclid(2.0 * len); if k > len { (2.0 * len - k, true) } else { (k, false) } }
            _ => (raw.rem_euclid(len), false),
        };
        let i = m.cum.partition_point(|x| *x <= d).clamp(1, m.pts.len() - 1);
        let (a, b) = (m.pts[i - 1], m.pts[i]);
        let f = (d - m.cum[i - 1]) / (m.cum[i] - m.cum[i - 1]).max(1e-5);
        p.pos = a.lerp(b, f);
        // the tangent in game axes (x, y, z up) from Bevy (x, y up, -z)
        let tb = (b - a).normalize_or(Vec3::X);
        let t = Vec3::new(tb.x, -tb.z, tb.y);
        let mut yaw = m.def.yaw + std::f32::consts::FRAC_PI_2 - t.y.atan2(t.x);
        if back { yaw += std::f32::consts::PI; }
        let rot_g = match m.def.orient {
            0 => Quat::from_rotation_z(-yaw) * Quat::from_rotation_x(if back { t.z } else { -t.z }),
            1 => Quat::from_rotation_z(-yaw),
            _ => Quat::from_rotation_z(-(m.def.yaw + std::f32::consts::FRAC_PI_2) + if back { std::f32::consts::PI } else { 0.0 }),
        };
        p.rot = basis * rot_g * basis.inverse();
    }
}

fn move_props(props: Res<Props>, tick: Res<GameTick>, mut q: Query<(&PropVisual, &mut Transform, &mut Visibility)>) {
    let back = tick.back();
    for (v, mut tf, mut vis) in &mut q {
        if let Some(p) = props.0.get(v.0) {
            // drawn between ticks (`GameTick`), unless it jumped (put back, a level script)
            (tf.translation, tf.rotation) = match tick.props.get(v.0) {
                Some(&(pos, rot)) if pos.distance(p.pos) < 5.0 => (p.pos.lerp(pos, back), p.rot.slerp(rot, back)),
                _ => (p.pos, p.rot),
            };
            let want = if p.hidden { Visibility::Hidden } else { Visibility::Inherited };
            if *vis != want { *vis = want; }
        }
    }
}

/// [ and ] (or PageUp / PageDown) load the previous / next level project.
fn switch_level(
    mut commands: Commands, keys: Res<ButtonInput<KeyCode>>, mut list: ResMut<LevelList>,
    old: Query<Entity, With<LevelEntity>>,
    mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<StandardMaterial>>,
    mut cam: ResMut<CamRes>, lib: Res<CharLib>, mut game: ResMut<ui::Game>, mut reload: ResMut<editor::Reload>,
) {
    let step = (keys.just_pressed(KeyCode::BracketRight) || keys.just_pressed(KeyCode::PageDown)) as i32
        - (keys.just_pressed(KeyCode::BracketLeft) || keys.just_pressed(KeyCode::PageUp)) as i32 + std::mem::take(&mut game.track_step);
    // the editor asks for the same track again after saving
    let again = std::mem::take(&mut reload.0);
    if !again && (step == 0 || list.dirs.len() < 2) { return; }
    let n = list.dirs.len() as i32;
    let next = ((list.current as i32 + step) % n + n) % n;
    let loaded = match open_level(&list.dirs[next as usize]) {
        Ok(l) => l,
        Err(e) => { eprintln!("could not load {}: {e}", list.dirs[next as usize].display()); return; }
    };
    list.current = next as usize;
    for e in &old { commands.entity(e).despawn(); }
    spawn_level(&mut commands, &loaded.level, &mut meshes, &mut images, &mut materials, ui::CareerRes::mode(game.event), loaded.world.course.is_some());
    commands.insert_resource(RiderRes(Rider::new(loaded.start + Vec3::Y * 0.5, loaded.yaw), DrawLerp::default()));
    commands.insert_resource(make_opponents(loaded.start, loaded.yaw, lib.player, lib.chars.len(), 0, 0));
    commands.insert_resource(World(loaded.world));
    commands.insert_resource(riderlight::Lights(loaded.lights));
    commands.insert_resource(riderlight::Sets::default());
    commands.insert_resource(RailsRes(loaded.rails));
    let (race_lines, course_no) = race_lines_of(&loaded.level);
    commands.insert_resource(RaceRes(Race { ai_paths: tricky_game::aiglue::paths_of(&loaded.level.ai), ai_start_paths: tricky_game::aiglue::start_paths_of(&loaded.level.ai), race_lines, course_no, course: loaded.course, paths: loaded.paths, tube: loaded.tube, cml: loaded.cml, stage: loaded.stage, finish_area: loaded.finish_area, ..Race::new(loaded.line) }));
    commands.insert_resource(LevelRes(loaded.level));
    let mode = cam.0.mode;
    cam.0 = ChaseCam::default();
    cam.0.mode = mode;
    cam.1 = false;
    game.lineup = true;
}

type PatchChunks<'a> = HashMap<(&'a str, usize, i32, i32), MeshBuf>;

fn spawn_terrain(commands: &mut Commands, level: &Level, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>) -> usize {
    // lightmap pages uploaded as single-mip `Rgba8Unorm` textures and sampled per pixel (bilinear) in `patch.wgsl`,
    // matching the GS second pass (row G8q / X1e)
    let mut pages: HashMap<usize, Option<(Handle<Image>, f32, f32)>> = HashMap::new();
    let mut tex = TexCache::level_raw(level, level.dir.join("Textures"));
    let mut chunks: PatchChunks = HashMap::new();
    let mut ramps: PatchChunks = HashMap::new();
    let n = PATCH_SEGS;
    for p in &level.patches {
        if p.points.len() < 16 { continue; }
        let chunks = if p.trick_only_patch { &mut ramps } else { &mut chunks };
        let page = pages.entry(p.lightmap_id).or_insert_with(|| {
            let img = level_image_raw(level, &level.dir.join("Lightmaps").join(format!("{:04}.png", p.lightmap_id)))?;
            let (w, h) = (img.width() as f32, img.height() as f32);
            Some((images.add(make_lightmap_image(img)), w, h))
        });
        let (cx, cz) = chunk_of(g2b(bezier_patch(&p.points, 0.5, 0.5).0));
        let buf = chunks.entry((p.texture_path.as_str(), p.lightmap_id, cx, cz)).or_default();
        let base = buf.pos.len() as u32;
        let [lx, ly, lw, lh] = p.light_map_point;
        for j in 0..=n {
            for i in 0..=n {
                let (s, t) = (i as f32 / n as f32, j as f32 / n as f32);
                let (pos, nrm) = bezier_patch(&p.points, s, t);
                buf.pos.push(g2b(pos).into());
                buf.nrm.push([nrm.x, nrm.z, -nrm.y]);
                buf.uv.push(bilerp(&p.uv_points, s, t).into());
                let lm_uv = match *page {
                    Some((_, w, h)) => {
                        // stay half a texel inside the patch's square so bilinear never bleeds across cells
                        let (tw, th) = ((lw * w).max(1.0), (lh * h).max(1.0));
                        let u = (lx * w + 0.5 + s * (tw - 1.0)) / w;
                        let v = (ly * h + 0.5 + t * (th - 1.0)) / h;
                        [u, v]
                    }
                    None => [0.5, 0.5],
                };
                buf.uv1.push(lm_uv);
            }
        }
        let row = (n + 1) as u32;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let a = base + j * row + i;
                buf.idx.extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }
    // the show-off ramps are only there in show-off events
    let shown = spawn_patch_chunks(commands, "Terrain", chunks, &mut tex, &pages, meshes, images, ());
    shown + spawn_patch_chunks(commands, "ShowOffRamp", ramps, &mut tex, &pages, meshes, images, (TrickOnly, Visibility::Hidden))
}
/// The terrain's chunks, each given its (texture, lightmap page) `patchmat::PatchMaterial` (the game's blend of the two passes)
#[allow(clippy::too_many_arguments)]
fn spawn_patch_chunks<B: Bundle + Clone>(
    commands: &mut Commands, label: &str, chunks: PatchChunks, tex: &mut TexCache,
    pages: &HashMap<usize, Option<(Handle<Image>, f32, f32)>>, meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>, extra: B,
) -> usize {
    let n = chunks.len();
    for ((name, lm_id, cx, cz), buf) in chunks {
        let t = tex.get(name, images).map(|t| t.handle);
        let lm = pages.get(&lm_id).and_then(|p| p.as_ref().map(|(h, _, _)| h.clone()));
        commands.spawn((Name::new(format!("{label} {name} {cx},{cz}")), LevelEntity, Mesh3d(meshes.add(buf.build())), patchmat::PatchTex(t, lm), extra.clone()));
    }
    n
}
#[derive(Component, Clone, Copy)]
struct TrickOnly;
/// Show-off ramps (trick-only patches) and `.ltg` show-off-only instances (`INode.counts[1]..counts[2]`,
/// `World_CellActivate_RunPersistant` 0x25fed0) appear, and are solid, only in show-off events.
fn trick_only_ramps(game: Res<ui::Game>, level: Res<LevelRes>, mut world: ResMut<World>, mut rails: ResMut<RailsRes>, mut props: ResMut<Props>, mut q: Query<&mut Visibility, With<TrickOnly>>, mut last: Local<Option<(ui::Event, usize)>>) {
    let on = game.event == ui::Event::ShowOff;
    if world.0.showoff != on { world.0.showoff = on; }
    // the event's start-up scripts (RaceMode / ShowoffMode / FreerideMode): race-only or show-off-only
    // objects, the start gate in free ride, and the rails each event switches
    let k = match game.event { ui::Event::Race => 0, ui::Event::ShowOff => 1, ui::Event::FreeRide | ui::Event::Tutorial => 2 };
    let key = (game.event, world.0.len());
    let changed = *last != Some(key);
    if changed {
        *last = Some(key);
        if let Some(course) = world.0.course.clone() {
            world.0.off.clear();
            for r in rails.0.0.iter_mut() {
                r.on = true;
                if r.spline != usize::MAX {
                    course.set_rail_live(r.spline as u32, true);
                }
            }
            let mode_name = match game.event {
                ui::Event::Race => "RaceMode",
                ui::Event::ShowOff => "ShowoffMode",
                ui::Event::FreeRide | ui::Event::Tutorial => "FreerideMode",
            };
            let mut apply = |ev: tricky_game::cellhost::CellEvents| {
                for se in ev.script_events {
                    match se {
                        tricky_game::cellhost::ScriptEvent::DeadObject(o) => { world.0.off.insert(o as u32); }
                        tricky_game::cellhost::ScriptEvent::RestoreObject(o) => { world.0.off.remove(&(o as u32)); }
                        tricky_game::cellhost::ScriptEvent::SetRail { spline, on } => {
                            for r in rails.0.0.iter_mut().filter(|r| r.spline == spline as usize) {
                                r.on = on;
                            }
                        }
                        _ => {}
                    }
                }
            };
            // `cPreRaceHandler::Enter` 0x112b88 runs `NoCountdown` first when `!Race_HasStartGate`, then `cAI::vf12`
            // 0x112550 (`RaceMode` / `ShowoffMode` / `FreerideMode`).
            if matches!(game.event, ui::Event::FreeRide | ui::Event::Tutorial) {
                apply(course.run_script_named("NoCountdown", &mut tricky_game::rand::rand_game));
            }
            apply(course.run_script_named(mode_name, &mut tricky_game::rand::rand_game));
        } else {
            // STANDIN (levels folder without course collision): static `SSFLogic.json` hide/rail tables
            world.0.off = world.0.mode_off[k].clone();
            let sw = rails.0.1[k].clone();
            for r in rails.0.0.iter_mut() { r.on = sw.get(&r.spline).copied().unwrap_or(true); }
        }
    }
    // `cDeadNode` (`world.0.off` / `mode_off`) and `.ltg` show-off-only instances (`level.0.showoff_only`:
    // e.g. Show-Off multiplier snowflakes and rail stands) kill both static mode props and dynamic ones.
    // Hide them without un-hiding `Kind::Touch` pickups already collected during the current run.
    if !on {
        for &id in &level.0.showoff_only {
            world.0.off.insert(id as u32);
        }
    }
    let off = if world.0.course.is_some() { &world.0.off } else { &world.0.mode_off[k] };
    for p in props.0.iter_mut() {
        let is_off = off.contains(&(p.inst as u32)) || (!on && level.0.showoff_only.contains(&p.inst));
        match p.kind {
            props::Kind::Static | props::Kind::Mover(_, _) => p.hidden = is_off,
            props::Kind::Touch { .. } | props::Kind::Knock => {
                if changed { p.hidden = is_off; } else if is_off { p.hidden = true; }
            }
            props::Kind::Piece => {}
        }
    }
    for mut v in &mut q { let want = if on { Visibility::Inherited } else { Visibility::Hidden }; if *v != want { *v = want; } }
}

/// One static instance's meshes in Bevy space with its lights baked in: (material, mesh file, mesh).
fn bake_instance(level: &Level, set: &ModelSet, inst: &Instance, objs: &mut HashMap<String, ObjMesh>) -> Vec<(usize, String, MeshBuf)> {
    let mut out = Vec::new();
    let Some(model) = set.models.get(inst.model_id.max(0) as usize).filter(|_| inst.model_id >= 0) else { return out };
    let inst_m = Mat4::from_scale_rotation_translation(inst.scale.into(), quat4(inst.rotation), inst.location.into());
    let lights = [
        (v3(inst.light_vector1), v3(inst.light_colour1)),
        (v3(inst.light_vector2), v3(inst.light_colour2)),
        (v3(inst.light_vector3), v3(inst.light_colour3)),
    ];
    let ambient = v3(inst.ambent_light_colour);
    for (obj, obj_m) in model.model_objects.iter().zip(set.object_matrices(model)) {
        let Some(parts) = &obj.mesh_data else { continue };
        let m = inst_m * obj_m;
        let normal_m = Mat3::from_mat4(m).inverse().transpose();
        for part in parts {
            let src = objs.entry(part.mesh_path.clone()).or_insert_with(|| level.mesh(&set.dir.join("Meshes").join(&part.mesh_path)));
            if src.positions.is_empty() || set.materials.get(part.material_id.max(0) as usize).is_none() { continue; }
            let mut buf = MeshBuf::default();
            for ((p, n), uv) in src.positions.iter().zip(&src.normals).zip(&src.uvs) {
                let n = (normal_m * Vec3::from(*n)).normalize_or(Vec3::Z);
                let c = model_vertex_colour(ambient, &lights, n);
                buf.pos.push(g2b(m.transform_point3(Vec3::from(*p))).into());
                buf.nrm.push([n.x, n.z, -n.y]);
                buf.uv.push(*uv);
                buf.col.push(c);
            }
            out.push((part.material_id.max(0) as usize, part.mesh_path.clone(), buf));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn spawn_instances(
    commands: &mut Commands, level: &Level,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>, wa: &mut worldanim::WorldAnim,
) -> usize {
    let set = &level.world;
    let mut tex = TexCache::level(level, set.dir.join("Textures"));
    let mut objs: HashMap<String, ObjMesh> = HashMap::new();
    let mut chunks: Chunks = HashMap::new();
    for (index, inst) in level.instances.iter().enumerate() {
        if !inst.visable || inst.model_id < 0 || level.is_dynamic(index) || level.switchable.contains(&index) || animated(level, index) { continue; }
        let parts = bake_instance(level, set, inst, &mut objs);
        // flipped, scrolled or waving: drawn on its own with its own materials
        if wa.owns(level, index) { wa.spawn_static(commands, level, index, parts, meshes, images, materials, &mut tex); continue; }
        let (cx, cz) = chunk_of(g2b(inst.location.into()));
        for (mid, _, buf) in parts {
            chunks.entry((set.materials[mid].texture_path.as_str(), true, cx, cz)).or_default().append(buf);
        }
    }
    spawn_chunks(commands, "Objects", chunks, &mut tex, meshes, images, materials)
}

fn v3(a: [f32; 4]) -> Vec3 { Vec3::new(a[0], a[1], a[2]) }

/// A model's vertex colour as the model program (VU1 program 5, sent its lights by `cPS2GraphicsMan::DrawModel`
/// 0x1e1f70) makes it: the ambient plus each light's colour × max(0, normal · its direction), clamped to 255 (checked
/// on the original program, `game/tests/vu1world.rs`), the alpha 0x80. The GS modulates the texel by it ((T × C) >>
/// 7, TFX 0): with the texture modulated (`TexMode::Modulated`, the texel as stored) the vertex colour is C / 128,
/// made linear as the texture's sRGB is (the product of the two is the frame buffer's byte, to the power 2.2).
fn model_vertex_colour(ambient: Vec3, lights: &[(Vec3, Vec3); 3], n: Vec3) -> [f32; 4] {
    let mut c = ambient;
    for (dir, colour) in lights {
        if dir.length_squared() > 1e-6 { c += *colour * n.dot(dir.normalize()).max(0.0); }
    }
    let c = c.clamp(Vec3::ZERO, Vec3::splat(255.0)) / 128.0;
    [c.x.powf(2.2), c.y.powf(2.2), c.z.powf(2.2), 1.0]
}

/// The sky's vertex colour: `cSkyBoxObjNode::Draw` 0x1c79e8 lights it with the ambient 1.99 and three dark lights;
/// `Lights_Build` 0x1ce140 makes that 1.99 × 128 (`model_vertex_colour`'s C)
const SKY_COLOUR: [f32; 4] = [4.5444, 4.5444, 4.5444, 1.0]; // 1.99 ^ 2.2

fn spawn_sky(
    commands: &mut Commands, level: &Level,
    meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>,
) {
    let set = &level.sky;
    if set.models.is_empty() { return; }
    let mut tex = TexCache::level(level, set.dir.join("Textures"));
    let mut parts = Vec::new();
    let mut radius = 1.0f32;
    for model in &set.models {
        for (obj, obj_m) in model.model_objects.iter().zip(set.object_matrices(model)) {
            for part in obj.mesh_data.iter().flatten() {
                let src = level.mesh(&set.dir.join("Meshes").join(&part.mesh_path));
                for p in &src.positions { radius = radius.max(obj_m.transform_point3(Vec3::from(*p)).length()); }
                parts.push((src, obj_m, part.material_id));
            }
        }
    }
    // The sky dome follows the camera; scale it to sit well inside the far plane.
    let sky = commands.spawn((
        Name::new("Sky"), SkyRoot, LevelEntity, Visibility::default(),
        Transform { rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), scale: Vec3::splat(12_000.0 / radius), ..default() },
    )).id();
    for (src, m, mat_id) in parts {
        if src.positions.is_empty() { continue; }
        let n = src.positions.len();
        let t = set.materials.get(mat_id.max(0) as usize).and_then(|m| tex.get(&m.texture_path, images));
        let mesh = MeshBuf { pos: src.positions, nrm: src.normals, uv: src.uvs, uv1: vec![], col: vec![SKY_COLOUR; n], idx: vec![] }.build();
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(materials.add(material(t.as_ref(), true))), Transform::from_matrix(m), ChildOf(sky)));
    }
}

// ---------------------------------------------------------------- systems

fn sky_follow(cam: Single<&Transform, (With<FlyCam>, Without<SkyRoot>)>, mut sky: Query<&mut Transform, With<SkyRoot>>) {
    for mut t in &mut sky { t.translation = cam.translation; }
}

fn fly_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut cam: Single<(&mut Transform, &mut FlyCam)>,
) {
    if buttons.just_pressed(MouseButton::Left) {
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
    }
    let (ref mut tf, ref mut fly) = *cam;
    if window.cursor_options.grab_mode != CursorGrabMode::None {
        fly.yaw -= motion.delta.x * 0.0025;
        fly.pitch = (fly.pitch - motion.delta.y * 0.0025).clamp(-1.55, 1.55);
    }
    tf.rotation = Quat::from_euler(EulerRot::YXZ, fly.yaw, fly.pitch, 0.0);
    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) { dir += *tf.forward(); }
    if keys.pressed(KeyCode::KeyS) { dir -= *tf.forward(); }
    if keys.pressed(KeyCode::KeyD) { dir += *tf.right(); }
    if keys.pressed(KeyCode::KeyA) { dir -= *tf.right(); }
    if keys.pressed(KeyCode::Space) { dir += Vec3::Y; }
    if keys.pressed(KeyCode::ControlLeft) { dir -= Vec3::Y; }
    if keys.just_pressed(KeyCode::Equal) { fly.speed *= 1.5; }
    if keys.just_pressed(KeyCode::Minus) { fly.speed /= 1.5; }
    let boost = if keys.pressed(KeyCode::ShiftLeft) { 5.0 } else { 1.0 };
    tf.translation += dir.normalize_or_zero() * fly.speed * boost * time.delta_secs();
}

fn toggles(
    keys: Res<ButtonInput<KeyCode>>, mut overlay: ResMut<Overlay>, mut help: Query<&mut Visibility, With<HelpText>>,
    mut mode: ResMut<Mode>, mut cam: Single<(&Transform, &mut FlyCam)>, mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut model: Query<&mut Visibility, (With<RiderModel>, Without<HelpText>)>,
    mut msaa: Query<&mut Msaa>,
) {
    if keys.just_pressed(KeyCode::Tab) {
        *mode = if *mode == Mode::Ride { Mode::Fly } else { Mode::Ride };
        // carry the current view direction over to the free camera
        let (yaw, pitch, _) = cam.0.rotation.to_euler(EulerRot::YXZ);
        cam.1.yaw = yaw;
        cam.1.pitch = pitch;
        if *mode == Mode::Ride {
            window.cursor_options.grab_mode = CursorGrabMode::None;
            window.cursor_options.visible = true;
        }
        for mut v in &mut model { *v = Visibility::Inherited; }
    }
    if keys.just_pressed(KeyCode::KeyR) { overlay.rails = !overlay.rails; }
    if keys.just_pressed(KeyCode::F2) {
        for mut m in &mut msaa { *m = if *m == Msaa::Off { Msaa::Sample4 } else { Msaa::Off }; }
    }
    if keys.just_pressed(KeyCode::F1) {
        overlay.help = !overlay.help;
        for mut v in &mut help { *v = if overlay.help { Visibility::Inherited } else { Visibility::Hidden }; }
    }
}

fn draw_rails(overlay: Res<Overlay>, level: Res<LevelRes>, mut gizmos: Gizmos) {
    if !overlay.rails { return; }
    let rot = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    for spline in &level.0.splines {
        for seg in &spline.segments {
            if seg.points.len() < 4 { continue; }
            let pts = (0..=8).map(|i| rot * cubic(&seg.points, i as f32 / 8.0) * WORLD_SCALE);
            gizmos.linestrip(pts, Color::srgb(1.0, 0.2, 0.3));
        }
    }
}

/// With TRICKY_SHOT=file.png set, save one frame and quit (used for automated checks).
fn screenshot(mut commands: Commands, shot: Option<ResMut<Shot>>, mut exit: EventWriter<AppExit>, race: Res<RaceRes>, mut armed: Local<bool>) {
    let Some(mut shot) = shot else { return };
    shot.frame += 1;
    // TRICKY_SHOTAT=seconds: wait until the race clock reaches that time
    let secs: Option<f32> = std::env::var("TRICKY_SHOTAT").ok().and_then(|v| v.parse().ok());
    if let Some(t) = secs { if !*armed { if race.0.time >= t { *armed = true; shot.frame = 30; } else { shot.frame = 0; } } }
    let at = std::env::var("TRICKY_SHOTFRAME").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    if shot.frame == at { commands.spawn(Screenshot::primary_window()).observe(save_to_disk(std::path::PathBuf::from(&shot.path))); }
    if shot.frame == at + 15 { exit.write(AppExit::Success); }
}

// ---------------------------------------------------------------- riding

/// An object's collision meshes, each with the model part it moves with (`World_RayCastInstance` 0x25bf48):
/// mode 1 has a collision mesh per model part that has a mesh, in the parts' order; mode 3 collides
/// with the drawn meshes; mode 2 is a box test (not solid here yet).
fn collision_parts(level: &Level, inst: &Instance) -> Vec<(Option<usize>, PathBuf)> {
    let model = level.world.models.get(inst.model_id.max(0) as usize).filter(|_| inst.model_id >= 0);
    match inst.collsion_mode {
        1 => {
            let with_mesh: Vec<usize> = model.map(|m| m.model_objects.iter().enumerate().filter(|(_, o)| o.mesh_data.as_ref().is_some_and(|v| !v.is_empty())).map(|(k, _)| k).collect()).unwrap_or_default();
            inst.collsion_model_paths.iter().flatten().enumerate().map(|(j, p)| (with_mesh.get(j).copied(), level.dir.join("Collision").join(p))).collect()
        }
        3 => model.map(|m| m.model_objects.iter().enumerate().flat_map(|(k, o)| o.mesh_data.iter().flatten().map(move |part| (Some(k), level.dir.join("Meshes").join(&part.mesh_path)))).collect()).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// A keyframed object's collision, kept in its parts' frames (see `collide::Mover`), with its own
/// clock for a run without the scripts: the always-running clips run, a clip a touch plays waits
/// for its trigger, AnimDelta clips (given time by the scripts) stay.
fn make_mover(level: &Level, index: usize, parts: &[(Option<usize>, PathBuf)], surf: u8, kind: collide::ObjKind, inst_m: Mat4, cache: &mut HashMap<String, ObjMesh>) -> Option<collide::Mover> {
    let inst = level.instances.get(index)?;
    let model = level.world.models.get(usize::try_from(inst.model_id).ok()?)?;
    let mut local: Vec<(usize, Vec<[Vec3; 3]>)> = Vec::new();
    for (k, key) in parts {
        let mesh = cache.entry(key.to_string_lossy().to_string()).or_insert_with(|| level.mesh(key));
        local.push((k.unwrap_or(0), mesh.positions.as_chunks::<3>().0.iter().map(|t| [Vec3::from(t[0]), Vec3::from(t[1]), Vec3::from(t[2])]).collect()));
    }
    let objs = model.model_objects.iter().map(|o| collide::MoverObj {
        parent: o.parent_id,
        rest: Mat4::from_scale_rotation_translation(o.scale.map(Vec3::from).unwrap_or(Vec3::ONE), o.rotation.map(quat4).unwrap_or(Quat::IDENTITY), o.position.map(Vec3::from).unwrap_or(Vec3::ZERO)),
        anim: o.animation.clone(),
    }).collect();
    let logic = &level.logic;
    let always = logic.anims.contains_key(&index);
    let clip = logic.anims.get(&index).or(logic.anim_delta.get(&index)).or(logic.anim_on.get(&index)).map(|d| {
        let len = if d.end < 0.0 { model.anim_time } else { d.end } / 30.0;
        let start = d.start.max(0.0) / 30.0;
        let rate = if logic.anim_delta.contains_key(&index) && !always { 0.0 } else { d.rate / 30.0 };
        collide::Clip { mode: d.mode, start, len, rate, dir: if d.reverse { -1.0 } else { 1.0 }, running: always }
    });
    let t = clip.map_or(0.0, |c| if c.dir < 0.0 { c.len } else { c.start });
    Some(collide::Mover::new(index as u32, surf, kind, inst_m, objs, local, clip, t))
}

/// Everything the rider can touch: the terrain (same tessellation as what is drawn) and the
/// collision meshes of placed objects.
fn build_collision(level: &Level) -> CollisionWorld {
    let mut world = CollisionWorld::default();
    world.owner = u32::MAX;
    world.inst = u32::MAX;
    let n = PATCH_SEGS;
    for p in &level.patches {
        if p.points.len() < 16 { continue; }
        let mut grid = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                let (pos, nrm) = bezier_patch(&p.points, i as f32 / n as f32, j as f32 / n as f32);
                grid.push((g2b(pos), Vec3::new(nrm.x, nrm.z, -nrm.y)));
            }
        }
        let row = n + 1;
        for j in 0..n {
            for i in 0..n {
                let a = j * row + i;
                for t in [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]] {
                    world.add_ex([grid[t[0]].0, grid[t[1]].0, grid[t[2]].0], Some([grid[t[0]].1, grid[t[1]].1, grid[t[2]].1]), true, p.surface_type.clamp(0, 19) as u8, p.trick_only_patch);
                }
            }
        }
    }
    // Objects. Collision mode 1 has its own collision mesh; mode 3 (start/finish platforms, crash
    // bags, signs, snow cats) collides with the mesh that is drawn. Mode 2 (stands, billboards,
    // pickups) is a bounding-box test in the game and is not solid here yet. Water is not solid.
    let mut cache: HashMap<String, ObjMesh> = HashMap::new();
    let who = std::env::var("TRICKY_WHO").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 3).map(|v| Vec3::new(v[0], v[1], v[2]));
    // megaplex's glass floors are solid until they break (each piece its own owner, so its
    // triangles drop out when the scripts kill it); iris doors put a rider back only while shut
    let glass = level.glass();
    let gates = level.gates();
    for (index, inst) in level.instances.iter().enumerate() {
        // the start gate's cover is the barrier that holds riders until "GO"; we start with it open
        // triggers and emitters are not obstacles; reset zones put the rider back instead of stopping him
        let name = inst.instance_name.to_lowercase();
        if !inst.player_collision || name.contains("startgate") || name.contains("trigger") || name.contains("emitter") || (level.is_dynamic(index) && !glass.contains(&index)) { continue; }
        // objects the event scripts switch on and off keep their triangles apart
        world.owner = if level.switchable.contains(&index) || glass.contains(&index) || gates.contains(&index) { index as u32 } else { u32::MAX };
        world.inst = index as u32;
        let inst_m = Mat4::from_scale_rotation_translation(inst.scale.into(), quat4(inst.rotation), inst.location.into());
        let model = level.world.models.get(inst.model_id.max(0) as usize).filter(|_| inst.model_id >= 0);
        let obj_ms = model.map(|m| level.world.object_matrices(m)).unwrap_or_default();
        let at = |k: Option<usize>| k.and_then(|k| obj_ms.get(k)).map_or(inst_m, |m| inst_m * *m);
        let parts = collision_parts(level, inst);
        // a reset zone by name, or anything whose contact script puts the rider back (op 0xd)
        if name.contains("resetzone") || name.contains("_reset_") || name.contains("crowdtrap") || level.logic.resets.contains(&index) {
            let mut parts = parts;
            if parts.is_empty() {
                // no collision mesh of its own: the drawn mesh is the zone
                if let Some(model) = model {
                    for (k, obj) in model.model_objects.iter().enumerate() {
                        for part in obj.mesh_data.iter().flatten() { parts.push((Some(k), level.dir.join("Meshes").join(&part.mesh_path))); }
                    }
                }
            }
            // (one that moves, megaplex's rotating door, moves its zone with it)
            if animated(level, index) && !gates.contains(&index) && !parts.is_empty() {
                if let Some(mut m) = make_mover(level, index, &parts, 0, collide::ObjKind::Ghost, inst_m, &mut cache) { m.reset = true; world.movers.push(m); continue; }
            }
            for (k, key) in parts {
                let m = at(k);
                let mesh = cache.entry(key.to_string_lossy().to_string()).or_insert_with(|| level.mesh(&key));
                for t in mesh.positions.as_chunks::<3>().0 {
                    let v = |i: usize| g2b(m.transform_point3(Vec3::from(t[i])));
                    world.add_reset([v(0), v(1), v(2)]);
                }
            }
            continue;
        }
        // what the object is to a rider (`World_RayCast` / `World_QueryInstances`): ground with its
        // surface type, or (-1) something to bounce off; with no bounce (or no mass) it is not solid
        // (glass keeps its triangles so that touching it cracks it)
        let typed = inst.surface_type >= 0;
        let kind = if typed { collide::ObjKind::Ground } else if inst.player_bounce && inst.u0 != 0.0 { collide::ObjKind::Bounce } else { collide::ObjKind::Ghost };
        if kind == collide::ObjKind::Ghost && !glass.contains(&index) { continue; }
        let surf = if typed { inst.surface_type.clamp(0, 19) as u8 } else { 10 };
        if inst.collsion_mode == 3 && inst.instance_name.contains("Water") { continue; }
        // a keyframed object: its collision follows the clip
        if animated(level, index) && !gates.contains(&index) && kind != collide::ObjKind::Ghost && !parts.is_empty() {
            if let Some(m) = make_mover(level, index, &parts, surf, kind, inst_m, &mut cache) { world.movers.push(m); continue; }
        }
        let mut bounds = (Vec3::MAX, Vec3::MIN);
        for (k, path) in parts {
            let m = at(k);
            let key = path.to_string_lossy().to_string();
            let mesh = cache.entry(key).or_insert_with(|| level.mesh(&path));
            for t in mesh.positions.as_chunks::<3>().0 {
                let v = |i: usize| g2b(m.transform_point3(Vec3::from(t[i])));
                for k in 0..3 { bounds.0 = bounds.0.min(v(k)); bounds.1 = bounds.1.max(v(k)); }
                world.add_obj([v(0), v(1), v(2)], surf, kind);
            }
        }
        // TRICKY_WHO=x,y,z names every solid object whose box contains that point
        if let Some(p) = who { if p.cmpge(bounds.0 - 0.6).all() && p.cmple(bounds.1 + 0.6).all() { println!("solid here: {} (mode {}, model {}) box {:?} .. {:?}", inst.instance_name, inst.collsion_mode, inst.model_id, bounds.0, bounds.1); } }
    }
    world.owner = u32::MAX;
    world.inst = u32::MAX;
    world.tick_movers(0.0);
    if std::env::var("TRICKY_MOVERDBG").is_ok() {
        for (i, inst) in level.instances.iter().enumerate() {
            let Some(model) = level.world.models.get(inst.model_id.max(0) as usize).filter(|_| inst.model_id >= 0) else { continue };
            if !inst.player_collision || !model.model_objects.iter().any(|o| o.animation.is_some()) { continue; }
            println!("keyframed {i} {}: reset {} animated {} anims {} on {} delta {} dynamic {} switchable {} gate {} mover {}", inst.instance_name, level.logic.resets.contains(&i), animated(level, i), level.logic.anims.contains_key(&i), level.logic.anim_on.contains_key(&i), level.logic.anim_delta.contains_key(&i), level.is_dynamic(i), level.switchable.contains(&i), level.is_gate(i), world.movers.iter().any(|m| m.inst == i as u32));
        }
        // and each moving object's box as it goes (its own clock, 0.25 s steps for 3 s; a clip a
        // touch plays is played)
        let mut w2 = std::mem::take(&mut world.movers);
        for m in w2.iter_mut() {
            m.play();
            let name = &level.instances[m.inst as usize].instance_name;
            let loc = g2b(level.instances[m.inst as usize].location.into());
            let mut row = format!("mover {} {} at {:.1?} ({} tris, {:?}):", m.inst, name, loc, m.tri_count(), m.kind);
            for _ in 0..12 {
                let mut tmp = CollisionWorld::default();
                tmp.movers.push(std::mem::replace(m, collide::Mover::new(0, 0, collide::ObjKind::Ghost, Mat4::IDENTITY, Vec::new(), Vec::new(), None, 0.0)));
                tmp.tick_movers(0.25);
                *m = tmp.movers.pop().unwrap();
                let (lo, hi) = m.bounds();
                row += &format!(" [{:.1} {:.1?}..{:.1?}]", m.t, lo, hi);
            }
            println!("{row}");
        }
        world.movers = w2;
    }
    println!("moving collision: {} keyframed objects, {} triangles", world.movers.len(), world.movers.iter().map(|m| m.tri_count()).sum::<usize>());
    for k in 0..3 { world.mode_off[k] = level.logic.hide[k].iter().map(|i| *i as u32).collect(); }
    // the scripts' boosts and teleports act on whoever is inside the object's box
    let mut boxes = |i: usize| -> Option<(Vec3, Vec3)> {
        let inst = level.instances.get(i)?;
        let inst_m = Mat4::from_scale_rotation_translation(inst.scale.into(), quat4(inst.rotation), inst.location.into());
        let mut b = (Vec3::MAX, Vec3::MIN);
        let mut parts: Vec<(PathBuf, Mat4)> = inst.collsion_model_paths.iter().flatten().map(|p| (level.dir.join("Collision").join(p), inst_m)).collect();
        if let Some(model) = level.world.models.get(inst.model_id.max(0) as usize).filter(|_| inst.model_id >= 0) {
            for (obj, obj_m) in model.model_objects.iter().zip(level.world.object_matrices(model)) {
                for part in obj.mesh_data.iter().flatten() { parts.push((level.dir.join("Meshes").join(&part.mesh_path), inst_m * obj_m)); }
            }
        }
        for (key, m) in parts {
            let mesh = cache.entry(key.to_string_lossy().to_string()).or_insert_with(|| level.mesh(&key));
            for p in &mesh.positions { let v = g2b(m.transform_point3(Vec3::from(*p))); b.0 = b.0.min(v); b.1 = b.1.max(v); }
        }
        (b.0.x <= b.1.x).then_some(b)
    };
    for (&i, bd) in &level.logic.boosts {
        if let Some((lo, hi)) = boxes(i) {
            let d = Vec3::from(bd.dir);
            world.pads.push(collide::Pad { lo, hi, kind: collide::PadKind::Boost { dir: Vec3::new(d.x, d.z, -d.y).normalize_or_zero(), target: bd.target * 0.01, gain: bd.gain, inst: u32::try_from(i).ok() } });
        }
    }
    // multiplier gems, speed and spin boosts (the gems stay; touching again does nothing more)
    if std::env::var("TRICKY_LOGICDBG").is_ok() { eprintln!("pickups in scripts: {} (dynamic {})", level.logic.pickups.len(), level.logic.pickups.keys().filter(|i| level.is_dynamic(**i)).count()); }
    for (&i, &(mult, speed, spin)) in &level.logic.pickups {
        if level.is_dynamic(i) { continue; }
        if let Some((lo, hi)) = boxes(i) { world.pads.push(collide::Pad { lo, hi, kind: collide::PadKind::Pickup { mult, speed, spin } }); }
    }
    // Folder-only particle touch triggers: on disc courses, `CellHost` drives live `SpawnEffect`
    // (`TriggerOp_SpawnEffect` 0x13d130) respecting `.ltg` `show_off` and `DeadObject` state.
    if world.course.is_none() {
        for &i in level.logic.emit_touch.keys() {
            if let Some(b) = boxes(i) { world.emit_boxes.insert(i, b); }
        }
    }
    // the doors' clips, and the boxes whose touch plays them
    for &i in &gates {
        if let Some((len, open)) = gate_window(level, i) {
            world.gates.push(collide::Gate { inst: i as u32, len, open, t: None });
            for &(trig, _) in level.logic.anim_triggers.iter().filter(|t| t.1 == i) {
                if let Some((lo, hi)) = boxes(trig) { world.gate_triggers.push((lo, hi, i as u32)); }
            }
        }
    }
    // the boxes whose touch plays a keyframed object's clip (flippers, ramps)
    for &(trig, target) in &level.logic.anim_triggers {
        if gates.contains(&target) || !world.movers.iter().any(|m| m.inst == target as u32) { continue; }
        if let Some((lo, hi)) = boxes(trig) { world.mover_triggers.push((lo, hi, target as u32)); }
    }
    for (&i, &to) in &level.logic.teleports {
        let (Some((lo, hi)), Some(t)) = (boxes(i), level.instances.get(to)) else { continue };
        // `Boarder_TeleportToInstance` 0x11a098 on the object's matrix (the disc's record; the folder's location,
        // rotation and scale put back together), for each slot, and its heading (kept exact: `Rider::respawn_heading`)
        let m = t.matrix.unwrap_or_else(|| Mat4::from_scale_rotation_translation(Vec3::from(t.scale), quat4(t.rotation), Vec3::from(t.location)).to_cols_array_2d());
        let mut places = [Vec3::ZERO; 6];
        let mut heading = 0.0;
        for (s, p) in places.iter_mut().enumerate() {
            let (at, h) = tricky_game::teleport::teleport_target(&m, s as u32);
            *p = g2b(Vec3::new(at[0], at[1], at[2]));
            heading = h;
        }
        world.pads.push(collide::Pad { lo, hi, kind: collide::PadKind::Teleport { places, heading } });
    }
    world
}

/// When a door's clip (played once from the start) holds it open: the clip's length and the
/// stretch where its moving parts are at least half way out (s).
fn gate_window(level: &Level, i: usize) -> Option<(f32, (f32, f32))> {
    let inst = level.instances.get(i)?;
    let def = level.logic.anim_on.get(&i)?;
    let model = level.world.models.get(usize::try_from(inst.model_id).ok()?)?;
    let len = if def.end < 0.0 { model.anim_time } else { def.end } / 30.0;
    let start = def.start.max(0.0) / 30.0;
    // how far each animated part's mesh has moved from where it rests
    let parts: Vec<(&level::ObjAnim, Vec<Vec3>)> = model.model_objects.iter().filter_map(|o| {
        let an = o.animation.as_ref()?;
        let pts = o.mesh_data.iter().flatten().flat_map(|m| level.mesh(&level.dir.join("Meshes").join(&m.mesh_path)).positions.into_iter().map(Vec3::from)).collect();
        Some((an, pts))
    }).collect();
    let moved = |t: f32| parts.iter().map(|(an, pts)| {
        let d = an.local(t) * an.local(start).inverse();
        pts.iter().map(|p| (d.transform_point3(*p) - *p).length()).fold(0.0f32, f32::max)
    }).fold(0.0f32, f32::max);
    let n = ((len - start) * 30.0).ceil().max(1.0) as usize;
    let samples: Vec<(f32, f32)> = (0..=n).map(|k| { let t = start + (len - start) * k as f32 / n as f32; (t - start, moved(t)) }).collect();
    let most = samples.iter().map(|s| s.1).fold(0.0f32, f32::max);
    if most < 1.0 { return None; }
    let open: Vec<f32> = samples.iter().filter(|s| s.1 >= most * 0.5).map(|s| s.0).collect();
    Some((len - start, (*open.first()?, *open.last()? + 1.0 / 30.0)))
}

fn ride(
    tick: Res<GameTick>, keys: Res<ButtonInput<KeyCode>>, pads: Query<(Entity, &Gamepad)>,
    world: Res<World>, rails: Res<RailsRes>, mut rider: ResMut<RiderRes>, mut race: ResMut<RaceRes>,
    mut opponents: ResMut<Opponents>, lib: Res<CharLib>, mut props: ResMut<Props>,
    (mut game, list, mut career, mut roster): (ResMut<ui::Game>, Res<LevelList>, ResMut<ui::CareerRes>, ResMut<ui::RosterRes>),
    mut ride_local: Local<(f32, Option<rider::AiDriver>, bool, Vec<Vec<[f32; 2]>>, Vec<u8>)>, mut wa: Option<ResMut<worldanim::WorldAnim>>,
    (mut pad_host, mut tutorial): (ResMut<padhost::PadHost>, ResMut<tutorial::TutorialHost>), mut rumble_out: EventWriter<bevy::input::gamepad::GamepadRumbleRequest>,
) {
    // the AI skill clock, autoplay driver, TRICKY_RESTARTAT latch, pair records (rider+0x40 + 0x20 × k), and player shove cooldowns
    let (skill_clock, auto, restarted, pair_recs, shove_cd) = &mut *ride_local;
    let first_pad: Option<(Entity, &Gamepad)> = pads.iter().next();
    let RiderRes(r, lerp) = &mut *rider;
    let key = |a: KeyCode, b: KeyCode| keys.pressed(a) || keys.pressed(b);
    let up = key(KeyCode::KeyW, KeyCode::ArrowUp);
    let down = key(KeyCode::KeyS, KeyCode::ArrowDown);
    let mut input = Input {
        steer: (key(KeyCode::KeyD, KeyCode::ArrowRight) as i32 - key(KeyCode::KeyA, KeyCode::ArrowLeft) as i32) as f32,
        tuck: up,
        brake: down,
        jump: keys.pressed(KeyCode::Space),
        flip: keys.pressed(KeyCode::KeyE) as i32 as f32 - keys.pressed(KeyCode::KeyQ) as i32 as f32,
        // the four shoulder buttons: J = L1, L = R1, U = L2, O = R2
        grab: keys.pressed(KeyCode::KeyJ) as u8 | (keys.pressed(KeyCode::KeyL) as u8) << 1 | (keys.pressed(KeyCode::KeyU) as u8) << 2 | (keys.pressed(KeyCode::KeyO) as u8) << 3,
        tweak: keys.pressed(KeyCode::KeyK) || key(KeyCode::ShiftLeft, KeyCode::ShiftRight),
        boost: key(KeyCode::ShiftLeft, KeyCode::ShiftRight),
        wind: None,
        crouch: None,
        brake_amt: None,
        reset: false,
    };
    let playing = game.screen == ui::Screen::Playing;
    let is_tutorial = game.event == ui::Event::Tutorial;
    let mut restart = !is_tutorial && keys.just_pressed(KeyCode::Enter) && playing && game.since > 0.3;
    let mut unstick = keys.just_pressed(KeyCode::Backspace);
    for (_, pad) in &pads {
        let x = pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0);
        let y = pad.get(GamepadAxis::LeftStickY).unwrap_or(0.0);
        if x.abs() > 0.15 { input.steer = x; }
        input.steer += pad.pressed(GamepadButton::DPadRight) as i32 as f32 - pad.pressed(GamepadButton::DPadLeft) as i32 as f32;
        input.tuck |= pad.pressed(GamepadButton::DPadUp) || y > 0.6;
        input.brake |= pad.pressed(GamepadButton::DPadDown) || y < -0.6;
        let ry = pad.get(GamepadAxis::RightStickY).unwrap_or(0.0);
        if ry.abs() > 0.5 { input.flip = ry.signum(); }
        input.jump |= pad.pressed(GamepadButton::South);
        input.boost |= pad.pressed(GamepadButton::West);
        input.tweak |= pad.pressed(GamepadButton::West);
        input.grab |= pad.pressed(GamepadButton::LeftTrigger) as u8 | (pad.pressed(GamepadButton::RightTrigger) as u8) << 1
            | (pad.pressed(GamepadButton::LeftTrigger2) as u8) << 2 | (pad.pressed(GamepadButton::RightTrigger2) as u8) << 3;
        restart |= !is_tutorial && pad.just_pressed(GamepadButton::Start) && playing && game.since > 0.3;
        unstick |= pad.just_pressed(GamepadButton::Select);
    }
    input.steer = input.steer.clamp(-1.0, 1.0);
    input.flip = input.flip.clamp(-1.0, 1.0);
    restart |= game.lineup;
    game.lineup = false;
    // TRICKY_RESTARTAT=s: restart the run once, s seconds into it (for checks)
    if !*restarted && std::env::var("TRICKY_RESTARTAT").ok().and_then(|v| v.parse::<f32>().ok()).is_some_and(|t| race.0.time >= t) { *restarted = true; restart = true; println!("restart at race time {:.1}", race.0.time); }
    if restart {
        let at = r.spawn;
        r.respawn(at);
        // a new run: a new score object (`Score_Init`) and motors off (`Input_ResetDevices` 0x17a8b0)
        r.sc = tricky_game::rider::new_score();
        r.score = 0;
        r.boost = 0.0;
        r.letters = 0;
        r.last_trick.clear();
        r.vibration.level = 0.0;
        r.pad_rumble.set_small(0, -1);
        r.pad_rumble.set_large(0.0, -1);
        tricky_game::inputring::reset_devices(&mut pad_host.input.pads);
        race.0.restart();
        *opponents = prepare_lineup(at.0 - Vec3::Y * 0.5, at.1, &lib, &game, &list, &mut career, &mut roster);
        for p in props.0.iter_mut() { p.reset(); }
        // the level's scripted state too: glass whole, counters full, doors shut, animations as woken
        if let Some(wa) = wa.as_deref_mut() { wa.restart = true; }
    }
    // Live `.ssf` rider-gameplay trigger ops (`PickupPoints` 0x11e608, `PickupMultiplier` 0x11e660,
    // `PickupMeter` 0x11e958, `PickupTime` 0x11e8a0, `Boarder_AddSpeedBoostTime` 0x11e910,
    // `Boarder_AddSpinBoostTime` 0x11e930, `Boarder_TeleportToInstance` 0x11a098; row E9p).
    if let Some(wa) = wa.as_deref_mut() {
        let ops = std::mem::take(&mut wa.rider_ops);
        for ev in ops {
            use tricky_game::cellhost::ScriptEvent;
            let handle = match ev {
                ScriptEvent::PickupPoints { rider, .. }
                | ScriptEvent::PickupMultiplier { rider, .. }
                | ScriptEvent::PickupMeter { rider, .. }
                | ScriptEvent::PickupTime { rider, .. }
                | ScriptEvent::SpeedBoost { rider, .. }
                | ScriptEvent::SpinBoost { rider, .. }
                | ScriptEvent::Teleport { rider, .. } => rider,
                _ => 0,
            };
            if handle == 0 { continue; }
            let target: Option<&mut Rider> = if r.slot as u32 + 1 == handle {
                Some(&mut *r)
            } else {
                opponents.0.iter_mut().find(|o| o.rider.slot as u32 + 1 == handle).map(|o| &mut o.rider)
            };
            let Some(target) = target else { continue };
            match ev {
                ScriptEvent::PickupPoints { points, .. } => {
                    if target.showoff {
                        let (meter, msg) = target.sc.add_pickup_points(points);
                        target.show(&[msg]);
                        target.score = target.sc.xf0;
                        target.add_meter(meter);
                        target.last_trick = format!("+{points}");
                        target.trick_timer = 2.0;
                    }
                }
                ScriptEvent::PickupMultiplier { value, .. } => {
                    let m = f32::from_bits(value).round().max(1.0) as u32;
                    target.pick_multiplier(m);
                }
                ScriptEvent::PickupMeter { value, .. } => {
                    target.pick_boost(f32::from_bits(value));
                }
                ScriptEvent::PickupTime { value, .. } => {
                    let secs = f32::from_bits(value);
                    if target.showoff {
                        let msg = target.sc.add_pickup_time(secs);
                        target.show(&[msg]);
                        race.0.add_showoff_time(secs);
                        target.last_trick = format!("+{secs:.0}s");
                        target.trick_timer = 2.0;
                    }
                }
                ScriptEvent::SpeedBoost { value, .. } => {
                    target.pick_speed(f32::from_bits(value));
                }
                ScriptEvent::SpinBoost { value, .. } => {
                    target.pick_spin(f32::from_bits(value));
                }
                ScriptEvent::Teleport { object, .. } => {
                    if let Some(m) = world.0.course.as_ref().and_then(|c| c.object_matrix(object)) {
                        let (p, h) = tricky_game::teleport::teleport_target(&m, target.slot as u32);
                        let pos = Vec3::new(p[0], p[2], -p[1]) * WORLD_SCALE;
                        target.respawn_heading(pos, h);
                        target.vel = Vec3::ZERO;
                    }
                }
                _ => {}
            }
        }
    }
    // the reset button (select, backspace) goes to the rider's controls in the pad word on the next tick
    // (`Boarder_RequestReset` 0x118f10 with +0x304 = 0: `Boarder_PlaceAt` charges the meter 0.12)
    let mut reset_once = unstick;
    // Fallback shove when disc `AnimHost` is absent (folder level): F, right-stick flick, or L3/R3 click.
    // With `AnimHost` loaded, right-stick (`ShoveSide`/`ShoveFwd`) and F drive `Boarder_UpdateLeanAnim` 0x127918
    // (layer-1 clip type 0x15) and `Boarder_RiderCollisions` 0x123fc8 evaluates hits in the 60 Hz tick loop below.
    let stick_shove = pads.iter().any(|(_, p)| {
        let rx = p.get(GamepadAxis::RightStickX).unwrap_or(0.0);
        let ry = p.get(GamepadAxis::RightStickY).unwrap_or(0.0);
        rx.abs() > 0.5 || ry.abs() > 0.5
    });
    let shove = r.anim.is_none() && (keys.just_pressed(KeyCode::KeyF) || stick_shove || pads.iter().any(|(_, p)| p.just_pressed(GamepadButton::RightThumb) || p.just_pressed(GamepadButton::LeftThumb)));
    if shove && playing && r.crashed <= 0.0 && race.0.state == RaceState::Running && r.shove <= 0.0 {
        let mut hit = false;
        r.shove = 0.7;
        let right = Vec3::new(r.yaw.cos(), 0.0, -r.yaw.sin());
        let nearest = opponents.0.iter().map(|o| o.rider.pos - r.pos).min_by(|a, b| a.length().total_cmp(&b.length()));
        r.shove_side = nearest.map_or(1.0, |d| if d.dot(right) >= 0.0 { 1.0 } else { -1.0 });
        for o in opponents.0.iter_mut() {
            if o.rider.crashed > 0.0 { continue; }
            if let Some(push) = props::shove_push(r, &o.rider) {
                let was = o.rider.stumbling();
                o.rider.hit_by = r.slot;
                let down = o.rider.take_hit(push, false);
                o.rider.speech.push(tricky_game::rider::RiderSpeech::Shoved);
                if down { hit = true; }
                let now = race.0.time;
                if let Some(g) = o.grudge.as_mut() {
                    let grudge = if down { g.hit(30.0, now) } else if !was && o.rider.stumbling() { g.hit(15.0, now) } else { false };
                    if grudge { o.rider.speech.push(tricky_game::rider::RiderSpeech::Grudge { at: 0 }); }
                }
            }
        }
        if hit {
            r.knocked_someone();
            r.last_trick = game.text.knockdown();
            r.trick_timer = 2.5;
        }
    }
    // the player's signature moves come with the character
    if let Some(list) = lib.chars.get(lib.player).and_then(|c| c.ubers[(r.stats.kind as usize).min(2)].as_ref().or(c.ubers[0].as_ref())).map(|u| u.list()) {
        if r.ubers.len() != list.len() || r.ubers.first().map(|u| &u.0) != list.first().map(|u| &u.0) { r.ubers = list; r.uber_id = 0; }
    }
    // each rider's own attributes and trick set, from the game's tables
    let data_of = |c: usize| lib.chars.get(c).and_then(|e| trickdata::RIDERS.iter().find(|d| d.name.eq_ignore_ascii_case(&e.name))).unwrap_or(&trickdata::RIDERS[0]);
    let mine = data_of(lib.player);
    r.data = mine;
    let row_of = |d: &trickdata::RiderData| trickdata::RIDERS.iter().position(|x| std::ptr::eq(x, d)).unwrap_or(0);
    // the player's fractions from the career's levels (master: fully trained, the max-attributes cheat)
    r.stats = match game.levels.filter(|_| !game.master) {
        Some(levels) => rider::Stats::of_levels(mine, levels, &trickdata::BOARDS[row_of(mine)][game.board.min(11)]),
        None => rider::Stats::of(mine, game.training(), &trickdata::BOARDS[row_of(mine)][game.board.min(11)]),
    };
    // the stat bytes as `Career_SetupPlayerRider` 0x16a9d8 makes them: directly from `Career_PrepareRace`
    // when loaded from `SLUS_203.26` (row E1b2r1), else recomputed from the career's group levels.
    if let Some(bytes) = roster.player_stat_bytes {
        r.stats.bytes = bytes;
    } else if let Some(levels) = game.levels {
        let i = row_of(mine);
        r.stats.bytes = tricky_game::stats::player_bytes(&tricky_game::stats::BASE[i], &tricky_game::stats::CAPS[i], trickdata::BOARDS[i][game.board.min(11)].bonus, levels, game.master || game.cheats.max_attrib != 0);
    }
    r.showoff = game.event == ui::Event::ShowOff;
    // stats+0x74: `Career_GetPlayerLevel` 0x164840 as `Career_SetupPlayerRider` 0x16a9d8 writes it (0x16ab28)
    r.level = career.player_level(lib.player as u32).max(0) as u32;
    for o in opponents.0.iter_mut() {
        let d = data_of(o.character);
        o.rider.data = d;
        // their fractions from the rival value as their stat bytes (master: fully trained), on the board
        // `Career_SetupAIRider` 0x16ae68 chose (`o.board`, row E1b2r1)
        let ai_board = &trickdata::BOARDS[row_of(d)][o.board.min(11)];
        o.rider.stats = match game.rivals.filter(|_| !game.master) {
            Some(rivals) => rider::Stats::of_rival(d, row_of(d), rivals[row_of(d)], ai_board),
            None => rider::Stats::of(d, game.training(), ai_board),
        };
        // `Career_SetupAIRider` 0x16ae68's bytes directly from `Career_PrepareRace`, else fallback
        if let Some(bytes) = o.stat_bytes {
            o.rider.stats.bytes = bytes;
        } else if let Some(rivals) = game.rivals {
            let i = row_of(d);
            o.rider.stats.bytes = tricky_game::stats::ai_bytes(&tricky_game::stats::BASE[i], &tricky_game::stats::CAPS[i], Some(rivals[i]), game.master);
        }
    }
    // the start gate's places (`cAI::vf14` 0x111108 -> `cBoarder::vf8` 0x116ab8, `aiglue::gate_place`): rider k of
    // the race on the `.aip`'s start path k + (6 - riders) / 2, stepped back by its size; each rider put there once
    // (its spawn moved), before the countdown's gate code runs on it
    if race.0.state == RaceState::Countdown && !is_tutorial {
        let n = opponents.0.len() + 1;
        let mine = (0..n).find(|g| !opponents.0.iter().any(|o| o.gate == *g)).unwrap_or(0);
        let (paths, starts) = (&race.0.ai_paths, &race.0.ai_start_paths);
        let in_scene = race.0.in_scene;
        // `Race_HasStartGate` 0x112848 (the course and the race mode in the career block): the gate, else a sitting start
        let has_gate = tricky_game::prerace::has_start_gate(&career.0);
        let put = |rr: &mut Rider, gate: usize| {
            if let Some(at) = tricky_game::aiglue::gate_place(paths, starts, gate, n, rr.stats.scale) {
                if rr.spawn.0.distance(at.0) > 0.01 || (rr.spawn.1 - at.1).abs() > 1e-4 {
                    rr.spawn = at;
                    // `cBoarder::vf8` 0x116ab8: standing at the place, no speed, motion 4 (row G1s2)
                    rr.place_start(at);
                }
            }
            // `Boarder_PlaceAtStart` 0x11a840(rider, 1): the gate's clips, lean and state (row G1p), once the rider
            // stands on the snow (the placement's ray, on the step after `place_start`) and the pre-race scene is over
            // then `Boarder_SetStartState` 0x11a7d0(rider, 1): the gate's state 8 (row G1r), or with no gate both with 0:
            // sitting (state 0x11, row G1s)
            use tricky_game::rider::control_tick::{GATE_ANTICIPATE, SIT_AND_WAIT};
            if !in_scene && !matches!(rr.ctl, GATE_ANTICIPATE | SIT_AND_WAIT) && rr.grounded && rr.anim.is_some() {
                rr.place_at_start(has_gate);
                rr.set_start_state(has_gate);
            }
        };
        put(r, mine);
        for o in opponents.0.iter_mut() {
            put(&mut o.rider, o.gate);
            let slot = o.gate + 6usize.saturating_sub(n) / 2;
            o.port.start_path = starts.get(slot).copied();
            // `0x32dea4` in single-event race (mode 2), else the circuit heat (`0x32de9c`, row G9u3)
            o.port.difficulty = if game.flow.choices.game_mode == 2 {
                game.difficulty.min(2)
            } else {
                game.round.min(2) as u32
            };
            o.port.ai = None;
        }
    }
    if game.screen == ui::Screen::Menu {
        race.0.restart();
        if tutorial.active {
            tutorial.exit(r);
        }
    } else if !is_tutorial && tutorial.active {
        tutorial.exit(r);
    }
    // Start or restart Trick Tutorial (`LessonMan_Init` 0x14aaa0, mode 6 on `trick` course, row C11e)
    if is_tutorial && playing && (!tutorial.active || restart) {
        r.pad_cfg = pad_host.active_config();
        let mut player_map = r.button_map();
        let rider_idx = row_of(mine);
        let map0 = pad_host.config(0).cloned();
        let slots = r.trick_slots();
        tutorial.start(rider_idx, &mut player_map, map0.as_ref(), slots, &mut tricky_game::rand::rand_fx);
        r.pad_tables = tutorial.active_pad_tables();
    }
    // paused: nothing moves
    if game.screen == ui::Screen::Paused { return; }
    let waiting = race.0.state == RaceState::Countdown;
    // (in the start gate the stick leans the rider: up forward, down back)
    if waiting {
        let lean = r.in_gate() && !race.0.intro && playing;
        input = if lean { Input { tuck: input.tuck, brake: input.brake, ..Input::default() } } else { Input::default() };
    }
    if game.screen == ui::Screen::Results { input = Input { brake: true, ..Input::default() }; }
    // the original's catch-up (`Race_UpdatePlacingsAndRubberBand` 0x115100, `AI_RubberBandSpeedScale` 0x13a0f0,
    // `AIComputer_UpdateSkillScale` 0x13a220): each AI rider gets a lead window for its race slot (only `max` when
    // ahead of the player, only `min` when behind), `d = -dist * cos(bearing - path_heading)`, and its skill pair
    // (`AI_InitSkill` 0x13a2b0) is re-picked every second by who leads
    if game.event == ui::Event::Race && !waiting && race.0.state == RaceState::Running {
        let track = list.dirs.get(list.current).and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (off, end) = match track.as_str() {
            "gari" => (1532.37, 140005.72), "snowdream" => (907.67, 125085.09), "elysium" => (421.18, 159083.5),
            "mesablanca" => (-504.23, 138040.55), "merqury" => (503.47, 142028.88), "aloha" => (46.70, 131061.63),
            "megaplex" => (0.0, 40011.45), "alaska" => (0.0, 160036.53), _ => (0.0, 0.0),
        };
        let level = game.round.min(2);
        let (k, f) = [(0.6, 1.0), (0.4, 0.5), (0.35, 0.0)][level];
        const MAX: [f32; 6] = [5014.84, 4519.08, 4034.01, 4097.28, 3029.93, 2022.42];
        const MIN: [f32; 6] = [-1869.04, -2147.75, -2427.94, -2937.53, -3560.38, -4086.21];
        let (slow_skill, fast_skill) = tricky_game::aictl::init_skill(4, level as u32, level as u32);
        let course_len = race.0.race_lines.as_ref()
            .and_then(|rl| rl.to_finish.get(rl.main).copied())
            .filter(|&l| l > 0.0)
            .unwrap_or_else(|| race.0.remaining(0) * 100.0);
        *skill_clock += tick.dt();
        let repick = *skill_clock > 1.0;
        if repick { *skill_clock = 0.0; }
        let player_pos = r.pos;
        let dtf = |k: usize| race.0.to_finish(k).unwrap_or(f32::MAX);
        let player_dtf = dtf(0);
        let player_rem_cm = if player_dtf < f32::MAX * 0.5 { player_dtf * 100.0 } else { race.0.remaining(race.0.idx) * 100.0 };
        for (slot, o) in opponents.0.iter_mut().enumerate() {
            let ai_dtf = dtf(slot + 1);
            let ai_ahead = ai_dtf < player_dtf;
            let to = player_pos - o.rider.pos;
            let dx = to.x * 100.0;
            let dy = -to.z * 100.0;
            let dist = (dx * dx + dy * dy).sqrt();
            let d = if dist > 1.0 {
                let bearing = dy.atan2(dx);
                let path_h = o.port.ai.as_ref().map(|a| a.follow.heading)
                    .unwrap_or_else(|| tricky_game::rider::ground_tick::game_yaw(o.rider.yaw));
                -dist * tricky_game::math::cos(bearing - path_h)
            } else {
                0.0
            };
            let idx = o.gate.min(5);
            let (min, max) = if ai_ahead {
                let base_max = MAX[idx] + off * k;
                let extra = if player_rem_cm < end { player_rem_cm * (1.0 - f) } else { 0.0 };
                (-course_len, base_max + extra)
            } else {
                let base_min = MIN[idx] + off * k;
                let min = if player_rem_cm < end { -course_len } else { base_min };
                (min, course_len)
            };
            let m: f32 = if d < min { ((d - min) / min + 1.0) * 1.1359849 } else if d > max { 2.0487268 / (d - max) } else { 1.0 };
            let m = m.clamp(0.70005476, 1.5022597);
            let step = 0.008446341 * tick.n as f32;
            o.driver.time_scale += (m - o.driver.time_scale).clamp(-step, step);
            if repick { o.driver.skill = if ai_ahead { fast_skill } else { slow_skill }; }
        }
    } else {
        for o in opponents.0.iter_mut() { o.driver.time_scale = 1.0; }
    }
    // which way the course runs where each rider is (pushing, getting up after a fall)
    let dir_at = |line: &[Vec3], i: usize| -> Option<Vec3> {
        if line.len() < 2 { return None; }
        let i = i.min(line.len() - 2);
        let j = (i + 4).min(line.len() - 1);
        Some((line[j] - line[i]).normalize_or_zero()).filter(|d| *d != Vec3::ZERO)
    };
    r.course_dir = dir_at(&race.0.line, race.0.idx);
    r.course_pts = rider::course_points(&race.0.line, race.0.idx, r.pos);
    // resets go back onto the course's AI paths, as the original places riders, from wherever
    // the rider last was on the snow and riding (`Boarder_UpdatePathAhead` 0x118090, row E1b2g7d3b4h2a)
    {
        let player_follow = race.0.ensure_player_follow(r, 1 + opponents.0.len());
        let (paths, ai_paths) = (&race.0.paths, &race.0.ai_paths);
        // what a reset request reads of the race (`Boarder_RequestReset` 0x118f10): the mode, the course, every rider's
        // distance to the finish (+0x374), place (+0x110) and velocity (+0x150) on the race lines
        let mut vels = vec![r.vel];
        vels.extend(opponents.0.iter().map(|o| o.rider.vel));
        let riders: Vec<tricky_game::reset::RaceRider> = race.0.line_riders.iter().zip(&vels).map(|(m, v)| tricky_game::reset::RaceRider {
            to_finish: m.line.place.to_finish,
            place: m.place,
            vel: [v.x * 100.0, -v.z * 100.0, v.y * 100.0, 0.0],
        }).collect();
        let keep = |rr: &mut Rider, me: usize, follow: Option<&tricky_game::aipath::Follow>| {
            rr.reset_ctx = rider::ResetCtx { no_reset: false, mode: race.0.mode as i32, course: race.0.course_no as i32, me, riders: riders.clone() };
            if !ai_paths.is_empty() {
                if let Some(f) = follow {
                    rr.reset_ctx.no_reset = !tricky_game::aiglue::can_reset(ai_paths, f);
                    // in the reset state: where it will place the rider, moved on along its path (row E1b2g7d3b4h)
                    if let Some(s) = rr.reset {
                        if let Some((p, h)) = tricky_game::aiglue::reset_spot(ai_paths, f, s.advance) {
                            (rr.safe, rr.safe_heading, rr.safe_external) = ((p, rider::wrap(h - std::f32::consts::FRAC_PI_2)), Some(h), true);
                        }
                        return;
                    }
                }
            }
            if !rr.grounded || rr.crashed > 0.0 || rr.rail.is_some() { return; }
            // the game's reset place on the rider's path, at the game's heading (row G20c3b5)
            if !ai_paths.is_empty() {
                if let Some((p, h)) = follow.and_then(|f| tricky_game::aiglue::reset_place(ai_paths, f)) {
                    (rr.safe, rr.safe_heading, rr.safe_external) = ((p, rider::wrap(h - std::f32::consts::FRAC_PI_2)), Some(h), true);
                    return;
                }
            }
            if paths.is_empty() { return; }
            if let Some((p, yaw)) = paths.respawn_point(rr.pos) {
                let ground = world.0.ground(p + Vec3::Y * 3.0, 3.0, 20.0).map_or(p.y, |h| h.y);
                (rr.safe, rr.safe_heading) = ((Vec3::new(p.x, ground, p.z), yaw), None);
                rr.safe_external = true;
            }
        };
        keep(r, 0, player_follow.as_ref());
        for (k, o) in opponents.0.iter_mut().enumerate() { let f = o.port.ai.as_ref().map(|a| a.follow); keep(&mut o.rider, k + 1, f.as_ref()); }
    }
    for o in opponents.0.iter_mut() {
        o.rider.course_dir = if o.driver.route.is_empty() { dir_at(&race.0.line, o.driver.idx) } else { dir_at(&o.driver.route, o.driver.idx) };
        o.rider.course_pts = if o.driver.route.is_empty() { rider::course_points(&race.0.line, o.driver.idx, o.rider.pos) } else { rider::course_points(&o.driver.route, o.driver.idx, o.rider.pos) };
    }
    // TRICKY_CRASHAT=s: the player wipes out s seconds into the race (for checks)
    if let Some(at) = std::env::var("TRICKY_CRASHAT").ok().and_then(|v| v.parse::<f32>().ok()) {
        if race.0.state == RaceState::Running && race.0.time >= at && race.0.time - tick.dt() < at && r.crashed <= 0.0 { r.force_wipe(); }
    }
    // the game's tick: the race counts 60 a second (race+0x18, docs/checking.md F4b1) and every boarder moves
    // dt = timescale/60 a tick (boarder+0x12c; the player's is 1, the AI's `o.driver.time_scale`). Whole ticks
    // only, the frame time left over carried to the next frame; a hitch runs at most 0.1 s of ticks (`GameTick`).
    let mut tut_edges_once = if is_tutorial && playing && tutorial.active {
        tutorial::TutorialHost::menu_edges_from_input(&keys, first_pad.map(|(_, p)| p), tutorial.lesson.menu_level)
    } else {
        0
    };
    for _ in 0..tick.n {
        lerp.mark(r);
        for o in opponents.0.iter_mut() { o.draw.mark(&o.rider); }
        let dt = TICK;
        if is_tutorial && playing && tutorial.active {
            let edges = std::mem::take(&mut tut_edges_once);
            let tact = tutorial.tick(edges, !r.last_trick.is_empty(), false, &mut tricky_game::rand::rand_fx);
            if tact.pad_swap.is_some() {
                r.pad_tables = tutorial.active_pad_tables();
            }
            if tact.reset_scene || tact.restart_rider {
                let at = r.spawn;
                r.respawn(at);
                r.sc = tricky_game::rider::new_score();
                r.score = 0;
                r.last_trick.clear();
                race.0.restart();
            }
            if let Some((boost, uber)) = tact.set_speed {
                r.boost = boost;
                r.uber_timer = uber;
            }
            if tact.clear_trick_text {
                r.last_trick.clear();
                r.trick_timer = 0.0;
            }
            if tact.race_mode == Some(3) {
                race.0.state = RaceState::Running;
                race.0.countdown = 0.0;
            }
            if tact.rider_finish {
                r.vel = Vec3::new(0.0, r.vel.y.min(0.0), 0.0);
            }
            if tact.exit_to_menu {
                tutorial.exit(r);
                game.screen = ui::Screen::Menu;
                game.lineup = true;
                break;
            }
            if !tutorial.is_riding_attempt() {
                r.vel = Vec3::new(0.0, r.vel.y.min(0.0), 0.0);
                continue;
            }
        }
        // TRICKY_AUTOPLAY: the player's rider drives itself (for screenshots and checks)
        let autoplay = !waiting && std::env::var("TRICKY_AUTOPLAY").is_ok();
        let input = if autoplay {
            let d = auto.get_or_insert_with(|| rider::AiDriver::new(0.0, 1.0));
            d.drive(r, &world.0, &race.0.line, &race.0.course, dt)
        } else { input };
        // the pair records (rider+0x40 + 0x20 × k): `cRaceHandler::Update` 0x113820 → `Race_UpdatePairDistances`
        // 0x115a80 (at 0x11389c, its only call). The race's node (`cAI`, list 7 in `cGame::Init`) updates before the
        // riders' (`cPlayer` and `cComputer`, list 8: `cAI::vf11` 0x110bf8 makes both with 8, at 0x110d28 and 0x110e0c),
        // `Game_UpdateObjectLists` 0x1814c0 going through the lists 0, 1, 2, 3, 5, 6, 7, 8, 4, 10, 11 (0x337c70); so
        // every rider's tick reads the records of where the last tick left them all, and only while the race's
        // handler is `cRaceHandler` (the records hold through the countdown and after the finish; row G5i).
        // STANDIN: `RaceState::Running` for the race's handler being `cRaceHandler`
        let riders = 1 + opponents.0.len();
        if pair_recs.len() != riders { *pair_recs = vec![vec![[0.0f32; 2]; riders]; riders]; }
        if race.0.state == RaceState::Running {
            let at = |v: Vec3| [v.x * 100.0, -v.z * 100.0, v.y * 100.0, 1.0];
            let ps: Vec<[f32; 4]> = std::iter::once(&*r).chain(opponents.0.iter().map(|o| &o.rider)).map(|x| at(x.pos)).collect();
            tricky_game::hit::pair_distances(&ps, pair_recs);
        }
        // the player's (no grudge: `Rivals_StartGrudge` is the computer riders')
        r.seat = rider::RaceSeat { riders, me: 0, pairs: seat_pairs(&pair_recs[0]), ..Default::default() };
        // the start gate: GO launches the riders in it (`Boarder_LaunchFromGate` 0x11a7b0); its states 8, 9 and 7
        // run in the rider's own control tick (row G1r)
        if race.0.state == RaceState::Running { r.launch_from_gate(); }
        // the race's state the sitting start waits for (4, the race)
        r.race_state = race.0.game_state();
        let held = r.held_at_start();
        let input = r.finish_input(input);
        // (pressed for the frame's first tick only; none in the app's own start gate, and none once finished:
        // `Boarder_RequestReset` asks none past the finish, +0x418)
        let allow_reset = !waiting && !held && r.fin.is_none();
        let input = Input { reset: std::mem::take(&mut reset_once) && allow_reset, ..input };
        // Row E10c3 & C11e: drive the player's pad through `Input_ReadDevices` -> `InputRecorder_Playback` ->
        // `Ps2Pad::play` and `BTNMAP<n>.DAT`, or swap in the recorded `PadDevice` during `State::Preview` (`0x14b7c8`).
        if let Some(rec_dev) = tutorial.preview_pad() {
            r.pad_tables = tutorial.active_pad_tables();
            r.set_host_pad(rec_dev, pad_host.active_config());
        } else if !autoplay && !waiting && !held && r.fin.is_none() {
            let rec = padhost::bevy_to_record(&keys, first_pad.map(|(_, p)| p), allow_reset);
            pad_host.step_tick(rec);
            r.set_host_pad(pad_host.pad_dev(), pad_host.active_config());
        } else {
            r.pad_from_host = false;
            r.pad_cfg = pad_host.active_config();
        }
        r.rumble_muted = !playing || waiting;
        let p_reset_adv = r.reset.map(|s| s.advance);
        r.step(&world.0, &rails.0, input, dt);
        tutorial.after_controls();
        if let Some(motors) = pad_host.sync_rumble(&mut r.pad_rumble, first_pad.is_some()) {
            if let Some((gp, _)) = first_pad {
                padhost::PadHost::emit_bevy_rumble(gp, motors, &mut rumble_out);
            }
        }
        if let Some(adv) = p_reset_adv {
            if r.reset.is_none() { race.0.reset_player_follow_placed(adv); }
        }
        r.finish_after(dt);
        if r.apply_pads(&world.0, dt) { race.0.snap_player_follow(r.pos); }
        // (still held after the tick: the tick that pushes off out of the gate or up from sitting keeps its push)
        if held && r.held_at_start() { r.vel = Vec3::new(0.0, r.vel.y.min(0.0), 0.0); }
        if let Some(t) = &race.0.tube { if t.apply(r, race.0.laps_left(0), dt) { race.0.snap_player_follow(r.pos); if let Some(d) = auto.as_mut() { d.reroute(); } } }
        if waiting { r.vel = Vec3::new(0.0, r.vel.y.min(0.0), 0.0); }
        // the game mode the event bits act on (0x32de8c: `courses::Mode` for the app's event)
        race.0.mode = match game.event {
            ui::Event::Race => tricky_game::courses::Mode::CircuitRace,
            ui::Event::ShowOff => tricky_game::courses::Mode::CircuitShowoff,
            ui::Event::FreeRide => tricky_game::courses::Mode::Freeride,
            ui::Event::Tutorial => tricky_game::courses::Mode::Tutorial,
        } as u32;
        let others: Vec<(Vec3, Vec3)> = opponents.0.iter().map(|o| (o.rider.pos, o.rider.vel)).collect();
        race.0.place_scores = std::iter::once(&*r).chain(opponents.0.iter().map(|o| &o.rider)).map(|x| tricky_game::race::PlaceScore::of(&x.sc)).collect();
        race.0.update(r, &others, dt);
        if is_tutorial && (race.0.state == RaceState::Finished || race.0.hooks.contains(&Hook::Finish(0))) {
            tutorial.on_rider_finish();
        }
        if race.0.state != RaceState::Countdown {
            race.0.tick_player_follow(r);
        }
        // what the riders' race-line events said into their scores (row E1b2g7b)
        for h in race.0.hooks.clone() {
            let (k, msg) = match h {
                // `Scoring_MsgMultiplier` 0x155ca0 at a lap line, the laps left before it
                Hook::Lap(k, n) => {
                    let sc = if k == 0 { &mut r.sc } else if let Some(o) = opponents.0.get_mut(k - 1) { &mut o.rider.sc } else { continue };
                    (k, sc.msg_multiplier(n).map(|c| (c, n)))
                }
                // `Scoring_MsgCheckpointTime` 0x155c60 (`Boarder_HitCheckpoint`'s score call)
                Hook::Checkpoint(k, tricky_game::boarder_misc::CheckpointCall::Score(v, late)) => {
                    let (life, kind, value) = tricky_game::grade::checkpoint_time_message(v, late != 0);
                    (k, Some((ScoreCall::Message(life.to_bits(), kind, value, 0), value)))
                }
                _ => continue,
            };
            let Some((ScoreCall::Message(life, kind, value, extra), n)) = msg else { continue };
            let sc = if k == 0 { &mut r.sc } else if let Some(o) = opponents.0.get_mut(k - 1) { &mut o.rider.sc } else { continue };
            sc.push_message(life, kind, value, extra);
            if k != 0 { continue; }
            // HUD messages from `AMERICAN.LOC` (`HUD_DrawPlayerText` 0x1a4f70: 0x115 / 0x116 / 0xe29;
            // `HUD_DrawPlayerSprites` 0x1a2c40: 0xe40 / 0xe59) when the game's HUD is off
            match kind {
                0xd => {
                    let left = n - 1;
                    r.last_trick = game.text.laps_left(left);
                    r.trick_timer = 2.5;
                }
                10 => {
                    // the split (`Boarder_GetTimeGap`, hundredths): time behind the leader, or ahead of second
                    let ahead = value >= 0;
                    let t = value.unsigned_abs() as f32 / 100.0;
                    r.last_trick = format!("{}  {}{}:{:05.2}", game.text.checkpoint(), if ahead { "+" } else { "-" }, (t / 60.0) as u32, t % 60.0);
                    r.trick_timer = 5.0;
                }
                _ => {
                    r.last_trick = game.text.time_bonus(value);
                    r.trick_timer = 2.5;
                }
            }
        }
        // places by distance to the finish (the AI's choice of path depends on it)
        let dtfs: Vec<f32> = (0..=opponents.0.len()).map(|k| race.0.to_finish(k).unwrap_or(f32::MAX)).collect();
        let me_idx = rivals::index(lib.chars.get(lib.player).map_or("", |c| c.name.as_str()));
        let opponents_len = opponents.0.len();
        // what the ported computer riders see of the race (row G4e3): every rider's position and velocity in the
        // game's units (the player first) and the pair records the race's node wrote before the riders' ticks (above)
        let game_v4 = |v: Vec3, w: f32| [v.x * 100.0, -v.z * 100.0, v.y * 100.0, w];
        let seen: Vec<([f32; 4], [f32; 4])> = std::iter::once(&*r).chain(opponents.0.iter().map(|o| &o.rider)).map(|x| (game_v4(x.pos, 1.0), game_v4(x.vel, 0.0))).collect();
        let recs = &*pair_recs;
        let port_ai = !race.0.ai_paths.is_empty() && std::env::var("TRICKY_OLDAI").is_err();
        for (oi, o) in opponents.0.iter_mut().enumerate() {
            if o.grudge.is_none() {
                let them = rivals::index(lib.chars.get(o.character).map_or("", |c| c.name.as_str()));
                // Starting attitude comes from `Rivals_InitPairs` / `Rivals_InitPairsCircuit` (`o.init_attitude`, rows
                // E1b2r1 & C12a) across all heats (which already carries and decays `Circuit_StoreRiderAttitudes`
                // attitudes); falls back to `game.attitude` only when no disc roster was prepared.
                let mut g = if let Some(att) = o.init_attitude {
                    rivals::Grudge::with_attitude(them, me_idx, att as i8)
                } else {
                    let last = if game.round > 0 { game.attitude.get(&them).copied() } else { None };
                    rivals::Grudge::carried(them, me_idx, last)
                };
                // TRICKY_GRUDGE: everyone starts out after the player (for testing)
                if std::env::var("TRICKY_GRUDGE").is_ok() { g.force_level(2); }
                o.grudge = Some(g);
            }
            let place = dtfs.iter().filter(|d| **d < dtfs[oi + 1]).count();
            let ai = if waiting { Input::default() } else {
                o.driver.drive_paths(&mut o.rider, &world.0, &race.0.paths, &race.0.line, &race.0.course, place, dt)
            };
            let ai = if port_ai && !waiting {
                let view = tricky_game::aiglue::RaceView { grudge: o.grudge.as_ref().map(|g| g.of()).unwrap_or_default(), place: place as i32, me: oi as i32 + 1, others: &seen, recs: &recs[oi + 1], tick: (race.0.time * 60.0) as i32, practice: false };
                let skill = o.driver.skill;
                o.port.frame(&mut o.rider, &mut o.driver, &race.0.ai_paths, &race.0.line, skill, dt, &view, &mut || tricky_game::rand::rand_game() as i32);
                o.port.input(&o.rider, &o.driver, ai)
            } else { ai };
            let g = o.grudge.as_mut().unwrap();
            g.tick(race.0.time);
            // a rider with a grudge goes after the player: the ported riders in their own rival mode
            // (`AIComputer_RideAtRival`, row G4e5); `attack` only with TRICKY_OLDAI
            let ai = if !port_ai && !waiting && g.hostile() && race.0.state == RaceState::Running && o.driver.finished.is_none() && game.event == ui::Event::Race {
                attack(ai, &o.rider, r)
            } else { ai };
            // the race around it as its control states read it (`Ride_AITauntCheck` 0x103660, `CruiseControl_LookBack`
            // 0x1033d0): its place in the list, the pair records and its grudge (rider+0x118..+0x128)
            o.rider.seat = rider::RaceSeat { riders: seen.len(), me: oi + 1, pairs: seat_pairs(&recs[oi + 1]), grudge: g.of() };
            // computer riders in the gate: the stick the computer's countdown word leans them by
            let mut ai = ai;
            if race.0.state == RaceState::Countdown && !race.0.intro && o.rider.in_gate() {
                // `AIComputer_ControlsCountdown` 0x138628 (`cComputer::GetControls` 0x1384b8 in state 8) on the race's
                // clock in ticks (+0x14, negative while counting down), its stick as the app's lean keys
                let mut pad = 0u32;
                let (lean, target) = (o.rider.gate_p, o.rider.gate_target);
                tricky_game::aictl::controls_countdown(&mut pad, o.driver.skill, -race.0.countdown * 60.0, lean, target, &mut o.rider.gate_side);
                let y = ((pad << 26) as i32) >> 26;
                ai = Input { tuck: y > 0, brake: y < 0, ..Input::default() };
            }
            if race.0.state == RaceState::Running { o.rider.launch_from_gate(); }
            o.rider.race_state = race.0.game_state();
            let held = o.rider.held_at_start();
            let ai = o.rider.finish_input(ai);
            let o_reset_adv = o.rider.reset.map(|s| s.advance);
            o.rider.step(&world.0, &rails.0, ai, dt * o.driver.time_scale);
            if let Some(adv) = o_reset_adv {
                if o.rider.reset.is_none() {
                    if let Some(a) = o.port.ai.as_mut() {
                        tricky_game::aiglue::advance_reset_follow(&race.0.ai_paths, &mut a.follow, adv);
                    }
                }
            }
            o.rider.finish_after(dt);
            if o.rider.apply_pads(&world.0, dt) { o.driver.reroute(); }
            if held && o.rider.held_at_start() { o.rider.vel = Vec3::new(0.0, o.rider.vel.y.min(0.0), 0.0); }
            if let Some(t) = &race.0.tube { if t.apply(&mut o.rider, race.0.laps_left(oi + 1), dt) { o.driver.reroute(); } }
            if waiting { o.rider.vel = Vec3::new(0.0, o.rider.vel.y.min(0.0), 0.0); }
            else if race.0.state != RaceState::Countdown && o.driver.finished.is_none() {
                // rivals cross the same finish the player does (`Boarder_Finish` from their own event bits)
                if race.0.hooks.contains(&Hook::Finish(oi + 1)) {
                    o.driver.finished = Some(race.0.line_riders[oi + 1].line.finish as f32 / 100.0);
                    let n = opponents_len + 1;
                    o.rider.start_finish(place < n.div_ceil(2));
                }
            }
        }
        if !waiting {
            // `Boarder_UpdatePairDistances` across the full roster (player = slot 0, opponents = slots 1..=N)
            let tick = (race.0.time * 60.0).round() as i32;
            let gp = |v: Vec3| [v.x * 100.0, v.z * 100.0, v.y * 100.0, 1.0];
            let n_all = 1 + opponents.0.len();
            let mut all_pos = Vec::with_capacity(n_all);
            all_pos.push(gp(r.pos));
            for o in &opponents.0 { all_pos.push(gp(o.rider.pos)); }
            let mut pair_recs = vec![vec![[0.0f32; 2]; n_all]; n_all];
            tricky_game::hit::pair_distances(&all_pos, &mut pair_recs);

            // riders shove each other, and anyone can send a marker or crash bag flying
            for i in 0..opponents.0.len() {
                let o = &mut opponents.0[i];
                o.driver.shove_wait -= dt;
                let gap = r.pos - o.rider.pos;
                let flat = Vec3::new(gap.x, 0.0, gap.z);
                let side_on = flat.normalize_or_zero().dot(heading(o.rider.yaw)).abs() < 0.866;
                let close = flat.length() < 2.0 && gap.y.abs() < 1.5 && side_on && r.crashed <= 0.0 && o.rider.crashed <= 0.0 && o.rider.rail.is_none() && race.0.time > 3.0;
                o.driver.beside = if close { o.driver.beside + dt } else { 0.0 };
                // the shove (`AIComputer_FindNearbyRider`, exact): every 6th tick, a rider it holds a grudge
                // against (level 1 or 2) within 2 m and 30-150 degrees off its heading, to that side.
                let ai_shoving = o.rider.anim.as_ref().map_or(o.rider.shove > 0.0, |a| a.clip_type(1) == 0x15);
                let h = heading(o.rider.yaw);
                let side = match o.grudge.as_ref() {
                    Some(g) if r.crashed <= 0.0 && o.rider.crashed <= 0.0 && o.rider.rail.is_none() && race.0.time > 3.0 && game.event == ui::Event::Race =>
                        tricky_game::aicomp::find_nearby_rider(ai_shoving, tick, &pair_recs[i + 1], h.z.atan2(h.x), (i + 1) as i32, n_all as i32, &g.of()),
                    _ => None,
                };
                if let Some(left) = side {
                    // play the rival's real layer-1 shove clip (`Boarder_UpdateLeanAnim` 0x127918) so the shove is visible
                    let shove_dir = if left { -1.0 } else { 1.0 };
                    o.driver.shove_wait = 0.7;
                    o.rider.shove = 0.7;
                    o.rider.shove_side = shove_dir;
                    if let Some(a) = o.rider.anim.as_ref() {
                        a.update_lean_anim(shove_dir, 0.0, o.rider.switch as u32, &mut tricky_game::rand::rand_game);
                    }
                    let push = props::shove_push(&o.rider, r);
                    let was = r.stumbling();
                    if let (true, Some(push)) = (r.shove <= 0.0, push) {
                        r.hit_by = o.rider.slot;
                        let down = r.take_hit(push, false);
                        r.speech.push(tricky_game::rider::RiderSpeech::Shoved);
                        if down { o.rider.add_meter(1.0); }
                        // getting its own back cools the grudge
                        if down || (!was && r.stumbling()) { if let Some(g) = o.grudge.as_mut() { g.got_even(down); } }
                    }
                }
                // `Boarder_RiderCollisions` 0x123fc8 shove hit window (row G1c): while the player's layer-1 clip is
                // a shove (type 0x15, started by `Boarder_UpdateLeanAnim` 0x127918 from right-stick `ShoveSide` /
                // `ShoveFwd` or F) between markers 1 and 2 (`test_flag(1, 1) && !test_flag(2, 1)`), test `hit::shove`
                // against each opponent with the 3-tick per-pair cooldown.
                if shove_cd.len() < opponents.0.len() {
                    shove_cd.resize(opponents.0.len(), 0);
                }
                shove_cd[i] = shove_cd[i].saturating_sub(1);
                let player_shoving = playing
                    && race.0.state == RaceState::Running
                    && r.crashed <= 0.0
                    && r.anim.as_ref().is_some_and(|a| a.clip_type(1) == 0x15 && a.test_flag(1, 1) && !a.test_flag(2, 1));
                let o = &mut opponents.0[i];
                if player_shoving && o.rider.crashed <= 0.0 && shove_cd[i] == 0 {
                    if let Some(push) = props::shove_push(r, &o.rider) {
                        let was = o.rider.stumbling();
                        o.rider.hit_by = r.slot;
                        shove_cd[i] = 4;
                        let down = o.rider.take_hit(push, false);
                        o.rider.speech.push(tricky_game::rider::RiderSpeech::Shoved);
                        let now = race.0.time;
                        if let Some(g) = o.grudge.as_mut() {
                            let grudge = if down { g.hit(30.0, now) } else if !was && o.rider.stumbling() { g.hit(15.0, now) } else { false };
                            if grudge { o.rider.speech.push(tricky_game::rider::RiderSpeech::Grudge { at: 0 }); }
                        }
                        if down {
                            r.knocked_someone();
                            r.last_trick = game.text.knockdown();
                            r.trick_timer = 2.5;
                        }
                    }
                }
                // running into each other: a rider the player knocks about remembers (30 down, 9 off balance)
                let (od, os, pd) = (o.rider.crashed > 0.0, o.rider.stumbling(), r.crashed > 0.0);
                props::bump(r, &mut o.rider);
                if let Some(g) = o.grudge.as_mut() {
                    let grudge = if !od && o.rider.crashed > 0.0 { g.hit(30.0, race.0.time) }
                    else if !os && o.rider.stumbling() { g.hit(9.0, race.0.time) } else { false };
                    if grudge { o.rider.speech.push(tricky_game::rider::RiderSpeech::Grudge { at: 0 }); }
                    if !pd && r.crashed > 0.0 && o.rider.crashed <= 0.0 { g.got_even(true); }
                }
                let (head, tail) = opponents.0.split_at_mut(i + 1);
                for other in tail { props::bump(&mut head[i].rider, &mut other.rider); }
            }
            let mut thrown: Vec<(usize, Vec3)> = Vec::new();
            // the course's knockables (row E8c3): the riders kicked them in their ground ticks; their frames
            world.0.tick_knockables(dt);
            // delayed op-13 out-of-bounds resets (e.g. Alaska's 0.5 s `op 4` wait -> `op 13`, row E1b2g7d3b4h2b)
            r.apply_script_reset(&world.0);
            for o in opponents.0.iter_mut() { o.rider.apply_script_reset(&world.0); }
            let knocks = world.0.take_knocks();
            for p in props.0.iter_mut() {
                if world.0.course.is_some() && p.kind == props::Kind::Knock {
                    if let Some((at, q)) = world.0.knockable(p.inst) { (p.pos, p.rot) = (at, q); }
                    if let Some(&(_, s)) = knocks.iter().find(|k| k.0 == p.inst) { p.knock = Some(s); }
                    continue;
                }
                p.hit_by(r);
                if let Some(pieces) = p.touched_by(r) { thrown.extend(pieces.into_iter().map(|i| (i, r.vel))); }
                for o in opponents.0.iter_mut() {
                    p.hit_by(&mut o.rider);
                    if let Some(pieces) = p.touched_by(&mut o.rider) { thrown.extend(pieces.into_iter().map(|i| (i, o.rider.vel))); }
                }
                p.step(&world.0, dt);
            }
            props::throw_all(&mut props.0, &thrown);
        }
    }
    lerp.alpha = tick.alpha;
    for o in opponents.0.iter_mut() { o.draw.alpha = lerp.alpha; }
    // across the line or show-off clock out (`cRaceHandler::Update` 0x113820): the heat is over;
    // over the line the rider brakes to a stop and reacts; the results come once it has stood
    // there (4 s after the line, as cRaceHandler_Update waits for Boarder_IsFinishedAndStopped).
    // Show-off win is any medal (`Circuit_GetMedal` 0x16baa8 < 3, row C13).
    if race.0.state == RaceState::Finished && rider.0.fin.is_none() {
        let n = opponents.0.len() + 1;
        let place = opponents.0.iter().filter(|o| o.driver.finished.is_some_and(|t| t < race.0.time)).count();
        let win = if game.event == ui::Event::ShowOff {
            tricky_game::courses::medal(rider.0.score as i32, race.0.course_no) < 3
        } else {
            place < n.div_ceil(2)
        };
        rider.0.start_finish(win);
    }
    // TRICKY_POST=win|lose|rival: jump straight to the end of the race (to look at the post-race scenes)
    if let Ok(p) = std::env::var("TRICKY_POST") {
        if race.0.state == RaceState::Countdown && game.screen == ui::Screen::Playing {
            race.0.state = RaceState::Finished;
            race.0.time = 100.0;
            rider.0.fin = Some((2, 5.0, p != "lose"));
            if p == "rival" { if let Some(o) = opponents.0.first_mut() { o.grudge.get_or_insert_with(|| rivals::Grudge::new(0, 0)).force_level(2); } }
        }
    }
    let stopped = rider.0.finished_and_stopped() || std::env::var("TRICKY_SIM").is_ok();
    let quiet = std::env::var("TRICKY_INTRO").is_err() && (std::env::var("TRICKY_SIM").is_ok() || std::env::var("TRICKY_NOINTRO").is_ok() || std::env::var("TRICKY_SHOT").is_ok());
    if playing && stopped && race.0.state == RaceState::Finished && race.0.post == 0 {
        // how each rider now feels about the player, for the next heat (`Circuit_StoreRiderAttitudes` 0x16c228, row C12a)
        if game.event == ui::Event::Race {
            if game.round == 0 { game.attitude.clear(); }
            let n = (1 + opponents.0.len()).min(6);
            let p_gate = roster.player_gate.min(n.saturating_sub(1));
            let opp_gates: Vec<usize> = (0..n).filter(|&g| g != p_gate).collect();
            let mut atts_by_gate = [None; 6];
            for (oi, o) in opponents.0.iter().enumerate() {
                if let Some(g) = &o.grudge {
                    let settled = g.settled();
                    game.attitude.insert(rivals::index(lib.chars.get(o.character).map_or("", |c| c.name.as_str())), settled);
                    if let Some(&og) = opp_gates.get(oi) {
                        atts_by_gate[og] = Some(settled.clamp(0.0, 100.0) as i8);
                    }
                }
            }
            career.store_circuit_attitudes(&atts_by_gate);
        }
        // the post-race scenes (`cEndRaceHandler::Enter` 0x113e10, row G11e): a rival who has it in for the
        // player has a word first, then the win/lose scene at the finish area.
        match race.0.cml.clone() {
            Some(_) if !quiet && race.0.finish_area.is_some() && game.event != ui::Event::FreeRide && roster.scenes.race_scene.has_selection => {
                let n = (1 + opponents.0.len()).min(6);
                let p_gate = roster.player_gate.min(n.saturating_sub(1));
                let mut counts = [[0i32; 6]; 6];
                let mut places = [0i32; 6];
                let mut times = [0i32; 6];
                let mut scores = [0i32; 6];
                // Career roster indices for non-human opponents match `prepare_lineup` order (0..n skipping p_gate).
                let opp_gates: Vec<usize> = (0..n).filter(|&i| i != p_gate).collect();
                for (oi, &og) in opp_gates.iter().enumerate() {
                    if let Some(o) = opponents.0.get(oi) {
                        counts[og][p_gate] = o.grudge.as_ref().map_or(0, |g| g.score());
                        times[og] = (o.driver.finished.unwrap_or(race.0.time) * 100.0) as i32;
                        scores[og] = o.rider.score as i32;
                    }
                }
                let force_post = std::env::var("TRICKY_POST").ok();
                if force_post.as_deref() == Some("rival") {
                    if let Some(&og) = opp_gates.first() {
                        counts[og][p_gate] = counts[og][p_gate].max(4);
                    }
                }
                let win = rider.0.fin.is_some_and(|f| f.2);
                let me_name = lib.chars.get(lib.player).map(|c| proper(&c.name)).unwrap_or_else(|| "Rider".into());
                let st = standings(&race.0, &opponents.0, &lib, &me_name);
                let p_place = match force_post.as_deref() {
                    Some("win") | Some("rival") => 0,
                    Some("lose") => n.saturating_sub(1) as i32,
                    _ => st.iter().position(|t| t.2).map_or(if win { 0 } else { n.saturating_sub(1) }, |p| p) as i32,
                };
                places[p_gate] = p_place;
                times[p_gate] = (race.0.time * 100.0) as i32;
                scores[p_gate] = rider.0.score as i32;
                roster.scenes.enter_end_race(&mut career.0, counts, places, times, scores);
                race.0.cast = None;
                race.0.post_scripts.clear();
                race.0.post = 1;
            }
            Some(cml) if !quiet && race.0.finish_area.is_some() && !matches!(game.event, ui::Event::FreeRide | ui::Event::Tutorial) => {
                // STANDIN: fallback post-race selection when `TRICKY_DISC` is absent (no `/SLUS_203.26` for `EndRace`).
                let me = rivals::index(lib.chars.get(lib.player).map_or("", |c| c.name.as_str()));
                let rival = opponents.0.iter().enumerate()
                    .filter_map(|(i, o)| o.grudge.as_ref().filter(|g| g.score() > 2).map(|g| (g.score(), i)))
                    .max_by_key(|a| a.0)
                    .map(|(_, i)| (rivals::index(lib.chars.get(opponents.0[i].character).map_or("", |c| c.name.as_str())), i + 1));
                let win = rider.0.fin.is_some_and(|f| f.2);
                let (scripts, cast) = intro::plan_post(&cml, me, win, rival, 1 + opponents.0.len(), &mut fx_pick);
                race.0.post_scripts = scripts;
                race.0.cast = Some(cast);
                race.0.post = 1;
            }
            _ => race.0.post = 3,
        }
    }
    if playing && stopped && race.0.state == RaceState::Finished && race.0.post == 3 && !matches!(game.event, ui::Event::FreeRide | ui::Event::Tutorial) {
        let me = lib.chars.get(lib.player).map(|c| proper(&c.name)).unwrap_or_else(|| "Rider".into());
        game.finish(standings(&race.0, &opponents.0, &lib, &me));
    }
    // TRICKY_FORCE=grab,flip holds the player in mid-air in a given state (for close-up checks)
    if let Ok(f) = std::env::var("TRICKY_FORCE") {
        let v: Vec<f32> = f.split(',').filter_map(|x| x.parse().ok()).collect();
        let r = &mut rider.0;
        r.pos = r.spawn.0 + Vec3::Y * 1.6;
        r.vel = Vec3::ZERO;
        r.grounded = false;
        r.air_time = 1.0;
        r.grab = v.first().copied().unwrap_or(0.0) as u8;
        r.flip = v.get(1).copied().unwrap_or(0.0);
        r.crashed = v.get(2).copied().unwrap_or(0.0);
        if let Some(u) = v.get(3) { if *u > 0.0 { r.uber = *u; r.uber_id = 0; } }
        if let Some(sp) = v.get(5) { r.spin = *sp; }
        if let Some(t) = v.get(4).filter(|t| **t > -900.0) { r.rail = Some((0, 3.0, 0.0)); r.rail_twist = t.to_radians(); r.yaw = r.spawn.1 - r.rail_twist; r.normal = Vec3::Y; }
        race.0.state = RaceState::Running;
        race.0.time = 10.0;
    }
}

/// Attach live `AnimHost` (`AnimCtl` + `PoseBlend`, rows G5d1–G5d3) and `.afl` clip markers (row E8t) to the
/// player and all opponents when `TRICKY_DISC` was loaded into `CharLib`.
fn attach_rider_anims(lib: &CharLib, rider: &mut Rider, opponents: &mut Opponents, game: &ui::Game) {
    if let Some(bank) = &lib.clip_markers {
        rider.attach_clip_markers(bank.clone());
        for o in &mut opponents.0 {
            o.rider.attach_clip_markers(bank.clone());
        }
    }
    let Some((elf, disc_path)) = lib.disc_elf.as_ref() else { return };
    let Ok(disc) = tricky_data::disc::Disc::open(disc_path) else { return };
    let mut files = tricky_data::big::Files::new(disc);
    if files.mount_game_archives().is_err() { return; }

    let mut lineup: Vec<(usize, usize, bool, f32)> = Vec::with_capacity(1 + opponents.0.len());
    lineup.push((lib.player, game.board.min(11), true, rider.stats.scale));
    for o in &opponents.0 {
        lineup.push((o.character, o.board.min(11), false, o.rider.stats.scale));
    }
    let roster: Vec<tricky_game::animhost::RosterEntry> = lineup.iter().filter_map(|&(ch_idx, brd, human, _)| {
        let entry = lib.chars.get(ch_idx)?;
        let info = &trickdata::BOARDS[entry.data][brd.min(11)];
        Some(tricky_game::animhost::RosterEntry { character: entry.data as u32, board_class: info.kind as u32, load_uber: human })
    }).collect();
    let Ok(mut host) = tricky_game::animhost::AnimHost::from_disc(elf, &mut files, &roster) else { return };

    let mut slots: Vec<Option<usize>> = Vec::with_capacity(lineup.len());
    for &(ch_idx, brd, _, scale) in &lineup {
        let Some(entry) = lib.chars.get(ch_idx) else { slots.push(None); continue };
        let info = &trickdata::BOARDS[entry.data][brd.min(11)];
        // `BdrLoad_BuildSkin` 0x201138 (0x2012c0): the board's part from the table at 0x341998 by the natural
        // stance (stats+0x40, ×3) and the class (stats+0x44)
        let shape = (info.kind as usize).min(2) * 2 + trickdata::RIDERS[entry.data].goofy as usize;
        let board_model = lib.shapes.get(shape).and_then(|s| s.as_ref()).or(lib.board.as_ref());
        let body_bones = entry.model.slot_raw_bones(0);
        let board_bones = board_model.map_or_else(Vec::new, |b| b.slot_raw_bones(1));
        if body_bones.is_empty() || board_bones.is_empty() {
            slots.push(None);
            continue;
        }
        let s = host.add_rider(entry.data as u32, info.kind as u32, scale, &[(0, &body_bones), (1, &board_bones)]);
        if let Some(b) = board_model {
            if !b.ik_points.is_empty() {
                host.set_board_ik_points(s, &b.ik_points);
            }
        }
        for &(morph_slot, morph_count) in &entry.model.morph_slots {
            host.add_morph_part(s, morph_slot as i32, morph_count);
        }
        slots.push(Some(s));
    }
    let shared = std::sync::Arc::new(std::sync::Mutex::new(host));
    if let Some(Some(s)) = slots.first() {
        rider.attach_anim(tricky_game::animhost::RiderAnim::new(shared.clone(), *s));
    }
    for (o, s) in opponents.0.iter_mut().zip(slots.iter().skip(1)) {
        if let Some(s) = s {
            o.rider.attach_anim(tricky_game::animhost::RiderAnim::new(shared.clone(), *s));
        }
    }
}

/// Keep exactly one body per rider, of the right character.
fn sync_visuals(
    mut commands: Commands, lib: Res<CharLib>, mut rider: ResMut<RiderRes>, mut opponents: ResMut<Opponents>, game: Res<ui::Game>,
    existing: Query<(Entity, &RiderVisual)>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if lib.chars.is_empty() { return; }
    // (who, which rider, which of that rider's boards, which outfit)
    let player_outfit = (game.flow.choices.outfit[0] as usize).min(5);
    let mut want: Vec<(Who, usize, usize, usize)> = vec![(Who::Player, lib.player, game.board.min(11), player_outfit)];
    want.extend(opponents.0.iter().enumerate().map(|(i, o)| (Who::Ai(i), o.character, o.board.min(11), o.outfit.min(5))));
    let mut have: Vec<(Who, usize, usize, usize)> = existing.iter().map(|(_, v)| (v.who, v.character, v.board, v.outfit)).collect();
    let key = |w: &(Who, usize, usize, usize)| (match w.0 { Who::Player => 0, Who::Ai(i) => i + 1 }, w.1, w.2, w.3);
    want.sort_by_key(key);
    have.sort_by_key(key);
    let need_anims = lib.disc_elf.is_some() && (rider.0.anim.is_none() || opponents.0.iter().any(|o| o.rider.anim.is_none()));
    if want == have {
        if need_anims {
            attach_rider_anims(&lib, &mut rider.0, &mut opponents, &game);
        }
        return;
    }
    for (e, _) in &existing { commands.entity(e).despawn(); }
    for (who, character, board, outfit) in want { spawn_visual(&mut commands, who, character, board, outfit, &lib, &mut meshes, &mut materials); }
    attach_rider_anims(&lib, &mut rider.0, &mut opponents, &game);
}

/// The characters' folder (riders, boards, and global textures such as the crowd's).
fn chars_dir(level_dir: &Path) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    // also by name: with the disc the level's folder need not exist, and `../..` does not resolve then (row E3a7)
    let beside = level_dir.parent().and_then(Path::parent).map_or_else(|| PathBuf::from("chars"), |p| p.join("chars"));
    [level_dir.join("../../chars"), beside, exe.join("../chars"), exe.join("chars"), PathBuf::from("chars")]
        .into_iter().find(|d| d.join("board.json").exists() || d.join("mac/model.json").exists())
}

fn load_chars(level_dir: &Path, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) -> CharLib {
    // the player's disc (TRICKY_DISC: an image or a drive, rows E2-E2b): the models come from it (row E4a)
    let mut disc_elf: Option<(Vec<u8>, String)> = None;
    let mut disc = std::env::var("TRICKY_DISC").ok().and_then(|p| {
        let mut raw = tricky_data::disc::Disc::open(&p).map_err(|e| eprintln!("disc {p}: {e}")).ok()?;
        if let Ok(Some(elf)) = raw.read_path("/SLUS_203.26") {
            disc_elf = Some((elf, p.clone()));
        }
        let mut f = tricky_data::big::Files::new(raw);
        f.mount_game_archives().map_err(|e| eprintln!("disc {p}: {e}")).ok()?;
        println!("models, animations and textures from the disc {p}");
        Some(f)
    });
    // with the disc the exported characters' folder is only a fallback: without it the riders still come from the disc
    let Some(dir) = chars_dir(level_dir).or_else(|| disc.is_some().then(|| PathBuf::from("chars"))) else { return CharLib::default() };
    let board = disc.as_mut().and_then(|f| CharModel::board_from_disc(f, None).map_err(|e| eprintln!("{e}")).ok());
    let mut lib = CharLib { board: board.or_else(|| CharModel::load(&dir.join("board.json")).ok()), dir: dir.clone(), disc_elf, ..default() };
    lib.shapes = [("bx", "Bx"), ("bx_goofy", "BxGoofy"), ("fr", "Fr"), ("fr_goofy", "FrGoofy"), ("al", "Al"), ("al_goofy", "AlGoofy")].iter()
        .map(|(n, part)| disc.as_mut().and_then(|f| CharModel::board_from_disc(f, Some(part)).map_err(|e| eprintln!("{e}")).ok())
            .or_else(|| CharModel::load(&dir.join(format!("board_{n}.json"))).ok()))
        .collect();
    // the disc's riders (`mpf::names::RIDERS`), else the exported folders
    let mut dirs: Vec<PathBuf> = if disc.is_some() {
        tricky_data::mpf::names::RIDERS.iter().map(|n| dir.join(n)).collect()
    } else {
        std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("model.json").exists()).collect()
    };
    dirs.sort();
    for d in dirs {
        let name = d.file_name().unwrap().to_string_lossy().to_string();
        let from_disc = disc.as_mut().and_then(|f| CharModel::rider_from_disc(f, &name).map_err(|e| eprintln!("{e}")).ok());
        let Some(model) = from_disc.or_else(|| CharModel::load(&d.join("model.json")).ok()) else { continue };
        // a texture from the disc (row E4c / X1a), else the exported PNG
        let disc_tex = |disc: &mut Option<tricky_data::big::Files>, tex: &str, outfit: u8, board: u8| -> Option<image::RgbaImage> {
            let files = disc.as_mut()?;
            let rider = tricky_data::mpf::names::RIDERS.iter().find(|r| r.eq_ignore_ascii_case(&name))?;
            let path = tricky_data::ssh::rider_texture_path(rider, tex, outfit, board)?;
            let img = tricky_data::ssh::load_image(files, &path).map_err(|e| eprintln!("{e}")).ok()?;
            // modulated: the skinned draw's vertex colour carries the rest (row G8t)
            image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.rgba_modulated())
        };
        let mut mats = HashMap::new();
        for tex_name in model.parts.iter().map(|p| p.texture.as_str()).chain(["bord"]) {
            let file = d.join(format!("{tex_name}.png"));
            let tex = disc_tex(&mut disc, tex_name, 1, 1).or_else(|| image::open(&file).ok().map(|i| modulated_range(i.to_rgba8()))).map(|i| images.add(make_image(i, true, true)));
            mats.insert(tex_name.to_string(), materials.add(StandardMaterial {
                base_color_texture: tex, unlit: true, cull_mode: None, double_sided: true, ..default()
            }));
        }
        // outfits 1..=6 (`{r}{o}_suit.ssh` and `{r}{o}_boot.ssh`, row X1a; outfit 1 reuses `mats`)
        let outfits: Vec<HashMap<String, Handle<StandardMaterial>>> = (1u8..=6).map(|o| {
            let mut m = HashMap::new();
            if o == 1 || name.eq_ignore_ascii_case("zz_mmm") {
                return m;
            }
            for tex_name in ["suit", "boot"] {
                if let Some(i) = disc_tex(&mut disc, tex_name, o, 1) {
                    m.insert(tex_name.to_string(), materials.add(StandardMaterial {
                        base_color_texture: Some(images.add(make_image(i, true, true))), unlit: true, cull_mode: None, double_sided: true, ..default()
                    }));
                }
            }
            m
        }).collect();
        let ubers = [("bx", "uber.json"), ("fr", "uber_fr.json"), ("ex", "uber_ex.json")].map(|(kind, f)| {
            // from the disc (row E4b), else the exported clips
            disc.as_mut().and_then(|files| AnimSet::uber_from_disc(files, kind, &name).map_err(|e| eprintln!("{e}")).ok())
                .or_else(|| AnimSet::load(&d.join(f)).ok()).filter(|a| a.len() > 0)
        });
        // bord1.png .. bord12.png, the rider's twelve boards (the plain bord.png if they are missing)
        let boards = (1..=12).map(|n| match disc_tex(&mut disc, "bord", 1, n).or_else(|| image::open(d.join(format!("bord{n}.png"))).ok().map(|i| modulated_range(i.to_rgba8()))) {
            Some(i) => materials.add(StandardMaterial { base_color_texture: Some(images.add(make_image(i, true, true))), unlit: true, cull_mode: None, double_sided: true, ..default() }),
            None => mats.get("bord").cloned().unwrap_or_default(),
        }).collect();
        let data = trickdata::RIDERS.iter().position(|r| r.name.eq_ignore_ascii_case(&name)).unwrap_or(0);
        lib.chars.push(CharEntry { name, model, mats, outfits, ubers, boards, data });
    }
    lib.player = lib.chars.iter().position(|c| c.name == "mac").unwrap_or(0);
    // the clips from the disc (row E4b), else the exported ones
    let mut set = |file: &str, json: &str| disc.as_mut().and_then(|f| AnimSet::afl_from_disc(f, file).map_err(|e| eprintln!("{e}")).ok())
        .or_else(|| AnimSet::load(&dir.join(json)).ok()).filter(|a| a.len() > 0);
    lib.anims = set("bxanim", "anims/bx.json");
    lib.fr = set("franim", "anims/fr.json");
    lib.ex = set("exanim", "anims/ex.json");
    lib.cm = set("cmanim", "anims/cm.json");
    lib.scenes = disc.as_mut().and_then(|f| AnimSet::scenes_from_disc(f).map_err(|e| eprintln!("{e}")).ok());
    if lib.scenes.is_none() {
        lib.scenes = AnimSet::load(&dir.join("anims/scenes.json")).ok().filter(|a| a.len() > 0);
        // the post-race scenes' clips (win, lose, rivals), extracted into finish.json
        if let Ok(f) = AnimSet::load(&dir.join("anims/finish.json")) {
            match lib.scenes.as_mut() { Some(s) => s.merge(f), None => lib.scenes = Some(f) }
        }
    }
    let mut marker_bank = tricky_data::afl::ClipMarkerBank::new();
    for set in [&lib.anims, &lib.fr, &lib.ex, &lib.cm].into_iter().flatten() {
        set.export_markers(&mut marker_bank);
    }
    for c in &lib.chars {
        for set in c.ubers.iter().flatten() {
            set.export_markers(&mut marker_bank);
        }
    }
    if !marker_bank.is_empty() {
        lib.clip_markers = Some(std::sync::Arc::new(marker_bank));
    }
    println!("animations: {}", lib.anims.as_ref().map_or(0, |a| a.len()));
    println!("characters: {}", lib.chars.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "));
    lib
}

/// `BoarderRender_Draw` 0x1364d0 fade visibility & blend mode from `rider+0x448` (`Rider::fade.0`, row E1b2g7d3b4h2a):
/// skipped at `0.0` (`0x136520`), alpha-blended below `0.95` (`0x3f733333` at `0x1367c4`), opaque from `0.95` up.
fn rider_fade_mode(fade: f32) -> (Visibility, AlphaMode, f32) {
    if fade <= 0.0 {
        (Visibility::Hidden, AlphaMode::Blend, 0.0)
    } else if fade < f32::from_bits(0x3f73_3333) {
        (Visibility::Inherited, AlphaMode::Blend, fade)
    } else {
        (Visibility::Inherited, AlphaMode::Opaque, 1.0)
    }
}

fn spawn_visual(commands: &mut Commands, who: Who, character: usize, board: usize, outfit: usize, lib: &CharLib, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Entity {
    let entry = &lib.chars[character];
    // the board's shape goes with its kind (and the rider's stance), its graphic with its number
    let info = &trickdata::BOARDS[entry.data][board.min(11)];
    // the goofy shapes for a goofy rider (`BdrLoad_BuildSkin` 0x201138, 0x2012c0: by stats+0x40 and +0x44)
    let shape = (info.kind as usize).min(2) * 2 + trickdata::RIDERS[entry.data].goofy as usize;
    let board_model = lib.shapes.get(shape).and_then(|s| s.as_ref()).or(lib.board.as_ref());
    let mut root = commands.spawn((Name::new(format!("Rider {}", entry.name)), RiderVisual { who, character, board, outfit, shape, pose: Pose::default(), roll: 0.0, base: Quat::IDENTITY, anim: AnimState::default() },
        Transform::default(), Visibility::default()));
    if who == Who::Player { root.insert(RiderModel); }
    root.with_children(|p| {
        let mut piece = |verts: &[character::Vert], mat: Option<&Handle<StandardMaterial>>, part: usize, board: bool| {
            let n = verts.len();
            let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n])
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n])
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, verts.iter().map(|v| [v.uv.x, v.uv.y]).collect::<Vec<_>>())
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; n]);
            // Per-rider material clone (sharing the same `Handle<Image>` textures) so `rider+0x448` fade is per rider.
            if let Some(mat) = mat.and_then(|h| materials.get(h).cloned()).map(|m| materials.add(m)) {
                p.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat), BodyPart { part, board }, bevy::render::view::NoFrustumCulling));
            }
        };
        let outfit_mats = entry.outfits.get(outfit.min(5));
        for (i, part) in entry.model.parts.iter().enumerate() {
            let mat = outfit_mats.and_then(|m| m.get(&part.texture)).or_else(|| entry.mats.get(&part.texture));
            piece(&part.verts, mat, i, false);
        }
        if let Some(model) = board_model {
            for (i, part) in model.parts.iter().enumerate() { piece(&part.verts, entry.boards.get(board).or(entry.mats.get("bord")), i, true); }
        }
    });
    root.id()
}

/// Move every rider's body to its rider, pose it, and re-skin the meshes.
fn animate_visuals(
    time: Res<SmoothDt>, rider: Res<RiderRes>, opponents: Res<Opponents>, lib: Res<CharLib>, race: Res<RaceRes>, game: Res<ui::Game>,
    mut roots: Query<(&mut RiderVisual, &mut Transform, &mut Visibility, &Children)>,
    parts: Query<(&BodyPart, &Mesh3d, &MeshMaterial3d<StandardMaterial>)>, mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut scratch: Local<(Vec<[f32; 3]>, Vec<[f32; 3]>)>, mut lights: ResMut<riderlight::Lights>, spray: Res<spray::Spray>,
    mut sets: ResMut<riderlight::Sets>,
) {
    // paused: hold every body as it is
    if game.screen == ui::Screen::Paused { return; }
    // STANDIN: the body is posed once a frame, eased by the frame's time, for the boarder's animation state machine
    // on the game's tick (G5). Drawing only: nothing the game runs reads it (row E1a3), so it stays smooth between
    // ticks without a second copy to draw between
    let dt = time.dt;
    for (mut vis, mut tf, mut vis_flag, children) in &mut roots {
        let (r, draw): (&Rider, &DrawLerp) = match vis.who { Who::Player => (&rider.0, &rider.1), Who::Ai(i) => match opponents.0.get(i) { Some(o) => (&o.rider, &o.draw), None => continue } };
        let (want_vis, alpha_mode, fade_alpha) = rider_fade_mode(r.fade.0);
        if *vis_flag != want_vis { *vis_flag = want_vis; }
        if want_vis == Visibility::Hidden { continue; }
        let Some(entry) = lib.chars.get(vis.character) else { continue };
        let (drawn, h) = (draw.at(r.pos), heading(draw.yaw(r.yaw)));
        // the game's own `AnimCtl_BlendPose` / `Boarder_UpdatePose` (rows G5d3–G5d5, E11m) when disc animations are
        // live, including pre-/post-race scene clips (`clip_type(0) == 13`, `ctl == SCRIPTED`).
        let board_model = lib.shapes.get(vis.shape).and_then(|s| s.as_ref()).or(lib.board.as_ref());
        let pose_snap = r.anim.as_ref().and_then(|a| a.pose_snapshot());
        // posed by the game's `Boarder_UpdatePose` 0x129628 the bones are relative to its own frame (the attitude
        // rider+0x170 it starts from, `board_frame_raw`), and already hold the slope, the lean, the spin and the
        // flip: the body is drawn in that frame alone.
        if let Some(snap) = pose_snap.as_ref() {
            if let Some((rot, off)) = DrawLerp::frame_of(r, snap) {
                let (rot, off) = draw.frame(rot, off);
                tf.rotation = rot;
                tf.translation = drawn + off;
            }
        } else {
            // Non-disc fallback body transform and pose easing
            let on_snow = r.grounded || r.air_time < 0.15 || r.rail.is_some();
            let up = if on_snow { r.normal } else { Vec3::Y };
            let fwd = (h - up * h.dot(up)).normalize_or(h);
            let k = |rate: f32| 1.0 - (-rate * dt).exp();
            let want_roll = if r.grounded { -r.input.steer * 0.32 * (r.vel.length() / 12.0).min(1.0) } else { 0.0 };
            vis.roll += (want_roll - vis.roll) * k(8.0);
            let base = match r.wipe.as_ref().filter(|_| r.crashed > 0.0) { Some(w) => w.q, None => Transform::from_translation(drawn).looking_to(fwd, up).rotation * Quat::from_rotation_z(vis.roll) };
            tf.translation = drawn + tricky_game::rider::ground_tick::port_dir(r.up) * (r.body_height * 0.01);
            vis.base = vis.base.slerp(base, k(14.0));
            let flip = Quat::from_rotation_x(-r.flip);
            tf.rotation = vis.base * flip;
            if r.flip != 0.0 { tf.translation += vis.base * (Vec3::Y * 0.9 - flip * Vec3::Y * 0.9); }
            let want = Pose {
                crouch: if r.crashed > 0.0 { 1.0 } else if r.charge > 0.0 { 0.55 + 0.45 * r.charge } else if r.flip != 0.0 { 0.85 }
                    else if r.input.tuck || r.boosting { 0.7 } else if r.input.brake { 0.1 } else { 0.3 },
                air: if on_snow { 0.0 } else { 1.0 },
                lean: r.input.steer,
                trick: if r.grab != 0 { 1.0 } else { 0.0 }, trick_id: if r.grab != 0 { r.grab } else { vis.pose.trick_id },
            };
            vis.pose.crouch += (want.crouch - vis.pose.crouch) * k(9.0);
            vis.pose.air += (want.air - vis.pose.air) * k(7.0);
            vis.pose.lean += (want.lean - vis.pose.lean) * k(8.0);
            vis.pose.trick += (want.trick - vis.pose.trick) * k(12.0);
            vis.pose.trick_id = want.trick_id;
        }
        // the box centre rider+0x4ad0 as `Boarder_UpdatePose` 0x129628 leaves it (the frame moved to the pivot bone):
        // where `BoarderRender_UpdateLighting` 0x135eb8 takes the lights (row G8v)
        let centre: Option<[f32; 3]> = pose_snap.as_ref().map(|s| [s.board_frame[3][0], s.board_frame[3][1], s.board_frame[3][2]]);
        let blended = if pose_snap.is_none() {
            r.anim.as_ref().and_then(|a| Some((a.read_pose(0)?, a.read_pose(1)?)))
        } else {
            None
        };
        let (use_anim_space, use_vertex_mirror, mats, lift, board_mats) = if let Some(snap) = pose_snap {
            // Full `Boarder_UpdatePose` 0x129628 + `Boarder_BuildBoneMatrices` 0x2083f8 (2-bone leg IK onto board
            // bindings + foot binding orientations + `RiderSkin_Bind` scaled `inv_bind`, row G5d4).
            let b_mats = entry.model.skin_bone_matrices(&snap.body_local_mats, r.stats.scale);
            let brd_mats = match board_model {
                Some(b) => b.skin_bone_matrices(&[snap.board_local_mat], r.stats.scale),
                None => vec![Mat4::IDENTITY],
            };
            (true, false, b_mats, 0.0, brd_mats)
        } else if let Some((body_p, board_p)) = blended {
            let b_mats = entry.model.skin_pose(&body_p.trans, &body_p.rot);
            let brd_mats = match (board_model, board_p.trans.first(), board_p.rot.first()) {
                (Some(b), Some(&t), Some(&rot)) => b.skin_board_pose(t, rot),
                _ => vec![Mat4::IDENTITY],
            };
            // `PoseBlend_BlendSkeleton` 0x202b00 already applies real `.mpf` stance mirroring on the bones.
            (true, false, b_mats, 0.0, brd_mats)
        } else {
            let on_snow = r.grounded || r.air_time < 0.15 || r.rail.is_some();
            let mirror = r.switch && r.crashed <= 0.0;
            let gate = match race.0.state {
                RaceState::Countdown => Some(r.gate_p * 30.0),
                RaceState::Running if r.ctl == tricky_game::rider::control_tick::GATE_LAUNCH => Some(r.gate_p * 30.0),
                _ => None,
            };
            let finished = r.fin.is_some_and(|f| f.0 >= 2);
            let kind_set = match r.stats.kind { 1 => lib.fr.as_ref().map(|s| (s, "fr")), 2 => lib.ex.as_ref().map(|s| (s, "ex")), _ => None };
            let sample = lib.anims.as_ref().and_then(|set| animate(set, kind_set, lib.cm.as_ref(), entry.ubers[(r.stats.kind as usize).min(2)].as_ref().or(entry.ubers[0].as_ref()), gate, finished, r, &mut vis, on_snow, dt));
            let (m, l) = match &sample { Some(sm) => (entry.model.skin_sample(sm), 0.0), None => entry.model.skin(&vis.pose) };
            let bm = match (&sample, board_model) { (Some(sm), Some(b)) => b.skin_board(sm), _ => vec![Mat4::IDENTITY] };
            (sample.is_some(), mirror, m, l, bm)
        };
        // the course's lights at the rider (row G8t, `BoarderRender_UpdateLighting` 0x135eb8), their directions from
        // game axes to Bevy's and into the body's frame (the mesh's normals are the body's)
        let lit = lights.0.as_mut().map(|w| {
            // STANDIN: the rider's position for its box centre when the game's pose did not run (a scene's clip, no
            // animation host)
            let at = centre.unwrap_or_else(|| { let p = tricky_game::rider::ground_tick::to_game(r.pos, 100.0, 1.0); [p[0], p[1], p[2]] });
            let slot = match vis.who { Who::Player => 0, Who::Ai(i) => i + 1 };
            let set = w.rider(at, spray.light_tint(slot));
            sets.set(slot, set);
            let (ambient, ls) = set.draw();
            (ambient, ls.map(|(d, c)| (tf.rotation.inverse() * Vec3::new(d.x, d.z, -d.y), c)))
        });
        // STANDIN: our sun, for a level with no course lights (not from the disc)
        let sun = (tf.rotation.inverse() * Vec3::new(0.35, 0.8, 0.45)).normalize();
        for child in children.iter() {
            let Ok((part, mesh, mat_h)) = parts.get(child) else { continue };
            if let Some(mat) = materials.get_mut(&mat_h.0) {
                if mat.alpha_mode != alpha_mode { mat.alpha_mode = alpha_mode; }
            }
            let Some(mesh) = meshes.get_mut(&mesh.0) else { continue };
            let s = &mut *scratch;
            let (pos, nrm) = (&mut s.0, &mut s.1);
            let (model, mats) = if part.board { (board_model, &board_mats) } else { (Some(&entry.model), &mats) };
            let Some(p) = model.and_then(|m| m.parts.get(part.part)) else { continue };
            if use_anim_space {
                if !part.board {
                    if let (Some(mslot), Some(a)) = (p.morph_slot, r.anim.as_ref()) {
                        let mw = a.read_morph_weights(mslot as i32);
                        character::skin_part_anim_morphed(p, mats, &mw, r.stats.scale, pos, nrm);
                    } else {
                        character::skin_part_anim(p, mats, pos, nrm);
                    }
                } else {
                    character::skin_part_anim(p, mats, pos, nrm);
                }
            } else {
                character::skin_part(p, mats, if part.board { 0.0 } else { lift }, pos, nrm);
            }
            // legacy fallback switch mirror (unused when `PoseBlend_BlendSkeleton` posed the bones)
            if use_vertex_mirror {
                for v in pos.iter_mut().chain(nrm.iter_mut()) { v[0] = -v[0]; }
            }
            let col: Vec<[f32; 4]> = nrm.iter().map(|n| match &lit {
                Some((ambient, ls)) => {
                    let [r, g, b, _] = model_vertex_colour(*ambient, ls, Vec3::from(*n));
                    [r, g, b, fade_alpha]
                }
                None => {
                    let l = (0.58 + 0.6 * Vec3::from(*n).dot(sun).max(0.0)).min(1.25).powf(2.2);
                    [l, l, l, fade_alpha]
                }
            }).collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
        }
    }
}

/// Pick and blend the animation clips that match what the rider is doing.
/// STANDIN: our choice of clip from what the rider is doing, for the boarder's animation state machine (G5)
#[allow(clippy::too_many_arguments)]
fn animate(set: &AnimSet, kind_set: Option<(&AnimSet, &str)>, cm: Option<&AnimSet>, ubers: Option<&AnimSet>, gate: Option<f32>, finished: bool, r: &Rider, vis: &mut RiderVisual, on_snow: bool, dt: f32) -> Option<Sample> {
    let fps = character::ANIM_FPS;
    let crouch = vis.pose.crouch;
    let lean = vis.pose.lean;
    let a = &mut vis.anim;
    // only while actually turning: the stick is held, or a flip is still coming round to level
    let turning = |a: &mut AnimState| {
        let tau = std::f32::consts::TAU;
        let tilt = r.flip.rem_euclid(tau).min(tau - r.flip.rem_euclid(tau));
        let turning = r.input.steer.abs() > 0.1 || r.input.flip != 0.0 || tilt > 0.35;
        if !turning { a.rot = 0.0; }
        turning
    };
    a.cycle += dt * fps;
    if on_snow && !a.was_on_snow && a.air > 0.35 { a.land = 0.0; }
    a.air = if on_snow { 0.0 } else { a.air + dt };
    a.was_on_snow = on_snow;
    a.land += dt * fps;
    if r.grab != 0 && a.grab != r.grab { a.grab = r.grab; a.grab_frame = 0.0; }
    // a "bx" name is looked up in the board type's own set first (frRL_..., exRL_...)
    let clip = |n: &str| -> Option<&character::Clip> {
        if let (Some((ks, pre)), Some(rest)) = (kind_set, n.strip_prefix("bx")) {
            if let Some(c) = ks.get(&format!("{pre}{rest}")) { return Some(c); }
        }
        set.get(n)
    };
    let target: Sample = if let Some(g) = gate {
        // in the gate: hold the first frame through the countdown, then push out
        clip("bxG_GATESTART")?.at(g.max(0.0), false)
    } else if r.crashed > 0.0 {
        // the original's wipe-out clips (rider::wipeout, `WipeoutMotion_Update`): impacts (cmI_ /
        // cmCI_), the curled and stretched tumbles, the back and front slides, then a get-up
        let _ = (&mut a.impact, &mut a.was_down);
        let Some(w) = r.wipe.as_ref() else { return Some(clip("bxB_FWD")?.at(0.0, false)) };
        let name = rider::wipeout::clip_name(w.clip);
        let c = if name.starts_with("cm") { cm.and_then(|s| s.get(&name)) } else { clip(&name) };
        let f = w.clip_t * fps;
        use rider::wipeout::*;
        match c {
            Some(c) if matches!(w.clip, CLIP_BUTTSLIDE | CLIP_FACESLIDE | CLIP_FALLING | CLIP_CRUNCH) => c.at(f, true),
            Some(c) => c.at(f.min(c.len() - 0.01), false),
            None => clip("bxB_FWD")?.at(f.min(10.0), false),
        }
    } else if let Some(c) = r.recover.and_then(|(id, t)| clip(&rider::wipeout::clip_name(id)).map(|c| (c, t))).filter(|_| r.rail.is_none() && r.uber <= 0.0) {
        // back up without a get-up (CT_CRUNCH2BASE / STRETCH2BASE) or out of a tumble in the air (A_FALLRECOVER)
        c.0.at((c.1 * fps).min(c.0.len() - 0.01), false)
    } else if r.uber > 0.0 && ubers.and_then(|u| u.nth(r.uber_id)).is_some() {
        ubers?.nth(r.uber_id)?.at(r.uber, false)
    } else if r.rail.is_some() {
        // square on the rail, or sideways with the chest (frontside) or the back (backside) leading
        let side = r.rail_twist.sin();
        let base = clip("bxRS_CYCLEBASE")?.at(a.cycle, true);
        match clip(if side > 0.0 { "bxRS_CYCLEBS" } else { "bxRS_CYCLEFS" }) {
            Some(c) if side.abs() > 0.05 => base.blend(&c.at(a.cycle, true), ((side.abs() - 0.2) / 0.6).clamp(0.0, 1.0)),
            _ => base,
        }
    } else if !on_snow {
        // the grab clip at the rider's own frame: reaching in and holding at its second marker,
        // then played out from there when let go (the original's release)
        let shown = if r.grab != 0 { r.grab } else { r.grab_out.map_or(0, |g| g.0) };
        let grab = (shown as usize).checked_sub(1).and_then(|i| r.data.rows.get(i)).map_or("", |row| row.clip);
        if let Some(c) = clip(grab) {
            let _ = c.len();
            let peak = c.clip_markers().marker(2).unwrap_or(17.0);
            a.grab_frame = if r.grab != 0 { r.grab_hold } else { r.grab_out.map_or(0.0, |g| g.1) };
            a.grab = shown;
            let held = c.at(a.grab_frame.max(0.01), false);
            // the tweak has its own clip, played out from the held grab
            let tw = grab.strip_prefix("bxT_").and_then(|n| clip(&format!("bxTW_{n}")));
            a.tweak = if r.grab != 0 && r.input.tweak && a.grab_frame >= peak - 0.5 { a.tweak + dt * fps } else { (a.tweak - dt * fps * 2.0).max(0.0) };
            match tw { Some(t) if a.tweak > 0.0 => held.blend(&t.at(a.tweak.min(t.len() * 0.5), false), (a.tweak / 4.0).min(1.0)), _ => held }
        } else if turning(a) {
            // tuck into the rotation, then hold its cycle
            a.rot += dt * fps;
            let tau = std::f32::consts::TAU;
            let flipping = r.input.flip != 0.0 || r.flip.rem_euclid(tau).min(tau - r.flip.rem_euclid(tau)) > 0.35;
            let (into, cycle) = if flipping {
                if r.flip > 0.0 { ("bxA_INTOFLIPFWD", "bxA_FLIPCYCLEFWD") } else { ("bxA_INTOFLIPBWD", "bxA_FLIPCYCLEBWD") }
            } else if r.input.steer > 0.0 { ("bxA_INTOSPINFS", "bxA_SPINCYCLEFS") } else { ("bxA_INTOSPINBS", "bxA_SPINCYCLEBS") };
            match clip(into) {
                Some(c) if a.rot < c.len() - 1.0 => c.at(a.rot, false),
                _ => clip(cycle)?.at(a.cycle, true),
            }
        } else {
            let c = clip("bxJ_TAKEOFF")?;
            c.at(a.air * fps, false)
        }
    } else if a.land < clip("bxL_NORMAL")?.len() - 1.0 {
        // a crooked or tilted landing has its own recovery
        let c = clip(match r.land_kind { 1 => "bxL_HS", 2 => "bxL_TS", 3 => "bxL_ARMS", _ => "bxL_NORMAL" }).or(clip("bxL_NORMAL"))?;
        c.at(a.land * c.len() / clip("bxL_NORMAL")?.len(), false)
    } else if finished && clip("bxR_CRUISE2FINISH").is_some() {
        // over the line: stand up out of the ride
        // then a cheer or a sulk (bxRR_POS1-10 / bxRR_NEG1-9, picked at random), then the finish idle
        a.done += dt * fps;
        let c = clip("bxR_CRUISE2FINISH")?;
        let win = r.fin.is_some_and(|f| f.2);
        let pick = (r.pos.x.abs() * 7.0 + r.pos.z.abs() * 13.0) as usize;
        let react = if win { format!("bxRR_POS{}", 1 + pick % 10) } else { format!("bxRR_NEG{}", 1 + pick % 9) };
        let idle = cm.and_then(|c| c.get("cmFL_FINISHCYCLE"));
        if a.done < c.len() - 1.0 { c.at(a.done, false) }
        else if let Some(rc) = clip(&react).filter(|rc| a.done - c.len() < rc.len() - 1.0) { rc.at(a.done - c.len(), false) }
        else if let Some(ic) = idle { ic.at(a.cycle, true) }
        else { c.at(c.len() - 1.0, false) }
    } else if r.shove > 0.0 && clip("bxR_PUSHTS").is_some() {
        let c = clip(if r.shove_side > 0.0 { "bxR_PUSHTS" } else { "bxR_ELBOWHS" })?;
        c.at(((0.7 - r.shove) * fps).clamp(0.0, c.len() - 1.0), false)
    } else if r.charge > 0.05 && (r.wind.abs() > 0.1 || r.wind_flip.abs() > 0.1) {
        // crouched and winding up: lean into the spin or the flip that is coming
        let down = clip("bxRL_CROUCHCYCLE")?.at(a.cycle, true);
        let (name, w) = if r.wind.abs() >= r.wind_flip.abs() { (if r.wind > 0.0 { "bxJ_PWDRIGHT" } else { "bxJ_PWDLEFT" }, r.wind.abs()) }
            else { (if r.wind_flip > 0.0 { "bxJ_PWDFWD" } else { "bxJ_PWDBWD" }, r.wind_flip.abs()) };
        match clip(name) { Some(c) => down.blend(&c.at(w.min(1.0) * (c.len() - 1.0), false), (w * 2.0).min(1.0)), None => down }
    } else {
        // riding: stand / crouch cycles, replaced by the turn clips as the rider leans
        let up = clip("bxRL_BASECYCLEFAST")?.at(a.cycle, true);
        let down = clip("bxRL_CROUCHCYCLE")?.at(a.cycle, true);
        let base = up.blend(&down, ((crouch - 0.3) / 0.5).clamp(0.0, 1.0));
        if lean.abs() > 0.02 {
            let heel = lean < 0.0;
            let stand = clip(if heel { "bxR_TURNHS" } else { "bxR_TURNTS" })?;
            let tuck = clip(if heel { "bxRC_TURNHS" } else { "bxRC_TURNTS" })?;
            let f = lean.abs().min(1.0) * 0.8;
            let turn = stand.at(f * (stand.len() - 1.0), false).blend(&tuck.at(f * (tuck.len() - 1.0), false), ((crouch - 0.3) / 0.5).clamp(0.0, 1.0));
            base.blend(&turn, (lean.abs() * 4.0).min(1.0))
        } else { base }
    };
    if on_snow { a.grab = 0; a.grab_frame = 0.0; a.rot = 0.0; a.tweak = 0.0; }
    if !finished { a.done = 0.0; }
    // ease from whatever the body was doing into the new pose
    let out = match &a.cur { Some(cur) => cur.blend(&target, 1.0 - (-14.0 * dt).exp()), None => target };
    a.cur = Some(out);
    Some(out)
}

fn rider_model(time: Res<SmoothDt>, rider: Res<RiderRes>, opponents: Res<Opponents>, model: Option<Single<&mut Transform, (With<RiderModel>, Without<RiderVisual>)>>, mut g21: Local<[(Vec3, Vec3, Vec<(f32, f32)>); 2]>) {
    let r = &rider.0;
    // TRICKY_G21: how evenly the rider moves from frame to frame, drawn where its last tick left it and as drawn
    // (row G21): the spread of each frame's move over its frame time, as a fraction of the mean, once 120 frames;
    // the player's and the first computer rider's (row G21a)
    if std::env::var("TRICKY_G21").is_ok() && time.dt > 0.0 {
        let who = [Some((r, &rider.1)), opponents.0.first().map(|o| (&o.rider, &o.draw))];
        for (k, (g, w)) in g21.iter_mut().zip(who).enumerate() {
            let Some((r, draw)) = w else { continue };
            let (raw, drawn) = (r.pos, draw.at(r.pos));
            let (a, b) = ((raw - g.0).length() / time.dt, (drawn - g.1).length() / time.dt);
            if a < 100.0 && b < 100.0 { g.2.push((a, b)); }
            (g.0, g.1) = (raw, drawn);
            if g.2.len() >= 120 {
                let spread = |f: &dyn Fn(&(f32, f32)) -> f32| {
                    let m = g.2.iter().map(f).sum::<f32>() / g.2.len() as f32;
                    let v = g.2.iter().map(|x| (f(x) - m).powi(2)).sum::<f32>() / g.2.len() as f32;
                    (m, v.sqrt() / m.max(1e-3))
                };
                let ((m, sa), (_, sb)) = (spread(&|x| x.0), spread(&|x| x.1));
                println!("g21 {}: speed {m:.1} m/s, frame-to-frame spread: last tick {:.0}%, drawn {:.0}%", ["player", "ai 1"][k], sa * 100.0, sb * 100.0);
                g.2.clear();
            }
        }
    }
    // the placeholder rider (no characters exported); the characters are drawn by `animate_visuals`
    let Some(mut model) = model else { return };
    let up = if r.grounded || r.air_time < 0.15 { r.normal } else { Vec3::Y };
    let h = heading(rider.1.yaw(r.yaw));
    let fwd = (h - up * h.dot(up)).normalize_or(h);
    let target = Transform::from_translation(r.pos).looking_to(fwd, up).rotation;
    model.translation = rider.1.at(r.pos) + tricky_game::rider::ground_tick::port_dir(r.up) * (r.body_height * 0.01);
    model.rotation = model.rotation.slerp(target, 1.0 - (-14.0 * time.dt).exp());
}

/// TRICKY_G21: how evenly the camera moves from frame to frame (rows G21, E1a2), as `rider_model` does the riders.
fn g21_camera(time: Res<SmoothDt>, cam: Single<&Transform, With<FlyCam>>, mut g: Local<(Vec3, Vec<f32>)>) {
    if std::env::var("TRICKY_G21").is_err() || time.dt <= 0.0 { return; }
    let at = cam.translation;
    let v = (at - g.0).length() / time.dt;
    if v < 100.0 { g.1.push(v); }
    g.0 = at;
    if g.1.len() >= 120 {
        let m = g.1.iter().sum::<f32>() / g.1.len() as f32;
        let sd = (g.1.iter().map(|x| (x - m).powi(2)).sum::<f32>() / g.1.len() as f32).sqrt();
        println!("g21 camera: speed {m:.1} m/s, frame-to-frame spread {:.0}%", sd / m.max(1e-3) * 100.0);
        g.1.clear();
    }
}

/// `cAI::vf14` 0x111108 at 0x11143c..0x111474: the race's scenes picked (`RaceScene_SetupFromPicks` 0x169698) and
/// their files opened with the clip table (`AnimData_OpenBig`(1, now, `RaceScene_GetAnimList` 0x169948)), before any
/// scene runs.
// STANDIN: opened when the race's scenes are first stepped (once the rider's animations exist), not while loading
// the race; the app's clip table is loaded at start-up
fn open_race_scene_files(anim: Option<&tricky_game::animhost::RiderAnim>, ids: &[i32], lib: &CharLib) {
    let (Some(anim), Some((_, disc_path))) = (anim, lib.disc_elf.as_ref()) else { return };
    if !anim.scene_files_missing(ids) {
        return;
    }
    if let Ok(disc) = tricky_data::disc::Disc::open(disc_path) {
        let mut files = tricky_data::big::Files::new(disc);
        if files.mount_game_archives().is_ok() {
            anim.ensure_scene_files_loaded(ids, |p| files.load(p).ok().flatten());
        }
    }
}

fn chase_camera(
    tick: Res<GameTick>, mut rider: ResMut<RiderRes>, world: Res<World>, mut chase: ResMut<CamRes>,
    (game, mut career, mut roster, lib): (Res<ui::Game>, ResMut<ui::CareerRes>, ResMut<ui::RosterRes>, Res<CharLib>),
    mut cam: Single<(&mut Transform, &mut Projection), (With<FlyCam>, Without<RiderModel>)>,
    keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut flash: Local<f32>, mut label: Query<&mut Text, With<CamLabel>>,
    mut race: ResMut<RaceRes>, (mut fallback_director, mut started, mut scene_files, mut tracks_gen): (Local<bool>, Local<bool>, Local<bool>, Local<bool>),
    mut opponents: ResMut<Opponents>,
    mut wa: Option<ResMut<worldanim::WorldAnim>>,
    mut replay_cam: ResMut<ReplayCamRes>,
) {
    if let Some(cml) = race.0.cml.clone() {
        let had_cml = chase.0.has_cml();
        chase.0.set_cml(cml);
        if !had_cml {
            *tracks_gen = false;
        }
    }
    chase.0.set_areas(race.0.stage, race.0.finish_area);
    let opponents_n = opponents.0.len();
    if !*tracks_gen && chase.0.has_cml() && !chase.0.script_active() {
        replay_cam.0.generate(&mut chase.0, 1 + opponents_n);
        *tracks_gen = true;
    }
    let use_game_scenes = roster.scenes.race_scene.has_selection;
    let skip = keys.just_pressed(KeyCode::Space) || pads.iter().any(|p| p.just_pressed(GamepadButton::South));
    // the pre-race intro and post-race scenes (`PreRace` 0x112b88 / `EndRace` 0x113e10, row G11e),
    // driven by the game's camera script machine on `ExactCam` (row E11l)
    let post = race.0.post;
    if game.screen != ui::Screen::Playing || (race.0.state != RaceState::Countdown && post != 1 && post != 2) {
        *started = false;
        if game.screen != ui::Screen::Playing {
            *scene_files = false;
        }
        if chase.0.script_active() || *fallback_director {
            chase.0.stop_script();
            *fallback_director = false;
            race.0.intro = false;
        }
    } else if use_game_scenes {
        let total_riders = (1 + opponents_n) as i32;
        // once a race, before its first scene step (the rider's animations may come a few frames after the race)
        if !*scene_files && rider.0.anim.is_some() {
            open_race_scene_files(rider.0.anim.as_ref(), roster.scenes.anim_file_ids(), &lib);
            *scene_files = true;
        }
        if post == 1 || post == 2 {
            if race.0.cml.is_some() {
                race.0.post = 2;
                race.0.intro = true;
                let cam_running = chase.0.script_running();
                let mut marker_fn = |clip: i32| {
                    rider.0.anim.as_ref().map_or(-1, |a| if clip >= 0 { a.first_marker_frame(clip as u32) } else { -1 })
                };
                let step = roster.scenes.step_end_race(&career.0, total_riders, cam_running, skip, &mut marker_fn);
                if let Some(script) = step.start_script {
                    chase.0.start_script(&script);
                } else if step.stop_script {
                    chase.0.stop_script();
                }
                if step.done {
                    chase.0.stop_script();
                    race.0.intro = false;
                    chase.0.cut();
                    race.0.post = 3;
                }
            } else {
                race.0.post = 3;
            }
        } else {
            if !*started && game.since < 1.0 && race.0.state == RaceState::Countdown {
                *started = true;
                let quiet = std::env::var("TRICKY_INTRO").is_err() && (std::env::var("TRICKY_SIM").is_ok() || std::env::var("TRICKY_NOINTRO").is_ok() || std::env::var("TRICKY_SHOT").is_ok());
                if race.0.cml.is_some() && !quiet {
                    roster.scenes.enter_pre_race(&mut career.0, total_riders, false);
                    match std::env::var("TRICKY_INTRO").unwrap_or_default().as_str() {
                        "gate" => roster.scenes.pre.state = 10,
                        "stage" => roster.scenes.pre.state = 6,
                        _ => {}
                    }
                    race.0.intro = true;
                }
            }
            if roster.scenes.phase == tricky_game::scenehost::Phase::PreRace {
                if race.0.cml.is_some() {
                    let cam_running = chase.0.script_running();
                    let mut marker_fn = |clip: i32| {
                        rider.0.anim.as_ref().map_or(-1, |a| if clip >= 0 { a.first_marker_frame(clip as u32) } else { -1 })
                    };
                    let step = roster.scenes.step_pre_race(&career.0, total_riders, cam_running, skip, &mut marker_fn);
                    if let Some(script) = step.start_script {
                        chase.0.start_script(&script);
                    } else if step.stop_script {
                        chase.0.stop_script();
                    }
                    if step.done {
                        chase.0.stop_script();
                        race.0.intro = false;
                        chase.0.cut();
                    }
                }
            }
        }
    } else if post == 1 {
        // STANDIN: fallback post-race director when `TRICKY_DISC` is absent (no `/SLUS_203.26` for `EndRace`).
        if race.0.cml.is_some() {
            let names: Vec<&str> = race.0.post_scripts.iter().map(|s| s.as_str()).collect();
            chase.0.start_scripts(&names);
            *fallback_director = true;
            race.0.intro = true;
            race.0.post = 2;
        } else { race.0.post = 3; }
    }
    else if !*started && game.since < 1.0 && race.0.state == RaceState::Countdown {
        *started = true;
        let quiet = std::env::var("TRICKY_INTRO").is_err() && (std::env::var("TRICKY_SIM").is_ok() || std::env::var("TRICKY_NOINTRO").is_ok() || std::env::var("TRICKY_SHOT").is_ok());
        if race.0.cml.is_some() && !quiet {
            // STANDIN: fallback pre-race script picks when `TRICKY_DISC` is absent (no `/SLUS_203.26` for `PreRace`).
            let fly = match game.event { ui::Event::Race => "RaceLoaded", ui::Event::ShowOff => "ShowLoaded", ui::Event::FreeRide | ui::Event::Tutorial => "FreeLoaded" };
            let stg = format!("STG_COM_{}", 1 + fx_pick(4));
            let gat = format!("GAT_6COM_{}", 1 + fx_pick(4));
            let race_ev = game.event == ui::Event::Race;
            let only = std::env::var("TRICKY_INTRO").unwrap_or_default();
            let scripts: Vec<&str> = match only.as_str() {
                "gate" => vec![if race_ev { gat.as_str() } else { "Gate_Master" }],
                "stage" => vec![stg.as_str(), gat.as_str()],
                _ if race_ev => vec![fly, stg.as_str(), gat.as_str()],
                _ => vec![fly, "Gate_Master"],
            };
            chase.0.start_scripts(&scripts);
            *fallback_director = true;
            race.0.intro = true;
        }
    }
    // C / Triangle: the next camera (board, near, far, over), as in the original's options
    if game.screen == ui::Screen::Playing && !chase.0.script_active() && (keys.just_pressed(KeyCode::KeyC) || pads.iter().any(|p| p.just_pressed(GamepadButton::North))) {
        chase.0.cycle(1);
        *flash = 1.5;
    }
    *flash = (*flash - tick.frame_dt).max(0.0);
    for mut t in label.iter_mut() { t.0 = if *flash > 0.0 { chase.0.name().to_uppercase() } else { String::new() }; }
    // Live `.ssf` op 23 (`Cam_Shake` 0x177758 -> `Cam_SetShakeParams` 0x16e8f0, row E9s): forward script shakes
    // for the player's camera directly into `ExactCam::set_shake` before stepping `cBxCamera::vf1`.
    if let Some(wa) = wa.as_deref_mut() {
        let player_handle = rider.0.slot as u32 + 1;
        for (who, dur, amp) in wa.cam_shakes.drain(..) {
            if who == player_handle {
                chase.0.set_shake(dur, amp);
            }
        }
    }
    // the exact game camera (rows E11d, E11l, E11m) on all riders in race order, by the ticks run (`GameTick`)
    let (mut pos, mut look) = {
        let mut all_riders: Vec<&Rider> = Vec::with_capacity(1 + opponents.0.len());
        all_riders.push(&rider.0);
        for o in &opponents.0 {
            all_riders.push(&o.rider);
        }
        chase.0.set_laps((0..all_riders.len()).map(|k| race.0.laps_left(k)).collect());
        chase.0.update_riders(&world.0, &all_riders, 0, tick.dt())
    };
    if !use_game_scenes && *fallback_director && (!chase.0.script_running() || skip) {
        chase.0.stop_script();
        *fallback_director = false;
        race.0.intro = false;
        chase.0.cut();
        if race.0.post == 2 { race.0.post = 3; }
    }
    // Apply scene commands emitted by `CamScript_StartScene` 0x176850, `RaceScene_UpdateCastClips` 0x177020, and
    // `CamScript_ResetActorAnims` 0x176f38 (row E11m) onto the race's riders.
    let n_riders = 1 + opponents.0.len();
    if race.0.scene_saved.len() < n_riders {
        race.0.scene_saved.resize(n_riders, None);
    }
    race.0.in_scene = chase.0.scene_active();
    let scene_cmds = chase.0.take_scene_cmds();
    if !scene_cmds.is_empty() {
        let mut missing_clips: Vec<String> = Vec::new();
        for cmd in &scene_cmds {
            if let tricky_game::camera_host::SceneCmd::PlayClip { rider: k, clip_key } = *cmd {
                if k >= n_riders { continue; }
                let (ch, bc, anim) = if k == 0 {
                    (lib.chars.get(lib.player).map_or(0, |c| c.data as u32), rider.0.stats.kind as u32, rider.0.anim.as_ref())
                } else {
                    let o = &opponents.0[k - 1];
                    (lib.chars.get(o.character).map_or(0, |c| c.data as u32), o.rider.stats.kind as u32, o.rider.anim.as_ref())
                };
                if let (Some(a), Some((_, name))) = (anim, roster.scenes.resolve_cast_clip(clip_key, bc, ch)) {
                    if a.clip_id_by_name(&name).is_some_and(|cid| !a.is_clip_loaded(cid)) {
                        missing_clips.push(name);
                    }
                }
            }
        }
        if !missing_clips.is_empty() {
            if let (Some(anim), Some((_, disc_path))) = (rider.0.anim.as_ref(), lib.disc_elf.as_ref()) {
                if let Ok(disc) = tricky_data::disc::Disc::open(disc_path) {
                    let mut files = tricky_data::big::Files::new(disc);
                    if files.mount_game_archives().is_ok() {
                        anim.ensure_scene_clips_loaded(&missing_clips, |p| files.load(p).ok().flatten());
                    }
                }
            }
        }
        for cmd in scene_cmds {
            match cmd {
                tricky_game::camera_host::SceneCmd::PlaceRider { rider: k, pos: gpos, heading } => {
                    if k >= n_riders { continue; }
                    let rr: &mut Rider = if k == 0 { &mut rider.0 } else { &mut opponents.0[k - 1].rider };
                    if race.0.scene_saved[k].is_none() {
                        race.0.scene_saved[k] = Some((rr.pos, rr.yaw));
                    }
                    // game (x, y, z) cm, facing (cos yaw, sin yaw) -> Bevy metres and our yaw
                    rr.pos = Vec3::new(gpos[0], gpos[2], -gpos[1]) * WORLD_SCALE;
                    rr.yaw = heading - std::f32::consts::FRAC_PI_2;
                    rr.vel = Vec3::ZERO;
                    rr.grounded = true;
                    rr.set_motion(2);
                }
                tricky_game::camera_host::SceneCmd::PlayClip { rider: k, clip_key } => {
                    if k >= n_riders { continue; }
                    let ch = if k == 0 {
                        lib.chars.get(lib.player).map_or(0, |c| c.data as u32)
                    } else {
                        lib.chars.get(opponents.0[k - 1].character).map_or(0, |c| c.data as u32)
                    };
                    let rr: &mut Rider = if k == 0 { &mut rider.0 } else { &mut opponents.0[k - 1].rider };
                    let bc = rr.stats.kind as u32;
                    if let (Some(a), Some((_, name))) = (rr.anim.clone(), roster.scenes.resolve_cast_clip(clip_key, bc, ch)) {
                        if let Some(cid) = a.clip_id_by_name(&name).filter(|&cid| a.is_clip_loaded(cid)) {
                            rr.set_control(tricky_game::rider::control_tick::SCRIPTED);
                            a.set_stance(0);
                            a.play_clip(cid, 0, 5, &mut tricky_game::rand::rand_game);
                        }
                    }
                }
                tricky_game::camera_host::SceneCmd::ResetRiderAnim { rider: k } => {
                    if k >= n_riders { continue; }
                    let rr: &mut Rider = if k == 0 { &mut rider.0 } else { &mut opponents.0[k - 1].rider };
                    if let Some((p, yaw)) = race.0.scene_saved[k].take() {
                        rr.pos = p;
                        rr.yaw = yaw;
                        rr.vel = Vec3::ZERO;
                        rr.grounded = false;
                        rr.set_motion(1);
                    }
                    if rr.ctl == tricky_game::rider::control_tick::SCRIPTED {
                        rr.set_control(tricky_game::rider::control_tick::CRUISE);
                    }
                    if let Some(a) = &rr.anim {
                        a.blend_out_all();
                        if a.clip_type(0) == 13 {
                            a.play_clip(0x1ff, 0, 5, &mut tricky_game::rand::rand_game);
                        }
                    }
                }
            }
        }
    }
    if std::env::var("TRICKY_INTRODBG").is_ok() && (chase.0.script_active() || *fallback_director) {
        eprintln!("intro: running {} active {} pos {:?} scene {}", chase.0.script_running(), chase.0.script_active(), chase.0.pos, chase.0.scene_active());
    }
    // the camera on the rider as drawn (row G21, `DrawLerp`) while chasing
    if !chase.0.script_active() {
        let shift = rider.1.at(rider.0.pos) - rider.0.pos;
        (pos, look) = (pos + shift, look + shift);
    }
    let mut use_exact_basis = true;
    let mut roll = chase.0.roll;
    if game.screen == ui::Screen::Menu {
        // the menu looks at the chosen rider in the gate, circling slowly
        let a = rider.0.yaw + 0.6 + (game.since * 0.25).sin() * 0.9;
        look = rider.0.pos + Vec3::Y * 1.0;
        pos = look - Vec3::new(a.sin(), 0.0, a.cos()) * 4.2 + Vec3::Y * 0.7;
        use_exact_basis = false;
    }
    // TRICKY_ORBIT=distance,angle,height puts the camera around the rider instead (for close-ups)
    if let Ok(o) = std::env::var("TRICKY_ORBIT") {
        let v: Vec<f32> = o.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 3 {
            let a = rider.0.yaw + v[1].to_radians();
            look = rider.0.pos + Vec3::Y * 0.9;
            pos = look + Vec3::new(a.sin(), 0.0, a.cos()) * v[0] + Vec3::Y * v[2];
            roll = 0.0;
            use_exact_basis = false;
        }
    }
    if game.screen == ui::Screen::Menu { roll = 0.0; }
    // TRICKY_CAM=x,y,z,tx,ty,tz (Bevy metres): a fixed camera (for checks)
    if let Ok(o) = std::env::var("TRICKY_CAM") {
        let v: Vec<f32> = o.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 6 { pos = Vec3::new(v[0], v[1], v[2]); look = Vec3::new(v[3], v[4], v[5]); roll = 0.0; use_exact_basis = false; }
    }
    let fov_h = chase.0.fov;
    chase.1 = use_exact_basis;
    let (tf, proj) = &mut *cam;
    **tf = if use_exact_basis {
        Transform { translation: pos, rotation: chase.0.rotation(), scale: Vec3::ONE }
    } else {
        let mut t = Transform::from_translation(pos).looking_at(look, Vec3::Y);
        t.rotate_local_z(roll);
        t
    };
    // the original's field of view is across the width of the picture
    if let Projection::Perspective(p) = &mut **proj {
        let aspect = p.aspect_ratio.max(0.1);
        let h = if game.screen == ui::Screen::Menu { 1.2 } else { fov_h };
        p.fov = 2.0 * ((h * 0.5).tan() / aspect).atan();
    }
}

/// The original's race clock: m:ss.cc (HUD_FormatRaceTime)
fn clock(t: f32) -> String { let cs = (t.max(0.0) * 100.0) as u32; format!("{}:{:02}.{:02}", cs / 6000, cs / 100 % 60, cs % 100) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rider_fade_mode_matches_boarder_render_draw_thresholds() {
        let thresh = f32::from_bits(0x3f73_3333); // 0.95
        assert_eq!(rider_fade_mode(0.0), (Visibility::Hidden, AlphaMode::Blend, 0.0));
        assert_eq!(rider_fade_mode(-0.1), (Visibility::Hidden, AlphaMode::Blend, 0.0));
        let below = f32::from_bits(0x3f73_3332);
        assert_eq!(rider_fade_mode(below), (Visibility::Inherited, AlphaMode::Blend, below));
        assert_eq!(rider_fade_mode(0.5), (Visibility::Inherited, AlphaMode::Blend, 0.5));
        assert_eq!(rider_fade_mode(thresh), (Visibility::Inherited, AlphaMode::Opaque, 1.0));
        assert_eq!(rider_fade_mode(1.0), (Visibility::Inherited, AlphaMode::Opaque, 1.0));
    }
}
