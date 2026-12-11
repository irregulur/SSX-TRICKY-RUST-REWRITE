//! The bank monitor's sounds (rows X6h5, X6h6): placed sounds, their stereo pan, their cull and their fade.
//!
//! Pan: Bevy's `AudioSink` has no pan, so a placed sound plays through [`PannedSound`], our source that scales its
//! two output channels by levels the game's logic sets while it plays: `BankInstance_SetPan` 0x20ac50 (sent only
//! when the angle moved more than 0x1ff), `SndHandle_SetPan` 0x2d3480 (each layer's own pan + the angle) and the
//! sound library's levels for that angle (`tricky_game::libsnd_alloc::stereo_pan_levels`, `SndVoice_UpdatePan`
//! 0x2dd560). A program of several layers plays them as parts of one source, each at its own pan.
//!
//! Monitor: the 64 instances of `cBankMonitor` ([`Monitor`]): a sound started from the queue takes the first one
//! `BankMonitor_FindFreeInstance` 0x20bce8 finds free, or done and marked to be freed when done
//! (`BankInstance_IsFree` 0x20aa20); the riders' loops (`boardsound.rs`) and the sounds heard from no place
//! ([`Use::Shot`]: menu and HUD sounds, the world's emitters, the placing sound) take theirs from it too. A placed one-shot
//! ([`Placed`], an instance entity) keeps its instance after its voice ends, until a later start frees it, and
//! [`update_placed`] runs `BankInstance_UpdatePositional` 0x20b700 on it each frame: the cull (stopped past it with
//! the driver's fade, started again from its beginning within it), the Doppler pitch, the pan and the fall-off.

use bevy::audio::{AddAudioSource, AudioSinkPlayback, Decodable, PlaybackMode, Source};
use bevy::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use tricky_game::ps2f::F;

/// The two levels the source plays at now (f32 bits), left and right.
#[derive(Default)]
pub struct Levels { l: AtomicU32, r: AtomicU32 }

impl Levels {
    fn set(&self, l: f32, r: f32) {
        self.l.store(l.to_bits(), Ordering::Relaxed);
        self.r.store(r.to_bits(), Ordering::Relaxed);
    }
    fn get(&self) -> (f32, f32) {
        (f32::from_bits(self.l.load(Ordering::Relaxed)), f32::from_bits(self.r.load(Ordering::Relaxed)))
    }
}

/// One play of a program: each layer's sample (a wav's bytes) with its own levels, its own pitch (its random
/// pitch, a ratio to the sample's rate) and its loop.
#[derive(Asset, TypePath, Clone)]
pub struct PannedSound { parts: Vec<(Arc<[u8]>, Arc<Levels>, f32, Option<(usize, usize)>)> }

/// A layer to play: its wav, its pan byte (tag 0x0c, 64 the middle), its random pan range (tag 0x0d) and, for a
/// layer of a program of several, its own random pitch range in cents (tag 0x11; a program of one layer draws its
/// pitch with the voice's, [`Pitch`]) and, for a looping layer of such a program, its loop: the frames of `bytes`
/// it goes back to and where it turns back (an SPU voice runs its sample from the start and then loops between
/// the sample's loop points by itself, each layer's voice apart).
#[derive(Clone)]
pub struct Layer { pub bytes: Arc<[u8]>, pub pan: u8, pub pan_rand: u8, pub pitch_rand: i32, pub loop_at: Option<(usize, usize)> }

/// The pan side of a bank instance: the angle last sent (+0xac, 0xffff after `BankInstance_Reset` 0x20a9d8) and
/// each voice's program pan (+0x4a) with the levels its part plays at.
pub struct Pan { sent: u32, bases: Vec<(u16, Arc<Levels>)> }

impl Pan {
    /// `BankInstance_SetPan` 0x20ac50 (the angle, 0x10000 to a turn): nothing unless it moved more than 0x1ff from
    /// the one last sent; else `SndHandle_SetPan` 0x2d3480 sets each of the handle's voices' angle to its program
    /// pan + it and `SndVoice_UpdatePan` 0x2dd560 its levels. Whether it was sent.
    pub fn set(&mut self, angle: i16) -> bool {
        let pan = angle as u16 as u32;
        if pan.wrapping_sub(self.sent).wrapping_add(0x1ff) < 0x3ff { return false; }
        self.sent = pan;
        for (base, levels) in &self.bases {
            levels_at(levels, base.wrapping_add(pan as u16));
        }
        true
    }
    /// The levels the first voice plays at now, left and right.
    pub fn levels(&self) -> (f32, f32) { self.bases.first().map_or((0.0, 0.0), |b| b.1.get()) }
}

fn levels_at(levels: &Levels, angle: u16) {
    // channel 0 is the speaker at 0x4000, on the listener's right (`ListenerLocate`'s +x is the camera's
    // right, its angle atan2(x, z)); channel 1 the left: the MIDI pan 0 (hard left) is 0xc000 in
    // `Snd_MidiPanToPan`'s table, and `SndVoice_UpdateVolume` 0x2dc8e8 writes a hardware voice's levels
    // channel 1 then channel 0 (+0x16, +0x17), the SPU2's left then right (inferred).
    let [right, left] = tricky_game::libsnd_alloc::stereo_pan_levels(angle as u32);
    levels.set(left as f32 / 32768.0, right as f32 / 32768.0);
}

/// `SndVoice_PlayLayer` 0x2d59d8's pan: the layer's pan byte, moved by `Snd_RandRange` 0x2dff90 of its random range
/// (held to 0..127) when it has one, through `Snd_MidiPanToPan` 0x2d6910. Drawn before the layer's random pitch.
pub fn layer_pan(pan: u8, pan_rand: u8) -> u16 {
    let mut midi = pan as i8 as i32;
    if pan_rand != 0 {
        midi = midi.wrapping_add(tricky_game::sndlib::snd_rand_range(pan_rand as i8 as i32)).clamp(0, 0x7f);
    }
    tricky_game::sndmidi::midi_pan_to_pan(midi as u8)
}

/// A new play of `layers` (each layer's voice at its program pan until the first [`Pan::set`]), each layer's random
/// pan drawn and then its random pitch, layer after layer (`SndVoice_PlayLayer` 0x2d59d8).
pub fn play_layers(layers: &[Layer], panned: &mut Assets<PannedSound>) -> (Handle<PannedSound>, Pan) {
    let mut parts = Vec::new();
    let mut bases = Vec::new();
    for l in layers {
        let levels = Arc::new(Levels::default());
        let base = layer_pan(l.pan, l.pan_rand);
        levels_at(&levels, base);
        let ratio = if l.pitch_rand != 0 { Pitch::Cents(0, l.pitch_rand).draw() } else { 1.0 };
        parts.push((l.bytes.clone(), levels.clone(), ratio, l.loop_at));
        bases.push((base, levels));
    }
    (panned.add(PannedSound { parts }), Pan { sent: 0xffff, bases })
}

/// A new play of `src` (its bytes, from `sources`), one layer with the pan byte `midi_pan` (64 the middle).
pub fn play(sources: &Assets<AudioSource>, src: &Handle<AudioSource>, midi_pan: u8, panned: &mut Assets<PannedSound>) -> Option<(Handle<PannedSound>, Pan)> {
    let bytes = sources.get(src)?.bytes.clone();
    Some(play_layers(&[Layer { bytes, pan: midi_pan, pan_rand: 0, pitch_rand: 0, loop_at: None }], panned))
}

/// One part as it plays: its samples, channels, the frame it is at and its loop, levels, whether it still plays,
/// and its resampling (the step through the sample per frame out, where it is between two frames, and those two
/// frames).
pub struct Part {
    pcm: Vec<i16>,
    ch: u16,
    at: usize,
    loop_at: Option<(usize, usize)>,
    levels: Arc<Levels>,
    live: bool,
    step: f32,
    frac: f32,
    cur: Option<(f32, f32)>,
    next: Option<(f32, f32)>,
    primed: bool,
}

impl Part {
    fn frame(&mut self) -> Option<(f32, f32)> {
        let ch = self.ch as usize;
        if let Some((start, end)) = self.loop_at {
            if self.at >= end { self.at = start; }
        }
        let i = self.at * ch;
        let a = *self.pcm.get(i)?;
        let b = if ch == 1 { a } else { self.pcm.get(i + 1).copied().unwrap_or(0) };
        self.at += 1;
        Some((a as f32, b as f32))
    }
    /// The next frame out: the sample's own at step 1, else between two of its frames (linear).
    fn next_frame(&mut self) -> Option<(f32, f32)> {
        if self.step == 1.0 { return self.frame(); }
        if !self.primed {
            self.primed = true;
            self.cur = self.frame();
            self.next = self.frame();
        }
        let c = self.cur?;
        let n = self.next.unwrap_or(c);
        let out = (c.0 + (n.0 - c.0) * self.frac, c.1 + (n.1 - c.1) * self.frac);
        self.frac += self.step;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            self.cur = self.next;
            self.next = if self.cur.is_some() { self.frame() } else { None };
        }
        Some(out)
    }
}

/// The samples decoded and mixed, each part's first two channels (a one-channel sample twice) scaled by its levels.
pub struct PannedDecoder { parts: Vec<Part>, rate: u32, right: Option<i16> }

impl Iterator for PannedDecoder {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        if let Some(r) = self.right.take() { return Some(r); }
        let (mut l, mut r, mut any) = (0.0f32, 0.0f32, false);
        for p in &mut self.parts {
            if !p.live { continue; }
            let Some((a, b)) = p.next_frame() else { p.live = false; continue };
            let (gl, gr) = p.levels.get();
            l += a * gl;
            r += b * gr;
            any = true;
        }
        if !any { return None; }
        self.right = Some(r.clamp(-32768.0, 32767.0) as i16);
        Some(l.clamp(-32768.0, 32767.0) as i16)
    }
}

impl Source for PannedDecoder {
    fn current_frame_len(&self) -> Option<usize> { None }
    fn channels(&self) -> u16 { 2 }
    fn sample_rate(&self) -> u32 { self.rate }
    fn total_duration(&self) -> Option<std::time::Duration> { None }
}

impl Decodable for PannedSound {
    type DecoderItem = i16;
    type Decoder = PannedDecoder;
    fn decoder(&self) -> PannedDecoder {
        let parts: Vec<_> = self
            .parts
            .iter()
            .map(|(bytes, levels, ratio, loop_at)| {
                let inner = rodio::Decoder::new(std::io::Cursor::new(bytes.clone())).expect("a wav the app made");
                let (ch, rate) = (inner.channels().max(1), inner.sample_rate());
                // a loop that turns back past the end or before its start plays once
                let pcm: Vec<i16> = inner.collect();
                let frames = pcm.len() / ch as usize;
                let loop_at = loop_at.filter(|&(s, e)| s < e && e <= frames);
                (rate, Part { pcm, ch, at: 0, loop_at, levels: levels.clone(), live: true, step: *ratio, frac: 0.0, cur: None, next: None, primed: false })
            })
            .collect();
        // (the parts of a program are made at its first layer's rate: `worldsound::premix_layers`)
        let rate = parts.first().map_or(22050, |p| p.0);
        let parts = parts.into_iter().map(|p| p.1).collect();
        PannedDecoder { parts, rate, right: None }
    }
}

/// What holds one of the monitor's 64 instances.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Use {
    /// a rider's loop (`boardsound.rs`): never freed when done (+0x98 clear, the queue's +0x7c 0)
    Loop,
    /// a placed one-shot's instance entity, and whether its voice is done (`SndVoice_IsDone` 0x20a8e0); freed when
    /// done (+0x98 set: the queue's +0x7c, 1 for every entry `queue_begin` makes)
    Placed(Entity, bool),
    /// a sound of the queue heard from no place (a menu or HUD sound, the world's emitters, the announcer's
    /// placing sound, the board's one-shots, the boost, the wind): its voice entity, and whether it is done (gone);
    /// freed when done, as `Placed`
    Shot(Entity, bool),
    /// a crowd sound (`crowdhost`): its engine (1 a bank sound, 2 a MIDI, the instance's +0), its handle (+4) and
    /// whether it is done; freed when done
    Voice(u32, i32, bool),
}

/// `cBankMonitor`'s 64 instances (+0x8e0, `bankmon::COUNT`).
/// Every start through `SndSys_PlayPending` 0x20c948 or `MidiSys_PlayPending` 0x222358 takes one (rows X6h7,
/// X6h8): the riders' loops, the world's one-shots and emitters, the landing sound, the zbxsfx menu and HUD sounds,
/// the placing sound, the board's one-shots and boost, the wind and the crowd.
#[derive(Resource)]
pub struct Monitor { slots: Vec<Option<Use>> }

impl Default for Monitor {
    fn default() -> Self { Monitor { slots: vec![None; tricky_game::bankmon::COUNT as usize] } }
}

impl Monitor {
    /// `BankMonitor_AddInstance` 0x20bd68's `BankMonitor_FindFreeInstance` 0x20bce8 (n = 1): the first instance
    /// free, or done and marked to be freed (`BankInstance_IsFree` 0x20aa20 resets it: its entity despawned), taken
    /// by `u`; `None` when all 64 are held (the game stops the sound at once).
    pub fn add(&mut self, u: Use, commands: &mut Commands) -> Option<usize> {
        for (k, s) in self.slots.iter_mut().enumerate() {
            match *s {
                None => {}
                Some(Use::Placed(e, true)) => {
                    commands.entity(e).try_despawn();
                }
                Some(Use::Shot(_, true)) | Some(Use::Voice(_, _, true)) => {}
                Some(_) => continue,
            }
            *s = Some(u);
            return Some(k);
        }
        // (`BankMonitor_AddInstance`'s debug print)
        if std::env::var("TRICKY_WORLDSOUNDLOG").is_ok() { println!("bank monitor: full"); }
        None
    }
    /// How many instances are held (`TRICKY_WORLDSOUNDLOG`).
    pub fn held(&self) -> usize { self.slots.iter().filter(|s| s.is_some()).count() }
    /// `BankInstance_Reset` 0x20a9d8 on instance `k` by its owner (a loop's reset, a new ride, a new level).
    pub fn release(&mut self, k: usize) {
        if let Some(s) = self.slots.get_mut(k) { *s = None; }
    }
    /// `add` for a sound heard from no place, its voice `voice`: when the monitor is full the game stops the sound
    /// (`BankMonitor_AddInstance`'s `SndHandle_Stop`), so the voice is despawned. Whether it got one.
    pub fn add_shot(&mut self, voice: Entity, commands: &mut Commands) -> bool {
        if self.add(Use::Shot(voice, false), commands).is_some() {
            return true;
        }
        commands.entity(voice).try_despawn();
        false
    }
    /// `SndSys_StopBankSound` 0x20c2a0: the instance of `voice` found (`BankMonitor_Find` 0x20c200) and reset
    /// (`BankInstance_Reset` 0x20a9d8), by its owner.
    pub fn release_shot(&mut self, voice: Entity) {
        for s in &mut self.slots {
            if matches!(*s, Some(Use::Shot(v, _)) if v == voice) { *s = None; }
        }
    }
    /// `add` for a crowd sound (`MidiSys_PlayPending` 0x222358 passes engine 2, `SndSys_PlayPending` 1). Whether
    /// it got one: if not, the caller stops it (`BankMonitor_AddInstance` 0x20bd68: `SndHandle_Stop` /
    /// `SndMidi_Stop`).
    pub fn add_voice(&mut self, engine: u32, voice: i32, commands: &mut Commands) -> bool {
        self.add(Use::Voice(engine, voice, false), commands).is_some()
    }
    /// `SndSys_StopBankSound` 0x20c2a0 for a crowd sound: its instance found (`BankMonitor_Find` 0x20c200, by engine
    /// and handle) and reset.
    pub fn release_voice(&mut self, engine: u32, voice: i32) {
        for s in &mut self.slots {
            if matches!(*s, Some(Use::Voice(e, v, _)) if e == engine && v == voice) { *s = None; }
        }
    }
    /// The crowd's sounds that ended marked done (`SndVoice_IsDone` 0x20a8e0 / `SndMidi_Validate`), by `alive`.
    pub fn watch_voices(&mut self, alive: impl Fn(u32, i32) -> bool) {
        for s in &mut self.slots {
            if let Some(Use::Voice(e, v, done)) = s {
                *done = !alive(*e, *v);
            }
        }
    }
    fn set_done(&mut self, k: usize, e: Entity, done: bool) {
        if let Some(s) = self.slots.get_mut(k) {
            if matches!(*s, Some(Use::Placed(o, _)) if o == e) { *s = Some(Use::Placed(e, done)); }
        }
    }
}

/// Where a placed sound is: a fixed place (the instance's copy, +0x38 set) or a rider's emitter (+0x140, moving).
#[derive(Clone, Copy)]
pub enum At { Place(Vec3), Rider(usize) }

/// What a placed one-shot starts with: `BankMonitor_AddInstance`'s volume (+0x64, 0..127) and volume scale (+0x60,
/// channel slot 4's float, or none), the app's own level on top (`gain`: the program's level, our mix), its place,
/// fall-off (+0x88, 0 = 30 m) and cull (+0x8c, 0 = none) distances, its pitch, its layers and whether they loop.
pub struct PlacedSpec { pub vol0: u32, pub scale: Option<f32>, pub gain: f32, pub at: At, pub far: f32, pub cull: f32, pub pitch: Pitch, pub layers: Vec<Layer>, pub looped: bool }

/// A play's pitch: the program's offset in cents and its random range, drawn at every start of the program
/// (`SndVoice_PlayLayer` 0x2d59d8: `Snd_RandRange` 0x2dff90 of the range, after the pan's draw, then
/// `Snd_CentsToPitchMult` 0x2d51f8); `Scaled` with the play's pitch scale on top (0x1000 = 1,
/// `crowdhost::pitch_speed`).
#[derive(Clone, Copy, Debug)]
pub enum Pitch { Cents(i32, i32), Scaled(i32, i32, u16) }

impl Pitch {
    pub fn draw(self) -> f32 {
        match self {
            Pitch::Cents(c, r) => {
                let c = if r != 0 { c + tricky_game::sndlib::snd_rand_range(r) } else { c };
                tricky_game::sndlib::pitch_ratio(c) as f32 / 4096.0
            }
            Pitch::Scaled(c, r, scale) => {
                let c = if r != 0 { c + tricky_game::sndlib::snd_rand_range(r) } else { c };
                let mult = ((tricky_game::sndlib::pitch_ratio(c) as u32).wrapping_mul(scale as u32) as i32) >> 12;
                mult.max(1) as f32 / 4096.0
            }
        }
    }
}

/// A placed one-shot's bank instance (+8 playing, +0x54 stopping, +0x5c the last distance), its voice and the volume
/// last sent to it (the voice's +0xa8, −1 none yet).
#[derive(Component)]
pub struct Placed { spec: PlacedSpec, speed: f32, slot: usize, playing: bool, stopping: bool, last: Option<f32>, pan: Pan, voice: Option<Entity>, sent: i32, stop: Option<i32> }

impl Placed {
    /// The place it follows (+0x68 points at it) and its volume (+0x64), as its owner moves them
    pub fn follow(&mut self, at: At, vol0: u32) {
        self.spec.at = at;
        self.spec.vol0 = vol0;
    }
    /// `SndSys_StopBankSound` 0x20c2a0 with a fade of `ticks` driver ticks (`BankInstance_Stop` 0x20ba00: +0x98 and
    /// +0x58 set, the voice faded to −1, `(int)(fade · 100)`), done by the next update
    pub fn stop(&mut self, ticks: i32) {
        self.stop = Some(ticks);
    }
}

/// A placed sound's voice (what plays), and its fade once stopped.
#[derive(Component)]
pub struct Voice { fade: Option<Fade> }

/// `SndHandle_Fade` 0x2d3048 (the handle, 25, −1) as `SND_Tick` 0x2d0698 runs it at 100 Hz: the voice's volume
/// (+0x38, 16.16) stepped by (−1·0x10000 − volume) / 25 each tick, the voice stopped once it is below 0.
struct Fade { acc: f32, raw: i32, step: i32, gain: f32 }

impl Fade {
    /// From the volume `v` (0..127) toward −1 over 25 ticks (`SndHandle_Fade`'s step: (target − now) / ticks).
    fn from(v: i32, gain: f32) -> Fade {
        Fade::over(v, gain, 25)
    }
    /// The same over `ticks`
    fn over(v: i32, gain: f32, ticks: i32) -> Fade {
        let cur = v.max(0) << 16;
        Fade { acc: 0.0, raw: cur, step: ((-1i32) << 16).wrapping_sub(cur) / ticks.max(1), gain }
    }
    /// One driver tick (`SND_Tick` 0x2d0698): the step added, held at the target; whether the voice is stopped
    /// (its volume below 0).
    fn tick(&mut self) -> bool {
        let tgt = -1i32 << 16;
        self.raw = self.raw.wrapping_add(self.step);
        let still = if self.step < 0 { tgt < self.raw } else { self.raw < tgt };
        if !still {
            self.raw = tgt;
            self.step = 0;
        }
        self.raw < 0
    }
}

fn spawn_voice(commands: &mut Commands, src: Handle<PannedSound>, speed: f32, looped: bool) -> Entity {
    // `SndSys_PlayPending` starts a placed sound silent; its first update sets the volume
    let mode = if looped { PlaybackMode::Loop } else { PlaybackMode::Despawn };
    let settings = PlaybackSettings { mode, volume: crate::ui::snd_volume(0.0), speed, ..default() };
    commands.spawn((AudioPlayer(src), settings, Voice { fade: None })).id()
}

/// `SndSys_PlayPending` 0x20c948 → `BankMonitor_AddInstance` 0x20bd68 for a placed one-shot: its instance (taken
/// from `monitor`) and its voice, or `None` when the monitor is full.
pub fn spawn(commands: &mut Commands, monitor: &mut Monitor, panned: &mut Assets<PannedSound>, spec: PlacedSpec) -> Option<(Entity, Entity)> {
    let inst = commands.spawn_empty().id();
    let Some(slot) = monitor.add(Use::Placed(inst, false), commands) else {
        commands.entity(inst).despawn();
        return None;
    };
    let (src, pan) = play_layers(&spec.layers, panned);
    let speed = spec.pitch.draw();
    let voice = spawn_voice(commands, src, speed, spec.looped);
    commands.entity(inst).insert(Placed { spec, speed, slot, playing: true, stopping: false, last: None, pan, voice: Some(voice), sent: -1, stop: None });
    Some((inst, voice))
}

/// Every placed instance gone (a new level), their voices too.
pub fn clear(commands: &mut Commands, monitor: &mut Monitor, placed: &Query<(Entity, &Placed)>) {
    for (e, p) in placed.iter() {
        if let Some(v) = p.voice { commands.entity(v).try_despawn(); }
        commands.entity(e).try_despawn();
        monitor.release(p.slot);
    }
}

/// The listener (`cBXAudio::ListenerLocate` 0x20e730 on `boardsound::listener_view`): a place's distance (metres) and
/// angle about the up axis (0 with the career's sound mode mono); without a view, the distance from `ear`.
pub fn locate(view: Option<[[f32; 4]; 4]>, pan_on: bool, ear: Vec3, p: Vec3) -> (f32, i16) {
    match tricky_game::sfxcalc::listener_locate(view, crate::boardsound::game_vec(p * 100.0), pan_on) {
        Some(l) => (F(l.d2).sqrt().ee(), l.pan.map_or(0, |a| a.0)),
        None => (p.distance(ear), 0),
    }
}

/// `BankInstance_UpdatePositional` 0x20b700 on every placed instance, once a drawn frame that ran ticks (as the
/// riders' loops, `cController::vf7` 0x21e9d0). `BankInstance_CullByDistance` 0x20b688 first: with a cull distance,
/// a playing one past it is stopped (`SndVoice_Stop` 0x20b0b8: +8 cleared, +0x54 set, the voice faded over 25)
/// and one not playing is started again from its beginning within it (`BankInstance_Start` 0x20b158: a new voice;
/// the pan last sent is kept). One that plays gets its Doppler pitch (`SndVoice_DopplerPitch` 0x20ab48 of the
/// distance closed; the first update finds none closed, as `BankMonitor_AddInstance` measured it), its pan and its
/// fall-off (`SndVoice_DistanceVolume` 0x20aab8 of +0x64, scaled by +0x60, held to 0..127); the distance is kept
/// either way. While stopping no volume is sent; once its voice is done +8 and +0x54 are cleared.
#[allow(clippy::too_many_arguments)]
pub fn update_placed(
    mut commands: Commands, mut monitor: ResMut<Monitor>, mut panned: ResMut<Assets<PannedSound>>,
    mut placed: Query<(Entity, &mut Placed)>, mut voices: Query<(&mut Voice, Option<&mut AudioSink>)>,
    (mode, exact_cam, career, tick): (Res<crate::Mode>, Res<crate::CamRes>, Res<crate::ui::CareerRes>, Res<crate::GameTick>),
    (rider, opponents, mut frames): (Res<crate::RiderRes>, Res<crate::Opponents>, Local<u32>), cam: Query<&GlobalTransform, With<Camera3d>>,
) {
    if tick.n == 0 { return; }
    let Ok(cam) = cam.single() else { return };
    let view = crate::boardsound::listener_view(*mode == crate::Mode::Ride && exact_cam.1, &exact_cam.0, Some(cam));
    let pan_on = career.0.sound_mode() != 0;
    let dt = tick.dt();
    let log = std::env::var("TRICKY_WORLDSOUNDLOG").is_ok();
    *frames += 1;
    if log && *frames % 300 == 0 { println!("bank monitor: {} of 64 held", monitor.held()); }
    for (e, mut pl) in placed.iter_mut() {
        let pos = match pl.spec.at {
            At::Place(p) => p,
            At::Rider(0) => rider.0.pos,
            At::Rider(k) => opponents.0.get(k - 1).map_or(rider.0.pos, |o| o.rider.pos),
        };
        let (d, angle) = locate(view, pan_on, cam.translation(), pos);
        let before = pl.voice;
        // `SndSys_StopBankSound`: with no fade the instance reset at once (`BankInstance_Reset` 0x20a9d8: its voice
        // stopped, the instance free); else faded and freed once done
        if let Some(ticks) = pl.stop.take() {
            if ticks <= 0 {
                if let Some(v) = pl.voice.take() { commands.entity(v).try_despawn(); }
                pl.playing = false;
                pl.spec.cull = -1.0;
                monitor.set_done(pl.slot, e, true);
                continue;
            }
            if pl.playing && !pl.stopping {
                pl.stopping = true;
                if let Some(Ok((mut v, _))) = pl.voice.map(|v| voices.get_mut(v)) {
                    v.fade = Some(Fade::over(pl.sent, pl.spec.gain, ticks));
                }
            }
            pl.playing = false;
            // never started again (no cull distance it could come back within)
            pl.spec.cull = -1.0;
        }
        let cull = pl.spec.cull;
        // `BankInstance_CullByDistance`
        let plays = if cull == 0.0 {
            true
        } else if pl.playing {
            if cull < d {
                // `SndVoice_Stop`, once (+0x54): the voice faded from the volume last sent
                if !pl.stopping {
                    pl.stopping = true;
                    if let Some(Ok((mut v, _))) = pl.voice.map(|v| voices.get_mut(v)) {
                        v.fade = Some(Fade::from(pl.sent, pl.spec.gain));
                    }
                    if log { println!("world sound: culled at {d:.1} m, fading from {}", pl.sent); }
                }
                pl.playing = false;
                false
            } else {
                true
            }
        } else if d < cull {
            // `BankInstance_Start`: the program played anew (`SND_PlayBankSound` 0x2d1718), from its beginning, at
            // the layers' own pans and a new draw of the random pan and pitch (+0xac, the pan last sent, kept)
            pl.playing = true;
            let (src, pan) = play_layers(&pl.spec.layers, &mut panned);
            pl.pan = Pan { sent: pl.pan.sent, ..pan };
            pl.speed = pl.spec.pitch.draw();
            pl.voice = Some(spawn_voice(&mut commands, src, pl.speed, pl.spec.looped));
            // inferred: the new voice takes the next volume whatever the old one was last sent
            pl.sent = -1;
            if log { println!("world sound: started again at {d:.1} m"); }
            true
        } else {
            false
        };
        let mut vol = 0;
        let mut speed = None;
        if plays {
            let pitch = match pl.last { Some(last) => tricky_game::bankmon::doppler_pitch(F(last - d), F(dt)), None => F(1.0) };
            if pl.pan.set(angle) && log { println!("world sound: placed at {d:.1} m, angle {angle:#06x}, levels {:.2?}", pl.pan.levels()); }
            let p = tricky_game::sndlib::cvt_w((pitch * F(4096.0)).ee()).clamp(0, 0x3fff) as f32 / 4096.0;
            speed = Some((pl.speed * p).clamp(0.25, 4.0));
            let far = if pl.spec.far == 0.0 { 30.0 } else { pl.spec.far };
            vol = tricky_game::bankmon::instance_distance_volume(pl.spec.vol0, F(d), F(far)).min(0x7f) as i32;
        }
        pl.last = Some(d);
        // the voice is done once Bevy has despawned it (ended, or faded out); one started this frame is not
        let done = pl.voice.is_none_or(|v| pl.voice == before && !voices.contains(v));
        if let (Some(sp), Some(Ok((_, Some(sink))))) = (speed, pl.voice.map(|v| voices.get_mut(v))) {
            sink.set_speed(sp);
        }
        if pl.stopping {
            if done {
                pl.playing = false;
                pl.voice = None;
                pl.stopping = false;
            }
        } else {
            if let Some(scale) = pl.spec.scale {
                vol = tricky_game::sndlib::cvt_w((F(vol as f32) * F(scale)).ee());
            }
            // `SndVoice_SetVolume` 0x20ae28: held to 0..127, and not sent within four of the last one sent
            let v = vol.clamp(0, 0x7f);
            if pl.sent < 0 || (v.wrapping_sub(pl.sent).wrapping_add(4) as u32) >= 9 {
                pl.sent = v;
                if let Some(Ok((_, Some(mut sink)))) = pl.voice.map(|v| voices.get_mut(v)) {
                    sink.set_volume(crate::ui::snd_volume(pl.spec.gain * v as f32 / 127.0));
                }
            }
        }
        let done = pl.voice.is_none_or(|v| pl.voice == before && !voices.contains(v));
        monitor.set_done(pl.slot, e, done);
    }
}

/// The fades of the stopped voices, at the driver's 100 Hz on the real clock (the sound library runs on its own
/// thread, paused or not); a voice is despawned once its volume is below 0.
pub fn fade_voices(time: Res<Time<Real>>, mut commands: Commands, mut voices: Query<(Entity, &mut Voice, Option<&mut AudioSink>)>) {
    let dt = time.delta_secs();
    for (e, mut v, sink) in voices.iter_mut() {
        let Some(f) = v.fade.as_mut() else { continue };
        f.acc += dt * 100.0;
        let mut stopped = false;
        while f.acc >= 1.0 && !stopped {
            f.acc -= 1.0;
            stopped = f.tick();
        }
        if stopped {
            commands.entity(e).try_despawn();
        } else if let Some(mut sink) = sink {
            sink.set_volume(crate::ui::snd_volume(f.gain * (f.raw >> 16) as f32 / 127.0));
        }
    }
}

/// The monitor's sounds heard from no place: done once their voice is gone (`SndVoice_IsDone` 0x20a8e0, asked by
/// `BankInstance_IsFree` 0x20aa20 when an instance is wanted).
pub fn watch_shots(mut monitor: ResMut<Monitor>, entities: &bevy::ecs::entity::Entities) {
    for s in monitor.slots.iter_mut() {
        if let Some(Use::Shot(v, done)) = s {
            *done = !entities.contains(*v);
        }
    }
}

/// `Audio_PauseAll` 0x2153f8 / `Audio_UnpauseAll` 0x215488, which the pause menu calls as its first page opens
/// (`PauseMenu_PushPage` 0x1ac410) and its last one closes (`PauseMenu_PopLevel` 0x1ac580), and which
/// `cFE3DStateVideo` calls on `Activate` 0x2ab9f8 (`cFE3DSound::vf32` 0x270af8 -> 0x21e4f0 -> `Audio_PauseAll`) and
/// `Deactivate` 0x2aba30 (`cFE3DSound::vf33` 0x270b08 -> 0x21e520 -> `Audio_UnpauseAll`, row E1k4): every voice that
/// plays stops where it is and goes on from there. Pausing: `BankMonitor_PauseAll` 0x20bfe8 (each instance's pitch
/// and volume to 0, a MIDI player paused, but not one stopping: +0x54, our [`Voice`]'s fade, which the driver keeps
/// running), the song (`MusicSys_PauseSong` 0x225240) and the streams (`StreamSys_FreezeAll` 0x229e00, their
/// pitch to 0). Unpausing undoes the three (`StreamSys_UnfreezeAll` 0x229e68, `Audio_ResumeSong` 0x225260,
/// `BankMonitor_UnpauseAll` 0x20c040: the pitch back; the volume is the next update's). Bevy's sink pause is the
/// pitch held at 0. What starts while paused (the pause menu's own sounds) plays on.
pub fn pause_all(
    game: Res<crate::ui::Game>, films: Res<crate::bootfilms::Boot>, movie: Res<crate::movie::MoviePlayer>,
    mut was: Local<bool>, mut held: Local<Vec<Entity>>,
    mut sinks: Query<(Entity, &AudioSink, Option<&Voice>)>,
) {
    let paused = game.screen == crate::ui::Screen::Paused || films.showing() || movie.is_playing();
    if paused == *was { return; }
    *was = paused;
    if paused {
        held.clear();
        for (e, sink, v) in &mut sinks {
            if sink.is_paused() || v.is_some_and(|v| v.fade.is_some()) { continue; }
            sink.pause();
            held.push(e);
        }
    } else {
        // `PauseMenu_PopLevel` skips it when the game's +0x54 is 1: the results shown (`Game_UpdateOrShowResults`
        // 0x180e00 runs the race while it is clear; `cGame::Init` 0x17e148 clears it). The app's pause opens only
        // while the race runs. A restart or a quit unpauses anyway: `Audio_RaceInit` 0x2116d8 (from `cGame::vf4`)
        // and `Audio_ShutdownRace` 0x211960 (from the destructor) make the same call
        for e in held.drain(..) {
            if let Ok((_, sink, _)) = sinks.get(e) { sink.play(); }
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_audio_source::<PannedSound>()
        .init_resource::<Monitor>()
        .add_systems(Update, (update_placed, fade_voices).chain().after(crate::worldsound::world_sound))
        .add_systems(PreUpdate, (watch_shots, pause_all));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn pan_is_sent_only_past_0x1ff() {
        let levels = Arc::new(Levels::default());
        let mut p = Pan { sent: 0xffff, bases: vec![(0, levels.clone())] };
        assert!(p.set(0x4000));
        assert_eq!(levels.get(), (0.0, (0x7f * 0x102) as f32 / 32768.0));
        // within 0x1ff of the last one sent: kept
        assert!(!p.set(0x41ff));
        assert_eq!(p.sent, 0x4000);
        assert!(p.set(-0x4000));
        assert_eq!(levels.get(), ((0x7f * 0x102) as f32 / 32768.0, 0.0));
    }

    #[test]
    fn the_monitor_frees_the_first_done_one_shot_only() {
        let mut world = World::new();
        let (a, b) = (world.spawn_empty().id(), world.spawn_empty().id());
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        let mut m = Monitor::default();
        assert_eq!(m.add(Use::Loop, &mut commands), Some(0));
        assert_eq!(m.add(Use::Placed(a, false), &mut commands), Some(1));
        assert_eq!(m.add(Use::Placed(b, false), &mut commands), Some(2));
        m.set_done(1, a, true);
        m.set_done(2, b, true);
        // the first done one is taken (and its entity despawned); the later one stays
        assert_eq!(m.add(Use::Loop, &mut commands), Some(1));
        assert_eq!(m.slots[2], Some(Use::Placed(b, true)));
        m.release(0);
        assert_eq!(m.add(Use::Loop, &mut commands), Some(0));
        queue.apply(&mut world);
        assert!(world.get_entity(a).is_err());
        assert!(world.get_entity(b).is_ok());
    }

    #[test]
    fn a_full_monitor_stops_the_shot_and_a_gone_one_is_freed() {
        let mut world = World::new();
        let mut m = Monitor::default();
        let voices: Vec<Entity> = (0..65).map(|_| world.spawn_empty().id()).collect();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            for v in &voices[..64] { assert!(m.add_shot(*v, &mut commands)); }
            assert!(!m.add_shot(voices[64], &mut commands));
        }
        queue.apply(&mut world);
        assert!(world.get_entity(voices[64]).is_err(), "the 65th is stopped");
        // the 6th ends: the next start takes its instance once `watch_shots` has seen it gone
        world.despawn(voices[5]);
        world.insert_resource(m);
        world.run_system_once(watch_shots).unwrap();
        let mut m = world.remove_resource::<Monitor>().unwrap();
        let v = world.spawn_empty().id();
        let mut commands = Commands::new(&mut queue, &world);
        assert_eq!(m.add(Use::Shot(v, false), &mut commands), Some(5));
        m.release_shot(voices[0]);
        assert_eq!(m.slots[0], None);
    }

    #[test]
    fn a_part_plays_at_its_own_pitch() {
        let wav: Arc<[u8]> = tricky_data::bnk::encode_wav(&[0, 100, 200, 300], 22050, 1).into();
        let left = |step: f32| {
            let levels = Arc::new(Levels::default());
            levels.set(1.0, 1.0);
            let d = PannedSound { parts: vec![(wav.clone(), levels, step, None)] }.decoder();
            d.step_by(2).collect::<Vec<i16>>()
        };
        assert_eq!(left(1.0), [0, 100, 200, 300]);
        // half the pitch: twice as long, between the frames
        assert_eq!(left(0.5), [0, 50, 100, 150, 200, 250, 300, 300]);
        assert_eq!(left(2.0), [0, 200]);
    }

    #[test]
    fn a_looping_part_plays_its_start_once_then_its_loop_and_the_others_end() {
        let wav: Arc<[u8]> = tricky_data::bnk::encode_wav(&[1, 2, 3, 4, 5, 6], 22050, 1).into();
        let short: Arc<[u8]> = tricky_data::bnk::encode_wav(&[10, 10], 22050, 1).into();
        let levels = Arc::new(Levels::default());
        levels.set(1.0, 1.0);
        // frames 2..5 loop (the sixth is past the loop's end and never plays); the second layer plays once
        let d = PannedSound { parts: vec![(wav, levels.clone(), 1.0, Some((2, 5))), (short, levels, 1.0, None)] }.decoder();
        let left: Vec<i16> = d.step_by(2).take(10).collect();
        assert_eq!(left, [11, 12, 3, 4, 5, 3, 4, 5, 3, 4]);
    }

    #[test]
    fn the_fade_stops_the_voice_once_below_0() {
        // from 127 the step is (−0x10000 − 127·0x10000) / 25: below 0 on the 25th tick; from 1, on the 13th
        for (v, n) in [(127, 25), (100, 25), (1, 13), (0, 1)] {
            let mut f = Fade::from(v, 1.0);
            let ticks = (1..=30).find(|_| f.tick()).unwrap();
            assert_eq!(ticks, n, "from {v}");
        }
    }

}
