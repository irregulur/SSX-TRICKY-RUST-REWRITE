//! Sound. Plays the game's own effects and music if they have been extracted into an `audio`
//! folder next to `levels` (see the README); silent otherwise.

use crate::props::Kind;
use crate::rider::RaceState;
use crate::{ui, LevelRes, Mode, Props, RaceRes, RiderRes};
use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;
use std::collections::HashMap;

// STANDIN: effect samples picked from the banks by ear (audio/<name>.wav, README "Sound and snow"), and when to play them, for the
// game's own sound programs where boardsound.rs and worldsound.rs have none yet (countdown and menu_move play the
// game's own programs instead when the board sounds are loaded: `game_sfx`)
const SHOTS: [&str; 10] = ["land", "jump", "rail_on", "crash", "menu_move", "countdown", "pickup", "tricky", "boost", "reset"];

#[derive(Component, Clone, Copy, PartialEq)]
pub enum Loop { Ride, Air, Grind, Slide, Crowd, Music(usize) }

#[derive(Resource, Default)]
pub struct Sounds { shots: HashMap<&'static str, Handle<AudioSource>>, pub music: bool, pub effects: bool, songs: usize, pub dir: std::path::PathBuf }

pub fn setup_sound(mut commands: Commands, level: Res<LevelRes>, mut assets: ResMut<Assets<AudioSource>>) {
    // `audio` sits next to `levels`; look from the path as given and from where it really is
    let audio_of = |p: &std::path::Path| p.parent().and_then(|p| p.parent()).map(|p| p.join("audio"));
    let given = std::path::absolute(&level.0.dir).unwrap_or(level.0.dir.clone());
    let real = std::fs::canonicalize(&level.0.dir).unwrap_or(given.clone());
    let dir = [audio_of(&given), audio_of(&real)].into_iter().flatten().find(|d| d.is_dir()).unwrap_or_default();
    let mut load = |name: &str| -> Option<Handle<AudioSource>> {
        let bytes = std::fs::read(dir.join(name)).ok()?;
        Some(assets.add(AudioSource { bytes: bytes.into() }))
    };
    let mut sounds = Sounds { music: true, effects: true, ..default() };
    for n in SHOTS { if let Some(h) = load(&format!("{n}.wav")) { sounds.shots.insert(n, h); } }
    let mut loops = 0;
    for (kind, file) in [(Loop::Ride, "ride.wav"), (Loop::Air, "air.wav"), (Loop::Grind, "grind.wav"), (Loop::Slide, "slide.wav"), (Loop::Crowd, "crowd.wav")] {
        if let Some(h) = load(file) {
            commands.spawn((AudioPlayer::new(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: crate::ui::snd_volume(0.0), ..default() }, kind));
            loops += 1;
        }
    }
    println!("sound: {} effects and {} loops from {}", sounds.shots.len(), loops, dir.display());
    sounds.dir = dir;
    commands.insert_resource(sounds);
}

/// Each course has its own songs, kept once each in `audio/music/<song>.ogg`.
pub fn course_music(
    mut commands: Commands, list: Res<crate::LevelList>, mut sounds: ResMut<Sounds>, mut assets: ResMut<Assets<AudioSource>>,
    old: Query<(Entity, &Loop)>, mut current: Local<Option<usize>>,
) {
    if *current == Some(list.current) { return; }
    *current = Some(list.current);
    for (e, kind) in &old { if matches!(kind, Loop::Music(_)) { commands.entity(e).despawn(); } }
    let name = list.dirs.get(list.current).and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    // the songs DATA/CONFIG/MUSICMAP.INF gives each course, by their file names on the disc: read as the game
    // reads them from the player's disc (row E5b), else the same lists written out below
    let songs: Vec<String> = disc_course_songs(&name).unwrap_or_else(|| course_songs(&name).iter().map(|s| s.to_string()).collect());

    sounds.songs = 0;
    let folder = sounds.dir.join("music");
    for song in songs {
        let Ok(bytes) = std::fs::read(folder.join(format!("{song}.ogg"))) else { continue };
        let h = assets.add(AudioSource { bytes: bytes.into() });
        commands.spawn((AudioPlayer::new(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: crate::ui::snd_volume(0.0), ..default() }, Loop::Music(sounds.songs)));
        sounds.songs += 1;
    }
    println!("music: {} songs from {}", sounds.songs, folder.display());
}


/// The songs the game's music configuration gives a course (row E5b): `MusicSys_Init`'s song table from
/// DATA/CONFIG/MUSIC.INF and `MusicSys_LoadMusicMap`'s choice from MUSICMAP.INF (`tricky_data::music`), read from the
/// player's disc (TRICKY_DISC), in the game's song order, by each song's Pathfinder file's name (PATHDATA without
/// `.mpf`, our audio files' names). The course's key is its archive name upper-cased (inferred for `Course_GetInfo`'s
/// string; the map's sections match it by prefix either way).
fn disc_course_songs(track: &str) -> Option<Vec<String>> {
    let p = std::env::var("TRICKY_DISC").ok()?;
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&p).ok()?);
    let music = files.load("data/config/music.inf").ok().flatten()?;
    let map = files.load("data/config/musicmap.inf").ok().flatten()?;
    let table = tricky_data::music::music_table(&music);
    let course = tricky_data::aip::big_name(track)?.to_ascii_uppercase();
    let (mask, _) = tricky_data::music::course_songs(&map, &table, course.as_bytes());
    let songs: Vec<String> = table.songs.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0)
        .filter_map(|(_, s)| s.path_data.as_ref()).map(|p| String::from_utf8_lossy(p).trim_end_matches(".mpf").to_string()).collect();
    (!songs.is_empty()).then_some(songs)
}

/// The songs DATA/CONFIG/MUSICMAP.INF gives each course, by their file names on the disc (written out, for when
/// there is no disc to read them from).
pub fn course_songs(track: &str) -> &'static [&'static str] {
    match track {
        "gari" => &["systemover", "smartbomb", "adamsrev"],
        "snowdream" => &["ginandsin", "shakemomma", "songfordot"],
        "elysium" => &["peaktime", "downtime", "superwoman"],
        "mesablanca" => &["topbomb", "hiphop", "bassinvader"],
        "merqury" => &["bburner", "reality", "slayboarder"],
        "megaplex" => &["reality", "hiphop", "downtime"],
        "aloha" => &["kingbeat", "songfordot", "adamsrev"],
        "alaska" => &["moveit", "smartbomb", "systemover"],
        "untracked" => &["finsym"],
        "pipedream" => &["bburner", "slayboarder"],
        "trick" => &["slaybreak"],
        _ => &["smartbomb"],
    }
}

/// The zbxsfx program the game plays for one of our moments (kind 0 through the sound system's vf at +0x6c,
/// `cBXAudio::PlayFESound` 0x20eaf0): `Audio_PlayCountdownBeep` 0x216930 (0x4e, each half second of
/// `cCountdownHandler::Update` 0x113600's count, and each of a show-off's last ten seconds from `cHUDOverlay::Update`
/// 0x1a1f18) and `Sfx_PlayMenuSelect` 0x2138f0 (0x70). GO (`Audio_OnRaceGo` 0x215288, the countdown's tail call) plays
/// no effect of its own: the music and the announcer; nothing plays a sound when the boost meter passes a third (the
/// thirds are read only by the speed caps, the HUD, the streaks and `Sfx_UpdateBoost`'s start sound), so neither has
/// a shot (row X6g). The rest of `SHOTS` have no call found yet and stay on their stand-ins.
///
/// The pause menu's: opening it, `Audio_PlayPauseSound` 0x215458 (0x7e, after `Audio_PauseAll` 0x2153f8 in
/// `PauseMenu_PushPage` 0x1ac410); a move, `Audio_PlayMenuMoveSound` 0x213d60 (0x70); back,
/// `Audio_PlayMenuBackSound` 0x213f88 and select, `Sfx_PlayMenuSelect` 0x2138f0: the same 0x70, bent (the record's
/// byte 1, `SND_PlayBankSound` 0x2d1718's bend: [`game_bend`]).
pub fn game_sfx(name: &str) -> Option<u32> {
    match name {
        "countdown" => Some(0x4e),
        "menu_move" | "menu_back" | "menu_select" => Some(0x70),
        "pause" => Some(0x7e),
        _ => None,
    }
}

/// The bend (64 none) the record gives a [`game_sfx`]: 0x18 back, 0x5c select.
pub fn game_bend(name: &str) -> f32 {
    match name {
        "menu_back" => 24.0,
        "menu_select" => 92.0,
        _ => 64.0,
    }
}

#[derive(Default)]
pub struct Prev { on_snow: bool, air: f32, crashed: bool, rail: bool, uber: bool, gone: usize, cursor: usize, screen: Option<ui::Screen>, count: i32, master: bool, song: usize, boosting: bool, respawns: u32, pause: usize }

pub fn sound(
    time: Res<Time>, keys: Res<ButtonInput<KeyCode>>, rider: Res<RiderRes>, race: Res<RaceRes>, mut game: ResMut<ui::Game>, props: Res<Props>, mode: Res<Mode>,
    mut sounds: ResMut<Sounds>, mut sinks: Query<(&Loop, &mut AudioSink)>, mut commands: Commands, mut prev: Local<Prev>,
    (board, world, course, pf): (Res<crate::boardsound::BoardSounds>, Res<crate::worldsound::WorldSounds>, Res<crate::coursemusic::CourseMusic>, Res<crate::pathmusic::PathMusic>),
    (mut hud, mut monitor): (ResMut<crate::gamehud::GameHud>, ResMut<crate::panned::Monitor>),
) {
    // with the game's own board sounds the stand-ins for them stay quiet
    let original = board.on;
    if keys.just_pressed(KeyCode::KeyM) { sounds.music = !sounds.music; }
    if keys.just_pressed(KeyCode::KeyN) { sounds.effects = !sounds.effects; }
    let r = &rider.0;
    let riding = *mode == Mode::Ride && !matches!(game.screen, ui::Screen::Menu | ui::Screen::Paused) && sounds.effects;
    let speed = r.vel.length();
    let fast = (speed / 28.0).min(1.0);
    let on_snow = r.grounded && r.rail.is_none();
    let in_air = !r.grounded && r.rail.is_none();
    let near_crowd = game.screen != ui::Screen::Playing || race.0.state != RaceState::Running || race.0.progress() < 0.04 || race.0.progress() > 0.94;
    // a big air ducks the music and brings up the wind (the original's music factor:
    // clamp(1 - 0.437 T, 16/127, 1), T the seconds into the big part of the air)
    let big = if in_air && r.crashed <= 0.0 { (prev.air - 1.0).max(0.0) } else { 0.0 };
    let duck = (1.0 - 0.437 * big).clamp(16.0 / 127.0, 1.0);
    for (kind, mut sink) in &mut sinks {
        let (vol, pitch) = match kind {
            Loop::Ride | Loop::Air | Loop::Grind | Loop::Slide if original => (0.0, 1.0),
            Loop::Ride if riding && on_snow && r.crashed <= 0.0 => {
                let carve = r.input.steer.abs() * 0.3 * (speed / 10.0).min(1.0) + if r.input.brake { 0.3 * (speed / 6.0).min(1.0) } else { 0.0 };
                ((fast * 0.45 + carve).min(0.9), 0.75 + 0.5 * fast - 0.1 * r.input.steer.abs())
            }
            Loop::Air if riding && in_air => ((0.12 + 0.25 * fast) * (2.0 - duck), 0.8 + 0.4 * fast),
            Loop::Grind if riding && r.rail.is_some() => (0.55, 0.8 + 0.4 * fast),
            Loop::Slide if riding && on_snow && r.crashed <= 0.0 && r.input.brake => (0.55 * (speed / 8.0).min(1.0), 0.85 + 0.3 * fast),
            Loop::Crowd if sounds.effects && *mode == Mode::Ride && near_crowd && !world.on => (if game.screen == ui::Screen::Menu { 0.18 } else { 0.4 }, 1.0),
            Loop::Music(i) if sounds.music && *i == prev.song % sounds.songs.max(1) && !course.holding && !pf.active => (if game.screen == ui::Screen::Menu { 0.5 } else { 0.4 * duck }, 1.0),
            _ => (0.0, 1.0),
        };
        // ease towards the level wanted so nothing clicks on or off
        let now = sink.volume().to_linear();
        let k = 1.0 - (-12.0 * time.delta_secs()).exp();
        sink.set_volume(Volume::Linear(now + (crate::ui::snd_gain(vol) - now) * k));
        if !matches!(kind, Loop::Music(_) | Loop::Crowd) { sink.set_speed(pitch); }
    }

    // one-off sounds, from what changed since the last frame
    let mut play_at = |name: &str, vol: f32, speed: f32| {
        if !sounds.effects { return; }
        if original && matches!(name, "land" | "jump" | "rail_on" | "crash" | "pickup" | "boost" | "reset" | "tricky") { return; }
        // the game's own sound for it where its call is known (row X6e): zbxsfx's program, through the board sounds
        // (from the disc or audio/bnk), at the program's own level and pitch
        let game = game_sfx(name).map(|id| format!("sfx_{id}")).and_then(|n| board.get(&n).map(|h| (h, board.level(&n), board.pitch(&n, game_bend(name)))));
        if let Some((h, level, pitch)) = game {
            // through the queue: `SndSys_PlayPending` 0x20c948 takes it an instance of the bank monitor (row X6h7)
            let e = commands.spawn((AudioPlayer::new(h), PlaybackSettings { mode: PlaybackMode::Despawn, volume: crate::ui::snd_volume(level), speed: pitch, ..default() })).id();
            monitor.add_shot(e, &mut commands);
        } else if let Some(h) = sounds.shots.get(if game_sfx(name) == Some(0x7e) || game_sfx(name) == Some(0x70) { "menu_move" } else { name }) {
            commands.spawn((AudioPlayer::new(h.clone()), PlaybackSettings { mode: PlaybackMode::Despawn, volume: crate::ui::snd_volume(vol), speed, ..default() }));
        }
    };
    // the show-off's last ten seconds (`cHUDOverlay::Update` 0x1a1f18 → `Audio_PlayCountdownBeep` 0x216930)
    for _ in 0..std::mem::take(&mut hud.beeps) { play_at("countdown", 0.9, 1.0); }
    let gone = props.0.iter().filter(|p| p.hidden && matches!(p.kind, Kind::Touch { .. })).count();
    if game.screen != ui::Screen::Menu && *mode == Mode::Ride {
        if on_snow && !prev.on_snow && prev.air > 0.3 && r.crashed <= 0.0 { play_at("land", (0.4 + prev.air * 0.3).min(1.0), 1.0); }
        if !r.grounded && prev.on_snow && r.vel.y > 3.0 { play_at("jump", 0.7, 1.0); }
        if r.rail.is_some() && !prev.rail { play_at("rail_on", 0.8, 1.0); }
        if r.crashed > 0.0 && !prev.crashed { play_at("crash", 1.0, 1.0); }
        if r.uber_ready() && !prev.uber { play_at("tricky", 0.9, 1.0); }
        if gone > prev.gone {
            // a pane or fence broken: the game has no sound of its own for it (`cCrackedNode`'s `Update` 0x1455a0,
            // `Finish` 0x1456c0, `Kill` 0x145740, `ApplyImpact` 0x145808 call none): the object's hit sound
            // (`Sfx_InstanceCollision` 0x216c50, `worldsound.rs`) and its event script's SoundPlay (op 8) carry it (row X6i)
            let glass = props.0.iter().any(|p| p.hidden && matches!(&p.kind, Kind::Touch { pieces, .. } if !pieces.is_empty()) && (p.home.0 - r.pos).length() < 12.0);
            if !glass { play_at("pickup", 0.8, 1.0); }
        }
        // the countdown beeps every half second, four times (0.5, 1.0, 1.5, 2.0 s), and GO comes at 2.5 s
        let count = if race.0.state == RaceState::Countdown { (race.0.countdown * 2.0).ceil() as i32 } else { 0 };
        // the boost sound goes with how full the meter is
        if r.boosting && !prev.boosting { play_at("boost", 0.6 + 0.1 * r.boost_level(), 0.9 + 0.1 * r.boost_level()); }
        if r.respawns > prev.respawns && prev.screen == Some(game.screen) && race.0.state == RaceState::Running { play_at("reset", 0.8, 1.0); }
        if count != prev.count && game.screen == ui::Screen::Playing && (1..=4).contains(&count) { play_at("countdown", 0.9, 1.0); }
        prev.count = count;
    }
    if game.cursor + game.row * 10 + game.board * 100 != prev.cursor || game.master != prev.master { play_at("menu_move", 0.7, 1.0); }
    // the pause menu's own sounds (`game_sfx`): opening it, a move, and the button that leaves it
    let into_pause = prev.screen == Some(ui::Screen::Playing) && game.screen == ui::Screen::Paused;
    let out_of_pause = prev.screen == Some(ui::Screen::Paused) && game.screen != ui::Screen::Paused;
    if prev.screen.is_some() && prev.screen != Some(game.screen) && !into_pause && !out_of_pause { play_at("menu_move", 0.9, 1.0); }
    if into_pause { play_at("pause", 0.9, 1.0); }
    if game.screen == ui::Screen::Paused && prev.screen == Some(ui::Screen::Paused) && game.pause_cursor != prev.pause { play_at("menu_move", 0.7, 1.0); }
    match game.pause_left.take() {
        Some(ui::PauseButton::Back) => play_at("menu_back", 0.9, 1.0),
        Some(ui::PauseButton::Select) => play_at("menu_select", 0.9, 1.0),
        None => {}
    }
    // each new run moves on to the course's next song
    let song = prev.song + (prev.screen == Some(ui::Screen::Menu) && game.screen == ui::Screen::Playing) as usize;
    prev.air = if r.grounded || r.rail.is_some() { 0.0 } else { prev.air + time.delta_secs() };
    *prev = Prev { on_snow, air: prev.air, crashed: r.crashed > 0.0, rail: r.rail.is_some(), uber: r.uber_ready(), gone, cursor: game.cursor + game.row * 10 + game.board * 100, screen: Some(game.screen), count: prev.count, master: game.master, song, boosting: r.boosting, respawns: r.respawns, pause: game.pause_cursor };
}
