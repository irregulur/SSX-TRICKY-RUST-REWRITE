//! The rider's sounds as the game makes them (`BoardIn_*`, `Voice_*`, `Audio_SurfaceGroup`,
//! DATA/CONFIG/SNOW.INF): the original board samples (zboard.bnk) and effects (zbxsfx.bnk),
//! exported as `audio/bnk/board_<program>.wav` / `sfx_<program>.wav`, and the snow sound programs
//! from `audio/snow.inf` that turn the board's load, slip, dig and lean into volume and bend.
//!
//! Board program = surface group * 8 + slot: 1 landing, 2 takeoff, 3 carve loop, 4 glide loop.
//! Program 0 is the slow scrape. The three loops are the game's (row E1b2g7d5i): started by
//! `sndqueue::start_rider_loops` and run every frame by `sndqueue::update_loop`, which restart
//! them with the new group's samples when the surface changes. When these files are there, the
//! stand-in loops and effects in `sound.rs` stand aside.

use crate::rider::Rider;
use crate::{ui, LevelRes, Mode, RiderRes};
use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;
use std::collections::HashMap;
use tricky_game::sfxcalc::{board_input, run_snow_program, BoardIn};
use tricky_game::bankmon;
use tricky_game::ps2f::F;
use tricky_game::sndqueue::{self, LoopInstance, LoopRider, Queue, QueueEnv};

/// The snow sound programs as `Sfx_LoadSurfaceConfig` compiles them (`tricky_data::snowsfx`): per mode (GLIDE,
/// AIGLIDE, CARVE), per surface sound type (PACK .. CHUTE), the game's own bytes, run by `sfxcalc::run_snow_program`.
#[derive(Default)]
struct Programs(Vec<Vec<Vec<u8>>>);

impl Programs {
    fn parse(text: &str) -> Self {
        Self(tricky_data::snowsfx::compile_all(text.as_bytes()))
    }
    /// `Sfx_RunSnowProgram` 0x21ae90 on the record at cBXAudio + `table` + `surface` · 0x50 (`sndqueue::GLIDE_PROGRAMS`
    /// and the others), its words `w` kept between runs as the record keeps them. A program that divides by zero
    /// stops there, `vol` and `bend` as far as it got.
    // STANDIN: the stop, for the original's `break 7` (a crash on the console)
    fn run(&self, table: u32, surface: u32, w: &mut [i32; 0x14], b: &BoardIn, vol: &mut i32, bend: &mut i32) {
        let mode = match table {
            sndqueue::GLIDE_PROGRAMS => 0,
            sndqueue::AI_GLIDE_PROGRAMS => 1,
            _ => 2,
        };
        if let Some(prog) = self.0.get(mode).and_then(|m| m.get(surface as usize)) {
            let _ = run_snow_program(prog, w, &mut |n| board_input(n, b), vol, bend);
        }
    }
}

/// The rider fields the programs read (`BoardIn_*`): the game-side rider's forward in the ground plane (+0x320),
/// velocity (+0x150, cm/s), forward drag (+0x160) and steer (+0x214); before the first ground tick, the port's.
fn board_in(r: &Rider) -> BoardIn {
    match &r.gm {
        Some(c) => {
            let g = c.rider();
            BoardIn { normal: g.p.plane_fwd, vel: g.vel, f160: g.drag, f214: g.steer }
        }
        None => {
            let (f, v) = (r.forward(), r.vel * 100.0);
            BoardIn { normal: [f.x, f.y, f.z, 0.0], vel: [v.x, v.y, v.z, 0.0], f160: 0.0, f214: r.input.steer }
        }
    }
}

/// The rider's sound loops as the audio system runs them (rows E1b2g7d5i, E1b2g7d5j3b1): `Audio_InitRiderSounds`
/// 0x210a38 starts them when a ride starts (`sndqueue::start_rider_loops`: the scrape, glide and carve loops), and
/// every frame `cController::vf7` 0x21e9d0 iterates the 64 bank-monitor instance slots (`bankmon::COUNT`) in index
/// order (`BankInstance_Update` 0x21e8f0): each slot runs its callback (`sndqueue::update_loop`) then
/// `BankInstance_UpdatePositional` 0x20b700. New or restarted loops take the lowest free slot via
/// `BankMonitor_FindFreeInstance` 0x20bce8. A surface change restarts a loop with the new surface's sample.
#[derive(Resource, Default)]
pub struct RiderLoops {
    /// the audio system's queue the starts push on (`cSndPlayOpts::cSndPlayOpts` 0x226848's header)
    q: Option<Queue>,
    /// the race's riders as `Race_GetRider` lists them: the player's first, then the opponents
    riders: Vec<LoopRider>,
    /// the bank monitor's 64 instance slots (`bankmon::COUNT`, `BankMonitor_Init` 0x20bb98 / `BankMonitor_FindFreeInstance` 0x20bce8)
    slots: Vec<Option<Voice>>,
    /// the snow program records' words (cBXAudio + table + surface · 0x50), kept between runs
    words: HashMap<(u32, u32), [i32; 0x14]>,
    handle: u32,
    /// the level the loops were started for; none while not riding
    ride: Option<usize>,
}

/// A playing loop: its bank instance (the address the handle) and what the monitor keeps of it.
struct Voice {
    /// the rider it belongs to (the instance's +0x80), an index in `riders`
    owner: usize,
    inst: LoopInstance,
    /// the update its entry carried (+0x44)
    update: u32,
    name: String,
    e: Entity,
    /// the bend last set (`BankInstance_SetPitchBend` 0x21e7e0)
    bend: i64,
    /// the instance's fall-off (+0x88) and cull (+0x8c) distances, metres
    far: F,
    cull: F,
    /// the distance last seen (+0x5c, −1 unknown) and whether the voice plays (+8)
    last: F,
    playing: bool,
    /// azimuth and elevation halfwords from `cBXAudio::ListenerLocate` 0x20e730 (`(0, 0)` when career +0x1670 is mono)
    pan: (i16, i16),
    /// the pan its source plays at (`BankInstance_SetPan` 0x20ac50, row X6h5)
    panner: crate::panned::Pan,
}

/// Convert a Bevy world vector (x right, y up, -z ahead) into the game's right-handed space (x, -z, y; z up).
pub fn game_vec(v: Vec3) -> [f32; 3] {
    [v.x, -v.z, v.y]
}

/// `Game_UpdateCameras` 0x17f390 fallback: build the 4x4 transposed view matrix written at `race + 0xc0 + 0x80 * view`
/// (`m[0..3]` hold camera right `R = F × U`, up `U`, forward `F` in columns 0, 1, 2; `m[3]` holds
/// `[-dot(R, cam), -dot(U, cam), -dot(F, cam), 1]`, cm), so `cBXAudio::ListenerLocate` 0x20e730 maps world cm
/// into `(+X right, +Y up, +Z ahead)`. Used only when an override camera (menu orbit, intro director, free cam,
/// `TRICKY_ORBIT`/`TRICKY_CAM`) is active instead of `ExactCam`.
pub fn listener_matrix(cam: &GlobalTransform) -> [[f32; 4]; 4] {
    let r = game_vec(cam.right().as_vec3());
    let u = game_vec(cam.up().as_vec3());
    let f = game_vec(cam.forward().as_vec3());
    let c = game_vec(cam.translation() * 100.0);
    let dot3 = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    [
        [r[0], u[0], f[0], 0.0],
        [r[1], u[1], f[1], 0.0],
        [r[2], u[2], f[2], 0.0],
        [-dot3(r, c), -dot3(u, c), -dot3(f, c), 1.0],
    ]
}

/// Listener view matrix (`race + 0xc0 + 0x80 * view`, `Game_UpdateCameras` 0x17f390) for `cBXAudio::ListenerLocate`
/// 0x20e730: feeds `ExactCam::view_matrix` directly whenever the exact game camera drives the view (`exact_active`),
/// falling back to `listener_matrix` from Bevy's `Camera3d` transform only for override cameras (menu orbit, intro
/// director, free cam, `TRICKY_ORBIT`/`TRICKY_CAM`).
pub fn listener_view(
    exact_active: bool,
    exact_cam: &tricky_game::race::ChaseCam,
    fallback: Option<&GlobalTransform>,
) -> Option<[[f32; 4]; 4]> {
    if exact_active {
        Some(exact_cam.view_matrix)
    } else {
        fallback.map(listener_matrix)
    }
}

/// `BankMonitor_FindFreeInstance` 0x20bce8 (n = 1): lowest free slot index in `0..bankmon::COUNT`.
#[cfg(test)]
fn find_free_slot<T>(slots: &[Option<T>]) -> Option<usize> {
    slots.iter().position(Option::is_none)
}

/// The riders' addresses as the loops carry them (the instance's owner, +0x80): this, then 0x10000 apart.
// STANDIN: tokens, the app's riders have no addresses
const RIDER: u32 = 0x0100_0000;

/// What the loops' starts and updates ask of the audio system and the rider.
struct LoopEnv<'a> {
    bs: &'a BoardSounds,
    words: &'a mut HashMap<(u32, u32), [i32; 0x14]>,
    inp: BoardIn,
    /// the rider's motion, its surface (+0x290) and the audio system's rail word (+0x6e40, the rail's word
    /// `Rail_TryCapture` 0x125cb8 stores)
    motion: u32,
    surface: u32,
    rail: u32,
    handle: &'a mut u32,
    /// the handles `play_pending` gave, in order, with the pending volume's two distances set before each
    played: Vec<(u32, (f32, f32))>,
    pending: (f32, f32),
    reset: Vec<u32>,
    bends: Vec<(u32, i64)>,
    cancel_break: bool,
}

impl QueueEnv for LoopEnv<'_> {
    /// `SndMgr_GetSlot` 0x211f38: channel slot address in `BankHost` (its float is `AudioLevels::slot`)
    fn get_slot(&mut self, ch: u32) -> u32 {
        tricky_game::bankhost::BankHost::slot_addr(ch)
    }
    /// `Audio_GetRiderListener` 0x20fc60
    fn rider_listener(&mut self, rider: u32) -> u32 {
        crate::racespeech::rider_listener(Some((rider.wrapping_sub(RIDER) / 0x1_0000) as usize))
    }
    /// `SndSys_PlayPending` 0x20c948: a handle; the queue's top entry is played once the call is back
    fn play_pending(&mut self) -> u64 {
        *self.handle += 1;
        self.played.push((*self.handle, self.pending));
        *self.handle as u64
    }
}

impl sndqueue::RiderLoopEnv for LoopEnv<'_> {
    /// `Sfx_SurfaceSoundType` 0x20f908
    fn surface_sound_type(&mut self, _: u32) -> u32 {
        tricky_game::sfxcalc::surface_sound_type(self.motion, self.rail, self.surface)
    }
    /// `SndSys_SetPendingVolume` 0x226dd8: kept for the entry `play_pending` plays next
    fn set_pending_volume(&mut self, cull: f32, far: f32) {
        self.pending = (cull, far);
    }
}

impl sndqueue::LoopUpdateEnv for LoopEnv<'_> {
    /// `Sfx_ImpactSpeed` 0x21a6a8
    fn impact_speed(&mut self, _: u32) -> i32 {
        board_input(0, &self.inp)
    }
    /// `Sfx_EvalCurve` 0x20d928 on the executable's curves
    fn eval_curve(&mut self, slot: u32, x: i32) -> i64 {
        tricky_game::sfxcalc::eval_slot(slot, x as i64)
    }
    /// `Music_CancelBreak` 0x2257d8, sent to the race's music once the update is back
    fn cancel_break(&mut self) {
        self.cancel_break = true;
    }
    /// `BankInstance_Reset` 0x20a9d8: stopped and freed once the update is back
    fn reset_instance(&mut self, inst: u32) {
        self.reset.push(inst);
    }
    fn run_snow_program(&mut self, table: u32, surface: u32, _: u32, vol: &mut i32, bend: &mut i32) {
        let w = self.words.entry((table, surface)).or_insert([0; 0x14]);
        self.bs.programs.run(table, surface, w, &self.inp, vol, bend);
    }
    /// `BankInstance_SetPitchBend` 0x21e7e0
    fn set_pitch_bend(&mut self, inst: u32, bend: i64) {
        self.bends.push((inst, bend));
    }
}

impl RiderLoops {
    fn ensure_slots(&mut self) {
        if self.slots.len() != bankmon::COUNT as usize {
            self.slots.resize_with(bankmon::COUNT as usize, || None);
        }
    }

    /// The queue's entries `played` started, top first, placed into the lowest free bank-monitor slot via
    /// `BankMonitor_FindFreeInstance` 0x20bce8 (`BankMonitor_AddInstance` 0x20bd68: fall-off and cull distances from
    /// the entry, distance known at once since the entry has a position, `d`).
    // STANDIN: the sound driver, for the bank's exported loop sample (tools/bnk/bnk2wav.py), silent until updated
    #[allow(clippy::too_many_arguments)]
    fn take_played(
        &mut self, played: Vec<(u32, (f32, f32))>, owner: usize, d: F, pan: (i16, i16), bs: &BoardSounds, commands: &mut Commands,
        (sources, panned, monitor): (&Assets<AudioSource>, &mut Assets<crate::panned::PannedSound>, &mut crate::panned::Monitor),
    ) {
        self.ensure_slots();
        let q = self.q.as_mut().expect("the queue");
        for (h, (cull, far)) in played.into_iter().rev() {
            let i = q.count.max(0) as usize;
            // what `SndSys_SetPendingVolume` did to the entry before it was played
            sndqueue::set_pending_volume(q, cull, far);
            let (far, cull) = (F(f32::from_bits(q.a6c[i])), F(f32::from_bits(q.a70[i])));
            q.count -= 1;
            let (id, update) = (q.id[i], q.a44[i][1]);
            let name = format!("board_{id}");
            let midi_pan = bs.pans.get(&name).copied().unwrap_or(64);
            let Some(h0) = bs.get_loop(&name) else { continue };
            // the monitor's instance, shared with the placed one-shots (`panned::Monitor`, row X6h6)
            let Some(slot) = monitor.add(crate::panned::Use::Loop, commands) else { continue };
            if let Some((src, panner)) = crate::panned::play(sources, &h0, midi_pan, panned) {
                let e = commands.spawn((AudioPlayer(src), PlaybackSettings { mode: PlaybackMode::Loop, volume: crate::ui::snd_volume(0.0), ..default() }, RiderLoop)).id();
                if std::env::var("TRICKY_BOARDLOG").is_ok() {
                    println!("board loop {name}: slot {slot} handle {h}, update {update:#x}");
                }
                self.slots[slot] = Some(Voice { owner, inst: LoopInstance { addr: h, volume: 0 }, update, name, e, bend: 0x40, far, cull, last: d, playing: true, pan, panner });
            }
        }
    }
    fn stop(&mut self, commands: &mut Commands, monitor: &mut crate::panned::Monitor) {
        for (k, slot) in self.slots.iter_mut().enumerate() {
            if let Some(v) = slot.take() {
                commands.entity(v.e).try_despawn();
                monitor.release(k);
            }
        }
        self.q = None;
    }

    /// `BankInstance_UpdatePositional` 0x20b700 on one occupied slot: culled beyond cull distance and restarted
    /// within it, Doppler pitch of the distance closed, volume falling off to none at fall-off distance (30 when 0),
    /// then scaled by channel slot 4 and truncated.
    #[allow(clippy::too_many_arguments)]
    fn update_positional(
        v: &mut Voice, d: F, pan: (i16, i16), dt: f32, bs: &BoardSounds, fx: f32, scale: f32, motion: u32,
        sinks: &mut Query<&mut AudioSink, With<RiderLoop>>,
    ) {
        if v.cull.ee() != 0.0 {
            v.playing = if v.playing { d.ee() <= v.cull.ee() } else { d.ee() < v.cull.ee() };
        }
        let (mut vol, mut pitch) = (0, F(1.0));
        if v.playing {
            if v.last.ee() != -1.0 {
                pitch = bankmon::doppler_pitch(v.last - d, F(dt));
            }
            v.pan = pan;
            v.panner.set(pan.0);
            let far = if v.far.ee() == 0.0 { F(30.0) } else { v.far };
            vol = bankmon::instance_distance_volume(v.inst.volume as u32, d, far).min(0x7f);
        }
        v.last = d;
        // the volume scaled by the slot's float, truncated
        let vol = tricky_game::sndlib::cvt_w((F(vol as f32) * F(scale)).ee());
        if let Ok(mut sink) = sinks.get_mut(v.e) {
            // the volume (0..127) on the bank program's own level; the bend as the driver bends the voice
            // (`SndHandle_SetPitchBend` 0x2d6a18 → `SNDVoice_CalcPitchMult`) on the monitor's pitch (4096 = 1).
            sink.set_volume(crate::ui::snd_volume(vol as f32 / 127.0 * bs.level(&v.name) * fx));
            let p = tricky_game::sndlib::cvt_w((pitch * F(4096.0)).ee()).clamp(0, 0x3fff) as f32 / 4096.0;
            sink.set_speed((bs.pitch(&v.name, v.bend as f32) * p).clamp(0.25, 4.0));
        }
        if std::env::var("TRICKY_BOARDLOG").is_ok() && v.inst.volume != 0 {
            println!("board loop {}: volume {} heard {vol} at {} m, pan {:?}, bend {} motion {motion}", v.name, v.inst.volume, d.ee(), v.pan, v.bend);
        }
    }

    /// One frame of the loops: started for a new ride, else each of the 64 monitor slots updated in index order
    /// (`cController::vf7` 0x21e9d0 -> `BankInstance_Update` 0x21e8f0). `riders` are the race's riders, the player's
    /// first; `view` is the listener's transposed view matrix (`race + 0xc0`, `Game_UpdateCameras` 0x17f390),
    /// `pan_on` is `career.sound_mode() != 0` (`0x32ca00` / career+0x1670), `dt` the monitor's step, `scale` channel
    /// slot 4's volume (`SndMgr_GetSlot` 0x211f38 with 4, instance +0x60).
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self, ride: Option<usize>, riders: &[&Rider], view: Option<[[f32; 4]; 4]>, pan_on: bool, dt: f32, bs: &BoardSounds, fx: f32, scale: f32,
        pm: &mut crate::pathmusic::PathMusic, commands: &mut Commands, sinks: &mut Query<&mut AudioSink, With<RiderLoop>>,
        (sources, panned, monitor): (&Assets<AudioSource>, &mut Assets<crate::panned::PannedSound>, &mut crate::panned::Monitor),
    ) {
        // a new ride, or a field of another size (a new heat), starts them again
        if ride != self.ride || (self.q.is_some() && riders.len() != self.riders.len()) {
            self.stop(commands, monitor);
            self.ride = ride;
        }
        if self.ride.is_none() {
            return;
        }
        self.ensure_slots();
        let start = self.q.is_none();
        if start {
            self.q = Some(Queue { header: sndqueue::play_opts_header(), ..Queue::with_capacity(8) });
            // `Audio_InitRiderSounds` 0x210a38: every rider of the race, its motion (+0x424) read below
            self.riders = riders
                .iter()
                .enumerate()
                .map(|(k, _)| LoopRider { addr: RIDER + 0x1_0000 * k as u32, flag_41c: (k == 0) as u32, ..Default::default() })
                .collect();
        }
        // each rider's motion word (+0x424, `Boarder_EnterMotionState` 0x11c710); a change mutes or unmutes its loops
        // as the motions' enter and exit routines do
        for (lr, r) in self.riders.iter_mut().zip(riders) {
            let (old, new) = (lr.motion, r.motion);
            lr.motion = new;
            if !start {
                for muted in tricky_game::states::motion_change_sfx_mutes(old, new) {
                    tricky_game::control::set_sfx_muted(&mut lr.w5ae4, &mut lr.w5af0, muted);
                }
            }
        }
        // each rider's emitter (+0x140) where the listener hears it (`cBXAudio::ListenerLocate` 0x20e730) through the
        // `Game_UpdateCameras` 0x17f390 transposed view matrix (`race + 0xc0`, `+X right, +Y up, +Z ahead`, cm) and
        // career pan flag (`0x32ca00` / career +0x1670).
        let located: Vec<(F, (i16, i16))> = riders
            .iter()
            .map(|r| {
                let p = game_vec(r.pos * 100.0);
                match tricky_game::sfxcalc::listener_locate(view, p, pan_on) {
                    Some(l) => (F(l.d2).sqrt(), l.pan.unwrap_or((0, 0))),
                    None => (F(1.0), (0, 0)),
                }
            })
            .collect();
        let env_for = |r: &Rider, lr: &LoopRider| (board_in(r), lr.motion, r.surface as u32, r.rail_word);
        let mut cancel = false;
        if start {
            for k in 0..riders.len() {
                let (inp, motion, surface, rail) = env_for(riders[k], &self.riders[k]);
                let q = self.q.as_mut().expect("the queue");
                let mut env = LoopEnv {
                    bs, words: &mut self.words, inp, motion, surface, rail, handle: &mut self.handle, played: Vec::new(), pending: (0.0, 0.0),
                    reset: Vec::new(), bends: Vec::new(), cancel_break: false,
                };
                sndqueue::start_rider_loops(q, &mut self.riders[k], &mut env);
                let played = env.played;
                let (d, pan) = located[k];
                self.take_played(played, k, d, pan, bs, commands, (sources, panned, monitor));
            }
            for slot in self.slots.iter_mut().flatten() {
                let (d, pan) = located[slot.owner];
                Self::update_positional(slot, d, pan, dt, bs, fx, scale, self.riders[slot.owner].motion, sinks);
            }
        } else {
            // `cController::vf7` 0x21e9d0 -> `BankInstance_Update` 0x21e8f0: iterate the 64 instance slots in index
            // order; each occupied slot runs its loop callback then `BankInstance_UpdatePositional` 0x20b700. A reset
            // frees its slot and a replacement takes the lowest free slot (`BankMonitor_FindFreeInstance` 0x20bce8).
            for k in 0..bankmon::COUNT as usize {
                let Some((owner, update)) = self.slots[k].as_ref().map(|v| (v.owner, v.update)) else { continue };
                let (inp, motion, surface, rail) = env_for(riders[owner], &self.riders[owner]);
                let q = self.q.as_mut().expect("the queue");
                let mut env = LoopEnv {
                    bs, words: &mut self.words, inp, motion, surface, rail, handle: &mut self.handle, played: Vec::new(), pending: (0.0, 0.0),
                    reset: Vec::new(), bends: Vec::new(), cancel_break: false,
                };
                if let Some(v) = self.slots[k].as_mut() {
                    sndqueue::update_loop(update, q, &mut v.inst, &mut self.riders[owner], &mut env);
                }
                let LoopEnv { played, reset, bends, cancel_break, .. } = env;
                cancel |= cancel_break;
                for (h, bend) in bends {
                    for v in self.slots.iter_mut().flatten() {
                        if v.inst.addr == h {
                            v.bend = bend;
                        }
                    }
                }
                for (k, slot) in self.slots.iter_mut().enumerate() {
                    if let Some(v) = slot {
                        if reset.contains(&v.inst.addr) {
                            commands.entity(v.e).try_despawn();
                            *slot = None;
                            monitor.release(k);
                        }
                    }
                }
                let (d, pan) = located[owner];
                self.take_played(played, owner, d, pan, bs, commands, (sources, panned, monitor));
                if let Some(v) = self.slots[k].as_mut() {
                    let (vd, vpan) = located[v.owner];
                    Self::update_positional(v, vd, vpan, dt, bs, fx, scale, self.riders[v.owner].motion, sinks);
                }
            }
        }
        if cancel {
            pm.cancel_break();
        }
    }
}

/// A voice of the rider's loops.
#[derive(Component)]
pub struct RiderLoop;

/// piecewise-linear curve through points, clamped at the ends
fn curve(pts: &[(f32, f32)], x: f32) -> f32 {
    if x <= pts[0].0 { return pts[0].1; }
    for w in pts.windows(2) { if x <= w[1].0 { return w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0); } }
    pts[pts.len() - 1].1
}

#[derive(Component, Clone, Copy, PartialEq)]
pub enum BoardLoop { Wind, Boost }

#[derive(Resource, Default)]
pub struct BoardSounds { pub on: bool, files: HashMap<String, Handle<AudioSource>>, programs: Programs,
    /// per program (bank tags): root note, bend range (semitones), volume, detune (cents)
    meta: HashMap<String, (f32, f32, f32, f32)>,
    /// per program: its first layer's pan byte (64 the middle; row X6h5)
    pans: HashMap<String, u8> }

impl BoardSounds {
    pub fn get(&self, name: &str) -> Option<Handle<AudioSource>> { self.files.get(name).cloned() }
    /// the loop part of a looping sample (else the whole sample)
    fn get_loop(&self, name: &str) -> Option<Handle<AudioSource>> { self.files.get(&format!("{name}_loop")).or(self.files.get(name)).cloned() }
    /// The sound driver's pitch (`SNDVoice_CalcPitchMult`): cents = detune − (root − 60)·100 +
    /// (bend − 64)·range·100/64, ratio 2^(cents/1200); bend does nothing without a range.
    pub fn pitch(&self, name: &str, bend: f32) -> f32 {
        let (root, range, _, detune) = self.meta.get(name).copied().unwrap_or((60.0, 0.0, 127.0, 0.0));
        let cents = detune - (root - 60.0) * 100.0 + (bend - 64.0) * range * 100.0 / 64.0;
        2f32.powf(cents / 1200.0)
    }
    pub fn level(&self, name: &str) -> f32 { self.meta.get(name).map_or(1.0, |m| m.2 / 127.0) }
}

/// The rider's sound banks and snow programs as they are on the player's disc (row X6a), in the form
/// `tools/bnk/bnk2wav.py` exported them to `audio/bnk/`: for every program of the course's BANKS.INF `MAIN`
/// (slot 0, `zbxsfx.bnk`, "sfx") and `BOARD` (slot 1, `zboard.bnk`, "board") banks (`Audio_LoadInGameConfig`
/// 0x211098, `tricky_data::audiocfg::ingame_banks`), its first layer's sample cut after the loop end
/// (`<prefix>_<program>`), the loop alone (`<prefix>_<program>_loop`), and its root note, bend range, volume and
/// detune; and `DATA/CONFIG/SNOW.INF`'s text.
pub struct DiscSounds { pub wavs: Vec<(String, Vec<u8>)>, pub meta: HashMap<String, (f32, f32, f32, f32)>, pub pans: HashMap<String, u8>, pub snow_inf: String }

pub fn disc_sounds(disc: &str, course_key: &[u8]) -> Option<DiscSounds> {
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(disc).ok()?);
    files.mount_game_archives().ok()?;
    let inf = files.load("data/config/banks.inf").ok().flatten()?;
    let cfg = tricky_data::audiocfg::ingame_banks(&inf, course_key);
    let mut out = DiscSounds { wavs: Vec::new(), meta: HashMap::new(), pans: HashMap::new(), snow_inf: String::new() };
    for (slot, prefix) in [(0u32, "sfx"), (1, "board")] {
        // the slot's last load wins, as `BankManager_LoadIfChanged` 0x20a460 leaves it
        let load = cfg.loads.iter().rfind(|l| l.slot == slot)?;
        let raw = files.load(&String::from_utf8_lossy(&load.path)).ok().flatten()?;
        let bank = tricky_data::bnk::parse(&raw)?;
        for (i, prog) in &bank.programs {
            let Some(l) = prog.layers.first() else { continue };
            out.wavs.push((format!("{prefix}_{i}"), l.wav()));
            if let Some(w) = l.loop_wav() { out.wavs.push((format!("{prefix}_{i}_loop"), w)); }
            out.meta.insert(format!("{prefix}_{i}"), (l.root as f32, l.bend_range as f32, l.vol as f32, l.detune as f32));
            out.pans.insert(format!("{prefix}_{i}"), l.pan);
        }
    }
    out.snow_inf = String::from_utf8_lossy(&files.load("data/config/snow.inf").ok().flatten()?).into_owned();
    Some(out)
}

pub fn setup_board_sound(mut commands: Commands, level: Res<LevelRes>, mut assets: ResMut<Assets<AudioSource>>) {
    commands.insert_resource(RiderLoops::default());
    let audio_of = |p: &std::path::Path| p.parent().and_then(|p| p.parent()).map(|p| p.join("audio"));
    let given = std::path::absolute(&level.0.dir).unwrap_or(level.0.dir.clone());
    let real = std::fs::canonicalize(&level.0.dir).unwrap_or(given.clone());
    let Some(dir) = [audio_of(&given), audio_of(&real)].into_iter().flatten().find(|d| d.join("bnk").is_dir()) else {
        // no export: the banks from the player's disc (row X6a)
        let mut s = BoardSounds::default();
        let track = level.0.dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let key = tricky_data::aip::big_name(&track).unwrap_or("gari").to_ascii_uppercase();
        if let Some(d) = std::env::var("TRICKY_DISC").ok().and_then(|p| disc_sounds(&p, key.as_bytes())) {
            for (name, bytes) in d.wavs { s.files.insert(name, assets.add(AudioSource { bytes: bytes.into() })); }
            s.meta = d.meta;
            s.pans = d.pans;
            s.programs = Programs::parse(&d.snow_inf);
            s.on = s.files.contains_key("board_4") && s.programs.0.iter().any(|m| !m.is_empty());
            println!("board sounds: {} samples, {} snow programs from the disc{}", s.files.len(), s.programs.0.iter().map(Vec::len).sum::<usize>(), if s.on { "" } else { " (not used)" });
        }
        commands.insert_resource(s);
        return;
    };
    let mut s = BoardSounds::default();
    for e in std::fs::read_dir(dir.join("bnk")).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "wav") {
            if let (Some(stem), Ok(bytes)) = (p.file_stem().map(|x| x.to_string_lossy().to_string()), std::fs::read(&p)) {
                s.files.insert(stem, assets.add(AudioSource { bytes: bytes.into() }));
            }
        }
    }
    s.programs = std::fs::read_to_string(dir.join("snow.inf")).map(|t| Programs::parse(&t)).unwrap_or_default();
    // the banks' program settings (written by tools/bnk/bnk2wav.py)
    for prefix in ["board", "sfx"] {
        let Ok(text) = std::fs::read_to_string(dir.join("bnk").join(format!("{prefix}.json"))) else { continue };
        let Ok(v) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&text) else { continue };
        for (k, m) in v {
            let g = |n: &str, d: f64| m.get(n).and_then(|x| x.as_f64()).unwrap_or(d) as f32;
            s.meta.insert(format!("{prefix}_{k}"), (g("root", 60.0), g("bend", 0.0), g("vol", 127.0), g("detune", 0.0)));
            s.pans.insert(format!("{prefix}_{k}"), g("pan", 64.0) as u8);
        }
    }
    s.on = s.files.contains_key("board_4") && s.programs.0.iter().any(|m| !m.is_empty());
    println!("board sounds: {} samples, {} snow programs{}", s.files.len(), s.programs.0.iter().map(Vec::len).sum::<usize>(), if s.on { "" } else { " (not used)" });
    commands.insert_resource(s);
}

/// What changed since last frame.
#[derive(Default)]
pub struct Last { vel: Vec3, grounded: bool, crashed: bool, grab: u8, boosting: bool, mult: u32, speed_t: f32, spin_t: f32, respawns: u32, uber: bool }

#[allow(clippy::too_many_arguments)]
pub fn board_sound(
    time: Res<Time>, rider: Res<RiderRes>, game: Res<ui::Game>, mode: Res<Mode>, sounds: Res<crate::sound::Sounds>, bs: Res<BoardSounds>,
    list: Res<crate::LevelList>, mut rl: ResMut<RiderLoops>, mut pm: ResMut<crate::pathmusic::PathMusic>,
    mut commands: Commands, mut loops: Query<(Entity, &BoardLoop, &mut AudioSink), Without<RiderLoop>>, mut sinks: Query<&mut AudioSink, With<RiderLoop>>, mut last: Local<Last>,
    (cam, exact_cam, opponents, levels, tick, career): (Query<&GlobalTransform, With<Camera3d>>, Res<crate::CamRes>, Res<crate::Opponents>, Res<ui::AudioLevels>, Res<crate::GameTick>, Res<ui::CareerRes>),
    (sources, mut panned, mut monitor): (Res<Assets<AudioSource>>, ResMut<Assets<crate::panned::PannedSound>>, ResMut<crate::panned::Monitor>),
) {
    if !bs.on { return; }
    let r: &Rider = &rider.0;
    let dt = time.delta_secs().max(1e-4);
    // paused, the riders' updates (which drive these) don't run, and what plays is held by `Audio_PauseAll` 0x2153f8
    // (`panned::pause_all`); in the menus no race runs
    if game.screen == ui::Screen::Paused { return; }
    let fx = if sounds.effects && *mode == Mode::Ride && game.screen != ui::Screen::Menu { 1.0 } else { 0.0 };
    // each one-shot takes a bank-monitor instance as it starts (`SndSys_PlayPending` 0x20c948 →
    // `BankMonitor_AddInstance` 0x20bd68; none free stops it), freed when it ends (`panned::watch_shots`)
    let play = |commands: &mut Commands, monitor: &mut crate::panned::Monitor, name: &str, vol: f32, speed: f32| {
        if fx <= 0.0 { return; }
        if let Some(h) = bs.get(name) {
            let e = commands.spawn((AudioPlayer::new(h), PlaybackSettings { mode: PlaybackMode::Despawn, volume: crate::ui::snd_volume(vol * bs.level(name) * 0.9), speed: speed * bs.pitch(name, 64.0), ..default() })).id();
            monitor.add_shot(e, commands);
        }
    };
    // the rider's loops, the game's
    let ride = (*mode == Mode::Ride && game.screen != ui::Screen::Menu).then_some(list.current);
    let riders: Vec<&Rider> = std::iter::once(r).chain(opponents.0.iter().map(|o| &o.rider)).collect();
    // the game updates its bank instances once a drawn frame by the ticks run since the last (`cGame::vf6` 0x1811a0 →
    // `Audio_InGameUpdate` 0x20ee58 with game+0x50 / 60 → `Audio_UpdateSystems` 0x21eb70 → `cController::vf7`
    // 0x21e9d0 → `BankInstance_Update`): so a frame that ran none leaves them as they are (`GameTick`, row E1a4)
    if tick.n > 0 {
        let pan_on = career.0.sound_mode() != 0;
        let view = listener_view(*mode == Mode::Ride && exact_cam.1, &exact_cam.0, cam.single().ok());
        rl.frame(ride, &riders, view, pan_on, tick.dt(), &bs, fx, levels.slot(4), &mut pm, &mut commands, &mut sinks, (&sources, &mut panned, &mut monitor));
    }
    // the game values, in cm/s
    let fwd = r.forward();
    let load = r.vel.dot(fwd).abs() * 100.0;
    // the surface's sound group (`Sfx_SurfaceSoundType` 0x20f908) for the one-shots below
    let g = tricky_game::sfxcalc::surface_sound_type(r.motion, r.rail_word, r.surface as u32);
    // big air: the wind comes up as the music ducks (`Audio_BigAirMusicDuck` 0x21b828, run by `pathmusic` on the
    // game's music system): started when the duck starts (`Audio_PlayBigAirWind` 0x20f630, sound (0, 0x20) of
    // zbxsfx, taking a bank-monitor instance not freed when done: queue +0x7c 0) and stopped when it ends
    // (`Audio_CancelMusicDuck` 0x20f8c0, which frees it); the bank monitor scales it by its volume slot +0x38a0 each
    // tick (`BankInstance_UpdatePositional` 0x20b700, +0x60)
    let (ducking, want) = match pm.wind() {
        crate::pathmusic::Wind::On(v) => (true, v * bs.level("sfx_32")),
        crate::pathmusic::Wind::Off => (false, 0.0),
        // STANDIN: without the game's music system, the duck's start and end by our air time, its level and our
        // smoothing
        crate::pathmusic::Wind::NoEngine => {
            let t_air = if !r.grounded && r.rail.is_none() { r.air_time } else { 0.0 };
            let ducking = t_air > 1.5 && r.crashed <= 0.0;
            let duck = if ducking { (1.0 - (1.0 - 16.0 / 127.0) * 0.5 * t_air).clamp(16.0 / 127.0, 1.0) } else { 1.0 };
            (ducking, (1.0 - duck) * bs.level("sfx_32") * 0.8)
        }
    };
    let exact = pm.wind() != crate::pathmusic::Wind::NoEngine;
    let wind = loops.iter().find(|l| *l.1 == BoardLoop::Wind).map(|l| l.0);
    match wind {
        None if ducking && fx > 0.0 => {
            if let Some(h) = bs.get_loop("sfx_32") {
                let e = commands.spawn((AudioPlayer::new(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: crate::ui::snd_volume(if exact { want * fx } else { 0.0 }), ..default() }, BoardLoop::Wind)).id();
                monitor.add_shot(e, &mut commands);
            }
        }
        Some(e) if !ducking || fx <= 0.0 => {
            commands.entity(e).despawn();
            monitor.release_shot(e);
        }
        _ => {}
    }
    for (_, kind, mut sink) in &mut loops {
        if *kind == BoardLoop::Wind {
            if exact {
                sink.set_volume(crate::ui::snd_volume(want * fx));
            } else {
                let now = sink.volume().to_linear();
                sink.set_volume(Volume::Linear(now + (crate::ui::snd_gain(want * fx) - now) * (1.0 - (-dt * 30.0).exp())));
            }
        }
    }
    // one-shots
    // STANDIN: without the disc's banks (`racespeech` runs `Sfx_UpdateAir` 0x217d50 on them, row X6j), the landing
    // sound by the speed into the snow on the exported samples
    let landed = r.grounded && !last.grounded && r.crashed <= 0.0 && std::env::var("TRICKY_DISC").is_err();
    if landed {
        // the impact: speed into the snow at touchdown (cm/s)
        let impact = (-last.vel.dot(r.normal)).max(0.0) * 100.0;
        play(&mut commands, &mut monitor, &format!("board_{}", g * 8 + 1), curve(&[(100.0, 22.0), (300.0, 60.0), (800.0, 100.0), (1200.0, 127.0)], impact) / 127.0, 1.0);
    }
    if !r.grounded && last.grounded && r.rail.is_none() && r.crashed <= 0.0 {
        play(&mut commands, &mut monitor, &format!("board_{}", g * 8 + 2), (load * 127.0 / 1000.0).clamp(64.0, 127.0) / 127.0, 1.0);
    }
    if r.crashed > 0.0 && !last.crashed {
        let impact = last.vel.length() * 100.0;
        let id = if matches!(r.prev_surface, 3 | 4) { 64 } else { 48 + (time.elapsed_secs() * 1000.0) as u32 % 3 };
        play(&mut commands, &mut monitor, &format!("sfx_{id}"), curve(&[(100.0, 80.0), (800.0, 90.0), (1200.0, 105.0), (1600.0, 127.0)], impact) / 127.0, 1.0);
    }
    if r.grab != 0 && last.grab == 0 { play(&mut commands, &mut monitor, "sfx_119", 0.7, 1.0); }
    if r.multiplier > last.mult { play(&mut commands, &mut monitor, &format!("sfx_{}", if r.multiplier >= 5 { 118 } else if r.multiplier >= 3 { 117 } else { 116 }), 1.0, 1.0); }
    if r.speed_timer > last.speed_t + 0.5 { play(&mut commands, &mut monitor, "sfx_115", 1.0, 1.0); }
    if r.spin_timer > last.spin_t + 0.5 { play(&mut commands, &mut monitor, "sfx_114", 1.0, 1.0); }
    if r.respawns > last.respawns { play(&mut commands, &mut monitor, "sfx_123", 1.0, 1.0); }
    if r.uber_ready() && !last.uber { play(&mut commands, &mut monitor, "sfx_107", 1.0, 1.0); }
    // boost (`Sfx_UpdateBoost` 0x2192a8 / `Sfx_UpdateBoostStop` 0x219760 / `Sfx_OnBoost` 0x2197d8):
    // loop the meter-tier boost sound (0x78 / 0x79 / 0x7a) while held, and fade out smoothly on release
    // instead of hard-despawning (matching SPU2 mode-1 key-off release tail).
    if r.boosting && !last.boosting {
        // Stop any fading previous boost voice before starting a fresh one
        for (e, kind, _) in &loops {
            if *kind == BoardLoop::Boost {
                commands.entity(e).despawn();
                monitor.release_shot(e);
            }
        }
        let id = if r.boost > f32::from_bits(0x3f2a_7e78) || r.tricky() {
            120
        } else if r.boost > f32::from_bits(0x3eaa_d18b) {
            121
        } else {
            122
        };
        let name = format!("sfx_{id}");
        if fx > 0.0 {
            let (handle, mode) = match bs.get_loop(&name) {
                Some(h) => (Some(h), PlaybackMode::Loop),
                None => (bs.get(&name), PlaybackMode::Despawn),
            };
            if let Some(h) = handle {
                let vol = crate::ui::snd_volume(0.8 * bs.level(&name) * fx);
                let speed = bs.pitch(&name, 64.0);
                let e = commands
                    .spawn((
                        AudioPlayer::new(h),
                        PlaybackSettings { mode, volume: vol, speed, ..default() },
                        BoardLoop::Boost,
                    ))
                    .id();
                monitor.add_shot(e, &mut commands);
            }
        }
    }
    if !r.boosting && last.boosting && r.boost <= 0.0 {
        play(&mut commands, &mut monitor, "sfx_108", 0.8, 1.0);
    }
    if !r.boosting {
        for (e, kind, mut sink) in &mut loops {
            if *kind == BoardLoop::Boost {
                let cur = sink.volume().to_linear();
                let next = cur * (-dt * 18.0).exp();
                if next < 0.005 {
                    commands.entity(e).despawn();
                    monitor.release_shot(e);
                } else {
                    sink.set_volume(Volume::Linear(next));
                }
            }
        }
    }
    *last = Last { vel: r.vel, grounded: r.grounded || r.rail.is_some(), crashed: r.crashed > 0.0, grab: r.grab, boosting: r.boosting, mult: r.multiplier, speed_t: r.speed_timer, spin_t: r.spin_timer,
        respawns: r.respawns, uber: r.uber_ready() };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row X6a: the banks read from the disc are what `tools/bnk/bnk2wav.py` exported (TRICKY_DISC and
    /// TRICKY_BNK_EXPORT = an `audio` folder with `bnk/` and `snow.inf`; skipped without them).
    #[test]
    fn disc_sounds_match_the_bnk2wav_export() {
        let (Ok(disc), Ok(export)) = (std::env::var("TRICKY_DISC"), std::env::var("TRICKY_BNK_EXPORT")) else { return };
        let export = std::path::PathBuf::from(export);
        let d = disc_sounds(&disc, b"GARI").expect("banks from the disc");
        let wavs: HashMap<_, _> = d.wavs.into_iter().collect();
        let mut n = 0;
        for e in std::fs::read_dir(export.join("bnk")).unwrap().flatten() {
            let p = e.path();
            let stem = p.file_stem().unwrap().to_string_lossy().to_string();
            // the export's extra layers and premixes are not used by the app
            if p.extension().is_none_or(|x| x != "wav") || stem.ends_with("_mix") || stem.contains("_l") && !stem.ends_with("_loop") { continue; }
            let want = std::fs::read(&p).unwrap();
            assert!(wavs.get(&stem) == Some(&want), "{stem} differs from the export");
            n += 1;
        }
        assert!(n > 100, "only {n} samples compared");
        for prefix in ["board", "sfx"] {
            let text = std::fs::read_to_string(export.join("bnk").join(format!("{prefix}.json"))).unwrap();
            let v: HashMap<String, serde_json::Value> = serde_json::from_str(&text).unwrap();
            for (k, m) in v {
                let g = |n: &str| m[n].as_f64().unwrap() as f32;
                assert_eq!(d.meta[&format!("{prefix}_{k}")], (g("root"), g("bend"), g("vol"), g("detune")), "{prefix}_{k}");
            }
        }
        assert_eq!(d.snow_inf.replace("\r", ""), std::fs::read_to_string(export.join("snow.inf")).unwrap().replace("\r", ""));
    }

    #[test]
    fn snow_inf() {
        let text = "[PACK]\n[ICE]\n    [GLIDE]\n        Load Dig\n        Map 127\n        AssignVol\n        Load 64\n        AssignBend\n[POWDER]\n    [GLIDE]\n        Load Slip\n        Bound 0, 10\n        AssignVol\n";
        let p = Programs::parse(text);
        let b = BoardIn { normal: [1.0, 0.0, 0.0, 0.0], vel: [300.0, 0.0, 0.0, 0.0], f160: -50.0, f214: 0.5 };
        let run = |surface: u32| {
            let (mut w, mut vol, mut bend) = ([0; 0x14], 0, 64);
            p.run(sndqueue::GLIDE_PROGRAMS, surface, &mut w, &b, &mut vol, &mut bend);
            (vol, bend)
        };
        let (ice, pow) = (run(3), run(1));
        assert_eq!(ice.1, 64);
        assert!((0..=127).contains(&ice.0));
        assert!(pow.0 <= 10);
    }

    #[test]
    fn listener_matrix_and_pan_match_game_update_cameras_and_career_mode() {
        // Camera at origin looking down Bevy -Z (+Y game forward, +Z game up, +X right)
        let cam = GlobalTransform::from(Transform::IDENTITY);
        let m = listener_matrix(&cam);
        // Rider 3 m right, 2 m up, 5 m ahead in Bevy => game cm [300, 500, 200]
        let p = game_vec(Vec3::new(3.0, 2.0, -5.0) * 100.0);
        // Career default sound_mode (+0x1670 / 0x32ca00) is 2 (stereo -> pan enabled).
        let (career, _) = tricky_game::career::CareerFile::open(None, 0, 1, None);
        assert_eq!(career.sound_mode(), 2);
        let stereo = tricky_game::sfxcalc::listener_locate(Some(m), p, career.sound_mode() != 0).unwrap();
        // Proven +Y up (NOT down): x = 3.0, y = (200 + 25)*0.01 = 2.25, z = (500 - 100)*0.01 = 4.0
        assert!((stereo.d2 - (3.0f32 * 3.0 + 2.25 * 2.25 + 4.0 * 4.0)).abs() < 1e-4);
        let (az, el) = stereo.pan.expect("stereo pan enabled");
        assert!(az > 0 && el > 0, "right & up should give positive azimuth/elevation, got ({az}, {el})");
        // Mono (sound_mode == 0 -> pan off) produces identical distance and no pan angles.
        let mono = tricky_game::sfxcalc::listener_locate(Some(m), p, false).unwrap();
        assert_eq!(mono.d2, stereo.d2);
        assert!(mono.pan.is_none());
    }

    #[test]
    fn exact_cam_view_matrix_feeds_listener_locate_directly() {
        let mut exact = tricky_game::race::ChaseCam::default();
        let world = tricky_game::collide::CollisionWorld::default();
        let r = Rider::new(Vec3::new(12.0, 3.5, -8.0), 0.45);
        exact.update(&world, &r, 1.0 / 60.0);

        // When exact camera is active, `listener_view` returns `ExactCam::view_matrix` (`race +0xc0`) directly.
        let fallback_tf = GlobalTransform::from(Transform::from_xyz(999.0, 0.0, 0.0));
        let exact_mat = listener_view(true, &exact, Some(&fallback_tf)).unwrap();
        assert_eq!(exact_mat, exact.view_matrix);
        // When an override camera (menu/intro/free cam) is active, it falls back to `listener_matrix`.
        let fallback_mat = listener_view(false, &exact, Some(&fallback_tf)).unwrap();
        assert_eq!(fallback_mat, listener_matrix(&fallback_tf));
        assert!(listener_view(false, &exact, None).is_none());

        // `ExactCam::view_matrix` agrees directly with `listener_matrix` built from `ExactCam`'s Bevy pose
        // and locates the rider in front of the chase camera with matching distance and pan.
        let bevy_tf = GlobalTransform::from(Transform {
            translation: exact.pos,
            rotation: exact.rotation(),
            scale: Vec3::ONE,
        });
        let p = game_vec(r.pos * 100.0);
        let from_exact = tricky_game::sfxcalc::listener_locate(Some(exact_mat), p, true).unwrap();
        let from_bevy = tricky_game::sfxcalc::listener_locate(Some(listener_matrix(&bevy_tf)), p, true).unwrap();
        assert!((from_exact.d2 - from_bevy.d2).abs() < 1e-3, "d2 mismatch: {} vs {}", from_exact.d2, from_bevy.d2);
        let (az_e, el_e) = from_exact.pan.unwrap();
        let (az_b, el_b) = from_bevy.pan.unwrap();
        assert!((az_e as i32 - az_b as i32).abs() <= 2, "az mismatch: {az_e} vs {az_b}");
        assert!((el_e as i32 - el_b as i32).abs() <= 2, "el mismatch: {el_e} vs {el_b}");
    }

    #[test]
    fn rider_motion_word_and_wipeout_surface_ten() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        assert_eq!(r.motion, 1);
        r.surface = 3; // ice
        r.set_motion(2);
        assert_eq!(r.motion, 2);
        assert_eq!(r.surface, 3);
        // `WipeoutMotion_Enter` 0x10c198 saves +0x290 into +0x310 and sets +0x290 = 10 -> surface sound type 7.
        r.set_motion(5);
        assert_eq!(r.motion, 5);
        assert_eq!(r.prev_surface, 3);
        assert_eq!(r.surface, 10);
        assert_eq!(tricky_game::sfxcalc::surface_sound_type(r.motion, 0, r.surface as u32), 7);
        r.set_motion(6);
        assert_eq!(r.motion, 6);
    }

    #[test]
    fn bank_monitor_slot_allocation_and_reuse_order() {
        let mut slots: Vec<Option<u32>> = vec![None; bankmon::COUNT as usize];
        // Allocate slots 0, 1, 2 sequentially (`BankMonitor_FindFreeInstance` 0x20bce8).
        for h in 1..=3 {
            let k = find_free_slot(&slots).unwrap();
            assert_eq!(k as u32, h - 1);
            slots[k] = Some(h);
        }
        // Resetting slot 1 lets the next start reclaim slot 1 (lowest free), preserving monitor slot order.
        slots[1] = None;
        let k = find_free_slot(&slots).unwrap();
        assert_eq!(k, 1);
        slots[k] = Some(4);
        assert_eq!(find_free_slot(&slots), Some(3));
    }
}
