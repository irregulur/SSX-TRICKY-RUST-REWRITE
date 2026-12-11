//! The front end: main menu, the event structure (World Circuit race heats on `tricky_game::circuit`, show-off,
//! free ride), the results screen and the on-screen display while riding.
//!
//! STANDIN: our menus and results screen widgets, for the game's front end and results overlays (`cResultsOverlay` /
//! `cUnlockedOverlay`).

use crate::rider::RaceState;
use crate::{clock, standings, CharLib, LevelList, Mode, Opponents, RaceRes, RiderRes, SmoothDt};
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen { Menu, Playing, Paused, Results }

/// The pause menu's buttons that leave it: back (0x120: `Overlay_PlayBackSound` 0x1a8658, then
/// `PauseMenu_PopLevel` 0x1ac580) and select (0x800: `Overlay_PlaySelectSound` 0x1a8668, then the row's action)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PauseButton { Back, Select }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event { Race, ShowOff, FreeRide, Tutorial }
/// A circuit race is two heats and a final (`Circuit_AfterRaceAdvanceHeat`): the top three go through.
pub const ROUND_COUNT: usize = 3;
/// Show-off medal scores (gold, silver, bronze) and time limit (s) per track: the game's course table (0x332f28),
/// medal table (0x335370) and Pipedream's own thresholds (`Circuit_GetMedal`), via `tricky_game::courses` (row C0).
/// An unknown folder is taken as Garibaldi.
pub fn showoff(track: &str) -> ([u32; 3], f32) {
    use tricky_game::courses::{by_file, time_limit, MEDALS};
    let course = tricky_data::aip::big_name(track).and_then(by_file).or_else(|| by_file("gari")).expect("garibaldi");
    let medals = if course.number == 6 {
        [800_000, 500_000, 250_000]
    } else {
        MEDALS.iter().find(|(c, _)| *c == course.number).map(|(_, t)| *t).unwrap_or(MEDALS[7].1)
    };
    (medals.map(|v| v as u32), time_limit(course.number, 3))
}
pub fn track_key(list: &LevelList) -> String { list.dirs.get(list.current).and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }
/// riders in a race heat, the player included; the first three go through
pub const HEAT: usize = 6;

/// The results the app kept before the career block held them (`tricky-save.json` next to the program): read once,
/// carried into the career, then renamed (row E12d2).
#[derive(serde::Deserialize, Default, Clone)]
struct OldRecord { race: Option<usize>, showoff: Option<usize> }
fn save_path() -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default().join("tricky-save.json")
}
/// The game's own career block (row E12d), saved on the virtual memory card (`memcard/` next to the
/// program, row E1k2d): loaded when its CRC is right, else a new game. The medals, best times and scores and what is unlocked
/// live in it (row E12d2): the player is slot 0 on the chosen character, whose character record holds its World
/// Circuit medals, points and boards.
#[derive(Resource)]
pub struct CareerRes(pub tricky_game::career::Career);

/// Loaded `SLUS_203.26` roster/scene tables and live `PreRaceSel` / `CircuitHeats` / `Circuit` / `SceneHost` state for
/// `Career_PrepareRace` (`0x163980`) -> `Career_SetupRidersForMode` (`0x165558`) (row E1b2r1),
/// `Circuit_ProcessRaceResult` (`0x16bcb0`) / `Circuit_AdvanceEvent` (`0x16c3b0`) (row C12a), and
/// `RaceScene` / `PreRace` / `EndRace` (row G11e).
#[derive(Resource, Default)]
pub struct RosterRes {
    pub data: Option<tricky_game::roster::RosterData>,
    pub sel: tricky_game::roster::PreRaceSel,
    pub heats: tricky_game::roster::CircuitHeats,
    /// Persistent World Circuit globals (`DAT_003353f0`..`DAT_00335664`: final unlocks, unlock list, eliminated riders, row C12a).
    pub circuit: tricky_game::circuit::Circuit,
    /// True when `Circuit_AdvanceEvent` (`0x16c3b0`) -> `Circuit_SetupEventRiders` (`0x16d300`) already populated
    /// `Career+0x27dc/+0x27e0` for the next heat so `prepare_lineup` consumes it without re-running `Circuit_SetupRiders`.
    pub heat_ready: bool,
    /// Live `RaceScene` (`0x32edc0`), `PreRace` (`cPreRaceHandler`), and `EndRace` (`cEndRaceHandler`) host (row G11e).
    pub scenes: tricky_game::scenehost::SceneHost,
    /// Exact 16 stat bytes written by `Career_SetupPlayerRider` (`0x16a9d8`) for the active run.
    pub player_stat_bytes: Option<[u8; 16]>,
    /// Starting gate index (`0..6`) assigned to the human player by `Career_PrepareRace` / `Circuit_SetupEventRiders`.
    pub player_gate: usize,
    /// The two race seeds (`+0x2b04`, `+0x2b00`) written by `Career_PrepareRace` (`0x163980`).
    pub race_seeds: Option<(u32, u32)>,
}

impl RosterRes {
    /// Load all roster and scene-selection tables from the disc's `/SLUS_203.26` ELF bytes.
    pub fn from_elf(elf: &[u8]) -> Self {
        Self { data: tricky_game::roster::RosterData::from_elf(elf), ..Self::default() }
    }
}
/// The career file of the app before the card (E12d): read once if the card has no save, never written again
fn old_career_path() -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default().join("tricky-career.sav")
}
/// The sound manager's channels the career's profile reads and sets (`career::AudioSettings`: `SndMgr_GetVolume`
/// 0x211f20 / `SndMgr_SetVolume` 0x211db0 channels 0..6, the speech level +0x383c, the output mode), as
/// `cBXAudio::cBXAudio` 0x20db18 starts them: the scales (+0x38a8..) 1.0, channel 0 at 10/11 (0x3f68ba2f),
/// `Audio_SetVolumePreset`(0) (`career::set_volume_preset`), channels 5 and 6 at 1. Each channel's slot is
/// `sfxcalc::set_volume`'s (+0 the volume, +4 on its mix level, +8 what plays: `SndMgr_GetSlot` 0x211f38's float).
/// Channel 0's call to the sound library goes to [`SND_MASTER`]; channel 1's to the song's volume
/// (`Audio_UpdateSongVolume` 0x2256a0) is the one `Audio_UpdateSystems` 0x21ebac makes every frame
/// (`pathmusic.rs`, `MusicHost::frame` after the channel slots are copied), which nothing plays between.
/// The sound library's master volume (`G_SND` 0x350fb8 + 0x1d9, a signed byte): 0x7f from `SND_Init` 0x2d0260,
/// which runs before `cBXAudio::cBXAudio` 0x20db18 sets channel 0 (inferred: the constructor's
/// `SND_SetMasterVolume` needs the library up). Then the channel's old output × 127 each time channel 0 is set:
/// 115 from the profile's at start (`Profile_ApplyAudioSettings` 0x161a98) and each course's levels on.
static SND_MASTER: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(0x7f);

/// `SND_SetMasterVolume` 0x2d2f90: the master byte kept. Its pass over the playing voices is each voice's next
/// volume set ([`snd_volume`]); a one-shot keeps the master it started with.
pub fn snd_set_master_volume(v: i8) {
    SND_MASTER.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// A voice's volume as the sound library plays it: `SndVoice_CalcVolume` 0x2d5148 scales every voice by the master
/// byte (base × the two faders × master / 127³; the app's voices carry the rest as floats).
pub fn snd_gain(v: f32) -> f32 {
    v * SND_MASTER.load(std::sync::atomic::Ordering::Relaxed) as f32 / 127.0
}
pub fn snd_volume(v: f32) -> bevy::audio::Volume {
    bevy::audio::Volume::Linear(snd_gain(v))
}
#[derive(Resource, Clone, Debug)]
pub struct AudioLevels {
    pub slots: [[f32; 3]; 7],
    /// the mix levels 0x343054.. (sfx, music, rider speech, PA speech, jukebox, uber), the executable's 1.0 until
    /// a course's AUDIO.INF is read ([`AudioLevels::load_levels`])
    pub mix: [f32; 6],
    pub speech: f32,
    pub mode: u32,
}
impl Default for AudioLevels {
    fn default() -> Self {
        use tricky_game::career::AudioSettings;
        let mut a = AudioLevels { slots: [[0.0; 3]; 7], mix: [1.0; 6], speech: 0.0, mode: 0 };
        a.set_volume(0, f32::from_bits(0x3f68_ba2f));
        tricky_game::career::set_volume_preset(&mut a, 0);
        a.set_volume(5, 1.0);
        a.set_volume(6, 1.0);
        a
    }
}
impl AudioLevels {
    /// `Audio_LoadVolumeLevels` 0x21ca20's end: the mix levels taken (`tricky_data::audiocfg::levels`), then every
    /// channel set again to its own volume
    pub fn load_levels(&mut self, l: &tricky_data::audiocfg::Levels) {
        use tricky_game::career::AudioSettings;
        self.mix = [l.sfx, l.music, l.char_speech, l.pa_speech, l.jukebox, l.uber];
        for ch in 0..7 {
            let v = self.volume(ch);
            self.set_volume(ch, v);
        }
    }
    /// `SndMgr_GetSlot` 0x211f38's float: what channel `ch` plays at
    pub fn slot(&self, ch: usize) -> f32 { self.slots[ch][2] }
}
impl tricky_game::career::AudioSettings for AudioLevels {
    /// `SndMgr_GetVolume` 0x211f20
    fn volume(&self, ch: u32) -> f32 { self.slots.get(ch as usize).map_or(0.0, |s| s[0]) }
    fn speech(&self) -> f32 { self.speech }
    fn mode(&self) -> u32 { self.mode }
    /// `SndMgr_SetVolume` 0x211db0, the channels' scales 1.0
    fn set_volume(&mut self, ch: u32, v: f32) {
        if let Some(s) = self.slots.get_mut(ch as usize) {
            if let Some(tricky_game::sfxcalc::VolumeCall::Master(m)) = tricky_game::sfxcalc::set_volume(s, ch, v, self.mix, 1.0) {
                snd_set_master_volume(m as i8);
            }
        }
    }
    /// `Audio_SetSpeechLevel` 0x212210
    fn set_speech(&mut self, v: f32) { self.speech = tricky_game::career::speech_level(v); }
    fn set_mode(&mut self, m: u32) { self.mode = m; }
}

impl CareerRes {
    /// The career from the card's settings save, or a new one; its profile's audio settings go to (or, new, come
    /// from) `levels`. STANDIN: the save file read straight from the virtual card, for when the start screen
    /// (`crate::startscreen`, which reads it the game's way) does not run; the old `tricky-career.sav` when the card
    /// has none.
    pub fn load(levels: &mut AudioLevels) -> Self {
        let file = std::fs::read(crate::startscreen::card_save_file()).or_else(|_| std::fs::read(old_career_path())).ok();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u32);
        let (mut career, _) = tricky_game::career::CareerFile::open(file.as_deref(), 0, seed, Some(levels));
        // the player slots are not in the card's part: no one in them until the menus put the player in slot 0
        for k in 0..4 { career.clear_player_slot(k); }
        Self(career)
    }
    /// Queue the career to be saved to the virtual card over frames through the front end's memory card overlay
    /// ([`crate::startscreen::CardSaveOverlay`], row E1k2e)
    pub fn save(&mut self) {
        self.0.save_image(None);
        crate::startscreen::request_card_save();
    }
    /// The game's number of a character (`rivals::NAMES`: Eddie 0 .. Marisol 11)
    pub fn character(name: &str) -> u32 {
        tricky_game::rivals::NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).unwrap_or(0) as u32
    }
    /// The course number of a level folder (its archive name in the course table)
    pub fn course(key: &str) -> Option<u32> {
        tricky_data::aip::big_name(key).and_then(tricky_game::courses::by_file).map(|c| c.number)
    }
    /// The game mode of an event: World Circuit race (4) or show-off (5), trick tutorial (6), or freeride (7)
    pub fn mode(event: Event) -> u32 {
        match event { Event::Race => 4, Event::ShowOff => 5, Event::Tutorial => 6, Event::FreeRide => 7 }
    }
    /// The character in slot 0, if a player is in it
    fn slot_character(&self) -> Option<u32> {
        (0 <= self.0.bytes[0x30fc] as i8 && self.0.r32(0x3114) != 0).then(|| ((self.0.ptr(0x3114) - 0x100) / 0x1c4) as u32)
    }
    /// Player 0 in slot 0 on character `c` (`Career_AssignPlayerRider`), unless it is there already
    pub fn ensure_player(&mut self, c: u32) {
        self.ensure_player_with(c, &tricky_game::cheats::Cheats::default());
    }
    /// Player 0 in slot 0 on character `c` (`Career_AssignPlayerRider`) with live cheats (row C16)
    pub fn ensure_player_with(&mut self, c: u32, cheats: &tricky_game::cheats::Cheats) {
        if self.slot_character() != Some(c) {
            self.0.assign_player_rider(0, 0, c as i32, cheats);
        }
    }
    /// `Career_IsCharacterUnlocked` 0x163b10
    #[cfg(test)]
    pub fn char_open(&self, name: &str) -> bool {
        self.char_open_with(name, &tricky_game::cheats::Cheats::default())
    }
    pub fn char_open_with(&self, name: &str, cheats: &tricky_game::cheats::Cheats) -> bool {
        self.0.is_character_unlocked(Self::character(name), cheats)
    }
    /// `Career_IsCourseUnlocked` 0x163bb8 for the event (a folder not in the course table is open)
    #[cfg(test)]
    pub fn course_open(&self, event: Event, key: &str) -> bool {
        self.course_open_with(event, key, &tricky_game::cheats::Cheats::default())
    }
    pub fn course_open_with(&self, event: Event, key: &str, cheats: &tricky_game::cheats::Cheats) -> bool {
        Self::course(key).is_none_or(|c| {
            tricky_game::courses::course_unlocked(&self.0.unlocks(), Self::mode(event), c, cheats.unlock_everything != 0)
        })
    }
    /// `Career_IsUnlockBitSet` 0x163d30: the slot's board bits (record +0x58)
    #[cfg(test)]
    pub fn board_open(&self, board: usize) -> bool {
        self.board_open_with(board, &tricky_game::cheats::Cheats::default())
    }
    pub fn board_open_with(&self, board: usize, cheats: &tricky_game::cheats::Cheats) -> bool {
        self.slot_character().is_some() && self.0.is_board_unlocked(0, board as u32, cheats)
    }
    /// `Career_IsUnlocked` 0x163d98: the slot's outfit bits (record +0x5c, row C16)
    pub fn outfit_open_with(&self, outfit: usize, cheats: &tricky_game::cheats::Cheats) -> bool {
        self.slot_character().is_some() && self.0.is_outfit_unlocked(0, outfit as u32, cheats)
    }
    /// The slot's medal points (record +4 race, +8 show-off), what the boards and the levels go by
    pub fn points(&self) -> u32 {
        if self.slot_character().is_none() { return 0; }
        let rec = self.0.ptr(0x3114);
        self.0.r32(rec + 4).wrapping_add(self.0.r32(rec + 8))
    }
    /// `Career_GetPlayerLevel` 0x164840 (+0x464 → +0x74, written by `Career_SetupPlayerRider` 0x16a9d8): player 0's
    /// level (0..9) from slot 0 when assigned, else from `character`'s record (direct launches skipping menus).
    pub fn player_level(&self, character: u32) -> i32 {
        if self.slot_character().is_some() {
            self.0.player_level(0) as i32
        } else {
            let rec = 0x100 + 0x1c4 * character.min(11) as usize;
            let pts = self.0.r32(rec + 4).wrapping_add(self.0.r32(rec + 8)) as i32;
            tricky_game::career::level_for_points(pts) as i32
        }
    }
    /// The slot's character's four group levels (its record's +0xc..+0xf, as `Career_SetupPlayerRider` reads them)
    pub fn levels(&self) -> Option<[u8; 4]> {
        let rec = self.0.ptr(0x3114);
        self.slot_character().map(|_| [self.0.bytes[rec + 0xc], self.0.bytes[rec + 0xd], self.0.bytes[rec + 0xe], self.0.bytes[rec + 0xf]])
    }
    /// The slot's character record's +0x164 + 8 · character: the value `Career_BuildRaceRiders` passes
    /// `Career_SetupAIRider` for each computer rider (`*param_3`, from the last player's record)
    pub fn rivals(&self) -> Option<[i32; 12]> {
        let rec = self.0.ptr(0x3114);
        self.slot_character().map(|_| std::array::from_fn(|c| self.0.r32(rec + 0x164 + 8 * c) as i32))
    }
    /// `Career_GetCourseMedal`: 0 gold, 1 silver, 2 bronze
    pub fn medal(&self, event: Event, key: &str) -> Option<usize> {
        let c = Self::course(key)?;
        let m = self.0.course_medal(Self::mode(event) as i32, c as i32);
        (m < 3).then_some(m as usize)
    }
    /// The character's best time (s) and score on the course (`Career_RecordBestTime` / `_RecordBestScore`'s words)
    pub fn best(&self, key: &str) -> (Option<f32>, u32) {
        let (Some(c), Some(ch)) = (Self::course(key), self.slot_character()) else { return (None, 0) };
        let t = self.0.r32(0x1fc + 4 * c as usize + 0x1c4 * ch as usize) as i32;
        let s = self.0.r32(0x230 + 4 * c as usize + 0x1c4 * ch as usize) as i32;
        ((t > 0).then(|| t as f32 / 100.0), s.max(0) as u32)
    }
    /// The old `tricky-save.json`'s medals into the slot's character record (not the game's: a one-time move of the
    /// app's own earlier save): each better medal with its points (as `Circuit_ProcessRaceResult` adds them) and the
    /// next course of its event opened, then the file renamed
    fn carry_old(&mut self) {
        let path = save_path();
        let Some(old) = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<std::collections::HashMap<String, OldRecord>>(&s).ok()) else { return };
        if self.slot_character().is_none() { return; }
        let rec = self.0.ptr(0x3114);
        let showoff_order = tricky_game::courses::MEDALS.map(|x| x.0);
        for (key, r) in old {
            let Some(c) = Self::course(&key) else { continue };
            for (m, byte, pts, open, order) in [(r.race, 0x25, 4, 0x26, &tricky_game::courses::CIRCUIT[..]), (r.showoff, 0x24, 8, 0x27, &showoff_order[..])] {
                let Some(m) = m.filter(|m| *m < 3) else { continue };
                let at = rec + 4 * c as usize + byte;
                let was = (self.0.bytes[at] as usize).min(3);
                if m < was {
                    let d = tricky_game::circuit::MEDAL_POINTS[m] - tricky_game::circuit::MEDAL_POINTS[was];
                    self.0.bytes[at] = m as u8;
                    self.0.w32(rec + pts, self.0.r32(rec + pts).wrapping_add(d as u32));
                    self.0.w32(rec, self.0.r32(rec).wrapping_add(d as u32));
                }
                if let Some(next) = order.iter().position(|k| *k == c).and_then(|i| order.get(i + 1)) {
                    self.0.bytes[rec + 4 * *next as usize + open] = 1;
                    self.0.w32(8, self.0.r32(8) | 1 << next);
                }
            }
        }
        self.0.update_attributes(&tricky_game::cheats::Cheats::default());
        let _ = std::fs::rename(&path, path.with_extension("json.carried"));
        self.save();
    }
}

/// What `Career_CheckNewRecords` asks: which race rider is the player, and the circuit's result
struct RecordsRun<'a> { player: usize, circuit: &'a mut tricky_game::circuit::Circuit }
impl tricky_game::career::RecordsEnv for RecordsRun<'_> {
    fn rider_is_human(&self, i: usize) -> bool { i == self.player }
    fn circuit_race_result(&mut self, career: &mut tricky_game::career::Career) { self.circuit.process_race_result(career); }
}


/// Board unlock costs in career points (0x332148 table): the original's twelve boards per rider.
pub const BOARD_POINTS: [u32; 12] = [0, 0, 5, 20, 35, 60, 90, 120, 160, 200, 240, 999];
impl Game {
    /// how far the riders are trained: fully when "master" or `gCheat_MaxAttrib` is active, else by career points
    pub fn training(&self) -> f32 {
        if self.master || self.cheats.max_attrib != 0 { 1.0 } else { (self.points as f32 / 240.0).min(1.0) }
    }
}
/// When a run ends, into the career block (`CareerRes::record_run`), and saved.
pub fn records(mut game: ResMut<Game>, race: Res<RaceRes>, rider: Res<RiderRes>, list: Res<LevelList>, lib: Res<CharLib>, mut career: ResMut<CareerRes>, mut roster: ResMut<RosterRes>, mut was: Local<bool>, mut carried: Local<bool>) {
    let me = lib.chars.get(lib.player).map(|c| c.name.clone()).unwrap_or_default();
    career.ensure_player_with(CareerRes::character(&me), &game.cheats);
    if !*carried {
        *carried = true;
        career.carry_old();
    }
    game.points = career.points();
    game.levels = career.levels();
    game.rivals = career.rivals();
    let done = game.screen == Screen::Results || (game.event == Event::FreeRide && race.0.state == RaceState::Finished && game.screen != Screen::Menu);
    if done && !*was {
        // the riders as they finished: the standings, or the player alone
        let table = if game.table.is_empty() || game.event == Event::FreeRide { vec![(me.clone(), Some(race.0.time), true)] } else { game.table.clone() };
        if career.record_run(&mut roster, game.event, game.round, &track_key(&list), &me, &table, rider.0.score) {
            game.points = career.points();
            game.levels = career.levels();
            game.rivals = career.rivals();
            career.save();
        }
    }
    *was = done;
}

impl CareerRes {
    /// Reset World Circuit heat (`Circuit_ResetHeat` `0x16bca8`) and persistent `Circuit` globals when starting a
    /// new event or returning to the main menu (row C12a).
    pub fn reset_circuit(&mut self, roster: &mut RosterRes) {
        tricky_game::circuit::reset_heat(&mut self.0);
        roster.circuit = tricky_game::circuit::Circuit::default();
        roster.heat_ready = false;
    }

    /// `Circuit_StoreRiderAttitudes` `0x16c228` (`circuit::take_rider_points`): copy each AI rider's settled
    /// attitude against the player (indexed by career roster gate `0..n`) into `SETUP + 0x1c + 4 * character` so
    /// `Rivals_InitPairsCircuit` (`0x16c008`) decays it for the next heat and `Circuit_SaveRiderPoints` (`0x16c328`)
    /// saves it permanently after a final-heat finish (row C12a).
    pub fn store_circuit_attitudes(&mut self, attitudes_by_gate: &[Option<i8>]) {
        let n = (self.0.r32(0x27dc) as i32).clamp(0, 6);
        if n <= 0 { return; }
        tricky_game::circuit::take_rider_points(&mut self.0, n, 0x27e0, &|i, _last| {
            attitudes_by_gate.get(i).and_then(|&a| a).unwrap_or(-1)
        });
    }

    /// A finished run into the block as the game's end of race does it (`Career_CheckNewRecords` `0x164fc0` ->
    /// `Circuit_ProcessRaceResult` `0x16bcb0` on the persistent `roster.circuit`, row C12a): preserves the real
    /// `Career_PrepareRace` / `Circuit_SetupEventRiders` roster at `+0x27e0` when it matches `table` and writes the
    /// finishing order (`+0x3264`), times (`+0x327c`, hundredths) and score (`+0x3310 + 0xbc*gate`); falls back to
    /// filling `+0x27dc/+0x27e0` when no disc roster was prepared. Returns false for a folder not in the course table.
    /// STANDIN: the race places/times/scores filled from our standings for the game's own race objects (`cAI::vf17`
    /// 0x111820's tables, row G4j).
    #[allow(clippy::too_many_arguments)]
    pub fn record_run(&mut self, roster: &mut RosterRes, event: Event, round: usize, key: &str, me: &str, table: &[(String, Option<f32>, bool)], score: u32) -> bool {
        let Some(course) = Self::course(key) else { return false };
        let ch = Self::character(me);
        self.ensure_player(ch);
        let c = &mut self.0;
        if c.r32(tricky_game::circuit::SETUP + 0x10) == 0 {
            c.rider_setup_init(tricky_game::career::CAREER_BASE + 0x30fc);
        }
        c.w32(0x2afc, Self::mode(event));
        c.w32(0x2af8, course);

        // Match finishing-order `table` onto the existing career roster at +0x27e0 when present, preserving gate order,
        // stats, and rival pairs; otherwise populate +0x27dc/+0x27e0 from `table` directly.
        let existing = c.race_roster();
        let matched: Option<Vec<usize>> = if existing.len() == table.len() && !existing.is_empty() {
            let mut used = vec![false; existing.len()];
            let mut gates = Vec::with_capacity(table.len());
            for (name, _, mine) in table {
                let want_ch = if *mine { ch } else { Self::character(name) };
                let g = existing.iter().enumerate().position(|(idx, row)| {
                    !used[idx] && row.is_human() == *mine && row.character == want_ch
                });
                if let Some(idx) = g {
                    used[idx] = true;
                    gates.push(idx);
                } else {
                    break;
                }
            }
            (gates.len() == table.len()).then_some(gates)
        } else {
            None
        };

        let (player_gate, player_pos);
        if let Some(gates) = matched {
            let mut p_gate = 0usize;
            let mut p_pos = 0usize;
            for (place, ((_, time, mine), &gate)) in table.iter().zip(gates.iter()).enumerate() {
                c.w32(0x3264 + 4 * place, gate as u32);
                c.w32(0x327c + 4 * gate, time.map_or(i32::MAX, |t| (t * 100.0) as i32) as u32);
                c.w32(0x3294 + 0xbc * gate + 0x7c, if *mine { score } else { 0 });
                if *mine {
                    p_gate = gate;
                    p_pos = place;
                }
            }
            player_gate = p_gate;
            player_pos = p_pos;
        } else {
            c.w32(0x27dc, table.len() as u32);
            let mut p_pos = 0usize;
            for (i, (name, time, mine)) in table.iter().enumerate() {
                let r = 0x27dc + 0x84 * i;
                c.bytes[r + 0x69] = if *mine { 0 } else { 0xff };
                c.w32(r + 0x3c, if *mine { ch } else { Self::character(name) });
                c.w32(0x3264 + 4 * i, i as u32);
                c.w32(0x327c + 4 * i, time.map_or(i32::MAX, |t| (t * 100.0) as i32) as u32);
                c.w32(0x3294 + 0xbc * i + 0x7c, if *mine { score } else { 0 });
                if *mine { p_pos = i; }
            }
            player_gate = p_pos;
            player_pos = p_pos;
        }

        // the heat (`RiderSetup` +0x14): the circuit's race medal comes at the final
        c.w32(tricky_game::circuit::SETUP + 0x14, round as u32);
        c.check_new_records(
            &mut RecordsRun { player: player_gate, circuit: &mut roster.circuit },
            &tricky_game::cheats::Cheats::default(),
        );
        match event {
            Event::ShowOff => c.record_best_score(ch as usize, course as usize, score as i32),
            Event::Tutorial => {}
            _ => {
                if let Some(t) = table[player_pos].1 { c.record_best_time(ch as usize, course as usize, (t * 100.0) as i32); }
                if event == Event::FreeRide { c.record_best_score(ch as usize, course as usize, score as i32); }
            }
        }
        true
    }

    /// `Career_FinishRace` `0x163ab0` -> `Circuit_AdvanceEvent` `0x16c3b0` -> `Circuit_ScoreEventResult` `0x16d0b0`
    /// and (when advancing to heat 1 or 2) `Circuit_SetupEventRiders` `0x16d300` (row C12a).
    /// Returns `career+0x3260`: `4` when the next heat was prepared (`roster.heat_ready = true` if disc tables are
    /// loaded), or `2` when the event ended (final heat completed, eliminated, or non-race event; heat reset to 0).
    #[cfg(test)]
    pub fn advance_circuit(
        &mut self,
        roster: &mut RosterRes,
        master: bool,
        rand_fx: &mut dyn FnMut() -> u32,
    ) -> u32 {
        self.advance_circuit_with(roster, master, &tricky_game::cheats::Cheats::default(), rand_fx)
    }

    pub fn advance_circuit_with(
        &mut self,
        roster: &mut RosterRes,
        master: bool,
        cheats: &tricky_game::cheats::Cheats,
        rand_fx: &mut dyn FnMut() -> u32,
    ) -> u32 {
        let data = roster.data.as_ref();
        let sel = &mut roster.sel;
        let heats = &mut roster.heats;
        let scenes = &mut roster.scenes;
        let mut built_next = false;
        self.0.finish_race(&mut roster.circuit, cheats, &mut |c, ci| {
            // `Circuit::out[r]` (`0x335664 + 0x10*r`) is the same word as `CircuitHeats::rows[r][3]`.
            for r in 0..12 {
                heats.rows[r][3] = ci.out[r];
            }
            if let Some(data) = data {
                let sel_tables = data.roster_tables();
                let env = tricky_game::roster::PlayerRiderEnv {
                    words: [0, 0],
                    character_cheat: cheats.character[0],
                    mallora: cheats.mallora != 0,
                    max_attrib: master || cheats.max_attrib != 0,
                };
                let mut ctx = data.ctx(sel, &sel_tables, env, &tricky_game::career::InitialRelations);
                c.circuit_setup_event_riders(0, heats, &mut ctx, rand_fx);
                let n = (c.r32(0x27dc) as i32).clamp(0, 6) as usize;
                for i in 0..6 {
                    c.w32(0x27e0 + 0x84 * i, if i < n { i as u32 } else { u32::MAX });
                }
                for r in 0..12 {
                    ci.out[r] = heats.rows[r][3];
                }
                scenes.setup_from_career(c, rand_fx);
                built_next = true;
            }
        });
        let next = self.0.r32(0x3260);
        if next == 4 && built_next {
            let rows = self.0.race_roster();
            if let Some((gate, row)) = rows.iter().enumerate().find(|(_, r)| r.is_human()) {
                roster.player_gate = gate;
                roster.player_stat_bytes = Some(row.stat_bytes);
            }
            roster.heat_ready = true;
        } else {
            roster.heat_ready = false;
            if next != 4 {
                roster.circuit.out.fill(0);
            }
        }
        next
    }
    /// Run `Career_PrepareRace` (`0x163980`) via `Career_SetupRidersForMode` (`0x165558`) on the career block
    /// using `SLUS_203.26` tables in `roster` (row E1b2r1). Fills `+0x27dc` / `0x27e0 + 0x84*s` (rider lineup,
    /// boards, outfits, stat bytes, rival pair attitudes), `+0x2b18` scene look records (`Career_FinalizeRoster`),
    /// `+0x2b04`/`+0x2b00` race seeds, and `roster.sel` (`PreRaceSel`) / `roster.heats` (`CircuitHeats`).
    /// Returns `None` when no `SLUS_203.26` ELF data was loaded (`TRICKY_DISC` absent).
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_race(
        &mut self,
        roster: &mut RosterRes,
        event: Event,
        round: usize,
        course_key: &str,
        player_name: &str,
        outfit: usize,
        board: usize,
        master: bool,
        rand_fx: &mut dyn FnMut() -> u32,
    ) -> Option<Vec<tricky_game::roster::RaceRiderRow>> {
        self.prepare_race_with(
            roster, event, round, course_key, player_name, outfit, board, 0, master,
            &tricky_game::cheats::Cheats::default(), rand_fx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_race_with(
        &mut self,
        roster: &mut RosterRes,
        event: Event,
        round: usize,
        course_key: &str,
        player_name: &str,
        outfit: usize,
        board: usize,
        difficulty: u32,
        master: bool,
        cheats: &tricky_game::cheats::Cheats,
        rand_fx: &mut dyn FnMut() -> u32,
    ) -> Option<Vec<tricky_game::roster::RaceRiderRow>> {
        let Some(data) = roster.data.as_ref() else {
            roster.player_stat_bytes = None;
            roster.race_seeds = None;
            return None;
        };
        let ch = Self::character(player_name);
        self.ensure_player_with(ch, cheats);
        if self.0.r32(0x320c + 0x10) == 0 {
            self.0.rider_setup_init(tricky_game::career::CAREER_BASE + 0x30fc);
        }
        let prof = self.0.ptr(0x3110);
        self.0.w32(prof + 0xc, outfit.min(6) as u32);
        self.0.w32(prof + 0x10, board.min(11) as u32);
        let course = Self::course(course_key).unwrap_or(0);
        self.0.w32(0x2af8, course);
        self.0.w32(0x2afc, Self::mode(event));
        self.0.w32(0x2b14, difficulty.min(2));
        self.0.w32(0x320c + 0x14, round.min(2) as u32);
        self.0.w32(0x27dc, if event == Event::Race { HEAT as u32 } else { 1 });
        self.0.clear_all_player_flags();
        let env = tricky_game::roster::PlayerRiderEnv {
            words: [0, 0],
            character_cheat: cheats.character[0],
            mallora: cheats.mallora != 0,
            max_attrib: master || cheats.max_attrib != 0,
        };
        let mut prep = tricky_game::roster::RosterPrepareEnv {
            data,
            sel: &mut roster.sel,
            heats: &mut roster.heats,
            env,
            rel: &tricky_game::career::InitialRelations,
            rand_fx: &mut *rand_fx,
        };
        self.0.prepare_race(&mut prep);
        for r in 0..12 {
            roster.circuit.out[r] = roster.heats.rows[r][3];
        }
        roster.heat_ready = false;
        // `RaceScene_Reset` 0x169688 + `RaceScene_SetupFromPicks` 0x169698 on `Career+0x2b18` (row G11e).
        roster.scenes.setup_from_career(&self.0, rand_fx);
        let rows = self.0.race_roster();
        if let Some((gate, row)) = rows.iter().enumerate().find(|(_, r)| r.is_human()) {
            roster.player_gate = gate;
            roster.player_stat_bytes = Some(row.stat_bytes);
        } else {
            roster.player_gate = 0;
            roster.player_stat_bytes = None;
        }
        roster.race_seeds = Some(self.0.race_seeds());
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The master byte as a start leaves it: the constructor's call takes channel 0's old output (none yet, 0),
    /// the profile's the constructor's 10/11 (× 127 truncated, 115); a new career applies the profile too.
    #[test]
    fn the_master_follows_channel_zero_one_set_late() {
        use tricky_game::career::AudioSettings;
        let mut a = AudioLevels::default();
        assert_eq!(snd_gain(127.0), 0.0);
        let _ = tricky_game::career::CareerFile::open(None, 0, 1, Some(&mut a));
        assert_eq!(snd_gain(127.0), 115.0);
        a.set_volume(0, 0.0);
        assert_eq!(snd_gain(127.0), 115.0);
        a.set_volume(0, 1.0);
        assert_eq!(snd_gain(127.0), 0.0);
        snd_set_master_volume(0x7f);
    }

    fn fresh() -> CareerRes {
        let (career, _) = tricky_game::career::CareerFile::open(None, 0, 1, None);
        CareerRes(career)
    }

    #[test]
    fn a_final_won_is_gold_and_opens_the_next() {
        let mut c = fresh();
        let mut roster = RosterRes::default();
        c.ensure_player(CareerRes::character("mac"));
        assert!(c.char_open("mac") && !c.char_open("brodi"));
        assert!(c.course_open(Event::Race, "gari") && !c.course_open(Event::Race, "snowdream"));
        assert_eq!(c.medal(Event::Race, "gari"), None);
        let table = |me: usize| (0..6).map(|i| (if i == me { "Mac".to_string() } else { tricky_game::rivals::NAMES[i + 4].to_string() }, Some(100.0 + i as f32), i == me)).collect::<Vec<_>>();
        // a heat won is no medal yet, and Circuit::advance_event moves to heat 1 (returns 4)
        assert!(c.record_run(&mut roster, Event::Race, 0, "gari", "mac", &table(0), 0));
        assert_eq!(c.medal(Event::Race, "gari"), None);
        assert_eq!(c.best("gari").0, Some(100.0));
        assert!(roster.circuit.unlocks.is_empty());
        let mut streams = tricky_game::rand::Streams::default();
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 4);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 1);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x18), tricky_game::circuit::HEAT_BONUS[0]);
        // heat 1 won -> heat 2
        assert!(c.record_run(&mut roster, Event::Race, 1, "gari", "mac", &table(1), 0));
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 4);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 2);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x18), tricky_game::circuit::HEAT_BONUS[1]);
        // the final won: gold, its 15 points, the next course of the circuit, next rider, board & ranking in circuit.unlocks
        assert!(c.record_run(&mut roster, Event::Race, 2, "gari", "mac", &table(0), 0));
        assert_eq!(c.medal(Event::Race, "gari"), Some(0));
        assert_eq!(c.points(), 15);
        assert!(c.course_open(Event::Race, "snowdream"));
        let next = tricky_game::rivals::NAMES[tricky_game::circuit::CHARACTER_ORDER.iter().map(|&k| k as usize).find(|&k| !["Mac", "Moby", "Elise", "Eddie"].contains(&tricky_game::rivals::NAMES[k])).unwrap()];
        assert!(c.char_open(next), "{next} opens with the gold");
        assert!(c.board_open(2) && !c.board_open(3), "boards up to 5 points");
        assert!(roster.circuit.unlocks.iter().any(|u| u.kind == 1 && u.value == 1), "Snowdream race venue unlock");
        assert!(roster.circuit.unlocks.iter().any(|u| u.kind == 3), "character unlock on gold");
        assert!(roster.circuit.unlocks.iter().any(|u| u.kind == 4 && u.value == 2), "board 2 unlock");
        assert!(roster.circuit.unlocks.iter().any(|u| u.kind == 6), "ranking unlock");
        // finishing final heat returns 2 and resets heat to 0
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 2);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 0);
        // a worse final keeps the gold and produces no new non-medal unlocks
        assert!(c.record_run(&mut roster, Event::Race, 2, "gari", "mac", &table(2), 0));
        assert_eq!(c.medal(Event::Race, "gari"), Some(0));
        assert_eq!(c.points(), 15);
        assert!(roster.circuit.unlocks.iter().all(|u| u.kind == 7));
        // elimination in heat 0 returns 2 and resets heat to 0
        assert!(c.record_run(&mut roster, Event::Race, 0, "gari", "mac", &table(4), 0));
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 2);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 0);
        // medals are the character's: another rider starts with none
        c.ensure_player(CareerRes::character("moby"));
        assert_eq!(c.medal(Event::Race, "gari"), None);
        assert_eq!(c.points(), 0);
    }

    #[test]
    fn a_showoff_scores_its_medal() {
        let mut c = fresh();
        let mut roster = RosterRes::default();
        let gold = showoff("gari").0[0];
        assert!(c.record_run(&mut roster, Event::ShowOff, 0, "gari", "elise", &[("Elise".into(), None, true)], gold));
        assert_eq!(c.medal(Event::ShowOff, "gari"), Some(0));
        assert_eq!(c.best("gari").1, gold);
        assert!(roster.circuit.unlocks.iter().any(|u| u.kind == 0 && u.value == 1), "Snowdream show-off venue unlock");
        assert!(roster.circuit.unlocks.iter().any(|u| u.kind == 3), "character unlock on gold");
        assert!(!c.record_run(&mut roster, Event::Race, 2, "nowhere", "elise", &[("Elise".into(), Some(1.0), true)], 0));
    }

    #[test]
    fn world_circuit_heats_advance_eliminate_and_save_attitudes_from_disc() {
        let Ok(disc_path) = std::env::var("TRICKY_DISC") else { return };
        let mut disc = tricky_data::disc::Disc::open(&disc_path).expect("open TRICKY_DISC");
        let elf = disc.read_path("/SLUS_203.26").expect("read ELF").expect("/SLUS_203.26 present");
        let mut roster = RosterRes::from_elf(&elf);
        let mut c = fresh();
        let mut streams = tricky_game::rand::Streams::default();
        streams.seed_fx(0x2026_c12a);

        // Heat 0 via Career_PrepareRace -> Circuit_SetupRiders -> Circuit_SetupEventRiders
        let rows0 = c.prepare_race(&mut roster, Event::Race, 0, "gari", "mac", 0, 0, false, &mut || streams.fx()).expect("heat 0");
        assert_eq!(rows0.len(), 6);
        assert!(!roster.heat_ready);

        // Pick finishing order where player (Mac) finishes 2nd and 3 specific AI riders finish 4th..6th (eliminated).
        let p_gate = roster.player_gate;
        let ai_gates: Vec<usize> = (0..6).filter(|&g| g != p_gate).collect();
        let order = [ai_gates[0], p_gate, ai_gates[1], ai_gates[2], ai_gates[3], ai_gates[4]];
        let table0: Vec<(String, Option<f32>, bool)> = order.iter().enumerate().map(|(place, &g)| {
            let row = &rows0[g];
            let name = tricky_game::rivals::NAMES[row.character as usize].to_string();
            (name, Some(95.0 + place as f32), row.is_human())
        }).collect();
        // Store a distinct settled attitude (92) for the winning AI rider via Circuit_StoreRiderAttitudes (0x16c228).
        let tracked_char = rows0[ai_gates[0]].character as usize;
        let mut atts = [None; 6];
        for &g in &ai_gates { atts[g] = Some(50); }
        atts[ai_gates[0]] = Some(92);
        c.store_circuit_attitudes(&atts);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x1c + 4 * tracked_char), 92);

        // Record heat 0 -> no medal yet; advance_circuit -> returns 4, sets heat=1, heat_ready=true, HEAT_BONUS[1]
        assert!(c.record_run(&mut roster, Event::Race, 0, "gari", "mac", &table0, 0));
        assert_eq!(c.medal(Event::Race, "gari"), None);
        let elim_chars: Vec<usize> = order[3..6].iter().map(|&g| rows0[g].character as usize).collect();
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 4);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 1);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x18), tricky_game::circuit::HEAT_BONUS[1]);
        assert!(roster.heat_ready);
        for &ch in &elim_chars {
            assert_eq!(roster.heats.rows[ch][3], 1, "eliminated rider {ch} marked out in CircuitHeats");
            assert_eq!(roster.circuit.out[ch], 1);
        }
        // Attitude stored in SETUP+0x1c survived into heat 1 (not wiped by Circuit_SetupRiders!)
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x1c + 4 * tracked_char), 92);
        let rows1 = c.0.race_roster();
        assert_eq!(rows1.len(), 6);
        // If tracked_char is in heat 1, Rivals_InitPairsCircuit decayed 92 by relation (1..=3) into row.relations[player_gate].0
        if let Some(row1) = rows1.iter().find(|r| !r.is_human() && r.character as usize == tracked_char) {
            let decay = match tricky_game::rivals::relation(tracked_char, 3) { 1 => 3, 2 => 1, _ => 2 };
            assert_eq!(row1.relations[roster.player_gate].0, 92 - decay);
        }

        // Heat 1 -> Heat 2 (player 1st)
        let p_gate1 = roster.player_gate;
        let mut order1: Vec<usize> = vec![p_gate1];
        order1.extend((0..6).filter(|&g| g != p_gate1));
        let table1: Vec<_> = order1.iter().enumerate().map(|(pl, &g)| {
            (tricky_game::rivals::NAMES[rows1[g].character as usize].to_string(), Some(90.0 + pl as f32), rows1[g].is_human())
        }).collect();
        assert!(c.record_run(&mut roster, Event::Race, 1, "gari", "mac", &table1, 0));
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 4);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 2);
        assert!(roster.heat_ready);

        // Heat 2 (final, player 1st): gold medal, unlocks populated, Circuit_SaveRiderPoints persists tracked_char attitude (92) to rec+0x168
        let rows2 = c.0.race_roster();
        let p_gate2 = roster.player_gate;
        let mut order2: Vec<usize> = vec![p_gate2];
        order2.extend((0..6).filter(|&g| g != p_gate2));
        let table2: Vec<_> = order2.iter().enumerate().map(|(pl, &g)| {
            (tricky_game::rivals::NAMES[rows2[g].character as usize].to_string(), Some(88.0 + pl as f32), rows2[g].is_human())
        }).collect();
        assert!(c.record_run(&mut roster, Event::Race, 2, "gari", "mac", &table2, 0));
        assert_eq!(c.medal(Event::Race, "gari"), Some(0));
        assert!(!roster.circuit.unlocks.is_empty());
        assert_eq!(c.advance_circuit(&mut roster, false, &mut || streams.fx()), 2);
        assert_eq!(c.0.r32(tricky_game::circuit::SETUP + 0x14), 0);
        assert!(!roster.heat_ready);
        let rec = c.0.ptr(0x3114);
        assert_eq!(c.0.r32(rec + 0x168 + 8 * tracked_char), 92, "Circuit_SaveRiderPoints persisted attitude to character record");
    }

    #[test]
    fn prepare_race_fills_career_roster_and_selection_from_disc() {
        let Ok(disc_path) = std::env::var("TRICKY_DISC") else { return };
        let mut disc = tricky_data::disc::Disc::open(&disc_path).expect("open TRICKY_DISC");
        let elf = disc.read_path("/SLUS_203.26").expect("read ELF").expect("/SLUS_203.26 present");
        let mut roster = RosterRes::from_elf(&elf);
        assert!(roster.data.is_some());
        let mut c = fresh();
        let mut streams = tricky_game::rand::Streams::default();
        streams.seed_fx(0x1234_5678);

        // World Circuit Race heat 0: 6 riders, 1 human (Mac = 3) in gate 1..=4, 5 distinct AI characters
        let rows = c.prepare_race(&mut roster, Event::Race, 0, "gari", "mac", 1, 2, false, &mut || streams.fx()).expect("race rows");
        assert_eq!(rows.len(), 6);
        assert_eq!(c.0.r32(0x27dc), 6);
        let humans: Vec<_> = rows.iter().enumerate().filter(|(_, r)| r.is_human()).collect();
        assert_eq!(humans.len(), 1);
        assert_eq!(humans[0].1.character, 3);
        assert_eq!(humans[0].1.board_index(), 2);
        assert_eq!(humans[0].1.outfit_index(), 1);
        assert!((1..=4).contains(&roster.player_gate));
        assert_eq!(roster.player_stat_bytes, Some(humans[0].1.stat_bytes));
        let mut chars: Vec<u32> = rows.iter().map(|r| r.character).collect();
        chars.sort();
        chars.dedup();
        assert_eq!(chars.len(), 6, "all 6 race riders must be distinct");
        assert!(roster.race_seeds.is_some());
        assert_eq!(roster.sel.rider, 3);
        assert!(roster.scenes.race_scene.has_selection);
        assert!(!roster.scenes.anim_file_ids().is_empty());

        // Heat 1 keeps valid 6-rider lineup using heats initialized in heat 0
        let rows1 = c.prepare_race(&mut roster, Event::Race, 1, "gari", "mac", 1, 2, false, &mut || streams.fx()).expect("heat 1 rows");
        assert_eq!(rows1.len(), 6);
        assert_eq!(rows1.iter().filter(|r| r.is_human()).count(), 1);

        // Show-off and FreeRide: 1 solo human rider
        let so = c.prepare_race(&mut roster, Event::ShowOff, 0, "gari", "elise", 0, 0, false, &mut || streams.fx()).expect("showoff rows");
        assert_eq!(so.len(), 1);
        assert!(so[0].is_human() && so[0].character == 7);
        let fr = c.prepare_race(&mut roster, Event::FreeRide, 0, "gari", "eddie", 0, 1, true, &mut || streams.fx()).expect("freeride rows");
        assert_eq!(fr.len(), 1);
        assert!(fr[0].is_human() && fr[0].character == 0 && fr[0].board_index() == 1);
    }
}

#[derive(Resource)]
pub struct Game {
    pub screen: Screen,
    pub event: Event,
    pub round: usize,
    /// set to line everyone up again (new run, new rider)
    pub lineup: bool,
    /// seconds on the current screen
    pub since: f32,
    /// the finishing order of the last run: (name, time if finished, is the player)
    pub table: Vec<(String, Option<f32>, bool)>,
    pub place: usize,
    /// riders fully trained on the best boards, instead of as they start the game
    pub master: bool,
    /// career points earned (World Circuit medals), for training and the rank
    pub points: u32,
    /// the player's character's four group levels in the career (its record's +0xc..+0xf), which its stat bytes are
    /// made from (`Career_SetupPlayerRider`)
    pub levels: Option<[u8; 4]>,
    /// how much each character dislikes the player's (its record's +0x164 + 8 · character), the value
    /// `Career_SetupAIRider` makes a computer rider's stat bytes with
    pub rivals: Option<[i32; 12]>,
    /// how each computer rider (by character) feels about the player after the last heat
    pub attitude: std::collections::HashMap<usize, f32>,
    pub cursor: usize,
    pub pause_cursor: usize,
    /// the pause menu's last button that leaves it, for its sound (`PauseMenu_UpdateMainPage` 0x1ace00)
    pub pause_left: Option<PauseButton>,
    /// which menu row is being changed, the player's board (0 to 11), difficulty (`0x32dea4`: 0..2), and a pending track change
    pub row: usize,
    pub board: usize,
    pub difficulty: u32,
    pub track_step: i32,
    /// the front end's screens as the game's (row G9u), and the game's strings from `DATA/LANG/AMERICAN.LOC` (row E5a2)
    pub flow: tricky_game::fe_flow::Flow,
    pub text: crate::loc::GameText,
    /// live button cheats (`gCheat_UnlockEverything` 0x3352a0, `gCheat_MaxAttrib` 0x3352ac, `gCheat_Mallora` 0x3352b0,
    /// `gCheat_Character` 0x3352b8) and front-end cheat entry (`cCheatCodes::Update` 0x26cf60, row C16)
    pub cheats: tricky_game::cheats::Cheats,
    pub cheat_player: tricky_game::cheats::FePlayer,
    pub cheat_dev: tricky_game::controls::PadDevice,
}
impl Default for Game {
    fn default() -> Self {
        Self {
            screen: Screen::Menu,
            event: match std::env::var("TRICKY_EVENT").as_deref() { Ok("showoff") => Event::ShowOff, Ok("freeride") => Event::FreeRide, Ok("tutorial") => Event::Tutorial, _ => Event::Race },
            round: 0, points: 0, levels: None, rivals: None, attitude: Default::default(), lineup: true, since: 0.0,
            table: Vec::new(), place: 0, master: false, cursor: 0, pause_cursor: 0, pause_left: None, row: 0,
            board: std::env::var("TRICKY_BOARD").ok().and_then(|b| b.parse().ok()).unwrap_or(0), difficulty: 0, track_step: 0,
            flow: tricky_game::fe_flow::Flow::new(), text: crate::loc::GameText::empty(),
            cheats: tricky_game::cheats::Cheats::default(),
            cheat_player: tricky_game::cheats::FePlayer { takes_codes: 1, ..Default::default() },
            cheat_dev: tricky_game::controls::PadDevice::default(),
        }
    }
}
impl Game {
    pub fn opponents(&self) -> usize { if self.screen != Screen::Menu && self.event != Event::Race { 0 } else { HEAT - 1 } }
    pub fn finish(&mut self, table: Vec<(String, Option<f32>, bool)>) {
        self.place = table.iter().position(|t| t.2).unwrap_or(0);
        self.table = table;
        self.screen = Screen::Results;
        self.since = 0.0;
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
pub enum HudItem { Place, Time, Score, Speed, Letters, Trick, Big, Fps, Panel }
/// One of the boost meter's fourteen segments (`HUD_DrawPlayerSprites`), bottom first.
#[derive(Component)]
pub struct BoostSeg(usize);
/// The segments' heights in the original's 640x480 HUD: three bands with a gap between them.
const SEG_Y: [f32; 14] = [288.0, 270.0, 252.0, 234.0, 216.0, 188.0, 170.0, 152.0, 134.0, 106.0, 88.0, 70.0, 52.0, 34.0];
/// The bands' colours: red, orange, yellow
const SEG_RGB: [(f32, f32, f32); 3] = [(0.965, 0.22, 0.141), (0.953, 0.659, 0.063), (0.984, 0.984, 0.337)];
fn seg_band(i: usize) -> usize { if i < 5 { 0 } else if i < 9 { 1 } else { 2 } }
#[derive(Component)]
pub struct PanelBox;
#[derive(Component)]
pub struct HudRoot;

pub fn setup_ui(mut commands: Commands) {
    let text = |size: f32, item: HudItem| (Text::new(""), TextFont { font_size: size, ..default() }, TextShadow { offset: Vec2::splat(2.0), color: Color::srgba(0.0, 0.0, 0.0, 0.8) }, item);
    let abs = |n: Node| Node { position_type: PositionType::Absolute, ..n };
    commands.spawn((abs(Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }), HudRoot)).with_children(|p| {
        p.spawn((text(54.0, HudItem::Place), abs(Node { top: Val::Px(124.0), left: Val::Px(24.0), ..default() })));
        p.spawn((text(34.0, HudItem::Time), abs(Node { top: Val::Px(14.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() }), TextLayout::new_with_justify(JustifyText::Center)));
        p.spawn((text(34.0, HudItem::Score), abs(Node { top: Val::Px(14.0), right: Val::Px(24.0), ..default() }), TextLayout::new_with_justify(JustifyText::Right)));
        // speed bottom left, as the original's (90,430)
        p.spawn((text(40.0, HudItem::Speed), abs(Node { bottom: Val::Px(28.0), left: Val::Px(24.0), ..default() })));
        p.spawn((text(30.0, HudItem::Letters), abs(Node { bottom: Val::Px(84.0), left: Val::Px(24.0), ..default() })));
        p.spawn((text(30.0, HudItem::Trick), abs(Node { bottom: Val::Px(110.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() }), TextLayout::new_with_justify(JustifyText::Center)));
        p.spawn((text(120.0, HudItem::Big), abs(Node { top: Val::Percent(28.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() }), TextLayout::new_with_justify(JustifyText::Center)));
        p.spawn((text(13.0, HudItem::Fps), abs(Node { bottom: Val::Px(4.0), left: Val::Px(10.0), ..default() })));
        // the boost meter: a column of fourteen segments on the right, as the original's
        for (i, y) in SEG_Y.iter().enumerate() {
            p.spawn((abs(Node { left: Val::Percent(570.0 / 6.4), top: Val::Percent((140.0 + y) / 4.8), width: Val::Px(26.0), height: Val::Px(12.0), border: UiRect::all(Val::Px(1.0)), ..default() }),
                     BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)), BorderColor(Color::srgba(1.0, 1.0, 1.0, 0.5)), BorderRadius::all(Val::Px(3.0)), BoostSeg(i)));
        }
    });
    // menu and results panel
    commands.spawn((abs(Node { width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::FlexStart, align_items: AlignItems::Center, padding: UiRect::left(Val::Px(50.0)), ..default() }), PanelBox))
        .with_children(|p| {
            p.spawn((Node { padding: UiRect::axes(Val::Px(48.0), Val::Px(30.0)), ..default() }, BackgroundColor(Color::srgba(0.02, 0.05, 0.15, 0.78))))
                .with_children(|b| { b.spawn((text(24.0, HudItem::Panel), TextLayout::new_with_justify(JustifyText::Center))); });
        });
}

/// The trick book (`Score_TrickBookCheck` 0x1579e0, row C15b): checks landed `ScoreCall::TrickBook(id)`
/// entries directly against the career block via `Career::trick_book_check` and `DATA/TUTORIAL/TRICKDEF.DAT`
/// (`Trick_GetInfo` `0x154638`), pushing score message `0x11` and `RiderSpeech::TrickBookDone` (`Sfx_OnTrickBookDone`
/// `0x2190f0`), and saving the career. Falls back to `book.check_fallback` when `TRICKY_DISC` is absent.
pub fn trick_book(mut rider: ResMut<RiderRes>, lib: Res<CharLib>, mut book: ResMut<crate::book::Book>, game: Res<Game>, mut career: ResMut<CareerRes>, mut tutorial: ResMut<crate::tutorial::TutorialHost>) {
    let me = lib.chars.get(lib.player).map(|c| c.name.clone()).unwrap_or_default();
    let tb = game.text.trick_book();
    if book.defs.is_some() {
        rider.0.landed.clear();
        if rider.0.trick_book_checks.is_empty() { return; }
        let ids: Vec<[u32; 2]> = std::mem::take(&mut rider.0.trick_book_checks);
        career.ensure_player(CareerRes::character(&me));
        let lesson_trick = if game.event == Event::Tutorial { tutorial.active_trick() } else { None };
        let mut changed = false;
        for id in ids {
            let r = &mut rider.0;
            let out = book.check_career(&mut career.0, &mut r.sc, id, true, lesson_trick);
            if out.lesson_done {
                tutorial.on_trick_seen();
                r.speech.push(tricky_game::rider::RiderSpeech::TrickBookDone);
                r.trick_timer = r.trick_timer.max(3.0);
            }
            if out.book_done {
                changed = true;
                r.speech.push(tricky_game::rider::RiderSpeech::TrickBookDone);
                let name = out.ticked_names.join(", ");
                r.last_trick = match out.finished_chapter {
                    Some(6) => format!("{}\n{tb}: {name}\n{}", r.last_trick, game.text.trick_book_completed()),
                    Some(c) => format!("{}\n{tb}: {name}\n{} {}", r.last_trick, game.text.chapter(c), game.text.chapter_completed()),
                    None => format!("{}\n{tb}: {name}", r.last_trick),
                };
                r.trick_timer = r.trick_timer.max(3.0);
            }
        }
        if changed {
            career.save();
        }
        return;
    }
    rider.0.trick_book_checks.clear();
    if rider.0.landed.is_empty() { return; }
    let landed: Vec<String> = std::mem::take(&mut rider.0.landed);
    for t in landed {
        if let Some((name, chapter)) = book.check_fallback(&me, &t) {
            let r = &mut rider.0;
            r.last_trick = match chapter {
                Some(6) => format!("{}\n{tb}: {name}\n{}", r.last_trick, game.text.trick_book_completed()),
                Some(c) => format!("{}\n{tb}: {name}\n{} {}", r.last_trick, game.text.chapter(c), game.text.chapter_completed()),
                None => format!("{}\n{tb}: {name}", r.last_trick),
            };
            r.trick_timer = r.trick_timer.max(3.0);
        }
    }
}

/// Menu and results input. Riding input is read in `ride`.
#[allow(clippy::too_many_arguments)]
pub fn menus(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, time: Res<Time>, mut game: ResMut<Game>, mut lib: ResMut<CharLib>, mode: Res<Mode>, mut career: ResMut<CareerRes>, mut roster: ResMut<RosterRes>, list: Res<LevelList>, book: Res<crate::book::Book>, tutorial: Res<crate::tutorial::TutorialHost>, films: Res<crate::bootfilms::Boot>, card_save: Res<crate::startscreen::CardSaveOverlay>) {
    game.since += time.delta_secs();
    // a film's video screen or the memory card overlay on top of the stack takes the frame (`cFE3D` vf5 0x265398 / vf6 0x264fd8)
    if *mode != Mode::Ride || films.showing() || card_save.showing() { return; }
    let pad = |b: GamepadButton| pads.iter().any(|p| p.just_pressed(b));
    let ok = keys.just_pressed(KeyCode::Enter) || pad(GamepadButton::South) || pad(GamepadButton::Start);
    let back = keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::East);
    let up = keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) || pad(GamepadButton::DPadUp);
    let down = keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) || pad(GamepadButton::DPadDown);
    match game.screen {
        Screen::Menu => {
            // `cCheatCodes::Update` 0x26cf60 (row C16): hold L1 + R1, enter 12-button code, release to toggle cheats
            let rec = crate::padhost::bevy_to_record(&keys, pads.iter().next(), false);
            game.cheat_dev.read(rec.buttons, Some(rec.sticks.map(|s| s as u8)));
            struct MenuCheatEnv { pad: tricky_game::cheats::CheatPad, hit: bool }
            impl tricky_game::cheats::CheatEnv for MenuCheatEnv {
                fn pad(&self, _: u32) -> tricky_game::cheats::CheatPad { self.pad }
                fn rumble_on(&mut self, _: u32) {}
                fn rumble(&mut self, _: u32, _: u32) {}
                fn cheat_sound(&mut self) { self.hit = true; }
            }
            let mut cenv = MenuCheatEnv {
                pad: tricky_game::cheats::CheatPad {
                    connected: 1,
                    prev: game.cheat_dev.prev,
                    buttons: game.cheat_dev.buttons,
                    input: 0,
                },
                hit: false,
            };
            let g = &mut *game;
            g.cheat_player.update_cheats(&mut g.cheats, &mut cenv);
            if cenv.hit {
                println!(
                    "cheat toggled: unlock_all={} max_attrib={} mallora={} character={:?}",
                    g.cheats.unlock_everything, g.cheats.max_attrib, g.cheats.mallora, g.cheats.character
                );
                g.lineup = true;
            }
            // STANDIN: keyboard shortcut M toggles master mode (fully trained, everything open)
            if keys.just_pressed(KeyCode::KeyM) { game.master = !game.master; game.lineup = true; }
            let master = game.master;
            let cheats = game.cheats;
            let event = event_of(game.flow.choices.game_mode);
            for (k, d) in crate::trickdata::RIDERS.iter().enumerate() { game.flow.locked_riders[k] = !master && !career.char_open_with(d.name, &cheats); }
            let sel_rider = (game.flow.choices.rider[(game.flow.player().max(0) as usize).min(1)] as usize).min(11);
            career.ensure_player_with(sel_rider as u32, &cheats);
            // the outfits (`Career_IsUnlocked` 0x163d98, row C16)
            for k in 0..6 { game.flow.locked_outfits[k] = !master && !career.outfit_open_with(k, &cheats); }
            // the boards by career points, the uber board also by the career trick book (row C15b)
            let who = crate::trickdata::RIDERS[sel_rider].name;
            for (k, l) in game.flow.locked_boards.iter_mut().enumerate().take(12) { *l = !master && !(career.board_open_with(k, &cheats) || (k == 11 && book.complete_in_career(&career.0, who))); }
            for c in tricky_game::courses::COURSES.iter() {
                let open = course_dir(&list, c.number).is_some_and(|i| master || career.course_open_with(event, &list.dirs[i].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), &cheats));
                game.flow.locked_courses[c.number as usize] = !open;
            }
            game.flow.pads = (pads.iter().count() as u32).max(1);
            if up { game.flow.step(-1); }
            if down { game.flow.step(1); }
            if back && game.since > 0.2 { game.flow.back(); game.since = 0.0; }
            else if ok && game.since > 0.2 {
                game.since = 0.0;
                if let tricky_game::fe_flow::Outcome::Race(c) = game.flow.accept() {
                    // the choices handed to the app (row G9u3, C11e): event, course, difficulty (`0x32dea4`),
                    // first player's rider, outfit (`flow.choices.outfit[0]`), and board
                    game.event = event_of(c.game_mode);
                    game.cursor = match game.event { Event::Race => 0, Event::ShowOff => 1, Event::FreeRide => 2, Event::Tutorial => 3 };
                    let name = crate::trickdata::RIDERS[(c.rider[0] as usize).min(11)].name;
                    if let Some(k) = lib.chars.iter().position(|ch| ch.name.eq_ignore_ascii_case(name)) { lib.player = k; }
                    game.board = (c.board[0] as usize).min(11);
                    game.difficulty = c.difficulty.min(2);
                    let target_course = if game.event == Event::Tutorial { 10 } else { c.course as u32 };
                    if let Some(i) = course_dir(&list, target_course) { game.track_step = i as i32 - list.current as i32; }
                    career.reset_circuit(&mut roster);
                    game.round = 0;
                    game.screen = Screen::Playing;
                    game.lineup = true;
                }
            }
        }
        Screen::Playing => {
            // In Tutorial mode while a tutorial menu or dialog is open, Back/Esc is consumed by `cLessonMan`;
            // Start (or Esc while riding an attempt) opens the pause menu.
            let pause_btn = if game.event == Event::Tutorial && tutorial.menu_open() {
                pad(GamepadButton::Start)
            } else {
                back
            };
            if pause_btn { game.screen = Screen::Paused; game.since = 0.0; game.pause_cursor = 0; }
        }
        Screen::Paused => {
            if up { game.pause_cursor = (game.pause_cursor + 2) % 3; }
            if down { game.pause_cursor = (game.pause_cursor + 1) % 3; }
            if back { game.screen = Screen::Playing; game.since = 0.0; game.pause_left = Some(PauseButton::Back); }
            else if ok && game.since > 0.15 {
                game.pause_left = Some(PauseButton::Select);
                match game.pause_cursor {
                    0 => game.screen = Screen::Playing,
                    1 => {
                        if game.round > 0 && roster.data.is_some() { roster.heat_ready = true; }
                        game.screen = Screen::Playing;
                        game.lineup = true;
                    }
                    _ => {
                        career.reset_circuit(&mut roster);
                        game.round = 0;
                        game.screen = Screen::Menu;
                        game.lineup = true;
                    }
                }
                game.since = 0.0;
            }
        }
        Screen::Results => {
            if back {
                // On final heat / elimination / show-off, finish the event so `Circuit_SaveRiderPoints` & attribute
                // updates still run; abandoning mid-circuit resets heat back to 0 without advancing.
                if game.event != Event::Race || game.round + 1 >= ROUND_COUNT || game.place >= 3 {
                    career.advance_circuit_with(&mut roster, game.master, &game.cheats, &mut tricky_game::rand::rand_fx);
                    career.save();
                } else {
                    career.reset_circuit(&mut roster);
                }
                game.round = 0;
                game.screen = Screen::Menu;
                game.since = 0.0;
                game.lineup = true;
            } else if ok && game.since > 0.8 {
                let was_final_win = game.event == Event::Race && game.round + 1 >= ROUND_COUNT && game.place < 3;
                let next = career.advance_circuit_with(&mut roster, game.master, &game.cheats, &mut tricky_game::rand::rand_fx);
                career.save();
                game.points = career.points();
                game.levels = career.levels();
                game.rivals = career.rivals();
                if next == 4 {
                    game.round = career.0.r32(tricky_game::circuit::SETUP + 0x14) as usize;
                    game.screen = Screen::Playing;
                } else {
                    game.round = 0;
                    game.screen = if was_final_win { Screen::Menu } else { Screen::Playing };
                }
                game.since = 0.0;
                game.lineup = true;
            }
        }
    }
}

/// The app's event for the game mode word (0x32de8c): 6 is Trick Tutorial (row C11e), 1/7 freeride, 3/5 show-off,
/// others race
pub fn event_of(game_mode: u32) -> Event {
    match game_mode {
        6 => Event::Tutorial,
        1 | 7 => Event::FreeRide,
        3 | 5 => Event::ShowOff,
        _ => Event::Race,
    }
}

/// The level folder of a course (by the course table's file name, as the HUD finds it)
pub fn course_dir(list: &LevelList, number: u32) -> Option<usize> {
    let c = tricky_game::courses::COURSES.iter().find(|c| c.number == number)?;
    list.dirs.iter().position(|d| {
        let folder = d.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        folder.starts_with(c.file) || (folder.len() >= 4 && c.file.starts_with(&folder[..4]))
    })
}

pub fn hud(
    game: Res<Game>, race: Res<RaceRes>, list: Res<LevelList>, time: Res<Time>, (smooth, tick): (Res<SmoothDt>, Res<crate::GameTick>), rider: Res<RiderRes>,
    opponents: Res<Opponents>, lib: Res<CharLib>, mode: Res<Mode>, (career, roster, book, tutorial): (Res<CareerRes>, Res<RosterRes>, Res<crate::book::Book>, Res<crate::tutorial::TutorialHost>),
    mut texts: Query<(&mut Text, &HudItem, &mut TextColor)>, mut segs: Query<(&mut Node, &mut BackgroundColor, &BoostSeg)>, mut shown: Local<f32>,
    mut panel: Single<&mut Visibility, (With<PanelBox>, Without<HudRoot>)>, mut root: Single<&mut Visibility, (With<HudRoot>, Without<PanelBox>)>,
    mut fps: Local<(f32, f32, u32)>,
) {
    fps.1 += time.delta_secs();
    fps.2 += 1;
    if fps.1 >= 0.5 { fps.0 = fps.2 as f32 / fps.1; fps.1 = 0.0; fps.2 = 0; }
    let r = &rider.0;
    let riding = *mode == Mode::Ride;
    let playing = riding && game.screen != Screen::Menu;
    let track_folder = list.dirs.get(list.current).and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let track = game.text.course_name_by_folder(&track_folder);
    let me = lib.chars.get(lib.player).map(|c| crate::proper(&c.name)).unwrap_or_else(|| "Rider".into());
    let tut_panel = if game.event == Event::Tutorial && game.screen == Screen::Playing {
        tutorial.panel_text(&book, &career.0, &game.text)
    } else {
        None
    };
    **root = if playing { Visibility::Inherited } else { Visibility::Hidden };
    **panel = if riding && (game.screen != Screen::Playing || tut_panel.is_some()) { Visibility::Inherited } else { Visibility::Hidden };

    // the shown level slews 0.005 a tick (the game's frame, `GameTick`) towards the meter; each segment is a
    // fourteenth, grows from 0.2 to full size as it fills, and takes its band's colour
    let want = if r.tricky() { 1.0 } else { r.boost.clamp(0.0, 1.0) };
    let step = 0.005 * tick.n as f32;
    *shown += (want - *shown).clamp(-step, step);
    let pulse = if r.uber_timer > 0.0 || r.tricky() { 0.75 + 0.25 * (time.elapsed_secs() * 8.0).sin() } else { 1.0 };
    for (mut node, mut bg, seg) in segs.iter_mut() {
        let f = (*shown * 14.0 - seg.0 as f32).clamp(0.0, 1.0);
        let k = 0.2 + 0.8 * f;
        node.width = Val::Px(26.0 * if f > 0.0 { k } else { 1.0 });
        node.height = Val::Px(12.0 * if f > 0.0 { k } else { 1.0 });
        let (cr, cg, cb) = SEG_RGB[seg_band(seg.0)];
        bg.0 = if f > 0.0 { Color::srgba(cr * pulse, cg * pulse, cb * pulse, 1.0) } else { Color::srgba(0.0, 0.0, 0.0, if *shown <= 0.0 { 0.2 } else { 0.4 }) };
    }

    for (mut text, item, mut color) in &mut texts {
        let mut tint = Color::WHITE;
        let new = match item {
            HudItem::Place => {
                if game.event == Event::Race && !opponents.0.is_empty() && race.0.state != RaceState::Countdown {
                    let place = standings(&race.0, &opponents.0, &lib, &me).iter().position(|t| t.2).unwrap_or(0);
                    let lap = if race.0.course_no == 8 { format!("\n{} {}/4", game.text.lap(), (5 - race.0.laps_left(0).min(4)).min(4)) } else { String::new() };
                    // gold in the lead (HUD_DrawPlayerText)
                    if place == 0 { tint = Color::srgb(0.953, 0.729, 0.106); }
                    format!("{}{lap}", game.text.ordinal(place))
                } else { String::new() }
            }
            HudItem::Time => match game.event {
                Event::Race => format!("{}\n", clock(race.0.time)),
                // show-off runs against the game's clock (`cRaceHandler::Enter` 0x113740 / `Update` 0x113820)
                Event::ShowOff => clock(race.0.showoff_clock()).to_string(),
                Event::FreeRide => format!("{}{}", clock(race.0.time), race.0.best.map(|b| format!("   best {}", clock(b))).unwrap_or_default()),
                Event::Tutorial => clock(race.0.time),
            },
            HudItem::Score => {
                let goal = if game.event == Event::ShowOff {
                    let sh = showoff(&track_key(&list)).0;
                    let next = sh.iter().rposition(|s| r.score < *s);
                    format!("\n{}", game.text.showoff_goal(next, next.map(|i| sh[i])))
                } else { String::new() };
                format!("{}{}{goal}", r.score, if r.multiplier > 1 { format!("  x{}", r.multiplier) } else { String::new() })
            }
            HudItem::Speed => format!("{:.0} km/h", r.vel.length() * 3.6),
            HudItem::Letters => {
                let word: String = "TRICKY".chars().enumerate().map(|(i, c)| if (i as u8) < r.letters { c } else { '.' }).collect();
                if r.tricky() { tint = Color::srgb(1.0, 0.4, 0.85); }
                let note = if r.uber_timer > 0.0 { format!("  {}", game.text.uber_trick()) } else { String::new() };
                format!("{word}{note}")
            }
            HudItem::Trick => {
                // the original shows each trick name in gold at full strength until it is replaced or
                // its time is up (Score_PostTrickName: 3 s); a crash puts up nothing
                tint = Color::srgb(1.0, 0.867, 0.0);
                if r.trick_timer > 0.0 && r.last_trick == "CRASH" { String::new() }
                else if r.trick_timer > 0.0 { r.last_trick.clone() }
                else if r.rail.is_some() { if r.rail_twist.sin() > 0.7 { "BS RAIL".into() } else if r.rail_twist.sin() < -0.7 { "FS RAIL".into() } else if r.rail_twist.cos() < 0.0 { "SWITCH 50/50".into() } else { "50/50".into() } }
                else if r.charge > 0.0 && (r.wind.abs() > 0.15 || r.wind_flip.abs() > 0.15) {
                    // what the jump is being wound up for
                    tint = Color::WHITE;
                    let bar = |v: f32| "|".repeat((v.abs() * 8.0).round() as usize);
                    let spin = if r.wind.abs() > 0.15 { format!("spin {} {}", if r.wind > 0.0 { "right" } else { "left" }, bar(r.wind)) } else { String::new() };
                    let flip = if r.wind_flip.abs() > 0.15 { format!("{} flip {}", if r.wind_flip > 0.0 { "front" } else { "back" }, bar(r.wind_flip)) } else { String::new() };
                    format!("wind-up   {spin}   {flip}")
                } else if r.switch && r.grounded { tint = Color::srgba(1.0, 1.0, 1.0, 0.6); "switch".into() }
                else { String::new() }
            }
            HudItem::Big => {
                if !playing { String::new() } else {
                    match race.0.state {
                        RaceState::Countdown => if race.0.intro { String::new() } else if race.0.countdown > 0.4 { format!("{}", race.0.countdown.ceil() as i32) } else { game.text.go() },
                        RaceState::Running if race.0.time < 0.8 => game.text.go(),
                        RaceState::Finished if game.event == Event::ShowOff => game.text.time_up(),
                        RaceState::Finished => if race.0.post == 2 { String::new() } else { game.text.finish() },
                        _ => String::new(),
                    }
                }
            }
            HudItem::Fps => format!("{:.0} fps   slowest frame {:.0} ms{}", fps.0, smooth.worst_ms, if riding { "" } else { "   free camera" }),
            HudItem::Panel => match game.screen {
                Screen::Menu => {
                    let key = list.dirs.get(list.current).and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let best = {
                        let mut parts = Vec::new();
                        let (time, score) = career.best(&key);
                        if let Some(t) = time { parts.push(format!("{}: {}", game.text.race_record(), clock(t))); }
                        if score > 0 { parts.push(game.text.best_score(score)); }
                        if let Some(m) = career.medal(Event::Race, &key) { parts.push(format!("{} {}", game.text.event_race(), game.text.medal_lower(m))); }
                        if let Some(m) = career.medal(Event::ShowOff, &key) { parts.push(format!("{} {}", game.text.event_showoff(), game.text.medal_lower(m))); }
                        parts.join("   ")
                    };
                    let st = r.stats;
                    // the screen on top of the game's flow (row G9u2): its title and items in the game's strings
                    let f = &game.flow;
                    let rider = f.choices.rider[(f.player().max(0) as usize).min(1)] as usize;
                    let label = |it: &tricky_game::fe_flow::Item| match it.label {
                        tricky_game::fe_flow::Label::Text(id) => game.text.get_or_hex(id),
                        tricky_game::fe_flow::Label::Course(c) => {
                            let fb = tricky_game::courses::COURSES.iter().find(|x| x.number == c as u32).map_or("course", |x| x.name);
                            game.text.course_name(c as u32, fb)
                        }
                        tricky_game::fe_flow::Label::Rider(r) => crate::trickdata::RIDERS[(r as usize).min(11)].name.to_string(),
                        tricky_game::fe_flow::Label::Outfit(k) => crate::trickdata::OUTFIT_NAMES[rider.min(11)][(k as usize).min(6)].to_string(),
                        tricky_game::fe_flow::Label::Board(k) => crate::trickdata::BOARDS[rider.min(11)][(k as usize).min(11)].name.to_string(),
                    };
                    let mut menu = match tricky_game::fe_flow::title_text(f.screen(), f.player()) { Some(t) => game.text.get_or_hex(t), None => "S S X   T R I C K Y".to_string() };
                    menu += "\n\n";
                    for (k, it) in f.items().iter().enumerate() {
                        let shut = match it.label {
                            _ if f.enabled(it) => String::new(),
                            tricky_game::fe_flow::Label::Board(k) => game.text.locked_board_hint(k as usize)
                                .map(|h| format!("  ({h})"))
                                .unwrap_or_else(|| format!("  ({})", game.text.locked())),
                            tricky_game::fe_flow::Label::Outfit(k) => game.text.locked_outfit_hint(k as usize)
                                .map(|h| format!("  ({h})"))
                                .unwrap_or_else(|| format!("  ({})", game.text.locked())),
                            _ => format!("  ({})", game.text.locked()),
                        };
                        menu += &if k == f.cursor() { format!(">  {}{shut}  <\n", label(it)) } else { format!("{}{shut}\n", label(it)) };
                    }
                    let [l_edging, l_speed, l_stability, l_tricks] = game.text.stat_labels();
                    let status = if game.master { game.text.status_name(240) } else { format!("{} ({}/240)", game.text.status_name(game.points), game.points) };
                    format!("{menu}\n{l_edging} {:.0}  {l_speed} {:.0}  {l_stability} {:.0}  {l_tricks} {:.0}\n{best}\n{} {}\n{}\n\nUp / Down, Enter    Esc    M: {status}",
                        st.edging * 100.0, st.speed * 100.0, st.stability * 100.0, st.tricks * 100.0, game.text.points_label(), career.points(), book.summary(&career.0, &me, &game.text))
                }
                Screen::Playing => tut_panel.clone().unwrap_or_default(),
                Screen::Paused => {
                    let row = |i: usize, s: String| if game.pause_cursor == i { format!(">  {s}  <") } else { s };
                    format!("{}\n\n{}\n{}\n{}", game.text.pause_title(), row(0, game.text.pause_continue()), row(1, game.text.pause_restart()), row(2, game.text.pause_quit()))
                }
                Screen::Results => match game.event {
                    Event::Race => {
                        let mut s = format!("{track}  -  {}\n\n", game.text.race_round_title(game.round));
                        let dnf = game.text.dnf();
                        for (i, (name, t, you)) in game.table.iter().enumerate() {
                            s += &format!("{}   {}{}   {}\n", game.text.ordinal(i), name, if *you { " *" } else { "" }, t.map(clock).unwrap_or_else(|| dnf.clone()));
                        }
                        let last = game.round + 1 >= ROUND_COUNT;
                        let unlock_lines = game.text.format_unlocks(&roster.circuit, &career.0, true);
                        let unlocks = if unlock_lines.is_empty() {
                            String::new()
                        } else {
                            format!("\n\n{}\n{}", game.text.unlocked_header(&me), unlock_lines.join("\n"))
                        };
                        s += &match (game.place < 3, last) {
                            (true, true) => format!("\n{} {}{unlocks}\n\nEnter: {}", game.text.medal_caps(game.place), game.text.medal_word(), game.text.opt_continue()),
                            (true, false) => format!("\n{}{unlocks}\n\nEnter: {}    Esc: {}", game.text.race_qualified(game.round), game.text.opt_continue(), game.text.opt_quit()),
                            (false, _) => format!("\n{}{unlocks}\n\nEnter: {}    Esc: {}", game.text.race_eliminated(), game.text.opt_restart(), game.text.opt_quit()),
                        };
                        s
                    }
                    Event::ShowOff => {
                        let sh = showoff(&track_key(&list)).0;
                        let medal = match tricky_game::courses::medal(r.score as i32, race.0.course_no) {
                            m @ 0..=2 => Some(m as usize),
                            _ => None,
                        };
                        let verdict = medal
                            .map(|m| format!("{} {}", game.text.medal_caps(m), game.text.medal_word()))
                            .unwrap_or_else(|| game.text.won_no_medal());
                        let unlock_lines = game.text.format_unlocks(&roster.circuit, &career.0, false);
                        let unlocks = if unlock_lines.is_empty() {
                            String::new()
                        } else {
                            format!("\n\n{}\n{}", game.text.unlocked_header(&me), unlock_lines.join("\n"))
                        };
                        format!("{track}  -  {}\n\n{me}\n{} {}\n{} {}\n\n{verdict}{unlocks}\n\n{} {}   {} {}   {} {}\n\nEnter: {}    Esc: {}",
                            game.text.showoff_results_title(), game.text.score_label(), r.score, game.text.time_label(), clock(race.0.time),
                            game.text.medal_lower(0), sh[0], game.text.medal_lower(1), sh[1], game.text.medal_lower(2), sh[2],
                            game.text.opt_restart(), game.text.opt_quit())
                    }
                    Event::FreeRide | Event::Tutorial => String::new(),
                },
            },
        };
        if text.0 != new { text.0 = new; }
        if color.0 != tint { color.0 = tint; }
    }
}
