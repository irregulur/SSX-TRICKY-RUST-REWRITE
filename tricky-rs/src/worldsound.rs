//! The course's own sounds: ambient emitters on the level's objects (crowds, snow cats, birds,
//! rivers: `WorldEmitter_GatherForListener` 0x22b370 / `WorldEmitter_Update` 0x22bf60), the
//! knock an object makes when a rider runs into it (`Sfx_InstanceCollision` 0x216c50) and the
//! level scripts' SoundPlay (op 8, `Sfx_ScriptSoundPlay` 0x2165c8: the fireworks).
//!
//! Data: `audio/world/` (every bank of DATA/AUDIO/AUDIO.BIG as wav + `worldsounds.json`, made by
//! tools/bnk/levelaudio.py + worldsounds.py) and each level's `audio/levelaudio.json` placements; or, without
//! them, the player's disc (TRICKY_DISC, row X6d, [`DiscWorld`]).
//!
//! Emitters: a sphere at Location + offset; inside its radius the volume is curve(d / radius)
//! (six curves, U6), with no other distance loss; one that drops out fades over 0.25 s; at most
//! 40 at once, and only one "swap" bank (the single-sample loops) sounds at a time.
//! Knocks and script sounds: one-shots scaled by ((30 - max(d - 0.5, 0)) / 30)^2 from the
//! listener (metres), none past 30 m, panned (row X6h5); a knock's volume follows the rider's speed.

use crate::{ui, LevelRes, Mode, Props, RaceRes, RiderRes, World};
use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone)]
struct Emitter { pos: Vec3, radius: f32, curve: u8, id: u32, wav: Option<String>, looped: bool, swap: bool }

#[derive(Resource, Default)]
pub struct WorldSounds {
    pub on: bool,
    dir: PathBuf,
    files: HashMap<String, Handle<AudioSource>>,
    /// per file: (root note, volume 0..127, detune cents, pitch randomness cents)
    meta: HashMap<String, (f32, f32, f32, f32)>,
    /// per file from the disc's banks: its program's pan byte (64 the middle; row X6h5)
    pans: HashMap<String, u8>,
    /// flat spectator chant list fallback when `speech_groups` is absent
    speech: Vec<String>,
    /// `Audio_LoadChantBanks` 0x22dce0 groups: generic chants (`GENERAL%d`) and per-character chants (`<NAME>%d`)
    speech_general: Vec<String>,
    speech_character: HashMap<String, Vec<String>>,
    kinds: HashMap<u32, (String, bool)>,
    level: Option<PathBuf>,
    emitters: Vec<Emitter>,
    collision: HashMap<usize, String>,
    /// trigger instance -> (where, sample) of the sounds its scripts play
    script: HashMap<usize, Vec<(Vec3, String)>>,
    /// emitters sounding: emitter -> (entity, current gain, started)
    active: HashMap<usize, (Entity, f32, bool)>,
    cool: HashMap<usize, f32>,
    /// wavs decoded from the disc, by the name the export gives them (row X6d)
    bytes: HashMap<String, Vec<u8>>,
    disc: Option<DiscWorld>,
    /// The course's `BANK` (BANKS.INF slot 2) programs and its instances' positions (+0x30), when the course came
    /// from the disc (rows X6d, X6f).
    course_bank: std::collections::BTreeMap<usize, ProgWavs>,
    inst_pos: Vec<Vec3>,
    /// the course's number (`tricky_game::courses`), when it came from the disc
    course_num: Option<u32>,
    /// instance -> its last script sound, while it plays (`Sfx_ScriptSoundPlay`'s "already queued")
    script_playing: HashMap<usize, Entity>,
}

#[derive(Component)]
pub struct WorldLoop;

/// A script's op-8 sound while it plays (row X6f).
#[derive(Component)]
pub struct ScriptShot;

/// A one-shot heard from a place: its level before the fall-off, the place, the fall-off distance (metres), its own
/// speed and its distance last tick (−1 at first), for `BankInstance_UpdatePositional` 0x20b700's fall-off and
/// Doppler each tick (rows X6h3, X6h4); its cull distance (+0x8c, 0 none), whether it plays (+8), the sound to start
/// again and its pan (row X6h5).
#[derive(Component)]
pub struct Placed { base: f32, pos: Vec3, far: f32, speed: f32, last: f32, cull: f32, playing: bool, src: Handle<crate::panned::PannedSound>, pan: crate::panned::Pan }

fn g2b(v: Vec3) -> Vec3 { Vec3::new(v.x, v.z, -v.y) * 0.01 }

/// The emitters' volume curves (x = distance / radius).
pub fn curve(kind: u8, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    match kind {
        0 => 1.0 - x * x,
        1 => 1.0 - x / (1.5 - 0.5 * x),
        3 => (1.0 - x) / (1.0 + 0.5 * x),
        4 => (1.0 - x) * (1.0 - x),
        5 => if x < 0.7 { 1.0 } else { (1.0 - x) / 0.3 },
        _ => 1.0 - x,
    }
}

/// How loud a knock is for the rider's speed (cm/s): the table in `Sfx_InstanceCollision` 0x216c50.
fn knock_level(cms: f32) -> f32 {
    let pts = [(200.0, 33.0), (400.0, 70.0), (550.0, 100.0), (800.0, 127.0)];
    if cms <= pts[0].0 { return pts[0].1 / 127.0; }
    for w in pts.windows(2) {
        if cms <= w[1].0 { return (w[0].1 + (w[1].1 - w[0].1) * (cms - w[0].0) / (w[1].0 - w[0].0)) / 127.0; }
    }
    1.0
}

/// The knocks' and trigger sounds' fall-off distance (metres): `BankInstance_UpdatePositional` 0x20b700's 30 for an
/// instance with none (+0x88 = 0).
const KNOCK_FAR: f32 = 30.0;

/// `SndVoice_DistanceVolume` 0x20aab8 (through `BankInstance_DistanceVolume` 0x20ab28), as a share of full volume:
/// full within half a metre, falling as the square to none at the fall-off distance `far` (metres).
fn falloff_over(d: f32, far: f32) -> f32 {
    use tricky_game::ps2f::F;
    tricky_game::bankmon::instance_distance_volume(0x7f, F(d), F(far)) as f32 / 127.0
}

impl WorldSounds {
    fn get(&mut self, assets: &mut Assets<AudioSource>, name: &str) -> Option<Handle<AudioSource>> {
        if let Some(h) = self.files.get(name) { return Some(h.clone()); }
        let bytes = match self.bytes.get(name) { Some(b) => b.clone(), None => std::fs::read(self.dir.join(name)).ok()? };
        let h = assets.add(AudioSource { bytes: bytes.into() });
        self.files.insert(name.to_string(), h.clone());
        Some(h)
    }
    /// Pitch and level of a bank sample from its program settings (`SndVoice_PlayLayer` 0x2d59d8 +
    /// `Snd_RandRange` 0x2dff90 -> `Snd_Rand` 0x2d6928 + `Snd_CentsToPitchMult` 0x2d51f8).
    fn tune(&mut self, name: &str) -> (f32, f32) {
        if !self.meta.contains_key(name) {
            // "Bank/Bank_12_loop.wav" -> Bank/Bank.json, program 12
            let mut m = (60.0, 127.0, 0.0, 0.0);
            let path = std::path::Path::new(name);
            if let (Some(folder), Some(stem)) = (path.parent(), path.file_stem().map(|s| s.to_string_lossy().to_string())) {
                let bank = folder.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let rest = stem.strip_prefix(&format!("{bank}_")).unwrap_or(&stem);
                let prog = rest.split('_').next().unwrap_or("");
                if let Ok(text) = std::fs::read_to_string(self.dir.join(folder).join(format!("{bank}.json"))) {
                    if let Ok(v) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&text) {
                        if let Some(e) = v.get(prog) {
                            let g = |k: &str, d: f64| e.get(k).and_then(|x| x.as_f64()).unwrap_or(d) as f32;
                            // a premixed set of layers already carries its levels and pitches
                            m = if rest.ends_with("mix") { (60.0, 127.0, 0.0, g("pitch_rand", 0.0)) } else { (g("root", 60.0), g("vol", 127.0), g("detune", 0.0), g("pitch_rand", 0.0)) };
                        }
                    }
                }
            }
            self.meta.insert(name.to_string(), m);
        }
        let (root, vol, detune, pitch_rand) = self.meta[name];
        let mut cents = detune.round() as i32 + (60 - root.round() as i32) * 100;
        let pr = pitch_rand.round() as i32;
        if pr != 0 {
            cents += tricky_game::sndlib::snd_rand_range(pr);
        }
        (tricky_game::sndlib::pitch_ratio(cents) as f32 / 4096.0, vol / 127.0)
    }
    /// Pick a spectator chant sample (`Audio_LoadWorldTriggerBanks` 0x22c648 `case 0x66`) on the game's `Rand_Fx`
    /// stream (`0x23d4a8`) using the listener rider's character name and 0-based race place (`rider+0x110`).
    fn pick_speech(&self, rider_name: &str, place: i32) -> Option<String> {
        self.pick_speech_with(rider_name, place, &mut tricky_game::rand::rand_fx)
    }
    fn pick_speech_with(&self, rider_name: &str, place: i32, rand_fx: &mut dyn FnMut() -> u32) -> Option<String> {
        let char_lines: &[String] = self
            .speech_character
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(rider_name))
            .map(|(_, v)| v.as_slice())
            .unwrap_or(&[]);
        let gen_lines: &[String] = if !self.speech_general.is_empty() { &self.speech_general } else { &self.speech };
        if char_lines.is_empty() && gen_lines.is_empty() {
            return None;
        }
        if !char_lines.is_empty() && !gen_lines.is_empty() {
            match tricky_game::fxrand::world_chant_pick(
                place,
                char_lines.len() as u32,
                gen_lines.len() as u32,
                rand_fx,
            )? {
                tricky_game::fxrand::ChantPick::Rider(k) => char_lines.get(k as usize).cloned(),
                tricky_game::fxrand::ChantPick::Generic(k) => gen_lines.get(k as usize).cloned(),
            }
        } else {
            let pool = if !char_lines.is_empty() { char_lines } else { gen_lines };
            let k = tricky_game::fxrand::segment_pick(rand_fx(), pool.len() as u32);
            pool.get(k as usize).cloned()
        }
    }
    fn load_level(&mut self, dir: &std::path::Path) {
        self.emitters.clear();
        self.collision.clear();
        self.script.clear();
        self.cool.clear();
        self.course_bank.clear();
        self.inst_pos.clear();
        self.course_num = None;
        self.script_playing.clear();
        let Ok(text) = std::fs::read_to_string(dir.join("audio").join("levelaudio.json")) else {
            if self.disc.is_some() { self.load_level_disc(dir); }
            return;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        let Some(p) = v.get("placements") else { return };
        let vec3 = |x: Option<&serde_json::Value>| -> Option<Vec3> {
            let a = x?.as_array()?;
            Some(Vec3::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32))
        };
        for e in p.get("emitters").and_then(|e| e.as_array()).into_iter().flatten() {
            let Some(pos) = vec3(e.get("pos")) else { continue };
            let id = e.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            // only the sphere records play here (the rest are not on the courses that ship)
            if e.get("type").and_then(|x| x.as_u64()).unwrap_or(0) != 0 { continue; }
            let (kind, looped) = self.kinds.get(&id).cloned().unwrap_or_default();
            let wav = e.get("wav").and_then(|x| x.as_str()).map(String::from);
            if wav.is_none() && kind != "speech" { continue; }
            self.emitters.push(Emitter {
                pos: g2b(pos), radius: e.get("radius").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32 * 0.01,
                curve: e.get("curve").and_then(|x| x.as_f64()).unwrap_or(2.0) as u8, id, wav, looped, swap: kind == "swap",
            });
        }
        let ids: HashMap<String, String> = p.get("collision_ids").and_then(|c| c.as_object()).map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.get("wav")?.as_str()?.to_string()))).collect()).unwrap_or_default();
        for (inst, id) in p.get("collision").and_then(|c| c.as_object()).into_iter().flatten() {
            let (Ok(i), Some(id)) = (inst.parse::<usize>(), id.as_u64()) else { continue };
            if matches!(id, 0x10 | 0x1c | 0x39) { continue; } // only once the object has been hit by a script
            if let Some(w) = ids.get(&id.to_string()) { self.collision.insert(i, w.clone()); }
        }
        for s in p.get("script_sounds").and_then(|e| e.as_array()).into_iter().flatten() {
            let (Some(by), Some(pos), Some(wav)) = (s.get("triggered_by").and_then(|x| x.as_u64()), vec3(s.get("pos")), s.get("wav").and_then(|x| x.as_str())) else { continue };
            self.script.entry(by as usize).or_default().push((g2b(pos), wav.to_string()));
        }
        println!("world sounds: {} emitters, {} objects with knocks, {} script triggers", self.emitters.len(), self.collision.len(), self.script.len());
    }
}

pub fn setup_world_sound(mut commands: Commands, level: Res<LevelRes>) {
    let audio_of = |p: &std::path::Path| p.parent().and_then(|p| p.parent()).map(|p| p.join("audio").join("world"));
    let given = std::path::absolute(&level.0.dir).unwrap_or(level.0.dir.clone());
    let real = std::fs::canonicalize(&level.0.dir).unwrap_or(given.clone());
    let mut ws = WorldSounds::default();
    if let Some(dir) = [audio_of(&given), audio_of(&real)].into_iter().flatten().find(|d| d.join("worldsounds.json").is_file()) {
        if let Ok(v) = std::fs::read_to_string(dir.join("worldsounds.json")).map_err(|_| ()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|_| ())) {
            for (k, e) in v.get("world_sounds").and_then(|w| w.as_object()).into_iter().flatten() {
                let Ok(id) = k.parse::<u32>() else { continue };
                let kind = e.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_string();
                ws.kinds.insert(id, (kind, e.get("loop").and_then(|x| x.as_bool()).unwrap_or(false)));
            }
            ws.speech = v.get("speech").and_then(|s| s.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            if let Some(g) = v.get("speech_groups") {
                ws.speech_general = g.get("general").and_then(|s| s.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                for (name, arr) in g.get("character").and_then(|c| c.as_object()).into_iter().flatten() {
                    let list: Vec<String> = arr.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
                    if !list.is_empty() { ws.speech_character.insert(name.clone(), list); }
                }
            }
            ws.on = true;
        }
        ws.dir = dir;
    }
    if !ws.on {
        if let Some(p) = std::env::var("TRICKY_DISC").ok() { ws.load_disc(&p); }
    }
    println!("world sounds: {}", if ws.disc.is_some() { "from the disc".into() } else if ws.on { ws.dir.display().to_string() } else { "not found (audio/world/worldsounds.json)".into() });
    commands.insert_resource(ws);
}

// ---- From the player's disc (row X6d) ----

/// What the disc gives that is the same on every course: the ambient ("swap") id's wav, and the path of the disc
/// for the course's own files.
pub struct DiscWorld {
    path: String,
    swap: HashMap<u32, String>,
}

fn open_disc(path: &str) -> Option<tricky_data::big::Files> {
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(path).ok()?);
    files.mount_game_archives().ok()?;
    Some(files)
}

/// A bank program's wavs as `tools/bnk/bnk2wav.py` names them in `<bank>/`: `<bank>_<p>` its first layer (cut
/// after its loop end), `<bank>_<p>_loop` its loop, `<bank>_<p>_mix` the premix of its layers.
#[derive(Clone, Debug, Default)]
pub struct ProgWavs { pub file: String, pub loop_file: Option<String>, pub mix_file: Option<String> }

/// STANDIN: a program's layers mixed down at note 60 into one sample (tools/bnk/bnk2wav.py's `mix`), for the game
/// playing them as voices side by side (`SndVoice_PlayLayer` 0x2d59d8 per layer). The first layer whole, the rest
/// cut after their loop end; each resampled (linear) to the first's rate by its root note and detune, scaled by
/// its volume, and summed.
pub fn premix(layers: &[tricky_data::bnk::Layer]) -> Vec<u8> {
    let rate_out = layers[0].rate as f64;
    let mut tracks: Vec<Vec<Vec<f64>>> = Vec::new();
    for (k, l) in layers.iter().enumerate() {
        let ch = l.channels.max(1) as usize;
        let frames = l.samples.len() / ch;
        let end = if k > 0 && l.loop_end >= 0 { (l.loop_end as usize + 1).min(frames) } else { frames };
        let ratio = 2f64.powf((60.0 - l.root as f64) / 12.0 + l.detune as f64 / 1200.0) * l.rate as f64 / rate_out;
        let g = l.vol as f64 / 127.0;
        tracks.push((0..ch).map(|c| {
            let src: Vec<f64> = (0..end).map(|i| l.samples[i * ch + c] as f64).collect();
            let n = (src.len() as f64 / ratio) as usize;
            (0..n).map(|i| {
                let x = i as f64 * ratio;
                let (a, f) = (x as usize, x % 1.0);
                g * (src[a.min(src.len() - 1)] * (1.0 - f) + src[(a + 1).min(src.len() - 1)] * f)
            }).collect()
        }).collect());
    }
    let nch = tracks.iter().map(Vec::len).max().unwrap_or(1);
    let n = tracks.iter().map(|t| t[0].len()).max().unwrap_or(0);
    let mut out = vec![vec![0.0f64; n]; nch];
    for t in &tracks {
        for (c, oc) in out.iter_mut().enumerate() {
            for (i, v) in t[c.min(t.len() - 1)].iter().enumerate() { oc[i] += v; }
        }
    }
    let pcm: Vec<i16> = (0..n).flat_map(|i| out.iter().map(move |c| (c[i] as i64).clamp(-32768, 32767) as i16)).collect();
    tricky_data::bnk::encode_wav(&pcm, layers[0].rate, nch as u8)
}

impl WorldSounds {
    /// Decode a bank of the disc (`|data\audio\<stem>.bnk`) into named wavs, with their tuning.
    fn add_bank(&mut self, files: &mut tricky_data::big::Files, stem: &str) -> Option<std::collections::BTreeMap<usize, ProgWavs>> {
        let raw = files.load(&format!("|data\\audio\\{stem}.bnk")).ok().flatten()?;
        let bank = tricky_data::bnk::parse(&raw)?;
        let mut out = std::collections::BTreeMap::new();
        for (&p, prog) in &bank.programs {
            let Some(l) = prog.layers.first() else { continue };
            let tune = (l.root as f32, l.vol as f32, l.detune as f32, l.pitch_rand as f32);
            let mut w = ProgWavs { file: format!("{stem}/{stem}_{p}.wav"), ..default() };
            self.bytes.insert(w.file.clone(), l.wav());
            self.meta.insert(w.file.clone(), tune);
            // STANDIN: the first layer's pan alone, for `SndVoice_PlayLayer`'s random pan (layer +0x12) and each
            // layer's own (a premixed program plays at the middle)
            self.pans.insert(w.file.clone(), l.pan);
            if let Some(b) = l.loop_wav() {
                let name = format!("{stem}/{stem}_{p}_loop.wav");
                self.bytes.insert(name.clone(), b);
                self.meta.insert(name.clone(), tune);
                self.pans.insert(name.clone(), l.pan);
                w.loop_file = Some(name);
            }
            if prog.layers.len() > 1 {
                let name = format!("{stem}/{stem}_{p}_mix.wav");
                self.bytes.insert(name.clone(), premix(&prog.layers));
                // a premixed set of layers already carries its levels and pitches
                self.meta.insert(name.clone(), (60.0, 127.0, 0.0, l.pitch_rand as f32));
                w.mix_file = Some(name);
            }
            out.insert(p, w);
        }
        Some(out)
    }

    /// Row X6d: what every course shares, from the disc. The ids: `SoundId_ToBankProgram` 0x22d8a8 (kind 6, the
    /// ambient banks: "swap"; kind 2, the course's `BANK`: "bank"); the ambient banks' files:
    /// `Audio_LoadWorldTriggerBanks` 0x22c648; the spectators' chants (id 0x66): CHANT.INF's `[GLOBAL]` banks by
    /// key, `GENERAL<n>` the general ones and `<NAME><n>` a rider's (`Audio_LoadChantBanks` 0x22dce0).
    /// The crowd ids (kind 3, `Crowd.bnk`) are left to the game's crowd boxes in `racespeech`.
    fn load_disc(&mut self, path: &str) {
        let Some(mut files) = open_disc(path) else { return };
        let mut swap = HashMap::new();
        for id in 0..0x100u32 {
            let (kind, prog) = tricky_game::worldemitter::sound_id_to_bank_program(id);
            if id == 0x66 {
                self.kinds.insert(id, ("speech".into(), false));
            } else if kind == 6 {
                // the traffic loop as `WorldTriggerMgr_Init` 0x22d098 leaves its flag (+0x4440 = 1)
                let Some(name) = tricky_game::worldemitter::trigger_bank_name(id, true) else { continue };
                let Some(w) = self.add_bank(&mut files, name).and_then(|b| b.get(&0).cloned()) else { continue };
                self.kinds.insert(id, ("swap".into(), w.loop_file.is_some()));
                swap.insert(id, w.loop_file.unwrap_or(w.file));
            } else if kind == 2 && prog.is_some() {
                self.kinds.insert(id, ("bank".into(), false));
            }
        }
        if let Some(inf) = files.load("data/config/chant.inf").ok().flatten() {
            let mut r = tricky_data::ini::IniReader::new(&inf);
            if r.find_section(b"GLOBAL") {
                while !r.at_section_end() {
                    let key = r.read_token();
                    let Some(file) = r.read_string(&key) else { continue };
                    let file = String::from_utf8_lossy(&file).into_owned();
                    let stem = file.rsplit(['\\', '/']).next().unwrap_or(&file).trim_end_matches(".bnk").to_string();
                    let Some(w) = self.add_bank(&mut files, &stem).and_then(|b| b.get(&0).cloned()) else { continue };
                    let who = String::from_utf8_lossy(&key).trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
                    if who.eq_ignore_ascii_case("GENERAL") { self.speech_general.push(w.file); } else { self.speech_character.entry(who).or_default().push(w.file); }
                }
            }
        }
        println!("world sounds: {} ambient banks, {} chant banks from the disc", swap.len(), self.speech_general.len() + self.speech_character.values().map(Vec::len).sum::<usize>());
        self.disc = Some(DiscWorld { path: path.into(), swap });
        self.on = true;
    }

    /// The course `BANK`'s (BANKS.INF slot 2) program `p`: its premix or its first layer.
    fn bank_wav(&self, p: usize) -> Option<String> {
        self.course_bank.get(&p).map(|w| w.mix_file.clone().unwrap_or(w.file.clone()))
    }

    /// The sample a world sound id plays from the disc (`SoundId_ToBankProgram` 0x22d8a8): an ambient id the swap
    /// bank's, otherwise the course `BANK`'s program (its premix or its first layer).
    fn disc_wav(&self, id: u32) -> Option<String> {
        match tricky_game::worldemitter::sound_id_to_bank_program(id) {
            (6, _) => self.disc.as_ref()?.swap.get(&id).cloned(),
            (2, Some(p)) => self.bank_wav(p as usize),
            _ => None,
        }
    }

    /// Row X6d: a course's placed sounds from the disc. Its `.adl` zones bound to its `.pbd` instances
    /// (`AudioTGroups_Bind` 0x22a5f0 by `pbd.hash.lists[1]`): each zone's word 0 is the sound the instance makes
    /// when hit (`Sfx_InstanceCollision` 0x216c50 reads `*(inst+0xf4)` word 0), each shape an emitter (word 0 its
    /// form, 1 the sound id, 2..4 its offset from the instance, then for a sphere 5 the radius and 6 the curve).
    /// A "bank" id plays the course's `BANK` (BANKS.INF, slot 2) program: its premix or its first layer.
    /// The scripts' SoundPlay (op 8) play the course `BANK`'s program ([`WorldSounds::bank_wav`]) at
    /// [`WorldSounds::inst_pos`] (row X6f).
    fn load_level_disc(&mut self, dir: &std::path::Path) {
        let Some(path) = self.disc.as_ref().map(|d| d.path.clone()) else { return };
        let track = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(big) = tricky_data::aip::big_name(&track) else { return };
        let Some(mut files) = open_disc(&path) else { return };
        let key = big.to_ascii_uppercase();
        let course_bank = files.load("data/config/banks.inf").ok().flatten()
            .and_then(|inf| tricky_data::audiocfg::ingame_banks(&inf, key.as_bytes()).loads.into_iter().rfind(|l| l.slot == 2))
            .and_then(|l| {
                let p = String::from_utf8_lossy(&l.path).into_owned();
                let stem = p.rsplit(['\\', '/']).next().unwrap_or(&p).trim_end_matches(".bnk").to_string();
                self.add_bank(&mut files, &stem)
            })
            .unwrap_or_default();
        let _ = files.mount(&format!("data/models/{big}.big"));
        let (Some(pbd), Some(adl)) = (
            files.load(&format!("|data/models/{big}.pbd")).ok().flatten().and_then(|b| tricky_data::pbd::Pbd::parse(&b)),
            files.load(&format!("|data/models/{big}.adl")).ok().flatten().and_then(|b| tricky_data::adl::Adl::parse(&b)),
        ) else { return };
        self.course_bank = course_bank;
        self.course_num = tricky_game::courses::by_file(big).map(|c| c.number);
        self.inst_pos = pbd.instances.iter().map(|iw| g2b(Vec3::new(f32::from_bits(iw[12]), f32::from_bits(iw[13]), f32::from_bits(iw[14])))).collect();
        let Some(ht) = &pbd.hash else { return };
        let by_hash: HashMap<u32, u32> = ht.lists[1].iter().copied().collect();
        for &(hash, zone_off) in &adl.entries {
            let (Some(&inst), Some(zone)) = (by_hash.get(&hash), adl.zone(zone_off)) else { continue };
            let Some(iw) = pbd.instances.get(inst as usize) else { continue };
            let at = Vec3::new(f32::from_bits(iw[12]), f32::from_bits(iw[13]), f32::from_bits(iw[14]));
            if zone.word0 != 0 && !matches!(zone.word0, 0x10 | 0x1c | 0x39) {
                if let Some(w) = self.disc_wav(zone.word0) { self.collision.insert(inst as usize, w); }
            }
            for sh in &zone.shapes {
                let f = |k: usize| sh.words.get(k).copied().map(f32::from_bits).unwrap_or(0.0);
                let id = sh.words.get(1).copied().unwrap_or(0);
                // only the sphere records play here (the rest are not on the courses that ship)
                if sh.kind != 0 { continue; }
                let Some((kind, looped)) = self.kinds.get(&id).cloned() else { continue };
                let wav = self.disc_wav(id);
                if wav.is_none() && kind != "speech" { continue; }
                self.emitters.push(Emitter {
                    pos: g2b(at + Vec3::new(f(2), f(3), f(4))), radius: f(5) * 0.01, curve: f(6) as u8, id, wav, looped, swap: kind == "swap",
                });
            }
        }
        println!("world sounds: {} emitters, {} objects with knocks from the disc", self.emitters.len(), self.collision.len());
    }
}

/// The level's sounds (`WorldEmitter_Update` 0x22bf60, `WorldEmitter_GatherForListener` 0x22b370, `Sfx_ScriptSoundPlay` 0x2165c8,
/// `Sfx_InstanceCollision` 0x216c50).
#[allow(clippy::too_many_arguments)]
pub fn world_sound(
    time: Res<Time>, level: Res<LevelRes>, world: Res<World>, game: Res<ui::Game>, mode: Res<Mode>, sounds: Res<crate::sound::Sounds>,
    race: Res<RaceRes>, mut ws: ResMut<WorldSounds>, mut rider: ResMut<RiderRes>, mut props: ResMut<Props>, (mut parts, mut wa, shots_q): (ResMut<crate::particles::Particles>, ResMut<crate::worldanim::WorldAnim>, Query<(), With<ScriptShot>>),
    mut assets: ResMut<Assets<AudioSource>>, mut commands: Commands, cam: Query<&GlobalTransform, With<Camera3d>>,
    (mut sinks, mut placed): (Query<&mut AudioSink, With<WorldLoop>>, Query<(Entity, &mut Placed, Option<&mut AudioSink>), Without<WorldLoop>>),
    (mut panned, exact_cam, career): (ResMut<Assets<crate::panned::PannedSound>>, Res<crate::CamRes>, Res<ui::CareerRes>),
) {
    if !ws.on { return; }
    if ws.level.as_deref() != Some(level.0.dir.as_path()) {
        for (_, (e, _, _)) in ws.active.drain() { commands.entity(e).try_despawn(); }
        for (e, _, _) in placed.iter() { commands.entity(e).try_despawn(); }
        ws.level = Some(level.0.dir.clone());
        let dir = level.0.dir.clone();
        ws.load_level(&dir);
        let boxed = ws.script.keys().filter(|t| world.0.emit_boxes.contains_key(t)).count();
        if boxed < ws.script.len() { println!("world sounds: {} of {} script-sound triggers have no touch box", ws.script.len() - boxed, ws.script.len()); }
    }
    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let fx = if sounds.effects && *mode == Mode::Ride && !matches!(game.screen, ui::Screen::Menu | ui::Screen::Paused) { 1.0 } else { 0.0 };
    let Ok(cam) = cam.single() else { return };
    let ear = cam.translation();
    // the listener as `BankInstance_UpdatePositional` 0x20b700 asks it (`cBXAudio::ListenerLocate` 0x20e730): the
    // distance (metres) and the angle about the up axis (0 with the career's sound mode mono); the camera's place
    // and no angle when there is no view
    let view = crate::boardsound::listener_view(*mode == Mode::Ride && exact_cam.1, &exact_cam.0, Some(cam));
    let pan_on = career.0.sound_mode() != 0;
    let locate = |p: Vec3| -> (f32, i16) {
        match tricky_game::sfxcalc::listener_locate(view, crate::boardsound::game_vec(p * 100.0), pan_on) {
            Some(l) => (tricky_game::ps2f::F(l.d2).sqrt().ee(), l.pan.map_or(0, |a| a.0)),
            None => (p.distance(ear), 0),
        }
    };

    // one-shots: knocks against walls and props, and the scripts' sounds
    for v in ws.cool.values_mut() { *v -= dt; }
    // (the sound, its level before the fall-off, its place, its fall-off distance)
    let mut shots: Vec<(String, f32, Vec3, f32)> = Vec::new();
    if let Some((c, speed)) = rider.0.wall_hit.take() {
        if let Some(i) = world.0.wall_instance(c, crate::rider::BODY_RADIUS + 0.05) {
            let i = i as usize;
            if let Some(w) = ws.collision.get(&i).cloned() {
                if ws.cool.get(&i).is_none_or(|t| *t <= 0.0) {
                    ws.cool.insert(i, 0.8);
                    shots.push((w, knock_level(speed * 100.0), c, KNOCK_FAR));
                }
            }
        }
    }
    for p in props.0.iter_mut() {
        let Some(speed) = p.knock.take() else { continue };
        if let Some(w) = ws.collision.get(&p.inst).cloned() { shots.push((w, knock_level(speed * 100.0), p.pos, KNOCK_FAR)); }
    }
    let fired: Vec<usize> = std::mem::take(&mut parts.fired);
    for t in fired {
        let Some(list) = ws.script.get(&t).cloned() else { continue };
        // a trigger can set off a whole row of objects; the game's voices run out after a few
        let mut near: Vec<(f32, Vec3, String)> = list.into_iter().map(|(p, w)| (p.distance(ear), p, w)).filter(|(d, _, _)| *d < 30.0).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p, w) in near.into_iter().take(4) { shots.push((w, 1.0, p, KNOCK_FAR)); }
    }
    // The scripts' op 8 on a disc course (`Sfx_ScriptSoundPlay` 0x2165c8): the course `BANK`'s program (the queue's
    // kind 2 is the bank slot, its id the program) at the object's place (+0x30), cut off past 31 m (the pending
    // volume 31, -1), unless the object's last one is still queued.
    // On course 4 (Merqury City, 0x32de88) program 0x7a is the special play instead: the audio system's +0x6c (2,
    // 0x7a), as a front-end sound, from no place and at the program's own level, outside the queue (row X6h).
    // Its volume falls by `SndVoice_DistanceVolume` 0x20aab8 to 31 m: `BankMonitor_AddInstance` 0x20bd68 copies the
    // pending fall-off (31) to the instance's +0x88 and cull (31) to +0x8c, which `BankInstance_UpdatePositional`
    // 0x20b700 uses (row X6h2). STANDIN: the volume is set once, when it starts, for `BankInstance_UpdatePositional`'s
    // every tick from the listener (pan, Doppler, cull and restart; row X6h3).
    let mut script_shots: Vec<(Option<usize>, String, f32, Option<Vec3>)> = Vec::new();
    for (o, prog) in std::mem::take(&mut wa.sounds) {
        if ws.script_playing.get(&o).is_some_and(|e| shots_q.contains(*e)) { continue; }
        if ws.course_num == Some(4) && prog == 0x7a {
            if let Some(w) = ws.bank_wav(0x7a) { script_shots.push((None, w, 1.0, None)); }
            continue;
        }
        let (Some(w), Some(&p)) = (ws.bank_wav(prog as usize), ws.inst_pos.get(o)) else { continue };
        script_shots.push((Some(o), w, 0.9, Some(p)));
    }
    if fx > 0.0 {
        // (each plays through its own `panned` source, at its program's pan until its first update)
        for (o, w, base, at) in script_shots {
            let vol = base * at.map_or(1.0, |p| falloff_over(locate(p).0, 31.0));
            if vol <= 0.01 { continue; }
            let (speed, lvl) = ws.tune(&w);
            let midi_pan = ws.pans.get(&w).copied().unwrap_or(64);
            let Some((src, pan)) = ws.get(&mut assets, &w).and_then(|h| crate::panned::play(&assets, &h, midi_pan, &mut panned)) else { continue };
            let mut e = commands.spawn((AudioPlayer(src.clone()), PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(vol * lvl), speed, ..default() }, ScriptShot));
            if let Some(pos) = at { e.insert(Placed { base: base * lvl, pos, far: 31.0, speed, last: -1.0, cull: 31.0, playing: true, src, pan }); }
            let e = e.id();
            if let Some(o) = o { ws.script_playing.insert(o, e); }
        }
        for (w, base, pos, far) in shots {
            let vol = base * falloff_over(locate(pos).0, far);
            if vol <= 0.01 { continue; }
            let (speed, lvl) = ws.tune(&w);
            let midi_pan = ws.pans.get(&w).copied().unwrap_or(64);
            let Some((src, pan)) = ws.get(&mut assets, &w).and_then(|h| crate::panned::play(&assets, &h, midi_pan, &mut panned)) else { continue };
            commands.spawn((AudioPlayer(src.clone()), PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(vol * lvl * 0.9), speed, ..default() }, Placed { base: base * lvl * 0.9, pos, far, speed, last: -1.0, cull: 0.0, playing: true, src, pan }));
        }
    }

    // the one-shots placed: `BankInstance_UpdatePositional` 0x20b700 on each instance, from where the listener is
    // now. `BankInstance_CullByDistance` 0x20b688 first: one with a cull distance (the script sounds' 31; the knocks
    // have none) is stopped (`SndVoice_Stop` 0x20b0b8) once past it and started again from its beginning
    // (`BankInstance_Start` 0x20b158) once back within it. One that plays gets its Doppler pitch
    // (`SndVoice_DopplerPitch` 0x20ab48 of the distance closed, 1 the first tick; row X6h4), its pan
    // (`BankInstance_SetPan` 0x20ac50, row X6h5) and its fall-off (row X6h3); the distance is kept either way.
    // STANDIN: stopped at once, for the driver's fade over 25 (`SndVoice_Stop`'s `SndHandle_Fade`), and a culled
    // sound is kept until the level ends, for the instance freed when `BankMonitor_FindFreeInstance` 0x20bce8 next
    // passes it; one that ended is gone at once (Bevy despawns it), where the game's instance could start again.
    let log = std::env::var("TRICKY_WORLDSOUNDLOG").is_ok();
    for (e, mut pl, sink) in placed.iter_mut() {
        let (d, angle) = locate(pl.pos);
        let plays = if pl.cull == 0.0 {
            true
        } else if pl.playing {
            if pl.cull < d {
                pl.playing = false;
                if log { println!("world sound: culled at {d:.1} m"); }
                commands.entity(e).remove::<(AudioPlayer<crate::panned::PannedSound>, AudioSink)>();
            }
            pl.playing
        } else {
            if d < pl.cull {
                pl.playing = true;
                if log { println!("world sound: started again at {d:.1} m"); }
                let settings = PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(pl.base * falloff_over(d, pl.far)), speed: pl.speed, ..default() };
                commands.entity(e).insert((AudioPlayer(pl.src.clone()), settings));
            }
            pl.playing
        };
        if plays {
            use tricky_game::ps2f::F;
            let pitch = if pl.last == -1.0 { F(1.0) } else { tricky_game::bankmon::doppler_pitch(F(pl.last - d), F(dt)) };
            if pl.pan.set(angle) && log { println!("world sound: placed at {d:.1} m, angle {angle:#06x}, levels {:.2?}", pl.pan.levels()); }
            if let Some(mut sink) = sink {
                sink.set_volume(Volume::Linear(pl.base * falloff_over(d, pl.far)));
                let p = tricky_game::sndlib::cvt_w((pitch * F(4096.0)).ee()).clamp(0, 0x3fff) as f32 / 4096.0;
                sink.set_speed((pl.speed * p).clamp(0.25, 4.0));
            }
        }
        pl.last = d;
    }

    // the emitters around the listener
    let swap_now: Option<u32> = ws.active.keys().filter_map(|i| ws.emitters.get(*i)).find(|e| e.swap).map(|e| e.id);
    let mut want: Vec<(usize, f32)> = Vec::new();
    for (i, e) in ws.emitters.iter().enumerate() {
        let d = e.pos.distance(ear);
        if d < e.radius { want.push((i, curve(e.curve, d / e.radius.max(1e-3)))); }
    }
    want.sort_by(|a, b| b.1.total_cmp(&a.1));
    want.truncate(40);
    let wanted: HashMap<usize, f32> = want.iter().copied().collect();
    let mut swap_now = swap_now;
    let place = race.0.line_riders.first().map_or(0, |m| m.place) as i32;
    let rider_name = rider.0.data.name;
    for (i, g) in want {
        if ws.active.contains_key(&i) || fx <= 0.0 { continue; }
        let e = ws.emitters[i].clone();
        if e.swap { if swap_now.is_some_and(|s| s != e.id) { continue; } swap_now = Some(e.id); }
        let file = match &e.wav { Some(w) => w.clone(), None => { let Some(w) = ws.pick_speech(rider_name, place) else { continue }; w } };
        let (speed, lvl) = ws.tune(&file);
        let Some(h) = ws.get(&mut assets, &file) else { continue };
        let mode = if e.looped { PlaybackMode::Loop } else { PlaybackMode::Despawn };
        let ent = commands.spawn((AudioPlayer::new(h), PlaybackSettings { mode, volume: Volume::Linear(g * lvl * 0.6), speed, ..default() }, WorldLoop)).id();
        ws.active.insert(i, (ent, g * lvl, false));
    }
    // Follow the gains and fade out emitters that left their sphere over 0.25 s (`WorldEmitter_Stop` 0x22c5a0).
    // A one-shot that finishes while the listener stays inside stays silent until leaving the sphere
    // (`WorldEmitter_Update` 0x22bf60: `BankMonitor_Find == 0` returns without clearing `e+0x30`).
    let keys: Vec<usize> = ws.active.keys().copied().collect();
    for i in keys {
        let (ent, gain, started) = ws.active[&i];
        let lvl = ws.emitters[i].wav.as_ref().map(|w| ws.meta.get(w).map_or(1.0, |m| m.1 / 127.0)).unwrap_or(1.0);
        let target = wanted.get(&i).map_or(0.0, |g| g * lvl) * fx;
        let g = if target < gain { (gain - dt / 0.25).max(target) } else { target };
        if let Ok(mut sink) = sinks.get_mut(ent) {
            sink.set_volume(Volume::Linear(g * 0.6));
            if g <= 0.0 && target <= 0.0 { commands.entity(ent).try_despawn(); ws.active.remove(&i); } else { ws.active.insert(i, (ent, g, true)); }
        } else if target <= 0.0 {
            if !started { commands.entity(ent).try_despawn(); }
            ws.active.remove(&i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tricky_game::{fxrand, rand, sndlib};

    /// Row X6d: every wav decoded from the disc (the ambient banks, the chant banks, Garibaldi's course bank) is the
    /// file tools/bnk/levelaudio.py + bnk2wav.py exported for it (TRICKY_DISC, and TRICKY_WORLD_EXPORT = the
    /// export's `audio/world`; skipped without them). Bank folders are matched without case.
    #[test]
    fn disc_wavs_match_the_world_export() {
        let (Ok(disc), Ok(export)) = (std::env::var("TRICKY_DISC"), std::env::var("TRICKY_WORLD_EXPORT")) else { return };
        let export = std::path::PathBuf::from(export);
        let dirs: HashMap<String, String> = std::fs::read_dir(&export).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().to_string()).map(|d| (d.to_lowercase(), d)).collect();
        let mut ws = WorldSounds::default();
        ws.load_disc(&disc);
        let mut files = open_disc(&disc).unwrap();
        ws.add_bank(&mut files, "garibaldi1").expect("garibaldi1.bnk");
        let (mut same, mut missing) = (0, Vec::new());
        for (name, ours) in &ws.bytes {
            let (bank, file) = name.split_once('/').unwrap();
            let Some(d) = dirs.get(&bank.to_lowercase()) else { missing.push(name.clone()); continue };
            let want = std::fs::read(export.join(d).join(file.replacen(bank, d, 1))).unwrap_or_else(|_| panic!("{name}: not in the export"));
            assert!(&want == ours, "{name} differs ({} vs {} bytes)", want.len(), ours.len());
            same += 1;
        }
        println!("{same} wavs the same; banks not in the export: {missing:?}");
        assert!(same > 200);
    }

    #[test]
    fn tune_uses_snd_rand_range_only_when_pitch_rand_nonzero() {
        let mut ws = WorldSounds::default();
        ws.meta.insert("fixed".into(), (60.0, 127.0, 100.0, 0.0));
        ws.meta.insert("varied".into(), (60.0, 100.0, -50.0, 200.0));

        let before = sndlib::snd_rand_state().state;
        let (sp, lvl) = ws.tune("fixed");
        assert_eq!(sndlib::snd_rand_state().state, before, "zero pitch_rand must not advance Snd_Rand");
        assert_eq!(sp, sndlib::pitch_ratio(100) as f32 / 4096.0);
        assert_eq!(lvl, 1.0);

        let mut want = sndlib::SndRand { state: before };
        let expected_cents = -50 + want.range(200);
        let (sp2, lvl2) = ws.tune("varied");
        assert_eq!(sndlib::snd_rand_state().state, want.state, "nonzero pitch_rand advances Snd_Rand once");
        assert_eq!(sp2, sndlib::pitch_ratio(expected_cents) as f32 / 4096.0);
        assert!((lvl2 - 100.0 / 127.0).abs() < 1e-6);
    }

    #[test]
    fn pick_speech_uses_game_rand_fx_and_place_rules() {
        let mut ws = WorldSounds::default();
        ws.speech_general = vec!["G0".into(), "G1".into(), "G2".into()];
        ws.speech_character.insert("Eddie".into(), vec!["E0".into(), "E1".into()]);

        let mut fx = rand::Rand::seeded(0xe1b2_0002);
        for place in [0, 1, 2, 3, 4, 5] {
            let mut copy = fx;
            let want = fxrand::world_chant_pick(place, 2, 3, &mut || copy.draw()).map(|p| match p {
                fxrand::ChantPick::Rider(k) => format!("E{k}"),
                fxrand::ChantPick::Generic(k) => format!("G{k}"),
            });
            let got = ws.pick_speech_with("Eddie", place, &mut || fx.draw());
            assert_eq!(got, want, "place {place}");
            assert_eq!(fx, copy, "Rand_Fx stream state after place {place}");
        }
    }
}
