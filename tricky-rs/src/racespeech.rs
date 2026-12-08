//! The race's speech heard (board row E1b2g7d3b3): the game's speech system (`tricky_game::speechhost`, the voice
//! banks from the player's disc, TRICKY_DISC) runs the announcer's calls the race queues (`race::Race::speech`)
//! through `speech::Announcer`, and the lines it starts are decoded from the disc's speech files
//! (`tricky_game::sndmt`, MicroTalk) and played, each stream's parts one after another as the game's stream queue
//! plays them (`SndStream_Queue` 0x2d2728). The placing sound (`Sfx_OnPlacingChange` 0x219a48) is played from the
//! main bank (zbxsfx, kind 0) as `boardsound` plays it, and kept on the audio system's ring of queued sounds
//! (`sndqueue::SoundRing`).

use crate::rider::RaceState;
use crate::{ui, Mode, RaceRes};
use bevy::audio::PlaybackMode;
use bevy::prelude::*;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tricky_game::bankhost::{BankHost, BankPlay};
use tricky_game::crowdhost::{self, CrowdHost, MidiVoiceAction};
use tricky_game::race::SpeechCall;
use tricky_game::rider::RiderSpeech;
use tricky_game::speech::{Announcer, Event, PlaceRace, SpeechEnv, SpeechRider, Trigger};
use tricky_game::sndqueue::{self, CheerEnv, PlacingChangeEnv, Queue, QueueEnv, RingEnv, SoundRing};
use tricky_game::speechhost::SpeechHost;

type Files = tricky_data::big::Files;

fn disc() -> Option<Files> {
    let disc = std::env::var("TRICKY_DISC").ok()?;
    let mut files = Files::new(tricky_data::disc::Disc::open(&disc).ok()?);
    files.mount_game_archives().ok()?;
    Some(files)
}

/// The speech system and its files, loaded off the main thread (115 banks).
struct Loaded {
    host: SpeechHost,
    files: Files,
    /// DATA/CONFIG/BANKS.INF
    banks: Option<Vec<u8>>,
    /// DATA/CONFIG/AUDIO.INF
    audio: Option<Vec<u8>>,
    /// DATA/CONFIG/CROWD.INF
    crowd: Option<Vec<u8>>,
}

/// One live Bevy voice driven by `CrowdHost`'s `SndMidi` sequencer on `Crowd.bnk`.
struct CrowdVoice {
    entity: Entity,
    program: usize,
    note: u8,
    vel: u8,
    vol: u8,
    pitch: u16,
    bend: u8,
    remaining: f32,
}

/// A stream's parts: the one playing (its sound and seconds left) and those queued behind it.
#[derive(Default)]
struct Stream {
    playing: Option<(Entity, f32)>,
    queued: VecDeque<(Handle<AudioSource>, f32)>,
}

#[derive(Resource, Default)]
pub struct RaceSpeech {
    /// the audio system's tick (+0x80): one more each game tick while not paused (`cMonitor::vf4` 0x222c30, run by
    /// the sound manager's update each frame; `Audio_PauseAll` 0x2153f8 sets the pause, +0x8c), from start
    tick: u32,
    tried: bool,
    loading: Option<Arc<Mutex<Option<Option<Loaded>>>>>,
    sys: Option<Loaded>,
    announcer: Announcer,
    /// the race's speech calls already run
    sent: usize,
    streams: HashMap<u32, Stream>,
    /// the audio system's pending-sound queue and its ring of queued sounds (+0x6e24)
    queue: Queue,
    ring: SoundRing,
    /// the rider event bits' sound (+0x7420)
    event: sndqueue::EventSound,
    /// the course's ambient banks (BANKS.INF's `SWAP` list, +0x38e0)
    ambient: sndqueue::AmbientBanks,
    /// hosted `cBankSys` (`tricky_game::bankhost`, 14 slots + `SndSys_PlayPending` 0x20c948, row E1b2g7d5d)
    banks: BankHost,
    /// decoded WAV `AudioSource` handles cached per `(bank_handle, program)` from `BankHost`'s `BNKl` banks
    bank_wavs: HashMap<(u32, u32), (Handle<AudioSource>, tricky_data::bnk::Layer)>,
    /// the same programs as the bank monitor's placed plays take them (all their layers)
    placed_progs: HashMap<(u32, u32), PlacedProg>,
    /// the audio system's `+0x372c` crowd boxes (`Audio_LoadCrowd` 0x2209c8, `tricky_game::crowdhost`, rows E1b2g7d3b7a / E1b2g7d3b7b2)
    crowd: CrowdHost,
    /// decoded `Crowd.bnk` programs (WAV handle + layer metadata) for `SndMidi` voice playback
    crowd_progs: HashMap<usize, (Handle<AudioSource>, tricky_data::bnk::Layer)>,
    /// live `SndMidi` voices playing on `Crowd.bnk`, keyed by `lib-snd` voice handle
    crowd_voices: HashMap<i32, CrowdVoice>,
    /// 100 Hz tick accumulator for `SndMidi_Tick` 0x2d4108 (`SND_RunTicks` 0x2d05a0)
    crowd_midi_acc: f32,
    /// the crowd boxes' bank sounds playing (`CrowdBox_StartSound` 0x21fc98, `Crowd.bnk` programs 0..2): voice →
    /// its placed instance
    crowd_beds: HashMap<i32, Entity>,
    /// course `.adl`/`.pbd` world crowd emitters (`WorldEmitter_Update` 0x22bf60 keys `0x61..=0x63`, row E1b2g7d3b7c)
    crowd_emitters: crowdhost::WorldCrowdTrack,
    /// the course the banks are for
    course: Option<usize>,
    /// the bank sounds playing, by `SND_PlayBankSound` handle
    bank: HashMap<u32, Entity>,
    /// scheduled `Sfx_OnTrickBookDone` (`0x2190f0`, row C15b) chimes (seconds remaining)
    trick_book_timers: Vec<f32>,
}

#[derive(Component)]
pub struct PlacingSound;

#[derive(Component)]
pub struct CrowdPlayer;

#[derive(Component)]
pub struct SpeechPlayer;

pub fn plugin(app: &mut App) {
    // the system's header as `cSndPlayOpts::cSndPlayOpts` 0x226848 sets it (`sndqueue::play_opts_header`)
    let queue = Queue { header: sndqueue::play_opts_header(), ..Queue::with_capacity(8) };
    app.insert_resource(RaceSpeech { queue, ..default() });
}

/// Whether bank sound `h` still plays (`BankMonitor_Find`), and its stop (`SndSys_StopBankSound`).
struct Bank<'a> {
    bank: &'a mut HashMap<u32, Entity>,
    alive: &'a std::collections::HashSet<Entity>,
    stops: Vec<Entity>,
}

impl RingEnv for Bank<'_> {
    fn find(&mut self, h: u32) -> bool {
        self.bank.get(&h).is_some_and(|e| self.alive.contains(e))
    }
    fn stop(&mut self, h: u32) {
        if let Some(e) = self.bank.remove(&h) {
            self.stops.push(e);
        }
    }
}

/// Adapter wiring `sndqueue::AmbientEnv` onto the hosted `cBankManager` slot 6 (`BankManager_LoadBank`
/// 0x20a520 / `BankManager_UnloadBank` 0x20a508, row E1b2g7d5d).
struct BankSlot6<'a> {
    banks: &'a mut BankHost,
    files: &'a mut Files,
}

impl sndqueue::AmbientEnv for BankSlot6<'_> {
    fn state(&mut self) -> i32 {
        self.banks.slot_state(6)
    }
    fn unload(&mut self) {
        self.banks.unload_bank(6);
    }
    fn load(&mut self, name: &[u8]) {
        self.banks.load_bank(6, name, 0x10, |p| self.files.load(p).ok().flatten());
    }
}

/// What the event sound (`sndqueue::EventSound`) asks of the audio system.
struct EventSfx<'a, 'b> {
    bank: Bank<'a>,
    ambient: &'b mut sndqueue::AmbientBanks,
    banks: &'b mut BankHost,
    files: &'b mut Files,
    played: bool,
}

impl QueueEnv for EventSfx<'_, '_> {
    /// `SndMgr_GetSlot` 0x211f38: channel slot address in `BankHost`.
    fn get_slot(&mut self, ch: u32) -> u32 {
        BankHost::slot_addr(ch)
    }
    fn rider_listener(&mut self, rider: u32) -> u32 {
        rider_listener(rider_index(rider))
    }
    /// `SndSys_PlayPending` 0x20c948: reserves the next `SND_PlayBankSound` handle; caller executes `play_from_queue`.
    fn play_pending(&mut self) -> u64 {
        self.played = true;
        self.banks.peek_next_voice_handle() as u64
    }
}

impl sndqueue::EventSoundEnv for EventSfx<'_, '_> {
    /// `Audio_FindBankName` 0x21a640 then `Audio_LoadAmbientBank` 0x21a548 on `cBankManager` slot 6.
    fn load_ambient_bank(&mut self, name: &str) -> i64 {
        let index = self.ambient.find(name.as_bytes());
        if index < 0 {
            return -1;
        }
        let mut slot6 = BankSlot6 { banks: self.banks, files: self.files };
        self.ambient.load(index as usize, &mut slot6)
    }
    fn stop_bank_sound(&mut self, h: u32) {
        self.bank.stop(h);
    }
}

/// Play a `SND_PlayBankSound` 0x2d1718 result emitted by `BankHost::play_from_queue` (`SndSys_PlayPending` 0x20c948)
/// directly from the bank decoded by `tricky_data::bnk`.
fn spawn_bank_play(
    play: &BankPlay,
    banks: &BankHost,
    cache: &mut HashMap<(u32, u32), (Handle<AudioSource>, tricky_data::bnk::Layer)>,
    vol: f32,
    audio: &mut Assets<AudioSource>,
    (commands, monitor): (&mut Commands, &mut crate::panned::Monitor),
) -> Option<Entity> {
    let key = (play.bank_handle, play.program);
    let (src, layer) = if let Some(entry) = cache.get(&key) {
        entry.clone()
    } else {
        let bank = banks.bank(play.bank_handle)?;
        let prog = bank.programs.get(&(play.program as usize))?;
        let layer = prog.layers.first()?.clone();
        let bytes = if layer.loops() {
            layer.loop_wav().unwrap_or_else(|| layer.wav())
        } else {
            layer.wav()
        };
        let src = audio.add(AudioSource { bytes: bytes.into() });
        cache.insert(key, (src.clone(), layer.clone()));
        (src, layer)
    };
    if std::env::var("TRICKY_SPEECHLOG").is_ok() {
        println!(
            "speech: SND_PlayBankSound(bank={}, prog={}, vol={}, note={})",
            play.bank_handle, play.program, play.volume, play.note
        );
    }
    let mode = if layer.loops() { PlaybackMode::Loop } else { PlaybackMode::Despawn };
    let gain = vol * (play.volume as f32 / 127.0) * (play.velocity as f32 / 127.0) * (layer.vol as f32 / 127.0);
    let speed = crowdhost::pitch_speed(layer.root, play.note, layer.detune, layer.bend_range, play.bend, play.pitch);
    let settings = PlaybackSettings { mode, volume: crate::ui::snd_volume(gain), speed, ..default() };
    let e = commands.spawn((AudioPlayer(src), settings, PlacingSound)).id();
    // `SndSys_PlayPending`'s instance of the bank monitor (row X6h7): none free stops the sound
    monitor.add_shot(e, commands).then_some(e)
}

/// A bank program as a placed play needs it: its layers (each with its pan and, when there are several, its random
/// pitch), the first layer's tuning, its level (1 when the layers carry their own) and whether it loops.
#[derive(Clone)]
struct PlacedProg { layers: Vec<crate::panned::Layer>, root: u8, detune: i32, bend_range: u8, pitch_rand: i32, vol: u8, looped: bool }

impl PlacedProg {
    fn new(prog: &tricky_data::bnk::Program) -> Option<PlacedProg> {
        let l = prog.layers.first()?;
        if prog.layers.len() == 1 {
            // a looping layer plays its loop (as `spawn_bank_play`)
            let bytes = if l.loops() { l.loop_wav().unwrap_or_else(|| l.wav()) } else { l.wav() };
            let layers = vec![crate::panned::Layer { bytes: bytes.into(), pan: l.pan, pan_rand: l.pan_rand, pitch_rand: 0, loop_at: None }];
            return Some(PlacedProg { layers, root: l.root, detune: l.detune, bend_range: l.bend_range, pitch_rand: l.pitch_rand, vol: l.vol, looped: l.loops() });
        }
        // several: resampled to the first layer's rate at note 60 and at their levels (`worldsound::premix_layers`),
        // each drawing its own pan and pitch
        let layers = crate::worldsound::premix_layers(&prog.layers);
        let looped = prog.layers.iter().any(|l| l.loops());
        Some(PlacedProg { layers, root: 60, detune: 0, bend_range: l.bend_range, pitch_rand: 0, vol: 127, looped })
    }
}

/// `spawn_bank_play` for a sound the bank monitor places on rider `k` (`panned::spawn`): every layer of the program
/// at its own pan and random pitch (`SND_PlayBankSound` 0x2d1718 → `SndVoice_PlayLayer` 0x2d59d8), looped when it
/// loops, its volume `vol0` (+0x64) set by the distance each frame and scaled by `scale` (+0x60, channel slot 4).
/// The voice's entity.
#[allow(clippy::too_many_arguments)]
fn place_bank_play(
    play: &BankPlay,
    banks: &BankHost,
    cache: &mut HashMap<(u32, u32), PlacedProg>,
    vol: f32,
    vol0: u32,
    scale: f32,
    k: usize,
    (commands, monitor, panned): (&mut Commands, &mut crate::panned::Monitor, &mut Assets<crate::panned::PannedSound>),
) -> Option<Entity> {
    let key = (play.bank_handle, play.program);
    if !cache.contains_key(&key) {
        let bank = banks.bank(play.bank_handle)?;
        let p = PlacedProg::new(bank.programs.get(&(play.program as usize))?)?;
        cache.insert(key, p);
    }
    let p = cache[&key].clone();
    let gain = vol * (play.velocity as f32 / 127.0) * (p.vol as f32 / 127.0);
    // `crowdhost::pitch_speed`'s cents, the random pitch drawn on top (`SndVoice_PlayLayer`)
    let cents = (play.note as i32 - p.root as i32) * 100 + p.detune + (((play.bend as i32 - 64) * (p.bend_range as i32) * 100) >> 6);
    let pitch = crate::panned::Pitch::Scaled(cents, p.pitch_rand, play.pitch);
    let spec = crate::panned::PlacedSpec { vol0, scale: Some(scale), gain, at: crate::panned::At::Rider(k), far: 0.0, cull: 0.0, pitch, layers: p.layers, looped: p.looped };
    let (_, voice) = crate::panned::spawn(commands, monitor, panned, spec)?;
    commands.entity(voice).insert(PlacingSound);
    Some(voice)
}

/// A crowd box's place (cm, game axes) in the app's axes (metres). `CrowdBox_Update` 0x21efb0 averages its sounds'
/// places weighted by their volumes, 0 / 0 when they are all 0: the PS2's FPU answers the largest float there (no
/// NaN), so the place goes far off (inferred: or stays, where the sounds' places agree); here such a place is taken as
/// far away, where the fall-off silences it.
fn crowd_place(p: [f32; 3]) -> Vec3 {
    let v = Vec3::new(p[0], p[2], -p[1]) * 0.01;
    if v.is_finite() { v } else { Vec3::splat(1.0e6) }
}

/// What `Sfx_OnPlacingChange` asks of the audio system, with the announcer's passing line behind it.
struct Placing<'a, 'b> {
    bank: Bank<'a>,
    ring: &'a mut SoundRing,
    next_handle: u32,
    /// set when `SndSys_PlayPending` was requested; caller runs `BankHost::play_from_queue`
    played: bool,
    announcer: &'a mut Announcer,
    env: Env<'b>,
    riders: &'a [SpeechRider],
}

impl QueueEnv for Placing<'_, '_> {
    /// `SndMgr_GetSlot` 0x211f38: channel slot address in `BankHost`.
    fn get_slot(&mut self, ch: u32) -> u32 {
        BankHost::slot_addr(ch)
    }
    fn rider_listener(&mut self, rider: u32) -> u32 {
        rider_listener(rider_index(rider))
    }
    /// `SndSys_PlayPending` 0x20c948: reserves the next `SND_PlayBankSound` handle; caller executes `play_from_queue`.
    fn play_pending(&mut self) -> u64 {
        self.played = true;
        self.next_handle as u64
    }
}

impl PlacingChangeEnv for Placing<'_, '_> {
    fn listener(&mut self) -> u32 {
        rider_id(0)
    }
    fn is_queued(&mut self) -> bool {
        self.ring.is_queued(0, &mut self.bank)
    }
    fn queue_sounds(&mut self, played: u64, id: u32) {
        self.ring.queue_sounds(0, played as u32, id, 0, &mut self.bank);
    }
    /// `Speech_OnPlacingChange` 0x2347c8 on the riders. Because `cBoarder::vf8` 0x116ab8 starts every rider's
    /// place (+0x110) at 0 and `Race_UpdatePlacingsAndRubberBand` 0x115100 only writes `i ∈ 0..n`, `old != i`
    /// guarantees `next != 0` when `i < old` and `prev != 0` when `i > old`, so `Sfx_OnPlacingChange` 0x219a48
    /// never hands a null rider here.
    fn speech_placing(&mut self, a: u32, b: u32) {
        let (Some(a), Some(b)) = (rider_index(a).and_then(|k| self.riders.get(k)), rider_index(b).and_then(|k| self.riders.get(k))) else {
            return;
        };
        self.announcer.on_placing_change(&mut self.env, a, b);
    }
}

/// What `Audio_CheerForRider` 0x21e528 (`sndqueue::cheer_for_rider`) asks of the audio system.
struct Cheer<'a> {
    crowd: &'a mut CrowdHost,
    log: bool,
}

impl CheerEnv for Cheer<'_> {
    /// `Audio_GetListenerRider` 0x20ed20: player 0's rider (`cGame+0xa4`) in 1P (2P is row L1).
    fn listener_rider(&mut self, who: u32) -> u32 {
        if who == 0 || who == u32::MAX { rider_id(0) } else { 0 }
    }
    // STANDIN: the app has no replays
    fn replay_is_playing(&mut self) -> bool {
        false
    }
    /// `Audio_PlayCrowdCheer` 0x221068 → `CrowdBox_PlayCheer` 0x2203a8.
    fn play_crowd_cheer(&mut self, level: u32, who: u32) {
        if self.log {
            println!("crowd: Audio_PlayCrowdCheer(level={level}, box={who})");
        }
        self.crowd.play_cheer(level, who);
    }
}

/// What `Sfx_UpdateAir` 0x217d50 (`sndqueue::update_air`) asks of the audio system at a landing.
struct AirSfx<'a> {
    crowd: &'a mut CrowdHost,
    /// the landing rider's position and the listener's (game cm)
    at: [f32; 3],
    view: [f32; 3],
    /// `Sfx_SurfaceSoundType` 0x20f908 of the rider, taken at the call
    sound: u32,
    next_handle: u32,
    played: bool,
    log: bool,
}

impl QueueEnv for AirSfx<'_> {
    /// `SndMgr_GetSlot` 0x211f38: channel slot address in `BankHost`.
    fn get_slot(&mut self, ch: u32) -> u32 {
        BankHost::slot_addr(ch)
    }
    fn rider_listener(&mut self, rider: u32) -> u32 {
        rider_listener(rider_index(rider))
    }
    /// `SndSys_PlayPending` 0x20c948: reserves the next `SND_PlayBankSound` handle; caller executes `play_from_queue`.
    fn play_pending(&mut self) -> u64 {
        self.played = true;
        self.next_handle as u64
    }
}

impl sndqueue::AirEnv for AirSfx<'_> {
    // STANDIN: the app has no replays
    fn replay_is_playing(&mut self) -> bool {
        false
    }
    /// `Audio_GetListenerRider` 0x20ed20: the player's rider (one player in the app, 2P is row L1)
    fn listener_rider(&mut self, _: u32) -> i64 {
        rider_id(0) as i64
    }
    /// `Audio_StopCrowdBox` 0x2210c8 → `CrowdBox_Stop` 0x2206e0.
    fn crowd_off(&mut self, who: u32) {
        if self.log {
            println!("crowd: Audio_StopCrowdBox(box={who})");
        }
        self.crowd.stop(who);
    }
    /// `Audio_PlayCrowdCheer` 0x221068 → `CrowdBox_PlayCheer` 0x2203a8.
    fn crowd_level(&mut self, level: u32, who: u32) {
        if self.log {
            println!("crowd: Audio_PlayCrowdCheer(level={level}, box={who})");
        }
        self.crowd.play_cheer(level, who);
    }
    /// `Audio_FindRiderNear` 0x20f9b0 over the app's one view
    fn find_rider_near(&mut self, radius: f32, _: u32) -> i64 {
        let view = self.view;
        sndqueue::find_rider_near(radius, &mut || 1, &mut |_| view, self.at) as i64
    }
    /// `Sfx_EvalCurve` 0x20d928 on the executable's curves
    fn eval_curve(&mut self, slot: u32, x: i32) -> i64 {
        tricky_game::sfxcalc::eval_slot(slot, x as i64)
    }
    fn surface_sound_type(&mut self) -> u32 {
        self.sound
    }
}

/// What `Sfx_OnWipeout` 0x2181e8 reaches: the crowd and the rider's wipe-out line.
struct Wipeout<'a, 'b> {
    announcer: &'a Announcer,
    env: &'a mut Env<'b>,
    rider: &'a SpeechRider,
    crowd: &'a mut CrowdHost,
    log: bool,
}

impl sndqueue::WipeoutEnv for Wipeout<'_, '_> {
    fn replay_is_playing(&mut self) -> bool {
        false
    }
    /// `Audio_GetListenerRider` 0x20ed20: the player's rider (the game object's +0xa4 for player 0; for −1 the
    /// first lead or focus rider, the player's too with one player)
    fn listener_rider(&mut self, _: u32) -> i64 {
        rider_id(0) as i64
    }
    /// `Audio_StopCrowdBox` 0x2210c8 → `CrowdBox_Stop` 0x2206e0.
    fn crowd_off(&mut self, who: u32) {
        if self.log {
            println!("crowd: Audio_StopCrowdBox(box={who})");
        }
        self.crowd.stop(who);
    }
    /// `CrowdSys_StartBoxCheer` 0x221088 → `CrowdBox_StartCheer` 0x220538.
    fn crowd_level(&mut self, level: u32, who: u32) {
        if self.log {
            println!("crowd: CrowdSys_StartBoxCheer(level={level}, box={who})");
        }
        self.crowd.start_cheer(level, who);
    }
    fn wipeout_voice(&mut self) {
        self.announcer.on_wipeout(self.env, self.rider);
    }
}

/// The announcer with its cap (+0x6e68: 10, from `cBXAudio::cBXAudio` 0x20db18); the speech level (+0x383c) is the
/// sound manager's (`ui::AudioLevels`), set each frame.
fn announcer() -> Announcer {
    Announcer { cap: 10, ..Default::default() }
}

/// What the announcer's race-line handlers ask of the game (`SpeechEnv`) for the riders of `race`.
struct Env<'a> {
    host: &'a mut SpeechHost,
    mode: u32,
    course: u32,
    clock: i32,
    /// the riders' positions (the race's order, the game's axes in cm: the rider's +0x140)
    pos: Vec<[f32; 3]>,
    /// the view's position (`Audio_GetRiderPos` 0x21c010: the race's +0xb0, written by `Game_UpdateCameras`
    /// 0x17f390; one view in the app)
    view: [f32; 3],
}

/// The game's axes in cm of a position in the app's (metres, y up)
fn game_pos(v: Vec3) -> [f32; 3] {
    [v.x * 100.0, -v.z * 100.0, v.y * 100.0]
}

/// Non-zero identity handle for rider `k` (standing for its `cBoarder *` pointer). Proven across `speech.rs`,
/// `sndqueue.rs` and `speechhost.rs`: the speech/audio layer only compares rider pointers for equality/null
/// (`== 0`, `Audio_GetListenerRider` 0x20ed20, `cGame+0xa4`/`+0x124` in `Speech_OnPlaceChange` 0x233ba0) or maps
/// them to `+0x140` for `Audio_FindRiderNear` 0x20f9b0 and `SpeechSys_Trigger` 0x228bd8 — never arithmetic,
/// ordering, or event words.
fn rider_id(k: usize) -> u32 {
    k as u32 + 1
}

/// `Audio_GetRiderListener` 0x20fc60 for the app's rider `k`: a game running (gApp+0x730), the player's rider (0) the
/// only one with +0x41c set and its player word (+0x38) 0, one view (`Audio_RiderCount` 0x21c078, the race's +0x298:
/// the app has one player)
pub fn rider_listener(k: Option<usize>) -> u32 {
    tricky_game::sfxcalc::rider_listener(true, (k == Some(0)) as u32, 0, 1, || unreachable!("one view"))
}

fn rider_index(id: u32) -> Option<usize> {
    id.checked_sub(1).map(|k| k as usize)
}

impl SpeechEnv for Env<'_> {
    fn rand_fx(&mut self) -> u32 {
        tricky_game::rand::rand_fx()
    }
    // STANDIN: the app has no replays
    fn replay_playing(&mut self) -> bool {
        false
    }
    /// `Audio_GetListenerRider`(−1): the player (rider 0), whom the sound follows
    fn listener(&mut self) -> u32 {
        rider_id(0)
    }
    fn mode(&mut self) -> u32 {
        self.mode
    }
    fn post(&mut self, e: Event) -> u32 {
        self.host.post(&e.words)
    }
    fn course(&mut self) -> u32 {
        self.course
    }
    fn race_clock(&mut self) -> i32 {
        self.clock
    }
    fn race_rider(&mut self, i: u32) -> u32 {
        rider_id(i as usize)
    }
    fn can_play(&mut self, slot: u32) -> bool {
        self.host.can_play(slot)
    }
    /// `Audio_FindRiderNear` 0x20f9b0 (`DAT_00343998` 30 m, the rider's position) over the app's one view
    fn find_near(&mut self, rider: u32) -> i32 {
        let Some(&at) = rider_index(rider).and_then(|k| self.pos.get(k)) else { return -1 };
        let view = self.view;
        sndqueue::find_rider_near(sndqueue::SPEECH_NEAR, &mut || 1, &mut |_| view, at)
    }
    /// `RelTable_GetRelation` 0x167e00 on the table `RelTable_Init` 0x167208 fills
    fn relation(&mut self, a: u32, b: u32) -> i32 {
        tricky_game::rivals::relation(a as usize, b as usize) as i32
    }
    fn line_state(&mut self, slot: u32) -> Option<Option<i32>> {
        self.host.line_state(slot)
    }
    fn handle_done(&mut self, handle: u32) -> bool {
        self.host.handle_done(handle)
    }
    fn trigger(&mut self, t: Trigger) -> Vec<u32> {
        self.host.trigger(t)
    }
    fn slot_hold(&mut self, slot: u32, v: u32) {
        self.host.slot_hold(slot, v);
    }
    fn clear_event(&mut self, slot: u32) {
        self.host.clear_event(slot);
    }
    // STANDIN: gApp+0x58, the app's mode word (0), for the game's
    fn app_mode(&mut self) -> u32 {
        0
    }
    // STANDIN: no career records past the new-record list (the pre-race selection object is not kept)
    fn record_after(&mut self, _: usize) -> i32 {
        -1
    }
}

/// What the handlers read of each rider (`speech::SpeechRider`): +0x418 finish time (< 0 still racing), +0x41c
/// local player (1), +0x38 race index, +0x460 slot, +0x150 velocity (cm/s), +0x370 heading, +0x50/+0x5c/+0x118/+0x120
/// rivalry/attitudes (`rivals::Grudge`), and through +0x464: +0x38 character (`gRider_Table` 0x331ea8), +0x64 voice
/// (`entry[0x34]`, equal to the character index 0..11 for all 12 riders), +0x74 level (`Career_SetupPlayerRider`
/// 0x16a9d8 → `Career_GetPlayerLevel` 0x164840 for player 0; `Career_SetupAIRider` 0x16ae68 → 0 for AI).
fn speech_riders(race: &tricky_game::race::Race, player: &crate::rider::Rider, opponents: &[crate::Opponent], career: &ui::CareerRes) -> Vec<SpeechRider> {
    let char_of = |r: &crate::rider::Rider| tricky_game::rivals::index(r.data.name) as u32;
    let p_char = char_of(player);
    let chars: Vec<u32> = std::iter::once(p_char).chain(opponents.iter().map(|o| char_of(&o.rider))).collect();
    let count = race.line_riders.len().max(chars.len());
    (0..count)
        .map(|k| {
            let rd = if k == 0 { Some(player) } else { opponents.get(k - 1).map(|o| &o.rider) };
            let character = chars.get(k).copied().unwrap_or(0);
            let finish = race.line_riders.get(k).map_or(-1, |r| r.line.finish);
            let mut attitudes = [0i8; 8];
            let mut counts = [0i32; 8];
            let mut rival_on = 0;
            let mut rival = 0;
            if k == 0 {
                for (oi, o) in opponents.iter().enumerate().take(7) {
                    let s = oi + 1;
                    if let Some(g) = &o.grudge {
                        let rec = g.player_rec();
                        attitudes[s] = rec.attitude;
                        counts[s] = rec.rivalry;
                    } else {
                        attitudes[s] = tricky_game::rivals::ATTITUDE[p_char.min(11) as usize][chars[s].min(11) as usize] as i8;
                    }
                }
            } else if let Some(o) = opponents.get(k - 1) {
                if let Some(g) = &o.grudge {
                    let of = g.of();
                    rival_on = of.on;
                    rival = of.target;
                    let rec = g.ai_rec();
                    attitudes[0] = rec.attitude;
                    counts[0] = rec.rivalry;
                } else {
                    attitudes[0] = tricky_game::rivals::ATTITUDE[character.min(11) as usize][p_char.min(11) as usize] as i8;
                }
                for (oj, _) in opponents.iter().enumerate().take(7) {
                    let s = oj + 1;
                    if s != k {
                        attitudes[s] = tricky_game::rivals::ATTITUDE[character.min(11) as usize][chars[s].min(11) as usize] as i8;
                    }
                }
            }
            SpeechRider {
                id: rider_id(k),
                controller: finish,
                kind: (k == 0) as i32,
                index: k as i32,
                rival_on,
                rival,
                slot: k as i32,
                attitudes,
                vel: rd.map_or([0.0; 3], |r| game_pos(r.vel)),
                heading: rd.map_or(0.0, |r| tricky_game::rider::ground_tick::game_yaw(r.yaw)),
                counts,
                character,
                voice: character as u8,
                level: if k == 0 { career.player_level(character) } else { 0 },
                ..Default::default()
            }
        })
        .collect()
}

fn rider_at(riders: &[SpeechRider], k: usize) -> SpeechRider {
    riders.get(k).copied().unwrap_or(SpeechRider { id: rider_id(k), controller: -1, kind: (k == 0) as i32, index: k as i32, slot: k as i32, ..Default::default() })
}

/// A part's samples as a WAV file Bevy plays.
fn wav(s: &tricky_game::sndmt::Sound) -> Vec<u8> {
    let data = (s.samples.len() * 2) as u32;
    let ch = s.channels as u16;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&ch.to_le_bytes());
    w.extend_from_slice(&s.rate.to_le_bytes());
    w.extend_from_slice(&(s.rate * 2 * ch as u32).to_le_bytes());
    w.extend_from_slice(&(2 * ch).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for x in &s.samples {
        w.extend_from_slice(&x.to_le_bytes());
    }
    w
}

/// The announcer during a race: its calls run, the speech system updated, its lines played.
#[allow(clippy::too_many_arguments)]
pub fn race_speech(
    mut rs: ResMut<RaceSpeech>, sounds: Res<crate::sound::Sounds>, game: Res<ui::Game>, mode: Res<Mode>, race: Res<RaceRes>, time: Res<Time>,
    mut audio: ResMut<Assets<AudioSource>>, mut commands: Commands,
    (playing, mut crowd_sinks): (Query<Entity, With<PlacingSound>>, Query<&mut AudioSink, With<CrowdPlayer>>),
    mut rider: ResMut<crate::RiderRes>, mut opponents: ResMut<crate::Opponents>,
    cam: Query<&GlobalTransform, With<Camera3d>>, music: Res<crate::pathmusic::PathMusic>,
    (list, mut levels, career, game_tick, exact_cam): (Res<crate::LevelList>, ResMut<ui::AudioLevels>, Res<ui::CareerRes>, Res<crate::GameTick>, Res<crate::CamRes>),
    (mut monitor, mut panned, mut placed_q): (ResMut<crate::panned::Monitor>, ResMut<Assets<crate::panned::PannedSound>>, Query<&mut crate::panned::Placed>),
) {
    if game.screen != ui::Screen::Paused {
        rs.tick = rs.tick.wrapping_add(game_tick.n);
    }
    // what the riders asked of the audio object this frame, taken whatever happens (rider `k` of the race: the player, then the others)
    let mut asks = vec![(0, std::mem::take(&mut rider.0.speech))];
    asks.extend(opponents.0.iter_mut().enumerate().map(|(i, o)| (i + 1, std::mem::take(&mut o.rider.speech))));
    if !rs.tried {
        rs.tried = true;
        rs.announcer = announcer();
        if std::env::var("TRICKY_DISC").is_ok() {
            let slot = Arc::new(Mutex::new(None));
            let s2 = slot.clone();
            std::thread::spawn(move || {
                let loaded = (|| {
                    let mut files = disc()?;
                    let inf = files.load("data/config/speech.inf").ok().flatten()?;
                    let mut banks = disc()?;
                    let host = SpeechHost::new(&inf, Box::new(move |p: &str| banks.load(p).ok().flatten()));
                    let banks = files.load("data/config/banks.inf").ok().flatten();
                    let audio = files.load("data/config/audio.inf").ok().flatten();
                    let crowd = files.load("data/config/crowd.inf").ok().flatten();
                    Some(Loaded { host, files, banks, audio, crowd })
                })();
                *s2.lock().unwrap() = Some(loaded);
            });
            rs.loading = Some(slot);
        }
    }
    if let Some(slot) = &rs.loading {
        let done = slot.lock().unwrap().take();
        match done {
            Some(l) => {
                println!("speech: {}", if l.is_some() { "the game's speech system on the disc's banks" } else { "the disc's speech could not be loaded" });
                rs.sys = l;
                rs.loading = None;
            }
            None => return,
        }
    }
    let rs = &mut *rs;
    // the speech level +0x383c (`Audio_SetSpeechLevel` 0x212210, from the profile)
    rs.announcer.level = levels.speech;
    let Some(sys) = &mut rs.sys else { return };
    // `Audio_LoadInGameConfig` 0x211098's BANKS.INF half for the course (`tricky_data::audiocfg::ingame_banks`): its
    // `SWAP` list and its `BANK`; the course's key is its archive name upper-cased, as the music's
    if rs.course != Some(list.current) {
        rs.course = Some(list.current);
        let track = list.dirs.get(list.current).and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let key = tricky_data::aip::big_name(&track).unwrap_or("").to_ascii_uppercase();
        // first `Audio_LoadVolumeLevels` 0x21ca20 on AUDIO.INF: the race's levels, then the course's
        if let Some(a) = sys.audio.as_deref() {
            levels.load_levels(&tricky_data::audiocfg::levels(a, b"IGLEVELSCALING", key.as_bytes()));
        }
        let banks = sys.banks.as_deref().map(|b| tricky_data::audiocfg::ingame_banks(b, key.as_bytes())).unwrap_or_default();
        rs.bank_wavs.clear();
        rs.banks.load_ingame_banks(&banks, |p| sys.files.load(p).ok().flatten());
        rs.banks.unload_bank(6);
        rs.bank_wavs.clear();
        rs.placed_progs.clear();
        rs.ambient = sndqueue::AmbientBanks { names: banks.swaps.into_iter().take(200).collect(), ..Default::default() };
        // `Audio_LoadCrowd` 0x2209c8 from `Audio_LoadInGameConfig` 0x211098: 1 box (Audio_RiderCount in 1P), bank kind 3 (Crowd.bnk)
        if let Some(c) = sys.crowd.as_deref() {
            rs.crowd.load_crowd_with(c, key.as_bytes(), 1, 3, |p| sys.files.load(p).ok().flatten());
        }
        // World crowd emitters (`AudioTGroups_Bind` 0x22a5f0, keys `0x61..=0x63`, row E1b2g7d3b7c) from the course's `.pbd`/`.adl`
        let crowd_ems = tricky_data::aip::big_name(&track)
            .and_then(|big| {
                let _ = sys.files.mount(&format!("data/models/{big}.big"));
                let pbd_b = sys.files.load(&format!("|data/models/{big}.pbd")).ok().flatten()?;
                let adl_b = sys.files.load(&format!("|data/models/{big}.adl")).ok().flatten()?;
                let pbd = tricky_data::pbd::Pbd::parse(&pbd_b)?;
                let adl = tricky_data::adl::Adl::parse(&adl_b)?;
                Some(crowdhost::extract_crowd_emitters(&pbd, &adl))
            })
            .unwrap_or_default();
        if std::env::var("TRICKY_SPEECHLOG").is_ok() {
            println!("crowd: course {key}: {} world crowd emitters (0x61..=0x63)", crowd_ems.len());
        }
        rs.crowd_emitters.load(crowd_ems);
        if rs.crowd_progs.is_empty() {
            if let Some(bank) = rs.banks.bank_in_slot(3) {
                for (&prog_id, prog) in &bank.programs {
                    if let Some(layer) = prog.layers.first() {
                        let bytes = if layer.loops() {
                            layer.loop_wav().unwrap_or_else(|| layer.wav())
                        } else {
                            layer.wav()
                        };
                        let handle = audio.add(AudioSource { bytes: bytes.into() });
                        rs.crowd_progs.insert(prog_id, (handle, layer.clone()));
                    }
                }
            }
        }
        if std::env::var("TRICKY_SPEECHLOG").is_ok() {
            println!("speech: course {key}: {} ambient banks, bank slot 2 loaded={}", rs.ambient.names.len(), rs.banks.slot_state(2) == 1);
        }
    }
    let calls = &race.0.speech[..];
    let racing = *mode == Mode::Ride && game.screen != ui::Screen::Menu && race.0.state != RaceState::Countdown;
    // a new run: the calls start again, the lines stop
    if calls.len() < rs.sent || !racing {
        rs.sent = calls.len();
        for s in rs.streams.values_mut() {
            if let Some((e, _)) = s.playing.take() {
                commands.entity(e).try_despawn();
            }
            s.queued.clear();
        }
        for (_, e) in rs.bank.drain() {
            commands.entity(e).try_despawn();
        }
        rs.ring = SoundRing::default();
        rs.event = Default::default();
        rs.banks.unload_bank(6);
        rs.ambient.clear_loaded();
        for (_, v) in rs.crowd_voices.drain() {
            commands.entity(v.entity).try_despawn();
        }
        rs.crowd_midi_acc = 0.0;
        rs.crowd_emitters.reset();
        rs.crowd.stop_all(0.0);
        let _ = rs.crowd.take_voice_actions();
        if !racing {
            return;
        }
    }
    if game.screen == ui::Screen::Paused {
        return;
    }
    let r = &race.0;
    // +0x6e50, the music zone playing (the music system's, as `Speech_OnRiderReset` 0x233a18 reads it)
    rs.announcer.resets_on = music.zone();
    let mut alive: std::collections::HashSet<Entity> = playing.iter().collect();
    rs.bank.retain(|_, e| alive.contains(e));
    let mut stops = Vec::new();
    let vol = if sounds.effects { 1.0 } else { 0.0 };
    let channel_slots: [f32; 7] = std::array::from_fn(|ch| levels.slot(ch));
    // `AsyncSys_Update` 0x209408 (first in `Audio_UpdateSystems` 0x21eb70): completes queued slot-6 ambient bank loads
    rs.banks.update(|p| sys.files.load(p).ok().flatten());
    let pos = std::iter::once(rider.0.pos).chain(opponents.0.iter().map(|o| o.rider.pos)).map(game_pos).collect();
    let riders = speech_riders(r, &rider.0, &opponents.0, &career);
    // the game's camera's +0xb0; a camera of ours (the menus', `TRICKY_CAM`) gives where it is
    let view = if exact_cam.1 { exact_cam.0.view_pos() } else { cam.iter().next().map_or([0.0; 3], |t| game_pos(t.translation())) };
    let mut env = Env { host: &mut sys.host, mode: r.mode, course: r.course_no, clock: r.line_frame, pos, view };
    for &c in &calls[rs.sent..] {
        if std::env::var("TRICKY_SPEECHLOG").is_ok() {
            println!("speech: {c:?}");
        }
        match c {
            SpeechCall::Checkpoint(k) => rs.announcer.on_checkpoint(&mut env, &rider_at(&riders, k)),
            SpeechCall::PlaceChange(k, old, new) => {
                // `cGame+0xa4` / `+0x124` (`Game_IsLeadOrFocusRider` 0x17f1f0, `Audio_GetListenerRider` 0x20ed20):
                // players 0 and 1's riders (one local player in the app, 2P is row L1)
                let place = PlaceRace { count: r.line_riders.len() as i32, a4: rider_id(0), a124: 0 };
                rs.announcer.on_place_change(&mut env, &rider_at(&riders, k), place, old, new as i64)
            }
            SpeechCall::LocalLine(k, kind) => rs.announcer.on_local_line(&mut env, &rider_at(&riders, k), kind as i64),
            SpeechCall::LocalLine2(k) => rs.announcer.on_local_line2(&mut env, &rider_at(&riders, k)),
            SpeechCall::ListenerLine(k) => rs.announcer.on_listener_line(&mut env, &rider_at(&riders, k)),
            SpeechCall::TimeUp => rs.announcer.on_time_up(&mut env),
            SpeechCall::PlacingChange { rider, next, prev, old, new } => {
                let id = |k: Option<usize>| k.map_or(0, rider_id);
                let mut p = Placing {
                    bank: Bank { bank: &mut rs.bank, alive: &alive, stops: Vec::new() },
                    ring: &mut rs.ring,
                    next_handle: rs.banks.peek_next_voice_handle(),
                    played: false,
                    announcer: &mut rs.announcer,
                    env,
                    riders: &riders,
                };
                sndqueue::on_placing_change(&mut rs.queue, rs.tick, rider_id(rider), (rider == 0) as u32, id(next), id(prev), old as i64, new as i64, &mut p);
                stops.append(&mut p.bank.stops);
                let played = p.played;
                env = p.env;
                if played {
                    let (_, play) = rs.banks.play_from_queue(&mut rs.queue, &channel_slots);
                    if let Some(play) = play {
                        if let Some(e) = spawn_bank_play(&play, &rs.banks, &mut rs.bank_wavs, vol, &mut audio, (&mut commands, &mut monitor)) {
                            rs.bank.insert(play.voice_handle, e);
                            alive.insert(e);
                        }
                    }
                }
            }
            // `Audio_CheerForRider` 0x21e528 → `Audio_PlayCrowdCheer` 0x221068 → `CrowdBox_PlayCheer` 0x2203a8
            SpeechCall::Cheer(k) => {
                let mut ch = Cheer { crowd: &mut rs.crowd, log: std::env::var("TRICKY_SPEECHLOG").is_ok() };
                sndqueue::cheer_for_rider(rider_id(k), k as u32, &mut ch);
            }
            SpeechCall::EventSound(Some(kind)) => rs.event.queue(kind),
            SpeechCall::EventSound(None) => {
                let mut e = EventSfx {
                    bank: Bank { bank: &mut rs.bank, alive: &alive, stops: Vec::new() },
                    ambient: &mut rs.ambient,
                    banks: &mut rs.banks,
                    files: &mut sys.files,
                    played: false,
                };
                rs.event.stop(&mut e);
                stops.append(&mut e.bank.stops);
            }
        }
    }
    rs.sent = calls.len();
    for (k, list) in asks {
        let who = rider_at(&riders, k);
        for a in list {
            if std::env::var("TRICKY_SPEECHLOG").is_ok() {
                println!("speech: rider {k} {a:?}");
            }
            match a {
                RiderSpeech::Trick { id, repeat, points } => {
                    if tricky_game::score::announce_speaks_trick(repeat, r.mode) {
                        rs.announcer.announce_trick(&mut env, &who, id, points);
                    } else {
                        rs.announcer.on_trick_landed(&mut env, &who);
                    }
                }
                // `Sfx_OnBoost` 0x2197d8: for the player's rider (+0x41c 1) its events cancelled, sound 0x6c queued
                // and played, then `Speech_OnBoost` 0x233e78 (STANDIN: the sound is `boardsound`'s sfx_108)
                RiderSpeech::BoostEmpty => {
                    if k == 0 {
                        rs.announcer.on_boost(&mut env, &who);
                    }
                }
                // `Audio_TrickyTrigger` 0x21c610: the audio system's +0x3844, +0x36f0 and +0x3700 set (STANDIN: taken as
                // set), no replay, the rider racing (+0x418 < 0) and the listener's; then +0x6e7c the rider, +0x6e84
                // 0x7f (0x5a while +0x6e50), `Music_StartTricky` (the music's: `pathmusic`) and `Speech_OnTricky` 0x2337c8
                RiderSpeech::Tricky { finished, ubers } => {
                    if !finished && k == 0 {
                        rs.announcer.on_tricky(&mut env, &SpeechRider { tricky: ubers, ..who });
                    }
                }
                RiderSpeech::Hit { by, which, crash } => {
                    let other = rider_at(&riders, by as usize);
                    tricky_game::speech::voices::rider_hit_line(&mut env, &other, &who, which as i64, crash as i64);
                    if crash {
                        rs.announcer.on_rider_hit(&mut env, &who, &other);
                    }
                }
                RiderSpeech::Grudge { at } => rs.announcer.on_grudge(&mut env, &who, &rider_at(&riders, at as usize)),
                RiderSpeech::Shoved => rs.announcer.on_rider_collision(&mut env, &who),
                RiderSpeech::Reset => rs.announcer.on_rider_reset(&mut env, &who),
                RiderSpeech::AirTime => rs.announcer.on_air_time(&mut env, &who),
                RiderSpeech::AirLanded { score, fall, sound } => {
                    let log = std::env::var("TRICKY_SPEECHLOG").is_ok();
                    let at = env.pos.get(k).copied().unwrap_or(env.view);
                    let mut a = AirSfx { crowd: &mut rs.crowd, at, view: env.view, sound, next_handle: rs.banks.peek_next_voice_handle(), played: false, log };
                    // the emitter (+0x140) only has to be non-zero: the sound is the rider's, placed
                    let air = sndqueue::AirRider { flag_41c: (k == 0) as u32, player: k as u32, air: fall, emitter: rider_id(k) };
                    let vol0 = {
                        sndqueue::update_air(&mut rs.queue, score, rider_id(k) as i64, &air, &mut a);
                        (a.played && rs.queue.count >= 0).then(|| rs.queue.a3c[rs.queue.count as usize])
                    };
                    if let Some(vol0) = vol0 {
                        let (_, play) = rs.banks.play_from_queue(&mut rs.queue, &channel_slots);
                        if let Some(play) = play {
                            // `SndSys_PlayPending` starts a placed sound silent and hands it to the bank monitor
                            // (`BankMonitor_AddInstance` 0x20bd68, no fall-off or cull set: 30 m, never culled), whose
                            // `BankInstance_UpdatePositional` 0x20b700 sets its volume by the distance, scaled by
                            // channel slot 4, its Doppler pitch and its pan each frame (`panned::update_placed`,
                            // row X6h6), the rider's emitter (+0x140) where the rider is now.
                            if log {
                                let d = {
                                    let (v, p) = (env.view, at);
                                    ((v[0] - p[0]).powi(2) + (v[1] - p[1]).powi(2) + (v[2] - p[2]).powi(2)).sqrt() / 100.0
                                };
                                println!("air: rider {k} landed score {score:.2} fall {fall:.0}: program {} volume {vol0} at {d:.1} m", play.program);
                            }
                            if let Some(e) = place_bank_play(&play, &rs.banks, &mut rs.placed_progs, vol, vol0, channel_slots[4], k, (&mut commands, &mut monitor, &mut panned)) {
                                rs.bank.insert(play.voice_handle, e);
                                alive.insert(e);
                            }
                        }
                    }
                }
                RiderSpeech::Celebrate(amount) => tricky_game::speech::voices::on_graded_line(&mut env, amount, &who),
                RiderSpeech::Disappointed => tricky_game::speech::voices::on_rider_line(&mut env, &who),
                RiderSpeech::Stumble { fast } => tricky_game::speech::voices::on_stumble(&mut env, &who, fast as i64),
                RiderSpeech::AiTaunt { at } => tricky_game::speech::voices::on_ai_taunt(&mut env, &who, &rider_at(&riders, at as usize)),
                RiderSpeech::AirEnter { kind, air, up } => {
                    let r = SpeechRider { air, vel: [0.0, 0.0, up], ..who };
                    if 5.0 < air {
                        rs.announcer.on_air_enter(&mut env, &r, kind as i64);
                    }
                    tricky_game::speech::voices::on_air_nearby(&mut env, &r, kind as i64);
                    // `Sfx_OnAirEnter` 0x2174f8: for the listener's rider when predicted air > 2.0 s, `Audio_ArmCrowdBox` 0x2210a8
                    if k == 0 && 2.0 < air {
                        if std::env::var("TRICKY_SPEECHLOG").is_ok() {
                            println!("crowd: Audio_ArmCrowdBox(box=0, air={air:.2})");
                        }
                        rs.crowd.arm(0);
                    }
                }
                RiderSpeech::TenSecondsLeft => rs.announcer.on_ten_seconds_left(&mut env, &who),
                RiderSpeech::Wipeout(level) => {
                    let air = sndqueue::AirRider { flag_41c: (k == 0) as u32, player: k as u32, air: 0.0, emitter: 0 };
                    let mut w = Wipeout { announcer: &rs.announcer, env: &mut env, rider: &who, crowd: &mut rs.crowd, log: std::env::var("TRICKY_SPEECHLOG").is_ok() };
                    sndqueue::on_wipeout(level, rider_id(k) as i64, &air, &mut w);
                }
                RiderSpeech::TrickBookDone => {
                    struct TbEnv<'a>(&'a mut Vec<f32>);
                    impl sndqueue::TrickBookEnv for TbEnv<'_> {
                        fn get_slot(&mut self) -> u32 { BankHost::slot_addr(4) }
                        fn global(&mut self) -> u64 { 0 }
                        fn schedule(&mut self, delay: u32, _global: u64, _slot: u32) {
                            self.0.push(delay as f32 / 1000.0);
                        }
                    }
                    sndqueue::on_trick_book_done(&mut TbEnv(&mut rs.trick_book_timers));
                }
            }
        }
    }
    // `SndSys_UpdateQueuedSounds` 0x215658, from `Audio_InGameUpdate`
    let mut bank = Bank { bank: &mut rs.bank, alive: &alive, stops };
    rs.ring.update(r.line_frame, &mut bank);
    // `Audio_PlayEventSound` 0x21d0c0, from `Audio_InGameUpdate` at 0x20ef24
    let mut ev = EventSfx {
        bank,
        ambient: &mut rs.ambient,
        banks: &mut rs.banks,
        files: &mut sys.files,
        played: false,
    };
    rs.event.update(&mut rs.queue, &mut ev);
    let played = ev.played;
    let bank = ev.bank;
    if played {
        let (h, play) = rs.banks.play_from_queue(&mut rs.queue, &channel_slots);
        rs.event.handle = h;
        if let Some(play) = play {
            if let Some(e) = spawn_bank_play(&play, &rs.banks, &mut rs.bank_wavs, vol, &mut audio, (&mut commands, &mut monitor)) {
                bank.bank.insert(play.voice_handle, e);
            }
        }
    }
    for e in bank.stops {
        // `SndSys_StopBankSound` 0x20c2a0: the sound's instance reset too
        commands.entity(e).try_despawn();
        monitor.release_shot(e);
    }
    // Fire due `Sfx_OnTrickBookDone` (`0x2190f0`, row C15b) fanfare chimes (`0x5f`, vol `0x7f`, slot 4) on `BankHost`.
    let dt_tb = time.delta_secs();
    let mut tb_fire = 0usize;
    rs.trick_book_timers.retain_mut(|t| {
        *t -= dt_tb;
        if *t <= 0.0 {
            tb_fire += 1;
            false
        } else {
            true
        }
    });
    for _ in 0..tb_fire {
        let i = sndqueue::queue_begin(&mut rs.queue, 0, 0x5f, Some(0x7f));
        rs.queue.a40[i] = BankHost::slot_addr(4);
        let (_, play) = rs.banks.play_from_queue(&mut rs.queue, &channel_slots);
        if let Some(play) = play {
            if let Some(e) = spawn_bank_play(&play, &rs.banks, &mut rs.bank_wavs, vol, &mut audio, (&mut commands, &mut monitor)) {
                rs.bank.insert(play.voice_handle, e);
            }
        }
    }
    // `Boarder_GatherWorldEmitters` 0x1166f0 -> `WorldEmitter_UpdateAll` 0x22d370 -> `WorldEmitter_Update` 0x22bf60
    // (keys `0x61..=0x63` -> `CrowdBox_StartSound` / `Audio_SetVoiceVolume` / `CrowdBox_StopSlot`, row E1b2g7d3b7c),
    // then `CrowdSys_UpdateBoxes` 0x220968 (from `Audio_UpdateSystems` 0x21eb70, before `SpeechSys_UpdateAll`) and
    // `SndMidi_Tick` 0x2d4108 at 100 Hz (`SND_RunTicks` 0x2d05a0) driving `Crowd.bnk` voices (row E1b2g7d3b7b2).
    let crowd_view = cam.single().map(|c| game_pos(c.translation())).unwrap_or_else(|_| game_pos(rider.0.pos));
    rs.crowd_emitters.tick(&mut rs.crowd, crowd_view, 0);
    let t_land = if rider.0.grounded { 0.0 } else { (rider.0.land_time - rider.0.air_time).max(0.0) };
    let mult = tricky_game::score::get_multiplier(rider.0.sc.units);
    // the crowd's plays take bank-monitor instances (`MidiSys_PlayPending` 0x222358 and `SndSys_PlayPending`
    // 0x20c948 → `BankMonitor_AddInstance` 0x20bd68, engines 2 and 1; none free stops the sound) and its stops free
    // them (`SndSys_StopBankSound` 0x20c2a0); one that ended is free to take (`BankInstance_IsFree` 0x20aa20)
    monitor.watch_voices(|e, v| rs.crowd.voice_alive(e, v));
    rs.crowd.update(|_| crowdhost::anticipate_level(t_land, mult));
    for act in rs.crowd.take_actions() {
        if std::env::var("TRICKY_SPEECHLOG").is_ok() {
            println!("crowd: {act:?}");
        }
        let (engine, voice) = match act {
            crowdhost::CrowdAction::PlayCheer { voice, .. } => (2, voice),
            // a box's bank sound (`SndSys_PlayPending` 0x20c948 → `SND_PlayBankSound` 0x2d1718 on `Crowd.bnk`): a
            // placed sound of the bank monitor (`BankMonitor_AddInstance` 0x20bd68: +0x68 the box's sound's place,
            // +0x64 its volume, no cull, no volume slot (+0x60 0: the box's +0x17c, from the emitter's entry, which
            // `WorldEmitter_Update` 0x22bf60 leaves 0), +0x94 1, not freed when done (+0x7c 0))
            crowdhost::CrowdAction::PlaySound { bank_kind, id, volume, voice, bend, note, velocity, pitch } => {
                let voice = voice as i32;
                let key = (u32::MAX - bank_kind, id);
                if !rs.placed_progs.contains_key(&key) {
                    let p = rs.banks.bank_in_slot(bank_kind).and_then(|b| b.programs.get(&(id as usize))).and_then(PlacedProg::new);
                    if let Some(p) = p { rs.placed_progs.insert(key, p); }
                }
                let at = rs.crowd.bank_voice(voice).map(|(_, p)| crowd_place(p));
                let spawned = match (rs.placed_progs.get(&key).cloned(), at) {
                    (Some(p), Some(at)) => {
                        let gain = vol * (velocity as f32 / 127.0) * (p.vol as f32 / 127.0);
                        let cents = (note as i32 - p.root as i32) * 100 + p.detune + (((bend as i32 - 64) * (p.bend_range as i32) * 100) >> 6);
                        let pitch = crate::panned::Pitch::Scaled(cents, p.pitch_rand, pitch);
                        let spec = crate::panned::PlacedSpec { vol0: volume, scale: None, gain, at: crate::panned::At::Place(at), far: 0.0, cull: 0.0, pitch, layers: p.layers, looped: p.looped };
                        crate::panned::spawn(&mut commands, &mut monitor, &mut panned, spec)
                    }
                    _ => None,
                };
                match spawned {
                    Some((inst, _)) => {
                        if std::env::var("TRICKY_SPEECHLOG").is_ok() { println!("crowd: bank sound {id} placed at {at:?}"); }
                        rs.crowd_beds.insert(voice, inst);
                    }
                    // none free (or nothing to play): the sound stopped
                    None => rs.crowd.stop_voice(1, voice),
                }
                continue;
            }
            crowdhost::CrowdAction::StopVoice { voice, engine: 1, fade } => {
                if let Some(inst) = rs.crowd_beds.remove(&voice) {
                    if let Ok(mut pl) = placed_q.get_mut(inst) {
                        pl.stop(tricky_game::sndlib::cvt_w(fade * 100.0));
                    }
                }
                continue;
            }
            crowdhost::CrowdAction::StopVoice { voice, engine, .. } => {
                monitor.release_voice(engine, voice);
                continue;
            }
            _ => continue,
        };
        if !monitor.add_voice(engine, voice, &mut commands) {
            rs.crowd.stop_voice(engine, voice);
        }
    }
    // the boxes move and re-level their bank sounds each frame (`CrowdBox_Update` 0x21efb0: the sound's place, the
    // instance's +0x64)
    let beds: Vec<(i32, Entity)> = rs.crowd_beds.iter().map(|(&v, &e)| (v, e)).collect();
    for (v, inst) in beds {
        match (rs.crowd.bank_voice(v), placed_q.get_mut(inst)) {
            (Some((vol0, p)), Ok(mut pl)) => pl.follow(crate::panned::At::Place(crowd_place(p)), vol0),
            // gone with the level (`panned::clear`) or no longer the crowd's
            _ => { rs.crowd_beds.remove(&v); }
        }
    }
    let dt = time.delta_secs();
    rs.crowd_midi_acc += dt.min(0.1) * 100.0;
    let midi_ticks = rs.crowd_midi_acc as u32;
    rs.crowd_midi_acc -= midi_ticks as f32;
    rs.crowd.tick_midi(midi_ticks);
    // Reap completed one-shot `Crowd.bnk` voices so `SndMidi_VoicesDone` 0x2d3938 finishes at EOT.
    let mut done_voices = Vec::new();
    for (&h, v) in rs.crowd_voices.iter_mut() {
        if v.remaining.is_finite() {
            v.remaining -= dt;
            if v.remaining <= 0.0 {
                done_voices.push(h);
            }
        }
    }
    for h in done_voices {
        rs.crowd_voices.remove(&h);
        rs.crowd.mark_voice_done(h);
    }
    let fx_scale = vol * levels.slot(4);
    for va in rs.crowd.take_voice_actions() {
        match va {
            MidiVoiceAction::Start { handle, program, note, volume, velocity, pitch, bend, .. } => {
                let Some((src, layer)) = rs.crowd_progs.get(&(program as usize)) else {
                    rs.crowd.mark_voice_done(handle);
                    continue;
                };
                let gain = (volume as f32 / 127.0)
                    * (velocity as f32 / 127.0)
                    * (layer.vol as f32 / 127.0)
                    * fx_scale;
                let speed = crowdhost::pitch_speed(layer.root, note, layer.detune, layer.bend_range, bend, pitch);
                let mode = if layer.loops() { PlaybackMode::Loop } else { PlaybackMode::Despawn };
                let remaining = if layer.loops() { f32::INFINITY } else { layer.duration_secs() / speed.max(0.05) };
                let entity = commands
                    .spawn((
                        AudioPlayer(src.clone()),
                        PlaybackSettings { mode, volume: crate::ui::snd_volume(gain), speed, ..default() },
                        CrowdPlayer,
                    ))
                    .id();
                rs.crowd_voices.insert(
                    handle,
                    CrowdVoice { entity, program: program as usize, note, vel: velocity, vol: volume, pitch, bend, remaining },
                );
            }
            MidiVoiceAction::SetVolume { handle, volume } => {
                if let Some(v) = rs.crowd_voices.get_mut(&handle) {
                    v.vol = volume.clamp(0, 127) as u8;
                    let layer_vol = rs.crowd_progs.get(&v.program).map(|(_, l)| l.vol).unwrap_or(127);
                    let gain = (v.vol as f32 / 127.0)
                        * (v.vel as f32 / 127.0)
                        * (layer_vol as f32 / 127.0)
                        * fx_scale;
                    if let Ok(mut sink) = crowd_sinks.get_mut(v.entity) {
                        sink.set_volume(crate::ui::snd_volume(gain));
                    }
                }
            }
            MidiVoiceAction::SetPitch { handle, pitch } => {
                if let Some(v) = rs.crowd_voices.get_mut(&handle) {
                    v.pitch = pitch;
                    if let Some((_, layer)) = rs.crowd_progs.get(&v.program) {
                        let speed = crowdhost::pitch_speed(layer.root, v.note, layer.detune, layer.bend_range, v.bend, v.pitch);
                        if let Ok(sink) = crowd_sinks.get_mut(v.entity) {
                            sink.set_speed(speed);
                        }
                    }
                }
            }
            MidiVoiceAction::SetPitchBend { handle, bend } => {
                if let Some(v) = rs.crowd_voices.get_mut(&handle) {
                    v.bend = bend;
                    if let Some((_, layer)) = rs.crowd_progs.get(&v.program) {
                        let speed = crowdhost::pitch_speed(layer.root, v.note, layer.detune, layer.bend_range, v.bend, v.pitch);
                        if let Ok(sink) = crowd_sinks.get_mut(v.entity) {
                            sink.set_speed(speed);
                        }
                    }
                }
            }
            MidiVoiceAction::Release { handle } | MidiVoiceAction::Stop { handle } => {
                if let Some(v) = rs.crowd_voices.remove(&handle) {
                    commands.entity(v.entity).try_despawn();
                }
                rs.crowd.mark_voice_done(handle);
            }
            MidiVoiceAction::SetPan { .. } => {}
        }
    }
    // `SpeechSys_UpdateAll` 0x228998, once a frame; its lines decoded and queued on their streams
    sys.host.update();
    for s in sys.host.take_stops() {
        if let Some(st) = rs.streams.get_mut(&s) {
            if let Some((e, _)) = st.playing.take() {
                commands.entity(e).try_despawn();
            }
            st.queued.clear();
        }
    }
    for p in sys.host.take_plays() {
        let sound = sys.files.load(&p.file).ok().flatten().and_then(|b| tricky_game::sndmt::decode(&b, p.offset as usize));
        let Some(s) = sound else {
            println!("speech: {} at {:#x} could not be decoded", p.file, p.offset);
            sys.host.line_started(p.handle, 0.0);
            continue;
        };
        let secs = (s.samples.len() / s.channels.max(1)) as f32 / s.rate as f32;
        if std::env::var("TRICKY_SPEECHLOG").is_ok() {
            println!("speech: stream {} plays {} at {:#x}, {secs:.2} s", p.stream, p.file, p.offset);
        }
        sys.host.line_started(p.handle, secs * 1000.0);
        let h = audio.add(AudioSource { bytes: wav(&s).into() });
        rs.streams.entry(p.stream).or_default().queued.push_back((h, secs));
    }
    sys.host.frame(dt);
    for st in rs.streams.values_mut() {
        if let Some((e, left)) = &mut st.playing {
            *left -= dt;
            if *left <= 0.0 {
                commands.entity(*e).try_despawn();
                st.playing = None;
            }
        }
        if st.playing.is_none() {
            if let Some((h, secs)) = st.queued.pop_front() {
                let e = commands.spawn((AudioPlayer(h), PlaybackSettings { mode: PlaybackMode::Despawn, volume: crate::ui::snd_volume(vol), ..default() }, SpeechPlayer)).id();
                st.playing = Some((e, secs));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tricky_game::career::CareerFile;
    use tricky_game::race::{AiDriver, Race};
    use tricky_game::rider::Rider;
    use tricky_game::rivals::Grudge;
    use tricky_game::speech::{character_bit, place_mask, wipeout_grade};
    use tricky_game::trickdata;

    #[derive(Default)]
    struct MockEnv {
        events: Vec<Event>,
        triggers: Vec<Trigger>,
        clock: i32,
        rng: u32,
    }

    impl SpeechEnv for MockEnv {
        fn rand_fx(&mut self) -> u32 { self.rng }
        fn replay_playing(&mut self) -> bool { false }
        fn listener(&mut self) -> u32 { rider_id(0) }
        fn mode(&mut self) -> u32 { 4 }
        fn can_play(&mut self, _: u32) -> bool { true }
        fn find_near(&mut self, _: u32) -> i32 { 0 }
        fn relation(&mut self, a: u32, b: u32) -> i32 { tricky_game::rivals::relation(a as usize, b as usize) as i32 }
        fn line_state(&mut self, _: u32) -> Option<Option<i32>> { None }
        fn handle_done(&mut self, _: u32) -> bool { true }
        fn post(&mut self, e: Event) -> u32 { self.events.push(e); 1 }
        fn trigger(&mut self, t: Trigger) -> Vec<u32> { self.triggers.push(t); Vec::new() }
        fn course(&mut self) -> u32 { 0 }
        fn app_mode(&mut self) -> u32 { 0 }
        fn slot_hold(&mut self, _: u32, _: u32) {}
        fn race_rider(&mut self, i: u32) -> u32 { rider_id(i as usize) }
        fn clear_event(&mut self, _: u32) {}
        fn race_clock(&mut self) -> i32 { self.clock }
        fn record_after(&mut self, _: usize) -> i32 { -1 }
    }

    #[test]
    fn speech_riders_populates_career_level_character_grudge_and_kinematics() {
        let (mut c, _) = CareerFile::open(None, 0, 1, None);
        for k in 0..4 { c.clear_player_slot(k); }
        let mut career = ui::CareerRes(c);
        // Player 0 on Mac (3); before menu slot assignment, 0 points -> level 9.
        let mut player = Rider::new(Vec3::ZERO, 0.0);
        player.data = &trickdata::RIDERS[3]; // Mac
        player.vel = Vec3::new(0.0, 0.0, -20.0); // Bevy -Z = game +Y (2000 cm/s)
        // Give Mac 220 medal points (level 1 -> wipeout_grade = 0xc) and assign slot 0.
        career.ensure_player(3);
        let rec = career.0.ptr(0x3114);
        career.0.w32(rec + 4, 220);

        let mut opp_rider = Rider::new(Vec3::ZERO, 0.0);
        opp_rider.data = &trickdata::RIDERS[4]; // Moby (Mac's foe)
        opp_rider.vel = Vec3::new(0.0, 0.0, -10.0); // 1000 cm/s along game +Y
        let mut grudge = Grudge::new(4, 3);
        grudge.force_level(2);
        let opp = crate::Opponent {
            rider: opp_rider,
            driver: AiDriver::new(0.0, 0.5),
            character: 4,
            board: 0,
            outfit: 0,
            stat_bytes: None,
            init_attitude: None,
            grudge: Some(grudge),
            port: Default::default(),
            draw: Default::default(),
            gate: 1,
        };

        let race = Race::new(vec![]);
        let riders = speech_riders(&race, &player, &[opp], &career);
        assert_eq!(riders.len(), 2);

        // Player 0: level from Career_GetPlayerLevel (1), character 3 (Mac), voice 3, heading π/2 (+Y).
        assert_eq!(riders[0].id, rider_id(0));
        assert_eq!(riders[0].kind, 1);
        assert_eq!(riders[0].slot, 0);
        assert_eq!(riders[0].character, 3);
        assert_eq!(riders[0].voice, 3);
        assert_eq!(riders[0].level, 1);
        assert!((riders[0].vel[1] - 2000.0).abs() < 1e-3);
        assert!((riders[0].heading - std::f32::consts::FRAC_PI_2).abs() < 1e-5);

        // AI rider 1: level always 0 (`Career_SetupAIRider` 0x16ae68), grudge on slot 0.
        assert_eq!(riders[1].id, rider_id(1));
        assert_eq!(riders[1].kind, 0);
        assert_eq!(riders[1].slot, 1);
        assert_eq!(riders[1].character, 4);
        assert_eq!(riders[1].voice, 4);
        assert_eq!(riders[1].level, 0);
        assert_eq!(riders[1].rival_on, 1);
        assert_eq!(riders[1].rival, 0);
        assert_eq!(riders[1].attitudes[0], tricky_game::rivals::ATTITUDE[4][3] as i8);

        // `Speech_OnPlaceChange` 0x233ba0 with cGame+0xa4 = rider_id(0): lead = 1 and wipeout_grade(1) = 0xc.
        let mut ann = announcer();
        ann.level = 1.0;
        let mut env = MockEnv { clock: 1000, ..Default::default() };
        let place = PlaceRace { count: 2, a4: rider_id(0), a124: 0 };
        ann.on_place_change(&mut env, &riders[0], place, 1, 0);
        assert_eq!(env.events, vec![Event::new(0x1002049, &[1, place_mask(1, 0), wipeout_grade(1)])]);

        // `Speech_OnPlacingChange` 0x2347c8: 2000 - 1000 = 1000 cm/s along heading +Y (inside 670.56..1788.16)
        // triggers a passing line with the real character bits and voice.
        env.events.clear();
        env.triggers.clear();
        env.rng = 1; // pick == 1 -> rider[0] (Mac) speaks over rider[1] (Moby, foe -> 0x3006019)
        ann.on_placing_change(&mut env, &riders[0], &riders[1]);
        assert_eq!(env.events, vec![Event::new(0x3006019, &[character_bit(3), character_bit(4)])]);
        assert_eq!(env.triggers.len(), 1);
        assert_eq!(env.triggers[0].at, Some(rider_id(0)));
        assert_eq!(env.triggers[0].voice, 3);
    }

    #[test]
    fn placing_change_never_passes_null_rider() {
        // Verify the invariant from `cBoarder::vf8` 0x116ab8 (+0x110 = 0),
        // `Race_UpdatePlacingsAndRubberBand` 0x115100, and `Sfx_OnPlacingChange` 0x219a48:
        // for any n >= 1 and any 0 <= old < n, whenever old != new, the partner passed to
        // `Speech_OnPlacingChange` is always non-zero.
        for n in 1usize..=6 {
            for old in 0..n as i64 {
                for new in 0..n as i64 {
                    if old == new { continue; }
                    let prev = if new > 0 { rider_id((new - 1) as usize) } else { 0 };
                    let next = if (new as usize) < n - 1 { rider_id((new + 1) as usize) } else { 0 };
                    let (a, b) = if new < old { (rider_id(0), next) } else { (prev, rider_id(0)) };
                    assert!(a != 0 && b != 0, "n={n} old={old} new={new} produced null rider");
                }
            }
        }
    }

    #[test]
    fn cheer_and_wipeout_adapters_drive_crowd_host() {
        // its own Rand_Fx stream: other tests draw from the global one in parallel (row X7)
        tricky_game::rand::own_streams();
        tricky_game::rand::streams().seed_fx(1);
        let inf = b"[GLOBAL]\nTRICK3 = \"|data\\audio\\Cheer30.eam\"\nFALL1 = \"|data\\audio\\Ahh10.eam\"\nFALL2 = \"|data\\audio\\Ahh20.eam\"\nFALL3 = \"|data\\audio\\Ahh30.eam\"\n";
        let mut crowd = CrowdHost::new();
        crowd.load_crowd(inf, b"GARI", 1, 3);
        crowd.start_sound(0, [0.0; 3], 100, 0x61);
        crowd.update(|_| 3);
        let _ = crowd.take_actions();

        // `SpeechCall::Cheer(0)` -> `sndqueue::cheer_for_rider` -> `Audio_PlayCrowdCheer(2, 0)`
        let mut ch = Cheer { crowd: &mut crowd, log: false };
        sndqueue::cheer_for_rider(rider_id(0), 0, &mut ch);
        let acts = crowd.take_actions();
        assert!(matches!(
            acts.as_slice(),
            [crowdhost::CrowdAction::PlayCheer { bank_kind: 3, file, .. }] if file == "|data\\audio\\Cheer30.eam"
        ));

        // Non-player cheer does not trigger player 0's crowd box.
        let mut ch = Cheer { crowd: &mut crowd, log: false };
        sndqueue::cheer_for_rider(rider_id(1), 1, &mut ch);
        assert!(crowd.take_actions().is_empty());
    }
}
