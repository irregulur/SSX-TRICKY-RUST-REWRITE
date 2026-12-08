# Sound and music: how the original works

Part of the port notes (index: [README.md](README.md)); units and wording as described there.

## Sound and music (`Audio_*`, `Music_*`, `gMusicSys` 0x343150, the one `cMusicSys`)

- Countdown beeps at 0.5, 1.0, 1.5, 2.0 s; no GO sound of its own (the song is unpaused at GO, `Audio_OnRaceGo`).
- Songs: musicmap.inf enables up to 4 songs per course; at race start the song is advanced rand(0..21) times
  through the enabled ones; the pause menu's Music Selection steps through them. Songs loop.
- Music events: 0 song start, 10 finish on the last lap (once), shortcut music zones 1/3/5 on entry, 2/4/6 on
  leaving (after 1 s). Pause sets the music rate to 0.
- Big air (air time > 1.5 s): music × clamp(1 − 0.437·T, 16/127, 1) with the wind brought up; a big-air loop
  phrase plays on the next beat. "It's Tricky" is the last big-air phrase, played when the meter fills with the
  uber timer at 0 (plus the announcer's "It's Tricky" while ubers < 6); it plays at least 16 beats and stops when
  the uber timer runs out.
- Ambient zones: trigger 0xE tunnel loop, 0x17 river loop (volume 35), 2 s fade out. Crowd reacts to landings and
  wipe-outs in tiers by score (≤ 0 calm, < 0.25, < 0.65, else top); full cheer at the finish.

## Rider sounds (`Audio_SurfaceGroup`, `BoardIn_*`, `Voice_Update3D`, DATA/CONFIG/SNOW.INF)

- Surface groups: 0 PACK (1, 15–17, default), 1 POWDER (0, 3, 4), 2 LOOSE (2), 3 ICE (5, 6), 4 METAL (13),
  5 WOOD (12), 6 RAIL, 7 ROCK (9–11), 8 GLASS (14), 9 CHUTE (18, 19). zboard.bnk program = group·8 + slot:
  1 landing, 2 takeoff, 3 carve loop, 4 glide loop, 5 AI landing, 6 AI glide; program 0 the slow scrape.
- SNOW.INF programs (accumulator + stack: Load, Map n → x·127/n clamped, Square, Sqrt, Add/Sub/Mul/Div,
  Bound, Push/Pop, SAdd..., AssignVol, AssignBend) per section and GLIDE / AIGLIDE / CARVE, on LOAD = |v·fwd|,
  SLIP = forward drag deceleration, DIG = |steer|·127, LEAN = LOAD/4 + 2·SLIP, BEND = LEAN + LOAD (cm/s).
- Compiled exactly (row E5b2, `tricky_data::snowsfx`, checked: `tricky-game/tests/ini.rs`): `Sfx_LoadSurfaceConfig`
  0x210c38 calls `Sfx_LoadBoardConfig` 0x21a7c8 for each of PACK, POWDER, LOOSE, ICE, METAL, WOOD, RAIL, ROCK, GLASS,
  CHUTE × GLIDE, AIGLIDE, CARVE (table +0x745c + surface·0x50 + mode·0x320: the program pointer, its length at +0x44):
  from the top, `IniReader_FindSection`(surface) then (mode), so a run of empty surface headers shares the modes after
  it (PACK, ICE, CHUTE, ROCK, METAL share one set; POWDER, LOOSE another; WOOD, RAIL, GLASS another). Bytes: LOAD 0 +
  input (SLIP 0, DIG 1, LEAN 2, BOARD 3, BEND 4; another word: the 0 alone, and the next byte is then the input),
  LOADCONST 1, MAP 2, SQUARE 3, SQRT 4, LOG 5, ADD 6, SUB 7, MUL 8, DIV 9 (operands: `sscanf` "%d" words, 4 bytes
  little-endian), NEG 10, ABS 11, BOUND 12 lo hi, PUSH 13, POP 14, SADD 15, SSUB 16, SMUL 17, SDIV 18, ASSIGNVOL 19,
  ASSIGNBEND 20; unknown words skipped; 0x7f ends. The interpreter is `FUN_0021ae90` (state words: program ptr, stack at [1..], pc [0x11], sp [0x12], acc [0x13];
  LOAD n calls 0x21a6a8, 0x21a6f0, 0x21a710, 0x21a740, 0x21a788 on the sound object); ported as
  `sfxcalc::run_snow_program`, runner-checked (tests/sfxprog.rs).
- Scrape: vol curve (10,0)(60,127)(200,100)(300,0), bend (10,0)(30,30)(500,80)(900,127) of LOAD. Takeoff vol
  clamp(LOAD·127/1000, 64, 127); landing vol by impact (100,22)(300,60)(800,100)(1200,127); crash zbxsfx 48–50
  (64 in powder) by impact (100,80)(800,90)(1200,105)(1600,127), slide loop 51.
- zbxsfx: 32 wind (big air only; gain = 1 − music duck), 0x77 grab, 0x78/0x79/0x7a boost by meter, 0x6c boost
  empty, 0x72 trick boost, 0x73 speed boost, 0x74/0x75/0x76 multipliers, 0x7b reset, 0x6b uber ready, 90/91
  rider bump, 0x31 wall. 3D: vol × ((R − max(d − 0.5, 0))/R)², R 40 m (human loops), 50 m (AI glide), 30 m
  one-shots. BNK: 'BNKl', u16 version, u16 program count, offsets from byte 20 (0 = none).

## Sound banks (EA BNKl; `SND_ParsePTLayer` 0x2d5410, `SNDVoice_CalcPitchMult` 0x2d5288)

- 'BNKl', u16 version 5, u16 program slots, u32 header size, u32, u32 data size; slot i at 20 + 4i holds an
  offset relative to the slot itself (0 = empty). A program: "PT" u16 5, tags (u8 tag, u8 length, big-endian
  value; FC pad, FD sample header, FE next layer, FF end). 07 root note [60], 0A bend range semitones [0],
  0C pan [64], 0E volume [127], 0F volume random, 10 detune cents, 11 random pitch cents, 1D/1E tremolo,
  20/21/22 vibrato table, length, depth cents; sample: 84 rate, 85 samples, 86 loop start, 87 loop end
  (inclusive), 88 data offset, A0 codec (5 VAG, 9 signed 8-bit PCM after a 16-byte header).
- Pitch: cents = detune − (root − note)·100 + (bend − 64)·range·100/64 (note 60), ratio 2^(cents/1200); bend
  does nothing without a range. Volume: (vol ± rand)·velocity/127 × request × envelope / 127³. Loops play to
  the loop end once, then loop start..end.

## Level sounds (DATA/AUDIO/AUDIO.BIG, DATA/CONFIG/BANKS.INF)

- BANKS.INF per course: MAIN zbxsfx, BOARD zboard, TRICKY tricky (trickyut on Untracked), BANK = the course bank (garibaldi1, snowdream1, elysium1, mesabanca1, merqurycity1, megaplex1, iceberg, alaska1, untracked1, pipedream1, tricktutorial), CROWD Crowd.bnk, and a list of SWAP banks (one-sample loops: River, Snowcat, Truckidle, birds, cowbells ...). All live inside AUDIO.BIG.
- A world sound id picks the bank (`SoundId_ToBankProgram` 0x22d8a8): 0x4f-0x60, 0x67-0x93, 0x9f-0xb2, 0xb7-0xb9 a swap bank (program 0, loaded into slot 6; only one swap bank at a time); 0x61-0x63 crowd programs 0-2; 0x66 a random chant (C_*.bnk); the rest a program of the course bank from a table.
- Ambient emitters (`WorldEmitter_GatherForListener` 0x22b370, `WorldEmitter_Update` 0x22bf60): each instance with IncludeSound has ExternalSounds records; type 0 is a sphere at Location + (U2,U3,U4), radius U5, volume curve U6 of x = d/radius: 0 `1-x^2`, 1 `1-x/(1.5-0.5x)`, 2 `1-x`, 3 `(1-x)/(1+0.5x)`, 4 `(1-x)^2`, 5 flat to 0.7 then linear. No other distance loss; dropped emitters fade in 0.25 s; at most 40.
- Knocks (`Sfx_InstanceCollision` 0x216c50): the instance's CollisonSound id; volume by rider speed (cm/s) 200 -> 33, 400 -> 70, 550 -> 100, 800 -> 127, times ((30 - max(d - 0.5, 0)) / 30)^2 with d metres from the camera.
- Script SoundPlay (op 8, `Sfx_ScriptSoundPlay` 0x2165c8): a program of the course bank played once at the target instance (the fireworks: program 82).
  Row X6f (irregulur/lynx, 2026-12-06), proven: op 8's p2 goes straight to the queue as its id with kind 2 (the queue's
  +0xa40 is the bank slot, BANKS.INF slot 2 the course `BANK`), so it is a program number, not a world sound id
  (no `SoundId_ToBankProgram`); the place is the object's +0x30; `SndSys_SetPendingVolume`(31, -1) gives cull and
  fall-off distance 31 m; nothing is queued while the object's sound still is (0x2154e0); on course 4 (Merqury City:
  0x32de88 is the course, not the game mode, 0x32de8c) program 0x7a takes the audio system's special play instead
  (row X6h: its vf +0x6c (2, 0x7a), the front-end play, from no place, then `SndSys_QueueSounds`; the app plays the
  program at its own level, unplaced, and does not mark the object as sounding, as the queue is bypassed). Port, with `TRICKY_DISC`: `CellHost`'s `ScriptEvent::ScriptSound` →
  `WorldAnim::sounds` → `world_sound` plays `WorldSounds::bank_wav(program)` at `inst_pos[object]` (the course `.pbd`'s
  instance +0x30), one at a time per object (`ScriptShot`). Garibaldi's start (instances 768..815) asks program 82
  (garibaldi1_82). Its fall-off (row X6h2, proven): `BankMonitor_AddInstance` 0x20bd68 copies the
  pending fall-off and cull (both 31) to the instance's +0x88 and +0x8c, and `BankInstance_UpdatePositional` 0x20b700
  scales it by `SndVoice_DistanceVolume` 0x20aab8 (full within 0.5 m, then ((far − d)/far)², none at 31 m; 30 m when
  +0x88 is 0); `worldsound.rs`'s `falloff_over` runs the ported one, each tick from where the listener is (row X6h3: the
  `Placed` one-shots, knocks at 30 m, script sounds at 31 m), with `SndVoice_DopplerPitch` 0x20ab48's pitch of
  the distance closed (row X6h4).
- **Pan and the cull of placed sounds (row X6h5).** Proven: `BankInstance_UpdatePositional` 0x20b700 runs
  `BankInstance_CullByDistance` 0x20b688 first: with a cull distance (+0x8c, not 0), a playing instance (+8) past it
  is stopped (`SndVoice_Stop` 0x20b0b8, a fade over 25) and one not playing is started again from its beginning
  (`BankInstance_Start` 0x20b158) once within it; the distance (+0x5c) is kept either way. A playing one gets its
  pan: `BankInstance_SetPan` 0x20ac50 sends `ListenerLocate`'s angle (atan2(x, z) of the place in the view, 0x10000
  to a turn; 0 with the career's sound mode mono) only when it moved more than 0x1ff from the last sent (+0xac,
  0xffff after `BankInstance_Reset`); `SndHandle_SetPan` 0x2d3480 puts the voice's angle (+0x1c) at the program's
  pan (+0x4a, `Snd_MidiPanToPan` 0x2d6910 of the layer's pan byte) + it, and `SndVoice_UpdatePan` 0x2dd560 (one
  channel) takes `SND_GetPanLevels` 0x2d68a8 of it from the table `SND_BuildPanTable` 0x2d6618 made: with the
  library's defaults (`SND_SetDefaultConfig` 0x2dad58: speaker mode 2, the speakers at 0x4000 and 0xc000), all of
  it on the speaker the angle sits on, 95/127 on both straight ahead or behind (`Snd_PanCurve` of half).
  `tricky_game::libsnd_alloc::stereo_pan_levels` builds that table with the ported functions. Channel 0 (0x4000)
  is the right: `ListenerLocate`'s +x is the camera's right, MIDI pan 0 (hard left) is 0xc000 in the
  `Snd_MidiPanToPan` table, and `SndVoice_UpdateVolume` 0x2dc8e8 writes a hardware voice's channel 1 then channel 0
  (+0x16, +0x17: the SPU2's left then right, inferred). Port: Bevy's `AudioSink` has no pan, so `src/panned.rs`'s
  `PannedSound` (our source, one asset per play) plays the sample with two levels `panned::Pan::set` changes as the
  game would. `worldsound.rs`'s `Placed` one-shots now take distance and angle from `sfxcalc::listener_locate` on
  `boardsound::listener_view` (the camera's place only without a view), pan each tick, and the script sounds (cull
  31; knocks have none) stop past 31 m and start again within it; `boardsound.rs`'s loops pan the same way (their
  cull already silenced them). `TRICKY_WORLDSOUNDLOG=1` prints the pans sent and the culls; in a 60 s Elysium
  autoplay 109 pans and 3 culls. (The stand-ins left here went with row X6h6, below.)
- **The bank monitor's instances, the fade at a cull and each layer's pan (row X6h6).** Proven: `SndVoice_Stop`
  0x20b0b8 runs once per stop (+0x54) and asks `SndHandle_Fade` 0x2d3048 (handle, 25, −1): each voice's volume
  (+0x38, 16.16) steps by (−1·0x10000 − now) / 25 per `SND_Tick` 0x2d0698 (100 Hz) and the voice stops once it is
  below 0 (25 ticks from 100 or 127, fewer from low volumes). While +0x54 is set `BankInstance_UpdatePositional`
  sends no volume, and clears +8, +4 and +0x54 once `SndVoice_IsDone`. An instance stays the monitor's after its
  voice ends: `BankMonitor_FindFreeInstance` 0x20bce8 (n = 1) takes the first instance free or, through
  `BankInstance_IsFree` 0x20aa20, done and marked to be freed (+0x98, the queue's +0x7c: 1 for every queued sound,
  0 for the riders' loops). So a one-shot that ended still counts as playing (+8): carried past its cull it is
  "stopped" and started again from its beginning when the listener comes back, until a later sound takes its
  instance. `SndVoice_SetVolume` 0x20ae28 holds the volume to 0..127 and skips one within four of the last sent.
  `SND_ParsePTLayer` reads the layer's pan (tag 0x0c, out +0x11) and random pan (tag 0x0d, out +0x12);
  `SndVoice_PlayLayer` 0x2d59d8 moves the pan by `Snd_RandRange` of the range (held to 0..127) before it draws the
  random pitch, then `Snd_MidiPanToPan`; each layer is its own voice at its own pan. Disc scan: no program on the
  disc has a random pan; 41 have several layers, three of them with layers at different pans (zArcade 110 at 0 and
  127, merqurycity1 25 at 32/96 and 122 at 0/127). Port: `src/panned.rs`'s `Monitor` (64 instances, `Use::Loop` for
  `boardsound.rs`'s loops, `Use::Placed` for the rest), `spawn` (an instance entity `Placed` and its voice entity
  `Voice`), `update_placed` (`BankInstance_UpdatePositional`: cull, stop with fade, restart, Doppler, pan,
  fall-off, the "within four" rule) and `fade_voices` (the 25-tick fade at 100 Hz); a program's layers are parts of
  one `PannedSound`, each with its own levels (`worldsound::premix_parts`, `tricky_data::bnk::Layer::pan_rand`).
  The landing sound (row X6j) is a placed instance on its rider now, updated every frame. `TRICKY_WORLDSOUNDLOG=1`
  prints the culls with the volume the fade starts from (60 s autoplay: Garibaldi 1, Elysium 4, all from 0..3:
  the fall-off is all but silent at 31 m). Inferred: a voice started again takes its first volume whatever the old
  one was last sent. (The stand-ins left here went with row X6h7, below.)
- **The monitor's other users, the pitch drawn again, every layer of the landing sound (row X6h7).** Proven:
  `BankMonitor_AddInstance` 0x20bd68 is called from `SndSys_PlayPending` 0x20c948, `MidiSys_PlayPending` 0x222358
  and `cBXAudio` vf14 0x20e430; `SndSys_PlayPending` from every queued sound (menu sounds 0x2138f0..0x214650, the
  rider sounds `Sfx_*`, `Sfx_OnPlacingChange` 0x219a48, `WorldEmitter_Update` 0x22bf60, `CrowdBox_*`, the meter
  cues, ...). `WorldEmitter_Update` builds its queue entry inline with +0x7c = 1 (0x22c3f0), so an emitter's
  instance is freed once done like any queued sound's, and `WorldEmitter_Stop` 0x22c5a0 → `SndSys_StopBankSound`
  0x20c2a0 (`BankMonitor_Find` 0x20c200, then `j BankInstance_Reset` 0x20a9d8) frees it at once.
  `BankInstance_Reset` is also reached from `Sfx_PlayWipeoutSlide`, the glide and carve loops and
  `Crowd_StopCheer`. `BankInstance_Start` 0x20b158 plays the instance's program anew through `SND_PlayBankSound`
  0x2d1718 from the queue's default record, so `SndVoice_PlayLayer` 0x2d59d8 draws every layer's pan and pitch
  again, layer after layer (pan, then pitch). Board bank program 1 (the player's snow landing) has two layers with
  random pitches of 200 and 300 cents. Port: `panned::Use::Shot` (a sound heard from no place: its voice, done once
  gone, `watch_shots`), `Monitor::add_shot` (none free: the sound is stopped, as `AddInstance`'s `SndHandle_Stop`)
  and `release_shot` (`SndSys_StopBankSound`), used by `sound.rs`'s zbxsfx menu and HUD sounds, the placing and
  other `spawn_bank_play` sounds and their stops (`racespeech.rs`), and the world's emitters and Merqury's 0x7a
  (`worldsound.rs`); `panned::Pitch` (cents and random range, or with the play's pitch scale) drawn at each start
  and restart; each part of a `PannedSound` has its own pitch, resampled in the decoder; `racespeech::PlacedProg`
  plays all of a program's layers, looped when one loops. In 60 s autoplays (`TRICKY_WORLDSOUNDLOG=1`, which prints
  the instances held every 300 frames and `bank monitor: full`) Garibaldi holds 8–11, Elysium 8–17, Merqury 8–12,
  never full. (The rest went with row X6h8, below.)
- **The monitor's last users, the layers' own loops (row X6h8).** Proven: `MidiSys_PlayPending` 0x222358 calls
  `BankMonitor_AddInstance` with engine 2 (`addiu a3, zero, 2` at 0x222630) right after `SndMidi_Play`, its entries
  made with +0x7c = 1 like every `queue_begin`; `AddInstance` with none free stops a MIDI with `SndMidi_Stop` (a bank
  sound with `SndHandle_Stop`). `Audio_PlayBigAirWind` 0x20f630 (only from `Audio_BigAirMusicDuck` 0x21b828, a tail
  `j` at 0x21bbe4, when the duck starts) queues zbxsfx sound 0x20 with +0x7c = 0, so its instance is never freed
  when done and only `Audio_CancelMusicDuck` 0x20f8c0 (the duck's end) frees it. Port: `panned::Use::Voice`
  (engine, handle, done) with `Monitor::add_voice`, `release_voice` and `watch_voices`; `racespeech.rs` gives every
  crowd `PlayCheer` (engine 2) and `PlaySound` (engine 1) an instance, stops one that gets none
  (`CrowdHost::stop_voice`), frees one on `StopVoice`, and marks ended ones done each frame
  (`CrowdHost::voice_alive`: `SndMidi_Validate`, or for a bank sound the app does not play, until it is stopped).
  `boardsound.rs`: every one-shot (`play`), the boost and the wind take shots; the wind now starts when the duck
  starts and stops when it ends (it was a loop always on at volume 0). STANDIN left: the duck's start, end and level
  were still ours then (row X6h9 runs the game's). An SPU voice plays its
  sample from the start and then loops between the sample's loop points by itself, each layer's voice apart:
  `panned::Layer::loop_at` (frames of the part, moved to the first layer's rate by `worldsound::premix_layers`)
  and the decoder now plays decoded PCM, turning back at the loop's end, so a program of several layers loops each
  layer from its own loop points (the old premix looped whole). Seen: in a 60 s Garibaldi autoplay with
  `TRICKY_ORBIT=30,135,0` (a camera swinging 30 m out) two placed sounds were culled and `started again` at 30.9 m
  and 22.3 m; 60 s autoplays hold Garibaldi 9–15, Elysium 9–22 (the crowd's PlaySound/StopVoice included),
  Merqury 9–15, Megaplex 8–20, Aloha 10–18 instances, never full.
- **The game's big-air duck, the crowd boxes' bank sounds (row X6h9).** Proven: `Audio_BigAirMusicDuck` 0x21b828 is
  called once a frame from `Audio_InGameUpdate` 0x20ee58 (0x20ef14, its only caller). It reads the listened rider's
  +0x424 (1: in the air) and its flight prediction (`cAirPredict` +0x57b0, `air::Predict`): +0x57f4 the landing
  time predicted at the take-off, +0x57fc the time flown (`AirPredict_Tick` 0x123ec8 adds 1/60), +0x5800 the time
  left to the top; the course number 0x32de88 (7, Untracked: floor 0x32, else 0x10); `Replay_IsPlaying` 0x21bfd0;
  channels 1, 4 and 6 (`SndMgr_GetSlot` 0x211f38). It sets the song's volume (`Audio_SetSongVolume` 0x225428,
  song +0x10, which `Song_UpdateVolume` sends to the stream), the air loops' slot +0x389c and the wind's +0x38a0,
  starts the wind when the duck starts and cancels it (`Audio_CancelMusicDuck` 0x20f8c0: the wind stopped, +0x38a4
  and +0x38a0 cleared) when it ends. Port: `MusicHost::big_air_duck` runs `audio_sfx_check::audio_big_air_music_duck`
  on the host's memory (the rider's four words at a place of their own, `DuckRider`) and answers its calls, returning
  `Wind::Start`/`Stop`; `pathmusic.rs` runs it each frame of a race on the game's music system, before the frame
  that sends the song's volume (the app's own duck is now only the STANDIN without the disc), and `PathMusic::wind`
  gives `boardsound.rs` the wind's state and its slot (the wind's volume: the slot × the sound's level, no
  smoothing). Test: `tests/musichost.rs` `the_big_air_duck_starts_and_stops_the_wind`. The crowd boxes' bank sounds
  (`CrowdBox_StartSound` 0x21fc98 → `SndSys_PlayPending`, `Crowd.bnk` programs 0..2): their queue entry has +0x28
  the box's sound's place (box entry +0x10, which `CrowdBox_Update` 0x21efb0 moves to the volume-weighted average of
  its emitters each frame), +0x78 1, +0x7c 0, +0x40 the box's +0x17c (0: `WorldEmitter_Update` pushes its entry with
  0x2210e8's defaults), no cull or far distance; `CrowdBox_Update` re-levels a playing one through `BankMonitor_Find`
  (+0x64). Port: `CrowdHost` keeps a monitor record per bank voice (+0 engine, +4 voice, +0x64, +0x68 the place;
  `CrowdHost::bank_voice`), and `PlaySound` now carries the record's bend, note, velocity and pitch;
  `racespeech.rs` plays each as a placed sound (`panned::spawn`, `At::Place`, volume +0x64, fall-off over the
  default 30 m, no channel slot), follows its place and volume each frame (`Placed::follow`) and stops it on
  `StopVoice` with the box's fade (`Placed::stop`: `BankInstance_Stop` 0x20ba00, `(int)(fade · 100)` ticks; none
  restarts it). Inferred: the average's 0 / 0 when every emitter is at volume 0 gives the PS2 the largest float,
  not a NaN; the app takes such a place as far away. Seen: Elysium and Garibaldi start three bed sounds each at the
  start and stop or re-request them as the rider moves; the wind starts on take-offs predicted over 1.5 s and
  stops on landing.
- Course music BIGs (DATA/AUDIO/GARI.BIG etc., per INTROMUS.INF): EA-XA stereo 22050 Hz segments A1-A4, B1-B4, C1-C8, end; start A1, A[2-4], B twice, then random C segments; `end` at the finish.

## Music (Audio_RaceInit 0x2116d8, Audio_InGameUpdate 0x20ee58, Audio_OnRaceGo 0x215288)

- Menus: the `[Menu]` Pathfinder song of MUSIC.INF, sections switched by events 0-5. The jukebox (jukebox.big) is only the DVD-extras player.
- Race start (all modes but the trick lesson): a random enabled MUSICMAP.INF song (at most four per course) is loaded, given event 0 and the Pathfinder variable 80, and paused; the course BIG plays the intro (A1, A[2-4], B, B, then a random C whenever fewer than two are queued; Mesablanca, Untracked, Megaplex, Alaska in order 0..15 then C1-C8 looping). End of intro (pre-race stage 0x12, or skip): queue flushed, `end` queued. GO: course stream stopped, race song resumed from the start.
- During the race the Pathfinder variable is set every frame: with rivals 99 - (place*99)/(n-1) (place 0-based); alone, clamp(boost*1.5,0,1)*99. Events: race-line trigger types 1 -> 0, 9 -> 9, finish -> 10 (once, with the crowd cheer); shortcut zones 1/2/3 post 1/3/5 on entry, 2/4/6 one second after leaving.
- In-air layer: the song's LOOPDATA bank, one sample per beat (60000/BPM ms), phrases of BeatsPerPhrase (8) from bank program phrase*PhraseAlign(16)+beat; normal phrase rand%(PPB-1), in a shortcut zone PPB+rand%2, Tricky PPB-1. Silent unless big air; Tricky at UBERLEVEL 85%.
- Big-air duck (Audio_BigAirMusicDuck 0x21b828): after 1.5 s of air the song drops to clamp((1-(1-floor/127)*t*0.5)*127, floor, 127), floor 16 (Untracked 50); the wind comes up by the same amount.
- "It's Tricky" (Audio_TrickyTrigger 0x21c610, when the meter fills): speech plus the Tricky phrase from the next beat, twice through, ending with the uber timer.

## Announcer's race-end lines (`Speech_*`, F1c)

- Proven (read in Ghidra): `Speech_QueueResultLine` 0x231548 picks one of `Speech_QueuePlaceLine` 0x231800 (the
  human's placing as a bit, 1, 2, 4, 8, 0x10, or 0x20 for last; event 0x4008007, plus 0x4008009 in a career event of
  mode 2) and `Speech_QueueMedalLine` 0x231af8 (one entry only: `Circuit_GetMedal` as a bit, event 0x4008013). Both
  set race+0x7dcc bit 0 so they speak once, and skip while a replay plays. `Speech_RaceStatsMask` 0x2315e0 turns the
  rider's run into condition bits from per-course thresholds (course id 0x32de88; time fast/slow, two counts, and
  +0x66c = 0 or > 1). `Speech_QueueUnlockLines` 0x232330 (from `cUnlockedOverlay::Reset` 0x1b5ef8) posts 0x4008015,
  then one 0x400800d per unlocked item (list at 0x3353f8, entries of 12 bytes; item kinds 0..8, 0xb mapped to bits).

- Rider event sounds (F1c, proven unless marked): `Audio_QueueEventSound` 0x21d0b0 (audio object `*0x343050`) stores
  a kind at +0x7428 and sets +0x7420 = 1 (pending); `Audio_StopEventSound` 0x21d5c8 stops the bank sound whose handle is
  at +0x7424 (if ≥ 0) and sets it to −1. `cBoarder::vf10` 0x11a348 queues kinds 0, 1, 2 when rider+0x388 bits 14, 23,
  24 turn on and stops on their turning off. The reader (E1b2g7d5, proven, checked in `tests/sndqueue.rs`) is
  `Audio_PlayEventSound` 0x21d0c0 (Ghidra had it as `Audio_LoadAmbientBanks`), run by `Audio_InGameUpdate` 0x20ee90 at
  0x20ef24: with one pending, kind 0 (and any kind over 2) loads the ambient bank `|data\audio\Tunnel1.bnk` (0x39f1c0)
  and kind 1 `|data\audio\RiverSmall.bnk` (0x39f1d8) through `Audio_FindBankName` 0x21a640 / `Audio_LoadAmbientBank`
  0x21a548 (not 1: nothing more, still pending) and queue sound 0 as kind 6 at volume 0x23; kind 2 queues sound 9 as
  kind 2 with no bank load. Then the voice slot (`SndMgr_GetSlot`(4)), `SndSys_PlayPending`'s handle into +0x7424 and
  +0x7420 = 0. The stop passes f12 = 2.0 to `SndSys_StopBankSound`. So the bits are the tunnel's, the river's and a
  third place's sound (inferred from the bank names). In the app (`src/racespeech.rs`): `race::Hooks` sends
  `SpeechCall::EventSound`; the ambient banks are not loaded (STANDIN, row E1b2g7d5a), kind 2 gets a handle but is not
  heard (its bank kind not found yet). None of the three bits came on in a Garibaldi race.

## The announcer's and riders' speech triggers (board row G10c1; checked: `tests/speech.rs`)

`tricky_game::speech`. A trigger posts a speech event: `SpeechEvt_Post<id>` (0x22e4e0..0x2306c0, 92 of them) zero a
0x50-byte record, put the id in word 0 and their arguments in order after it (through pointers or not, the record
is the same; the 0x8000..0x8005 posts too) and hand it to `SpeechLib_PostEvent` 0x2bba80. Slot 0 is the announcer,
slot 1 the riders' own voices: those post a 0x3006xxx event with the speaker's character bit (`Speech_CharacterBit`:
by voice 0..11 a bit of 0xfff, 0 past them) and call `SpeechSys_Trigger` at the rider's position with its voice
(13 the crash voice, 12 the announcer's).

- `Speech_RollChance` 0x235d58(kind): one `Rand_Fx`, its low ten bits below the table 0x3a3528 (24 kinds × 10
  levels, 0..1024) at the speech level (+0x383c truncated, held under +0x6e68).
- The announcer's guards, in the game's order (it matters for the draws): a player's rider (+0x418 < 0), then
  either roll → not the tutorial (mode word 0x32de8c ≠ 6) → no replay (boost 10 / 9, trick landed 4, air time 0x17,
  ten seconds left 0xc, 0xd, rider collision 7 then the listener) or no replay → not the tutorial → roll (grudge 0x11
  with the other a local player, 0x12 / tricky 0x13 the listener, tricky under six, rider hit 0x14, air enter 0x15 at
  1341.12 cm/s, wipe-out 8 / 0x10). Checkpoints count per race index (+0x6e6c) for local players before the roll.
- The riders' voices: a crash nearby interrupts the rider's voice and the announcer's, then (if slot 1 can play and
  a listener is near) 0x3006023 / 0x3006024 by a `Rand_Fx` bit; two riders hitting each other pick a speaker (a draw
  when both are near), the mask from `Speech_IsRivalOrGrudge` (relation 2, or 0..1 with a rival target or an attitude
  above 60) and which hit; taunts need both near the same listener; air nearby needs three seconds of air.
- The start (`Speech_OnRaceGo` 0x2334b0, roll 5): 0x100204a with the mode's bits (race 2|1, show-off 2|1 kind 2,
  circuit 4|1 kind 1 / 2), the course's bit and the kind; then the start line (`Speech_PickRaceGoLine`: by mode, the
  career's event mode for the circuit race, Pipedream / Mercury for the show-off) as 0x1002020 when it has bit 2,
  else 0x100201f. Score messages (`Speech_OnScoreMessage`, roll 3, the listener, not mode 1 or 6) post 0x100204e and,
  for messages 0xe / 0xf, 0x1002031. The next race (`Speech_OnNextRace`, one profile in mode 2 or 4) posts 0x4008017
  with how the computer riders' attitudes to the player's rider split (above 80, 20 or under) and the gApp+0x58 bit.
- Big scores (`Speech_OnBigScore` 0x235ba8, 1000 or more): 0x500a000 with the score, spoken at gain 1500 at the rider
  (race rider 0 when none); slot 1 held (+0x34c) while the library may call back `Speech_QueueBigScore` with values for
  the speech system's ring (+0x7dd4: size, buffer, write, read; a push is dropped when full), else −1 is queued; then
  −2. `Speech_CheckBigScore` passes scores over 999.
- The masks: `Speech_CourseMask` / `Speech_CharMaskOf` (12 bits, 0 / 0x2000 past 11), `Speech_CurrentCourseMask`
  (the course word, a different order), `Speech_GetModeMask` (gApp+0x58).
- The race's end (`tricky_game::speech`, checked; the F1c notes above read): `Speech_QueueResultLine` speaks once
  (+0x7dcc bit 0): the placing line (`FUN_00231800`: the first player rider in the places, its place bit, 2 | 4 when
  it is in the new-record list (the game reads on past the list's five entries into the pre-race selection object at
  0x32ecf0 until a negative word), the mode bit, the stats mask; 0x4008009 too at a circuit final) or the medal line
  (`FUN_00231af8`, one rider: slot 0 cleared, 0x4008013). The stats mask (`FUN_002315e0`) reads the rider's run at
  career +0x3300 (time), +0x32ac / +0x32b0 (counts), +0x32dc, 0xbc apart, against per-course thresholds.
  `Speech_QueueRaceEndLines` (once, bit 4) adds the circuit lines (top half: 0x400800c, then 0x400800a naming the
  character with the most of the player's count at +0x3348) or the show-off medal's 0x400800c; `Speech_OnHiScore`
  posts 0x400800b when no result line was spoken; `Speech_QueueUnlockLines` (0x232330) one 0x400800d per course
  unlocked (kinds 0..2 of the circuit's list). The mode and course words the lines read (0x32de8c, 0x32de88) are the
  career's +0x2afc and +0x2af8. `SpeechEvt_Post4008015` takes one word (a caller passes two).
- Overtakes (`Speech_OnPlacingChange` 0x2347c8): 600 frames after the last (+0x7ddc against the race clock), two
  players' riders near the same listener; who speaks from local player / listener / relation 1 / attitude above 60
  (a also needs its count +0x5c + 0x20 · slot above 0), a `Rand_Fx` bit when both; spoken when their velocities
  along b's heading (`Math_SinCos`, cos · x + sin · y + z · 0) part by 670.56..1788.16: 0x3006019..0x300601c.
- Tricks (`Speech_AnnounceTrick` 0x232498(rider, the trick's two words, score)): no replay, a line allowed (+0x6e04),
  a player's rider; the roll's kind is the score's band (0x3a38e8: 0, 4000, 10000 → 0, 1, 2; below 0 the ten words
  before the chance table, string data in the exe); then 0x100201c (4, 2, 2, under 4000 1 else 2) and, for the first
  line since +0x6e00 was cleared and a trick with parts, 0x100200f: the rotation's bit (word 0 bits 24..27, or 28..31
  when set; 0..10), the stance (word 1 bits 16..19, overridden by bits 12..15, which also add 4 to the last word),
  the grab and flip counts (bits 8..11), the spin (bits 24..26), the name (byte 1) and move (byte 0, ',' 0x3d) ids
  and word 1 bits 27..29. The post's answer is kept in +0x6e04 (0 stops later lines); when not 0 the line is counted
  and byte 2 names a second trick (0x1002010). Last, roll 0x10 in show-off 3 or 5: 0x1002054 with 1.
- Lessons and cut scenes: `Speech_LessonLine` 0x231398 (0x400800f; lessons 0..2 once each, +0x7dcc bits 1..3),
  `FUN_002314e0` (0x4008010 with a bit from 0x3a2750), `Speech_QueueCamScriptLine` 0x230dd0 (lines 1000..6999 by the
  thousand: 0x4008002, 0x4008004, 0x4008003, 0x4008005, 0x4008015 with the bit of line − 5001, 0x4008016; slot 0 at
  voice 1 with `FUN_00230998` as the callback, which keeps the library's value at +0x7dc8),
  `Speech_QueueCamScriptLines` 0x230ee0 (the last table entry with the id, +0x7dc0 / +0x7dc4, 31 words: its lines to a
  0, −1 queuing +0x7dc8 on the ring at +0x7dbc), `FUN_00230ff8` (drains the ring past finished handles; the game loops
  for ever when a negative word empties it), `Speech_IsCamScriptLinePlaying` / `Speech_StopCamScriptLine` (slot 0's
  bank monitor, +0x80 = 1), `Speech_OnCamScriptIntro` 0x2310c8 (0x4008006 at a circuit race's first event: the
  course's bit | 0x400, the riders in relation 2 or 1 with the rider's character, its bit, the mode bit) and
  `Speech_InterruptIfPlaying` 0x234bb8 (slot 1's monitor: a line of the voice cleared).
- Checked in the runner: each post four times with random arguments; 60,000 random calls over 52 handlers and
  helpers with the speech library, replay, listener, near test, relations, the race's rider 0, the library's
  callbacks, the race clock and `Rand_Fx` scripted the same and random career blocks: every call and draw in order,
  the checkpoint counts, the big-score ring and the end flags compared. `Speech_OnScriptCue47` / `48`, despite
  the names, fill a sound manager's slot (`SndMgr_GetSlot`, `SndSys_PlayPending`) before their one post: G10.

## Pathfinder's graph as the engine walks it (board row G10b; `tricky_game::pf`, checked: `tests/pf.rs`)

The engine keeps four song records from 0x3495e0 (0x1d4 each; the selected one's address at 0x3495c8, its number at
0x3495d3, the marker callback at 0x3495cc) and works on the `.mpf` graph and the 24 track records through pointers;
the port keeps the same bytes at the same addresses (`pf::Mem`).

- `PathX_RegisterSong` 0x2c0b08: the graph ("xDFP" = 0x50464478, version 0x103) goes to the slot its +0xc names when
  free; the record's tables: +0x18 the node offsets (shorts from graph +0x24, +0x12 of them), +0x1c after them, +0x20
  the event grid (after the last node's branches: tracks (+0xd) × rows (+0xf) × columns (+0xe) bytes, rounded to 4),
  +0x24 its entries (+0x10 words), +0x28 the router table, +0x2c / +0x30; +8 = 50 (ms of look-ahead), +0xc = 10.
  `Path_Init` clears the four records, `PathX_SelectSong` picks one.
- A node (graph + offset · 4): +0 its audio (below 1 none: 0 a marker, −1 a loop start), +2 its track, +3 the event
  grid column (top bit: the target has one), +9 a loop count, +10 its router, +0xb the branch count, from +0xc four
  bytes a branch (low, high as signed bytes, the target).
- `FUN_002bf038` the branch by the path variable (0..255): on a looping node (the track's +0xc) the loop count (+5)
  is the variable, counted down per pass (the node forgotten at −1). `FUN_002bf290` the router: the pairs (high half
  → low half) between the router table's entry and the one before it remap a node. `FUN_002bf108` walks from a node
  past every node without audio, telling the callback of markers (and keeping the marker in the track's +0x10),
  starting loop counts, branching each step; the node reached goes through the router once more.
  `FUN_002bf320` / `FUN_002bf490`: an event's grid cell (track · rows · columns + event · columns + the current
  node's column, or the first track's with one) and its entry (low byte the action, 0x300 moves, 0x400 set when the
  target's column has the top bit, high half the target).
- Checked in the runner on all 21 songs of MUSIC.BIG (TRICKY_MUSIC_DIR): registration, then 3000 random calls a song
  on random track records, the song table, the graph, the tracks and the marker calls compared (a small graph's
  lookups read past its end; the test gives both sides the same bytes there).
- The scheduler (`pf::PfEnv` the stream library under it: `PathX_TimeMs`, `PathX_GetPositionMs`,
  `StreamSlot_Play` / `_Stop` / `_Fade` / `_IsDone` / `_GetPosition`, `FUN_00223a90`, and `FUN_00223b70` the volume,
  which is empty in this build). A track record (0xd8 bytes): +0 its number, +1 its path variable, +4 its volume, +5
  the loop count, +6 the beat counter, +8 / +9 its handle ring's size and place (+0xd4 the ring: node, beat, handle),
  +10 the stream latency (under 50 ms a beat-counted track), +0xc the looping node, +0xe the event it waits on,
  +0x10 its marker, +0x14 the event entry's volume, +0x15 flags, +0x16 its node, +0x18 the saved entry, +0x19 /
  +0x1a what to do when released, +0x20 the beat length, +0x24 / +0x28 when to start, +0x2c the stream slot, +0x30
  the handle, +0x34 the name. The song record: +0 the lead track, +0x34 the pending event (below 0: the complement of
  a node to walk to), +0x37 immediate, +0x3c / +0x40 the earliest / latest start, +0x44 the tracks done this pass.
- `FUN_002bfe28` starts a track's node on its stream (a beat-counted track counts beats and times the next, rounded
  to 10 ms; a longer one starts at its time when the stream is idle) and keeps the handle in its ring; a track with no
  node stops and releases the tracks waiting on its event (`FUN_002bfa78`: their volume, then walked on or stopped).
  `FUN_002bfbb8` advances a track at its segment's end (the same node within its beats, else the branch walked on;
  restored when the start fails). `FUN_002bf508` takes the song's event for a track (or walks a pending node): the
  entry's volume and waits, a move synced to the lead track by `FUN_002c00d0` (the 0x7f marker: the lead's position
  less the segment, wrapped by the lead's length; the −1 marker: the next beat of the target; else the next bar at the
  lead's tempo, computed in soft-float doubles as the game's libgcc does); a track that cannot move stops or waits
  (restored). `PathX_CountActiveTracks`, `FUN_002bef08` (volumes over 500 ms or fades), `FUN_002befd8` (a node's
  segment offset).
- Where the game crashes or hangs on bad data the port panics instead, saying so: a division by zero (its traps),
  a lead segment or bar of no length (an endless loop), a released track whose walk ends nowhere (endless
  recursion). Checked in the runner on all 21 songs: 2500 random calls a song over random tracks, events, leads and
  stream answers; results, every stream call, the song table, the graph and the tracks compared; traps, endless
  loops and recursions agree. The runner learnt `multu`, `dsllv`, `dsrlv` and `dsrav` (libgcc's `__muldi3`).
- The driver's callbacks (`PathX_Init` takes them): `FUN_002c0488` (the update) finds each song's lead track (the
  longest latency among those at a node with a marker); a track not yet done with the head event takes it when due
  within the look-ahead (+8; `next_segment`); a track whose stream is done sets the song's earliest start (+0x3c, the
  track at +0x38) from its position and, when its time is near (+8, or +0xc for a beat-counted track) or its
  position past its latency, advances (or takes the event); a track waiting to start (+0x28) is released at its time.
  When every track is done with the event (+0x44 all set) and its latest start has passed, the volumes ease in and
  the event queue (sixteen entries of 0x14 from +0x34: the event, its priority, immediate, the lead, the earliest and
  latest start, the tracks' mask) moves up one. `FUN_002c0898` (the beat) advances the beat-counted tracks at their
  time. `FUN_002bedb8` (the stop) frees every track.
- The controls: `PathX_LoadSong` 0x2c0cb0 (a track record set up: number, variable, default volume (0x3495d2),
  latency, the handle ring, the name and its base name as "%-8s" with every '.' cut, the driver started with the
  first track, the stream opened in the record's rest, 16-aligned after the ring; the id song bit 24 + n | track bit),
  `FUN_002c15c8` (an event for some tracks queued by priority; −1 releases those waiting; priority 2 is immediate,
  and at the head stops the song and unpauses), `FUN_002c1890` (a track's jump to a node at the head), `FUN_002c1288`
  (the path variable, under 128), `FUN_002c1068` (the look-aheads), `PathX_SetVolume` (0..100; all songs: the
  default), `PathX_FadeTracks`, `PathX_StopSong`, `PathX_StopTracks` (frees the first named track; the driver
  stopped with none left), `FUN_002c1b98` (pitch / pause), `FUN_002c1130` (latency), `FUN_002c1168` (the stream
  slot), `FUN_002c1190` (what a track plays: its ring entry for the stream's handle), `FUN_002c1380` /
  `FUN_002c1430` / `FUN_002c1500` (the queue cleared, counted, its head). A mask of −1 is compared as a 64-bit −1:
  the callers pass ints.
- Checked in the runner on all 21 songs: 1500 random calls a song over the nineteen callbacks and controls, with the
  song queue, tracks, pause, volumes and driver answers random; results, every driver call and all memory compared
  (a track with no marker has the sync read address 0's bytes: compared too).

## Front-end sounds (`cFE3DSound` → `Audio_PlayFE*`, F1c)

Proven (live Ghidra):
- `cBXAudio::PlayFESound` 0x20eaf0 (vtable slot +0x6c, was vf12): queues one bank sound with no position
  (volume 100, 0x5a, 0x32 defaults), bank in the `+0xa40` column, sound in `+0xa44`, voice slot 4
  (`SndMgr_GetSlot(4)`), plays it and returns the handle. Every FE sound helper calls it with bank 0.
- The menu helpers are named by the sound they play: `Audio_PlayFESound11` 0x212680 (handle kept in
  audio+0x7434, the old one stopped first; `Audio_PlayFERiderChange` 0x212428 is the same with sound 0x10
  and +0x7430), `Audio_PlayFESound12/30/31/32` 0x2123c8/0x212348/0x212388/0x2123f8,
  `Audio_PlayFESound32Gated` 0x212300 (only when audio+0x3714 > 3), `Audio_PlayFESound01` 0x21c930.
  `cFE3DSound::vf9` 0x270610 maps its event index to them.
- audio+0x7438 is the screen sound handle: `Audio_PlayFEScreenChange` 0x212960 plays 0x21 there,
  `Audio_PlayFEScreenSound20` 0x2128d8 plays 0x20 there (both only when +0x3714 is set, the first also
  when +0x7454 is set). `Audio_PlayFESound11ThenScreen` 0x21c960 plays 0x11 and, when +0x3714 is 0,
  sets +0x7454 and plays the screen change.
- audio+0x7450 is a held sound: `Audio_PlayFEHeld01/02/32` 0x21c868/0x21c8a8/0x21c8e8 and
  `Audio_PlayFEHeld20And00` 0x21c808 (plays 0x20, holds 0x00); `Audio_StopFEHeld` 0x21c9a8 stops it if
  still alive and sets +0x7454 = 1.
- Jukebox (DVD extras): `Jukebox_Open` 0x21cf38 opens stream 2 on data/audio/jukebox.big;
  `Jukebox_PlayTrack` 0x21cfa0 plays track n (audio+0x6e98 count, names 0x40 bytes each from +0x6e9c,
  empty names skipped) with `StreamSys_PlayFile(2, 2000, name)`; `Jukebox_StopTrack` 0x21d020 stops stream 2.
- Crowd sample lists (`TRICKn`/`FALLn`/`ANTICIPATEn` in `Sfx_LoadTrickConfig` 0x220ce8, 3 levels of 0x54
  bytes from audio+0x3730): `CrowdSoundList_Construct` 0x21eca8 zeroes {count, 5 entries};
  `CrowdSoundList_Add` 0x21ed30 appends a loaded file (max 5), returns 1 when added.

Inferred: the sound ids are entries of the front-end bank; what each one sounds like is not checked.

## The pending-sound queue (`sndqueue.rs`)

Every `Sfx_On*` handler and `Sfx_UpdateAir` inline the same entry: `++count` (+0x20) indexes parallel arrays of the audio
system (record copy of +0x08..0x20 via +0x24, emitter inline at +0x28, +0x38, volume +0x3c, slot +0x40, 8 bytes inline at
+0x44, +0x64, listener +0x68, +0x6c, +0x70, 16-byte rows +0x74 = 100/0/0x5a/0x32, +0x78, +0x7c, kind +0xa40, sound id
+0xa44), then `SndMgr_GetSlot(4)`, `Audio_GetRiderListener`, `SndSys_PlayPending`. The inline arrays at +0x44 would run
into the pointers at +0x64 from the fourth entry, so the queue never holds more than three. `queue_sound` is that entry;
`update_air` is `Sfx_UpdateAir` (tests/sndqueue.rs).

`WorldEmitter_Update` 0x22bf60 (`worldemitter::update`, tests/sndqueue.rs) keeps one emitter record's voice going. With a
handle (+0x30): the volume `(int)(v * 127.0)` goes to 0x221000 when +0x38 is set, else into the bank monitor
(`BankMonitor_Find`) at +0x64. Without one, and the key known (0x22c638): the entry is pushed (0x2210e8, the same default
entry as above with no kind or id), 0x2212a0 starts the voice and drops the entry again (count is left alone when the
audio system has no voice table at +0x372c), and the handle becomes `handle << 8 | rider`. Otherwise the grid may refuse
(0x22dc88), kind 6 needs the rider to be the listener's, the trigger banks and the ambient bank loaded (it only queues when
that returns 1), and a full entry is queued whose `PlayPending` result is the handle; any refusal frees the record.

## EA's sound library pieces (`sndlib.rs`)

`SNDVoice_CalcPitchMult` 0x2d5288 works a voice's pitch ratio (base cents bent by the note and by a table at a position,
`(byte - 0x40) * depth >> 6` each) through 0x2d51f8: whole octaves of 1200 cents shift 0x1000, the rest goes through a
256-byte table at 0x351288 (about `256 * 2^(i/256) - 256`, not exactly a formula, so the bytes are kept; the negative side
reads the same table from the end). `SndVoice_SetVolume` 0x20ae28 scales the volume by the voice's float at +0x90, clamps
to 0..127, and sends it to the voice's engine (1 and 2 under the sound lock, 3 the stream) unless within four of the last
one sent; -1 means stop. The scale is read as the hardware does (a denormal is zero; an exponent of 255 is a big number,
not a NaN, so tests keep it out). `SndVoice_IsDone` 0x20a8e0 asks the engine the voice is in.

## BANKS.INF (`tricky_data::audiocfg::{ingame_banks, fe_banks}`)

`Audio_LoadInGameConfig` reads `[GLOBAL]` for the last `BASEPATH`, then every section whose name contains the course's
upper-cased name (`strstr` on the section name, so case matters and an empty course matches all): `BASEPATH` changes the
base path for the rest of the section, `MAIN` / `BOARD` / `BANK` / `CROWD` / `AUX` / `TRICKY` load `base + file` into slots
0 to 5 (`BankManager_LoadIfChanged`), `SWAP` appends to the swap list at +0x38e0. `Audio_LoadFEConfig` does the same for
section `FE`: `MAIN` into slot 0, `CHARSPCH<n>` into slot 7. The game compares the reader's token buffer, which a read
`BASEPATH` value has overwritten, so a section whose base path is "MAIN" loads a bank. A key without a readable value uses
the file name left from before, and the first one the stack's: the `_checked` functions say when that happened (the
tests skip it). The disc's own BANKS.INF is not in this repo, so the tests run the originals on generated text.

## CROWD.INF, CHANT.INF, NASCRIPT.INF (`tricky_data::audiocfg`)

`Audio_LoadCrowd` reads CROWD.INF's `[GLOBAL]` and then the course's section through `Sfx_LoadTrickConfig`: keys
`TRICK1..3`, `FALL1..3`, `ANTICIPATE1..3` add a file name (at most five per list) to the set `n - 1` at +0x3730 + 0x54 × (n - 1)
(+0x18 per list), `ATTACK`, `DECAY`, `MAXBEND` set the three floats. `Audio_LoadGlobalBankList` appends every `[GLOBAL]` value of
CHANT.INF to the swap list. `Speech_LoadNarration` reads NASCRIPT.INF's `[<course>]` then `[<course>_ENG|_GER|_FRE|_JAP]`
(by the app's language word +0x58; English twice at 0 and 1): each line's key is the line's id (`sscanf %d`), its value
comma-separated words (`b` is -1, a non-number 0) into a 0x7c-byte record that holds fifteen lines in all. A line whose `=` does not
read uses the value before it (the stack's, for the first), so a line without `=` repeats the last one's words; the `_checked`
and tuple results say when that was the stack's. A float key without a number leaves the stack word in the game, so the tests do
not use one.

## Speech library tables (0x2bb018..0x2bba50; `tricky_game::speechlib`)
The effect player's own state, all at fixed addresses: the bank table (0x348dcc pointer, 0x348dd0 count), eight event-bank slots (0x348e08, two words each), per-group voice counts and two limit arrays (0x348e48, 0x348e68, 0x348e88) and sixteen 0x60-byte voice records from 0x348eac (+0 start time, +6 in use, +7 group, +8 state, +0xc the playing sound whose +2 is the minimum age and +4 the size).
- A bank: +0 and +2 ids, +4 flags (low nibble: bytes an entry less two; bits 4..6: header bytes in eighths; bit 7: a bitmap of one bit an entry), +5 entries, +6 history length, +8/+9 event-bank kinds, +10 sound count (0xffff none), +0x10 u16 event count, +0x14 size, +0x18 offsets (in words) of the event entries.
- The history ring sits after the entries, header and bitmap: first byte the write position, then `bank[6]` bytes; `register_bank` only takes a bank whose ring is clean (position 0, every byte 0xff) and, with bit 7, stirs the bitmap first (`stir_bitmap`: the divisions by the entry count are unsigned, with the number at 0x3494f0).
- `alloc_voice(size, group, limited)`: a free record; else the first whose state is 0, whose sound has a minimum age and is older than it, and is not the group's kept slot (released first); else a record of the same group with a sound at most `size` big, taken over; else -1.
- `reset_voices` ends with a halfword store at 0x349520.
- The library's own random numbers (`rand` 0x2be678: six words 0x349528..0x34953c added with carries, the last counting up by one and rolling over into the rest; `seed_rand` 0x2be768; `init_history` 0x2be8c8 seeds with `seed · 0x10001`) and the variant history (a ring of 32 id / tag pairs at 0x349548, position 0x349540). `pick_variant(n, tag)` 0x2be908 draws up to 32 numbers `(rand >> 16) · n >> 16` and keeps the one heard longest ago among the last `min(n / 2, 10)` of that tag, stopping at one not heard; the divisions and compares are unsigned where the decompiler shows them so.
- The event queue (0x348950 id, 0x348954 count, 0x348958 entries used, eight 0x5c-byte records from 0x348adc, 48 eight-byte entries from 0x34895c): `queue_event` 0x2bdb68 takes an event for one sound-system id at a time and stores up to eight; **a ninth leaves the count at nine** (the count is written back as `count + 1` whenever the id fits, stored or not). Its entries copy the first `bank[3] >> 2` triples of the sound's list, with a byte looked up at list + 0x62 + the triple's index byte.
- `free_voice` 0x2bc200 (only when the voice's state is 0): the record not in use, no longer the group's kept slot (either limit array), the chain after it (record +0xa, a signed short) freed link by link, stopping at the first link whose state is 0 **or** that is not in use, the group's count down one, not below 0. `shuffle` 0x2bd198 swaps `count / 2` bytes with `pick_variant(count, count)`'s picks; the pending (id, value) at 0x348dc0.

## Speech_LoadEvents (G10j, `game/src/speechload.rs`)

0x227d70 walks the `data/config/speech.inf` section that matches the level and knows three tokens (strings 0x3a03c8, 0x3a03d0, 0x3a0410): set the streaming file; open a BIG of speech banks named from the level (`sys+0x68`, the format at 0x3a03e0), or, when it is not there, the plain file (0x3a03f0, a `|` in the name splits archive from entry) and register each entry's bank with `SpeechSys_LoadBank` unless it is the one already at `sys+0xc8+n*8`; or load one named bank. `sys+0xe8` counts the open archives (words at +0x358); entries are two words from +0xc8. A failed open or lookup ends the whole read. The port takes every callee through `LoadEnv::call` by address; the test fakes them with strings written into the frame, 117 mutants killed.

## Chant banks and the music list (G10j2, `game/src/chantload.rs`)

`Audio_LoadChantBanks` 0x22dce0 sets +0x4104 / +0x4108 to -1, reads two ints from the first section, then for each token of the second tries the keys 1..20 in turn: per row `n` it formats the thirteen key names (0x3a1908 first, then 0x3a1918 .. 0x3a1990) and the first one the token equals names the string's place, `obj + (n-1)*0x40 + offset` (0xf04 through a format, the others copied as they are: 0x1404, 0x2304, 0x504, 0x1e04, 0x1904, 0xa04, 4, 0x3204, 0x2804, 0x3704, 0x2d04, 0x3c04). `SoundMenu_BuildMusicList` 0x187f58 lists the enabled songs (pairs of index and the song record address `sys + cur*0x20 + 0x12e0` at +0x144) and fills the menu's list header at +0x404. Tested with faked callees; 83 mutants killed.

## Crowd box bookkeeping (G10m1, `game/src/crowdbox.rs`)

A crowd box is 0x190 bytes: +0 its sound id, +0x10..0x1c a list of cheer files (count and five handles; `CrowdSoundList_Add` 0x21ed30 opens the file, keeps the handle even when it is 0 and counts it only when it opened; `List_PickRandom` takes `Rand % count`), fifteen slots of three words from +0x20 (in use, a value, the sound entry) with the number in use at +0xd4, three sound entries of 0x30 bytes from +0xe0 (id, voice, use count), +0x170 the voices playing, +0x174 the cheer voice, +0x180 the cheer state (0 off, 1 armed, 2 playing), +0x188 the cheer level (capped to 0.25 when a cheer stops). `StopSlot` 0x2201f8 frees a slot, stops the entry's voice (mode 1, with the fade as float) when its use count reaches 0, and when the last slot goes caps the level and stops the cheer voice (mode 2, only for a fade of 0); `StopAll` 0x220338 does it for every slot in use; `Stop` 0x2206e0 stops a playing cheer. The voice stop is 0x20c2a0 (audio object at 0x343120, voice, mode, fade in f12). Not done: `CrowdBox_Update` 0x21efb0, `StartSound` 0x21fc98, `PlayCheer` 0x2203a8, `StartCheer` 0x220538 (they fill voice request records in the audio object's tables). 110 mutants killed.

## Speech library effect player, helpers (G10l, `game/src/speechplay.rs`)

Part two of the sound library (0x2bbcf8..0x2bd078): small helpers over the sound headers and the voice records. A header (a bank entry) has: +0 u16 id, +2 u8 index, +3 u8 (low two bits the mode, the rest / 4 the part count), +4 a byte (low nibble n: rows are n + 2 bytes; bits 4..6 the number of 13-bit keys; bit 7 a second bitmap), +5 the row count, +6 a byte, +8 a signed count, +0xa a u16, then the rows from +0xc, the keys (big-endian halfwords, top three bits a kind) and the row bitmaps. Entries of the tables: 0x3494b0 (id, count pairs), 0x3494f4 the total for percentages, 0x3494f8 a word table, 0x348930 weights (words, by the top three bits of a byte), 0x348dec an optional check callback. Ported (all checked in the runner, `tests/speechplay.rs`, 60,000 cases, every reachable mutation fails): `PostEventArgs` 0x2bbcf8 (the event and its arguments laid out in the frame and posted through 0x2bba80), list contains 0x2bbd78, release-all 0x2bc170, check callback 0x2bc490, mask agreement 0x2bc7a0, id lookup 0x2bc850, row-bit clear 0x2bc938 / tests 0x2bc9d8 / 0x2bca80, percentage 0x2bccd0, weight 0x2bcdb0, entry check 0x2bcf48, mode check 0x2bcf90, key find 0x2bcfd8. Left for the next rows: the event row builder (0x2bcb30, 0x2bcd08, 0x2bd078..0x2bd6a8), the starter / updater (0x2bd798..0x2be468) and the voice picker (0x2bbdd0, 0x2bc048, 0x2bc320, 0x2bc4c0, 0x2bc548, 0x2bc5e0).

### The voice picker (G10l4)

Voice records are 0x60 bytes from 0x348e48. Ported in `speechplay.rs`, checked in the runner (`tests/speechpick.rs`, call log, memory and the output frame compared): `find_victim` 0x2bbdd0 (the voice to steal: filter by id list, minimum age, group limit, size then age then priority), `pick_voice` 0x2bc048 (writes the event key and header pointer to the frame at sp+0 / sp+4), `claim_voice` 0x2bc320, `run_group` 0x2bc4c0, `try_start` 0x2bc548 (with a busy word that makes a re-entrant call return 0), the wrappers 0x2bc5d8 / 0x2bc700 and `start_voice` 0x2bc5e0. Still open in G10l: the event row builder and the starter / updater.

### The event row builder and the starter (G10l5, `speechplay.rs`, `tests/speechrows.rs`, `tests/speechstart.rs`)

Three kinds of header meet here. A *bank* header (the table at 0x348dcc by id): +4 low nibble n the extra bytes of a row, bits 4..6 the key count, bit 7 a row bitmap; +5 the row count; +6 the history length; +7 the scale (minus one, times 256); +8 u16 the end value; rows from +0xc, n + 2 bytes each (two bytes of value, big endian; with bit 7 of the first byte the row is an alias for the row the second byte names). An *event* header (what a sound id finds): +6 the number of variants (u16 offsets / 4 of their row headers from +0xc), +7 the number of three-byte records (value, parameter number, kind) after them, then a word of two-bit parameter tests and a u16 per variant, +0xa bit 0 / bit 3 flags. A *row* header (a variant): +3 top six bits the parts (at most twelve), +4.. a byte per part naming its record at four times the byte; a part record has the bank id at +0, an index and kind at +2 / +3, a parameter count at +4 (at most four), the parameter bytes at +8 (0xfe: any row, 0xff: the row whose mask bit is pending) and the bit numbers at +0xc. The built event (`ctx`) is eight-byte part records (+0 bank id, +4 first index in the list at ctx+0x62, +5 how many, +6 the one in use), the part count at +0x60 and the list length at +0x61.

Ported: `row_info` 0x2bea48 (a row of a bank described in sixteen bytes: the weight to the next row that is not an alias, its own threshold, the extra bytes), `collect_rows` 0x2bcb30, `weight_sum` 0x2bcd08, `order_rows` 0x2bcdd8, `build_event` 0x2bd078, `shuffle_rows` 0x2bd218, `next_combo` 0x2bd2e8 (an odometer over the parts), `find_combo` 0x2bd370, `select_row` 0x2bd430, `select_rows` 0x2bd6a8, `has_value` 0x2be218, `get_record` 0x2be2b0, `record_callback` 0x2be310 (only kinds 0 and 3, per the jump table at 0x3b8e20), `param_masks` 0x2be468, `fire_params` 0x2bd798, `play_rows` 0x2bd928, `queue_run` 0x2bdc98, `param_test` 0x2bddf0, `start_rec` 0x2bde40 and `start_entry` 0x2be140. The four callbacks are the words at 0x348de0 (the block of seven words describing a row being played), 0x348de4 (asks about a parameter), 0x348de8 (parameter values), 0x348df0 (asks for another try).

Things that are true of the game's code and show in the port: the word at 0x348ea8 (not 0x3488a8) is the flag that raises the slot count; the bit number bytes are read with `sllv`, so numbers of 32 and up wrap; the part counts above four would read the saved registers of the frame (the real events never have them: `masks_agree` refuses five); `find_combo` on an event without parts never ends (the odometer reads the record before the first); the callback block's eighth word is whatever the frame held.


## The crowd boxes' voice requests (G10m2, `tricky_game::crowdbox`)

`CrowdBox_Update` 0x21efb0 (frame 0x130), `_StartSound` 0x21fc98, `_SetSlotValue` 0x21fc68, `_PlayCheer` 0x2203a8 and
`_StartCheer` 0x220538. Every one builds its request inline in the audio object's queue (the new entry `++count`, then the
parallel arrays; `sndqueue.rs` has the same entry on structs). The order that matters: defaults (record copy of the header
at +8, +0x3c = the first byte, a memset call on the +0x44 row, +0x74 row 100 / 0 / 0x5a / 0x32, +0x7c = 1), then the caller
sets the kind (+0xa40), the id (+0xa44), the emitter, the volume (+0x3c whole, record byte 0 clamped to 0..127), +0x40 =
box+0x17c, **+0x78 = 1**, the 8 bytes at 0x39fbd8 into the +0x44 row, then +0x64 = the box, +0x7c = 0, +0x68 = the
listener (box+0), and 0x20c948 plays the pending sounds; its answer is the voice. The cheers do not push: 0x222160 begins
the entry and the box fills in the newest one before 0x222358 plays it.

- Update blends the slots (15 of three words: the position pointer, the weight, the sound entry): the box position is a
  running weighted mean, `p += (s - p) * w / (max + w)`, with `max` the largest weight so far and the smaller ones
  added in as a quarter each (`sum`); the box's loudness is `max + sum`. With two or more voices the same mean is kept
  per voice (the entry's +0x20 is its index, the weight kept is the largest, the quarters of the others are summed).
  One voice: the last slot's entry gets the position and, when its monitor (0x20c200) is gone, a new request with the
  loudness; several voices: each entry in use does the same with its own loudness.
- The cheer part calls the audio object's virtual function (vtable at audio+4, the `this` shift a halfword at +0x80, the
  function at +0x84) with the listener and the addresses of two frame words that start at 0x1000 (a scale for the
  volume and for the monitor's own call); its answer 1 or 2 is kept in box+0x18c; with the cheer armed (1) and the answer
  not 3 a new cheer is picked from the list at audio+0x3760+0x54*answer and played (state 2).
- `lq` / `sq` ignore the low four bits of the address; the port does too.
- Not reached by the game and not tested: the slot / entry scans running off their ends (they would read address 0).

## Names from F1c batch 14 (proven from the code, live Ghidra)

- Snow sound programs: `Sfx_RunSnowProgram` 0x21ae90 is the interpreter (`sfxcalc.rs`); its inputs 1, 3 and 4 are
  `Sfx_GetDragAmount` 0x21a6f0 (|(int) rider+0x160|, the drag), `Sfx_GetSnowInput3` 0x21a740 (impact / 4 + 2 × drag)
  and `Sfx_GetSnowInput4` 0x21a788 (input 3 + impact).
- `Audio_SetVolumePreset` 0x21bca8: audio+0x3834 = preset, then one of six cases (jump table 0x39f0b0) sets the volumes;
  the sound volume menu's item 9 (`cSoundVolumeMenu::vf3`) and `cFE3DSound::vf40` call it, the constructor with 0.
- `Music_CancelTricky` 0x21c6c0: clears the Tricky rider (+0x6e7c) and `Music_StopTricky`; from `Music_UpdateMeterCues`.
- `Audio_SetVoiceVolume` 0x221000 (handle, volume): the voice table (+0x372c, 400 bytes a bank) slot's +0x24, through
  `VoiceTable_SetSlotVolume` 0x21fc68 (only when the slot's +0x20 is set); `WorldEmitter_Update` passes v × 127.
- `Song_MusicEvent` 0x224458 / `Song_SetSection` 0x224470: `FUN_002c15c8`(song, event, 0 / 1); `Song_SetPathVar`
  0x224488 jumps to `FUN_002c1288`; `Song_GetStreamStatus` 0x224790; `SongBank_PickVariant` 0x224658 (`fxrand.rs`).
- `StreamSlot_SetVolume` 0x223b70 is empty (returns 0). `Audio_PlayTextCursorSound` 0x214dd0: `PlayFESound`(bank 0xd,
  sound 0x10), from `Font_DrawWithCursor`. `BankInstance_DistanceVolume` 0x20ab28 wraps `SndVoice_DistanceVolume`.
  `Sfx_OnGrabHeld` 0x218e20 (empty; each tick a grab clip holds, `SpinState_UpdateTrickClips`). `Debug_Printf2`
  0x188990 is a second empty printf (bank monitor and speech messages).
- Still unclear: 0x212270 / 0x21e688 set / get audio+0x3844 (profile +0x1674, the presets set it; `Sfx_SpinTrickStart`
  reads it); 0x21e498 (schedules event 0xfa, callback 0x21e4c0); 0x225948 (music+0xfc = 0, from `Music_CancelBreak`).

## Names from F1c batch 15 (proven from the code, live Ghidra)

- Stream state (`SndHandle_GetState` 0x2d2c10 fills four words: state 0 waiting, 1 queued, 2 playing, 3 done or no
  request; the ms played, req+0x14 × 1000 / rate; the ms left, (req+0x18 − req+0x14) × 1000 / rate; req+0x1c in ms):
  `Stream_GetPlayedMs` 0x229530 and `Stream_GetTimeLeftMs` 0x229578 (0 unless playing), `Stream_IsQueued` 0x2295f8
  (state 1), `StreamSys_GetSlotTimeLeftMs` 0x229fc8 and `StreamSys_IsSlotQueued` 0x22a088 (the slot table at +0xa50),
  `SndHandle_IsDone` 0x22a0c8 (state 3 or an error), `SndHandle_IsPlaying` 0x22a120 (state 2, no error).
  `SpeechSys_IsIdle` counts a playing slot as idle when under 500 ms are left.
- Speech slots: `SpeechSlot_IsPlaying` 0x228700, `SpeechSys_IsSlotPlaying` 0x228dd0 (slot table +0x3718),
  `SpeechSys_SetSlotHold` 0x228bb0 (+0x34c, the big-score hold above). `SndPlayOpts_InitCurrent` 0x227708
  (`SndPlayOpts_Init` on the entry +0x24 + [+0x20] × 0x18).
- World trigger manager (0x34370c, 40 emitter records of 0x50): `WorldTriggerMgr_Destroy` 0x22be88 (no callers found;
  deletes it and clears the pointer) and `WorldTriggerMgr_Destruct` 0x22d168, `WorldEmitter_Construct` 0x22bec0 (the
  record's defaults; +0x2c = 1.0, +0x30 and +0x40 = −1), `WorldTriggerMgr_ToBankProgram` 0x22c610
  (`SoundId_ToBankProgram` on the manager), `WorldEmitter_IsSpecialKey` 0x22c638 (keys 0x61..0x63),
  `WorldTriggerMgr_StopKey` 0x22d480 (stops every active record with that key), `WorldTriggerMgr_OtherKeyPlaying`
  0x22dc38 (an active record with a voice, +0x40 ≠ −1, of another key), `WorldTriggerMgr_HasSameSound` 0x22dc88 (another
  active record with the same +4, +8). These are the calls `worldemitter.rs` lists by address.
- `Speech_GetFEModeMask` 0x22e550 (gApp+0x58: 0/1 → 1, 2 → 2, 3 → 8, 4 → 4, else 1; for `Speech_PlayFELine`).
  `Speech_OnTimeUp` 0x234058 (`cRaceHandler::Update`, modes 3 and 5: when the clock runs out with a rider unfinished,
  rider+0x418 < 0; roll 0xd, not mode 6, not in a replay: 0x1002037). `Sfx_OnClipPlay` 0x235778 is empty (the clip's
  type, from `AnimCtl_PlayClip`).
- Still unclear: 0x22e1b8 / 0x22e240 (four values from 0x22baf8 tested for 0x1c, 0x10, 0x39), 0x22e388 / 0x22e3f0 (id
  ranges for `SoundId_ToBankProgram`), 0x233ab0 (jump table 0x3a2e30), 0x235e70.

## The speech system's glue (G10c2, `game/src/speechsys.rs`; checked: `tests/speechsys.rs`)

- `cSpeechSys` is the stream system (`MusicSys_Init` builds it) with two speech slots: `SpeechSys_Init` 0x228728 sets
  `gSpeechSys` 0x343700 to it and makes the slots' table (+0x3718, two words); `SpeechSys_AddBank` 0x228a00 makes a
  slot (0x36c bytes) through `SpeechBank_Init` 0x227cb8, which opens its stream (`StreamSys_Open`, 0x20000) and loads
  its events (`Speech_LoadEvents`). A slot holds its stream (+0), the stream it follows (+4, −1 none) and its banks
  (+0xec count, +0xf0 list; a bank's +0 is its id). `SpeechSys_FreeBanks` / `_FreeAll` undo it, taking the slot's
  banks off the loaded count (0x343704).
- `Speech_InitLibrary` 0x228830 starts the speech library (`SpeechLib_Init` 0x2baf38) with a tenth of a second of
  22050 Hz 16-bit sound as its buffer (0x2bae08: rate × width bits in bytes, a tenth for kind 1, two sevenths for
  kind 2) and gives it 300 event slots.
- `SpeechSys_UpdateAll` services each slot whose stream is idle (`SpeechSys_IsIdle`: no stream, or playing with
  under 500 ms left).
- `Speech_PlayEvent` 0x228400 finds the first bank with the event's id and has the stream system play the line
  (named after the bank). A slot that follows another stream (+0x348 set) times its line to that stream's end: the
  line starts at once and is scheduled (`SndSys_ScheduleEvent`) for the other's time left less 30 ms, plus its play
  time when that is under 300 ms. While the slot's own stream is busy this holds only when it is playing; with 300
  ms or more left on the other, the line is played as usual unless the two times left are 40 ms or more apart, and
  the play time is then added only when the other's time less 30 ms is under the slot's own.
- `Speech_PlayFELine` 0x22e5a8 posts a front-end line (two words from 0x343710, the game mode's bit from
  `Speech_GetFEModeMask`: 1, 2 race, 8 mode 3, 4 mode 4) and services the slots. `Speech_FreeNarration`,
  `SpeechSys_IsCharScriptReady` (1 unless a script's slot has a stream, then `StreamSys_HasReached` at 500 ms), the
  stream getters (state, time left, play time, playing; 0 or 0.0 with no stream) and the library's fatal stop
  0x2bebe8 are in the same module.
- Checked in the runner on 40,000 random systems over all 23 entry points, every call out logged with the same
  answers on both sides; 26 of 28 mutants caught (the two left cannot happen: equal times are 30 ms apart, and
  nothing the slot calls changes its bank count).

## The music system's song objects (G10b2a, `game/src/musicsong.rs`; checked: `tests/musicsong.rs`)

- A song (0x7134 bytes) is made by `Music_CreatePathfinder` 0x223ca8 and `Music_LoadPathfinder` 0x223d60 from its
  `MUSIC.INF` section: the defaults (BPM 120, 4 beats a bar, 2 bars, ...), a 0x37000-byte stream buffer, then the
  section read with the ini reader at the music system's +0xa54 while tokens last: PATHDATA (+0x18), MUSDATA (+0x38),
  BPM (+0x100, a float), eleven numbers (+0x104..+0x130), and LOOPDATA banks (+0x58, 0x20 each, counted at +0xf8). A
  token naming a note length ("Sixteenth", "Eighth", "Quarter", "Whole"; `stricmp`, so case does not matter) sets
  +0x124 to that note's milliseconds at the BPM. The graph (base path + PATHDATA) is loaded into +0x134 and registered
  with Pathfinder; the music system's volume for the song (its table at +0x3c, index +0x20) is scaled by the song's
  percent (+0x12c) and held to 0..127, the track record's byte (+0x24 + 0x18 · index) set from it; the track is
  loaded (`PathX_LoadSong`: base path + MUSDATA, latency 500, the record, 2, 0x96, the buffer) and its id kept at +0.
- `Song_Pause` / `_Resume` set the stream's pitch (0 / 0x1000); `_MusicEvent` / `_SetSection` post an event (priority
  0 / 1); `_SetPathVar` and 0x224490 set Pathfinder's variable and the track's latency; `_UpdateVolume` (not while
  fading) gives the stream volume byte × percent (× the scale) × the master volume (0x343058), held to 0..127;
  `_FadeOut` fades over the seconds × 1000 and sets +0x14; `Song_Delete` cancels the bank, stops the track and frees
  the buffer. The song's stream is the word at 0x343158 + 0x3c · its Pathfinder slot.
- Timing: a beat is 60 / BPM × 1000 ms, the song's length beat × beats × bars; the play position and length come from
  the stream handle's state when it plays (state 2); `Song_MsToNextBeat` is a beat less `fmodf`(position, beat),
  `Song_CurrentBeat` the position over a beat. 0x2249c0 says whether the song's bank is ready.
- Checked in the runner on 30,000 random songs, music systems and ini sections over every function (the ini's answers,
  upper- and mixed-case tokens, allocations failing); 18 of 18 mutants caught.

## The music system's song control (G10b2b, `game/src/musicsys.rs`; checked: `tests/musicsys.rs`)

- `cMusicSys` keeps one song (+0x36f0). `MusicSys_PlaySong` 0x224e68 opens a new stream index (+0x20 up one: its
  record copied from the settings at +8, its tables cleared, its volume the record's first byte, the defaults 100,
  90, 50, 1, the volume scale) around `MusicSys_StartSong` 0x225090, which stops the old song, scales the stream's
  volume (held to 0..127, the record's byte from it), clears the front end's event and creates the song
  (`Music_CreatePathfinder` with the base path +0x1260, the name or the chosen song's +0x12e0 + 0x20 · +0x36e8, the
  volume as it was before the scale), loads its LOOPDATA bank and marks it playing. `MusicSys_StopSong` cancels its
  three scheduled events, its bank, resumes and deletes it.
- PlaySong's store at +0x28 + 4 · index reaches the table pointers from +0x38 on for an index of 4 or more; the game
  read them first, and the port keeps the machine code's order of loads and stores so it does the same.
- Events: `Audio_MusicEvent` / `MusicSys_SetSection` pass an event to the song (the end, 10, only while playing,
  and it stops it playing); `Music_SetPathVar`, 0x225408 (latency), `Audio_SetSongVolume`, 0x225448 / 0x225c30
  (fade out, 4 s), `Audio_UpdateSongVolume`, `MusicSys_PauseSong` / `Audio_ResumeSong` (pause, resume) forward to the
  song; the front end's `Music_SetFEEvent0..5` post their event when it changes (+0x3714).
- `MusicSys_FadeTo` sets a fade (target, the volume now, a step of a twenty-fifth of the way over the seconds) and
  schedules its step (40 ms); the step 0x2254f8 moves the volume, writes it truncated to the song's volume byte while
  short of the target (rising or falling), else the target's (done).
- Breaks and air loops: `Music_ScheduleBreak` (a song not in a break; with Tricky on only when asked), its cancel,
  `Music_ScheduleAirLoop` (at the next beat: the song, the loop program from `Song_RandomSegmentMs` with the phrase
  +0x3704 and Tricky +0x3708, the next beat's number, a beat's ms), `Music_TryScheduleAirLoop` by the bank's state,
  0x2259d0 (the bank reloaded unless loaded), `Music_StartTricky` / `_StopTricky`.
- The song list: `MusicSys_CountEnabled` (+0x36ec's bits), `_SelectSong`, `Music_PrevSong`, `_NextEnabledSong`
  (round the +0x36e0 songs to an enabled one), `Music_CountEnabledSongs` (those among the first +0x36e8).
- Checked in the runner on 40,000 random systems over all 33 functions with the song functions running as the
  original underneath; 20 of 20 mutants caught.

## The race songs on the game's Pathfinder (G10b2c1, `game/src/pfplay.rs`, `src/pathmusic.rs`; checked: `tests/pfplay.rs`)

- With the disc, each race song runs on `tricky_game::pf` itself: its `.mpf` graph read from MUSIC.BIG (MUSIC.INF's
  BASEPATH `|data\audio\` + the song's name, with the game's archives mounted), registered, and its track loaded as
  `Music_LoadPathfinder` calls `PathX_LoadSong` (song 0, track 0, latency 500, ring 2, 0x96, the track record in a
  0x37000-byte buffer); the start event (0) and the finish (10) posted as `Song_MusicEvent` does, the path variable as
  `Song_SetPathVar`, and the engine's `update` run every frame (the game runs it as a poll task, `Sys_AddPollTask`).
  The engine's memory starts with no song selected (the byte at 0x3495d3 is 0xff in the game's data).
- The stream driver beneath is the port's (STANDIN for the PS2's `StreamSlot_*` / EA's `SndStream_*`), built on what
  the EE side asks: a play queues a request at the segment's offset (purging first when immediate), held when its
  start is −1 until released; `StreamSlot_IsDone` means at most one request outstanding and read in full (so the
  engine queues the next once the one playing is past the latency, and it follows sample-exact); the position is the
  request playing's ms; the clock is the frames played. The decoded segments (the tools' `song.ogg`) are found by the
  graph's own offsets (`Pf::node_segment`, `segment_offset`).
- Checked headless on bassinvader and kingbeat (`tests/pfplay.rs`): every request follows the last with no gap; the
  segments played match the port's earlier walk (the first 40 of bassinvader and the 181 in all, with the finish at
  300 s). In the app the first segment starts at the latency (0.5 s) and the rest follow every bar.
- Without the disc the earlier walk of `pathmusic.rs` plays (STANDIN). The music system's layers, its scheduler and
  the air loops on it are row G10b2c2.

## The sound system's scheduler (G10b2c2a, `game/src/sndevents.rs`; checked: `tests/sndevents.rs`)

- `cMonitor` (part of the audio system) keeps 48 events of 0x2c bytes from +0x90: in use, a period, a countdown, the
  callback as a doubleword (a this-adjust, a vtable index or −1 for a direct call, the function or the object's
  vtable field) and five words. `SndSys_ScheduleEvent` takes the free event at the scheduling depth (+0x88, so a
  callback that schedules gets the next free one) and sets it (the delay as both period and countdown);
  `SndSys_CancelEvents` clears every event with the same vtable index and, for a direct call or a differing low half,
  the same function word.
- Every 10 ms (`cController::vf4` 0x21eb10, unless paused at +0x8c) the tick count (+0x80) goes up and each event's
  countdown drops by 10; under 5 its callback runs with the adjusted object and the event, a nonzero answer clearing
  it, zero rearming it by its period. The music system's events are direct callbacks: the break 0x225958, the air loop
  0x225850, the bank reload 0x2259d0, the fade step 0x2254f8 (the doublewords at 0x3a0090..0x3a00a8).
- Checked in the runner on 30,000 random event tables over every function; 14 of 14 mutants caught.

## The race songs on the game's music system (G10b2c2b, `game/src/musichost.rs`, `src/pathmusic.rs`; checked: `tests/musichost.rs`)

- With the disc the app's race song runs through the ported music system: a `cMusicSys` in the engine's memory
  (MUSIC.INF's base path, song names and enabled songs, as `MusicSys_Init` leaves them; the stream index none yet; the
  stream settings' volume 0x7f; the music volume's slot 1.0), and `Audio_StartRaceMusic` 0x215220 as the game calls
  it: `MusicSys_PlaySong` with the chosen song (the app's pick, found by its PATHDATA), the bank (the enabled songs'
  count + 8) and the music volume's slot (`SndMgr_GetSlot` 0x211f38: +0x3850 + 0xc · 1), then the section 0 and the
  path variable 80. The song's section is read by the game's loader through the game's ini reader (BPM, the beats,
  PathLevel ...), its graph loaded from MUSIC.BIG and registered, its track loaded.
- Every frame: `Music_SetPathVar`, `Audio_UpdateSongVolume` (the stream volume: 0x7f × PathLevel × the music volume ×
  the master; the app's own sink no longer applies PathLevel), the scheduler's 10 ms ticks (the break, the bank reload
  and the fade step fire as the game's callbacks), and Pathfinder's update; the finish is `Audio_MusicEvent` 10.
- The host answers the layers' calls: a bump heap, `memset`, `sprintf` ("%s%s"), `stricmp`, the ini reader with its
  token buffer in memory (the loader compares the note names against that buffer after its reads, so "DelaySwitch =
  EIGHTH" sets the delay from the token two reads on, as in the game), the disc's files, Pathfinder, the driver
  (volume, fade, pitch as pause, status and handle state) and the scheduler. STANDIN: the banks (LOOPDATA) are not
  loaded (row G10b2c2c).
- Checked headless on Bassinvaders: the section's numbers as MUSIC.INF gives them (BPM 142, 4, 2, PathLevel 90,
  AsyncLevel 90), 181 segments with no gap through the finish at 300 s, the stream volume 114 (127 × 0.9). In the
  app the first segment starts at the latency and smartbomb's stream volume is 101 (PathLevel 80).

## The air loop's beat on the game's code (G10b2c2c1, `game/src/musicsys.rs`, `game/src/musichost.rs`; checked: `tests/musicsys.rs`, `tests/musichost.rs`)

- The chain:
  - A break (`Music_ScheduleBreak`) fires the break event. Its callback `Music_TryScheduleAirLoop` schedules the
    air loop at the song's next beat once the song's LOOPDATA bank is loaded.
  - The air-loop event's callback is 0x225850. It calls the audio object's virtual at +0x74 (this adjusted by
    +0x70) and passes the event on in a1; the port dropped the event until now. On the game's object that virtual
    is `cBXAudio::vf13` 0x20df08 (`air_loop_beat`).
  - The event's words are: +0x18 the song, +0x1c the loop's first program, +0x20 the beat, +0x24 a beat's ms.
- `air_loop_beat`:
  - **Past the phrase's beats** (song +0x114 BeatsPerPhrase): the beat goes back to 0, and the break flag +0x3710
    is cleared with Tricky on. The exception is Tricky on with no break asked and the word at 0x34308c clear; then
    `Music_CancelTricky` 0x21c6c0 runs (+0x6e7c cleared, `Music_StopTricky`) and nothing plays.
  - **Otherwise:** the beat is brought into the phrase (negative beats wrap) and a sound is queued:
    - It goes in the next stream index, set up in the same order of loads and stores as `MusicSys_PlaySong`.
    - Its kind (+0xa40) is the song's bank and its id (+0xa44) is the program plus the beat.
    - With Tricky on, its volume is the Tricky volume +0x6e84. It is then scaled by AsyncLevel (+0x130) / 100,
      truncated and held to 0..127.
    - Its slot is +0x389c. 0x224a50 copies the song's DelayCount, DelayFeedback and DelayTime (+0x11c, +0x120,
      +0x124) into words 1, 2 and 0 of its effect row.
  - Then `SndSys_PlayPending` runs, the beat goes up one, and the event's period becomes a beat's ms.
- `Song_RandomSegmentMs` 0x2246a8 picks the loop's first program, as a phrase × PhraseAlign (+0x118):
  - With Tricky: the bank's last phrase, PhrasesPerbank (+0x10c) − 1.
  - Otherwise: a random number's unsigned remainder by PhrasesPerbank − 1, or, with the phrase set +0x3704, by
    +0x110 counted after the bank's phrases.
- 0x224658 picks which LOOPDATA bank to load: a random number's remainder by +0xf8.
- Both take their random number from the game's random object (`[0x3436f8]`, its virtual +0x24 adjusted by +0x20).
- Checked in the runner inside the musicsys test (40,000 random systems; queue indices up to 5, whose +0x28 stores
  reach the table pointers).
- Mutants: 16 of 21 are caught (all 5 on the phrase pick). The 5 that survive are equivalent while the tables do
  not overlap, as in the game:
  - the t64 index read again;
  - the < 127 guard on the first product;
  - < against <= 127 (127 truncates to 127 either way);
  - the +0x3c table pointer read again after the slot store;
  - the period taken from +0x24 at the end.
- The host:
  - It frees the scheduler's 48 events at start (`SndEvent_Init`). Before this none were free, so nothing could be
    scheduled.
  - It gives the audio object its vtable (+0x74 → vf13), a random object answered by its own generator, the kind
    and id tables, and room up to +0x8000.
  - It sets the loop slot +0x389c to 1.0.
  - It answers vf13, `Song_RandomSegmentMs` and the variant pick with the ported functions.
  - STANDIN for `BankManager_Load`: the bank is marked loaded (state 1) and its path kept (`loop_bank`).
  - STANDIN for `SndSys_PlayPending`: the queue's top sound is taken (volume times its slot, held to 0..127) and
    kept for the app (`take_loops`), without the play or the delay's echoes, and the index goes down one.
- Checked on Bassinvaders, from the disc (bank `basslpz.bnk`, 8 beats a phrase, 4 phrases, align 16, AsyncLevel 90):
  - Nothing plays before a break.
  - After one, a sound comes every beat (422 ms ± 10). The programs run from the song's next beat in a phrase of the
    first three, through 8 and round. The volume is 114.
  - The forced cancel stops it.
  - Tricky plays phrase 3 (programs 48..). Its volume is 0 here, because the Tricky volume +0x6e84 is set by the
    Tricky trigger, which is not ported (G10b2c2c2).

## The app's air loop on the music system (G10b2c2c2a, `src/pathmusic.rs`, `game/src/rider.rs`; checked: `tests/musicsys.rs`, `tests/musichost.rs`)

- `Audio_TrickyTrigger` 0x21c610 (`musicsys::tricky_trigger`) runs only when all of these hold: music is on
  (+0x3844), there is a song, it is playing (+0x3700), no replay is playing (`Replay_IsPlaying` 0x21bfd0), the
  rider is not finished (+0x418 negative) and it is the rider listened to (`Audio_GetListenerRider` 0x20ed20 with −1).
  It then:
  - keeps the rider in +0x6e7c;
  - sets the Tricky volume +0x6e84 to 0x7f, or 0x5a when +0x6e50 is set;
  - calls `Music_StartTricky` with the rider, then `Speech_OnTricky` 0x2337c8.
- Checked in the runner inside the musicsys test. 6 of 6 mutants are caught.
- The host's STANDINs for it: music on, no replay, its one rider record (only +0x418) as the listened rider, and the
  speech call answered with nothing. With the trigger, Bassinvaders' Tricky plays the bank's last phrase at 114
  (0x7f × AsyncLevel 90 %). It plays from the song's next beat to the phrase's end, then once through again (the
  break it asked clears +0x3710 at the first wrap), then `Music_CancelTricky` stops it.
- The break at take-off: the air motion's enter 0x108310 predicts the flight (`AirPredict_AtTakeoff` 0x123b10 on
  rider+0x57b0), then calls `Sfx_OnAirEnter` 0x2174f8. For the listened rider, that asks `Music_ScheduleBreak`(audio,
  0) when the predicted landing time is over 1.5 s. The prediction's landing time is +0x57f4, the prediction's +0x44.
  - `sndqueue::on_air_enter` already had this call, under the misleading name `crowd_clear`.
  - The port's rider now makes the prediction when it leaves the snow in `step` (`Rider::land_time`,
    `Rider::takeoffs`), with the course's rays `cWorldLine`(0, …, 0). STANDIN: in a levels folder with no course
    collision, it uses the drawn mesh's ground instead (as the wipe-out does).
- The app: with the disc's music system, `pathmusic` handles three things itself (the app's own beat-timed loops
  are kept only without the disc, as a STANDIN):
  - it asks the break on such a take-off;
  - it calls the Tricky trigger when the rider's Tricky starts;
  - it plays each sound the host queued: `loops_<program>.wav` at the music level × its volume / 127.
- Seen on gari (`TRICKY_LOOPLOG`, autoplay, 90 s): 33 take-offs. The first one predicted over 1.5 s (2.26 s,
  44 s in) starts the loop on the next beat. From then on it plays one program a beat (about 0.44 s apart on
  smartbomb) at 114, through the phrase and round, for the rest of the run, as the game's loop does.

## The queued sound's play and the delay's echoes (G10b2c2c2b, `game/src/sndplay.rs`; checked: `tests/musicsys.rs`, `tests/musichost.rs`)

- `SndSys_PlayPending` 0x20c948 (the system) plays the queue's top sound:
  - **Volume:**
    - A rider's sound (+0x28 set) gets 0.
    - Otherwise, with a slot (+0x40), the volume is multiplied by the slot's float, truncated and held to 0..127.
      With no slot it is left as it is.
    - The record's first byte gets the volume held to the byte.
  - **Play:** with the sound library locked, `SND_PlayBankSound` 0x2d1718 runs with the kind's bank handle (state
    1: its +4; else −1), the id and the record.
  - **Bank monitor:** a sound that played, or one that failed without +0x7c set, goes to `BankMonitor_AddInstance`
    0x20bd68 (the system, the sound, the volume before the scaling, 1). 0x20aba8 then runs on its answer, with the
    handle and the id.
  - **Echoes:** while the effect row (+0x74: DelayTime, the count, DelayFeedback %, DelayLevel %) has a count left,
    each echo is scheduled with the event at 0x39e870 (callback 0x20c680). Each lands DelayTime further on and
    carries the slot, the kind, the id and its volume. The first echo's volume is the volume × level % ×
    feedback %; each later one is the last × feedback % (integer divisions, held to 0..127). It stops when the
    count runs out or the volume reaches 0.
  - Finally the index goes down one, and the sound's handle is returned.
- The echo callback 0x20c680 (the event: +0x18 the slot, +0x1c the kind, +0x20 the id, +0x24 the volume) queues a
  sound on `gAudio` (0x342c48):
  - It is set up as `MusicSys_PlaySong`'s stream is, with those words; its effect row is the default (no echoes).
  - It then calls `SndSys_PlayPending` and returns 1, which clears the event.
- Checked in the runner inside the musicsys test, with the real `SndSys_PlayPending` now running under vf13 too.
  14 of 15 mutants are caught; the survivor (< 0x80 against < 0x7f in the clamp) gives 0x7f either way.
- **In the game's music, echoes never sound.** MUSIC.INF gives every race song a DelayCount (2 or 4) but
  `DELAYFEEDBACK = 0`, so the first echo's volume is 0 and nothing is scheduled. Two more details:
  - 0x224a50 copies the song's count, feedback and time into the row, but not its DelayLevel, so the row keeps
    its default 50.
  - The host test checks both: no echoes on Bassinvaders as it is. With the song's feedback set to 90, two echoes
    of the same program come 295 ms apart at 51 and 45 (114 × 50 % × 90 %, then × 90 %).
- The host now runs this function. The only STANDIN left is `SND_PlayBankSound`, which keeps each sound for the
  app (its record byte as the volume) instead of playing it. The sound library and the bank monitor's own
  functions are G10.

## Names from F1c batch 17 (proven)

- `WorldTriggerMgr_SetActive` 0x22e400 (was `FUN_0022e400` in `game/src/prerace.rs`): manager 0x34370c +0x443c =
  on; called with (1, 1) it schedules the switch instead.
- `Audio_ScheduleWorldTriggersOn` 0x21e498 (from `cPreRaceHandler` Enter / Update): `SndSys_ScheduleEvent` in 0xfa
  with callback 0x21e4c0 (not a function in Ghidra), which calls `WorldTriggerMgr_SetActive`(mgr, 1, 0).
  Settles 0x21e498 from the batch 14 list.
- `SnowProgram_Destruct` 0x21e738: frees the program pointer of a 0x50-byte snow program record (the arrays at
  cBXAudio +0x745c, +0x777c, +0x7a9c).

## Names from F1c batch 19 (proven)

- Crowd sets: `CrowdSoundList_Destruct` 0x21ece0 (`PtrArray_FreeAll`, delete on flag 1), `CrowdSoundSet_Destruct`
  0x221538 (its three lists at +0, +0x18, +0x30: trick, fall, anticipate); `~cCrowdSys` runs it over the three sets
  at +0x3730.
- The speech library (`game/src/speechlib.rs`, `speechplay.rs`, `speechsys.rs`; the Rust function in brackets):
  - tables: `SpeechLib_InitBankTable` 0x2bb060 (from Init) and `SpeechLib_ClearBankTable` 0x2bb078 (from Shutdown),
    the same body [`clear_bank_table`]; `SpeechLib_BankHasSound` 0x2bb270; `SpeechLib_FindEventInBank` 0x2bb610;
    `SpeechLib_GetEventBankWord` / `Kind` / `Size` 0x2bb700 / 0x2bb750 / 0x2bb7d0; `SpeechLib_FindBankKey`
    0x2bcfd8; `SpeechLib_LookupHeaderBanks` 0x2bc850.
  - a bank's history ring and bitmap: `SpeechBank_PushRecent` 0x2bb2d8, `SpeechBank_FindRecent` 0x2bb370,
    `SpeechBank_StirBitmap` 0x2bb430, `SpeechBank_ClearRowBit` 0x2bc938, `SpeechBank_TestEntryBit` 0x2bc9d8,
    `SpeechBank_RowAllowed` 0x2bca80, `SpeechBank_GetKinds` 0x2bc738 (bytes +8, +9).
  - voices: `SpeechLib_ResetVoices` 0x2bb810, `SpeechLib_GroupLimitsOk` 0x2bba50, `SpeechLib_StartVoice0`
    0x2bc700 (0x2bc5e0 for group 0), `SpeechVoice_ClearFlags` 0x2bdad0 (+0x60, +0x61).
  - checks: `SpeechLib_MasksAgree` 0x2bc7a0, `SpeechLib_MaskMatch` 0x2be650, `SpeechLib_ModeOk` 0x2bcf90,
    `SpeechLib_IdCountOk` 0x2bcf48 and `SpeechLib_ClearIdCounts` 0x2badc0 (the eight (id, count) pairs at 0x3494b0),
    `SpeechLib_RunCheckCallback` 0x2bc490 (0x348dec), `SpeechLib_Percent` 0x2bccd0 (of 0x3494f4),
    `SpeechLib_Weight` 0x2bcdb0 (0x348930).
  - the pending (id, value) at 0x348dc0: `SpeechLib_SetPending` 0x2bc750, `_GetPending` 0x2bc768, `_ClearPending`
    0x2bc788.
  - `SpeechIdList_Clear` 0x2bbd68, `SpeechIdList_Contains` 0x2bbd78 ({count, halfwords}); `SpeechRow_Clear` 0x2bea20;
    `SpeechLib_SetClockBase` 0x2be208 (0x349518, from Init); `SpeechLib_CalcBufferBytes` 0x2bae08 (from
    `Speech_InitLibrary`); `SpeechLib_Fatal` 0x2bebe8 (0x3495d3 = 'B', `exit(0)`).
- Not settled: 0x2bad70 (`REGISTER` in `speechload.rs`: 0x2bac78 for a slot below 8), 0x2baeb8 / 0x2baed0 (each
  clears three words, at 0x348df8 and 0x348de0; `speechlib.rs` calls 0x2baed0 "stop every voice", which its body
  does not show), 0x2bb090 (`v << 2`).

## Names from F1c batch 20 (proven)

Functions already ported under a bare address, named from the code and the Rust port.

- Pathfinder (`game/src/pf.rs`, checked in the function runner): the driver's callbacks handed over by `PathX_Init`
  0x223648: `Path_OnDriverUpdate` 0x2c0488, `Path_OnDriverBeat` 0x2c0898, `Path_OnDriverStop` 0x2bedb8. The walk:
  `Path_FindTrack` 0x2bedf0, `Path_ApplyTrackVolumes` 0x2bef08, `Path_GetSegmentOffset` 0x2befd8,
  `Path_TakeBranch` 0x2bf038, `Path_WalkToAudioNode` 0x2bf108, `Path_RouteValue` 0x2bf290, `Path_GetEventCell`
  0x2bf320, `Path_GetEventTarget` 0x2bf490, `Path_NextSegment` 0x2bf508, `Path_ReleaseWaiting` 0x2bfa78,
  `Path_AdvanceTrack` 0x2bfbb8, `Path_StartSegment` 0x2bfe28, `Path_SyncToLead` 0x2c00d0. The calls in:
  `PathX_GetTrackBytes` 0x2c1018, `PathX_SetLookahead` 0x2c1068, `PathX_SetTrackLatency` 0x2c1130,
  `PathX_GetTrackSlot` 0x2c1168, `PathX_GetPlaying` 0x2c1190, `PathX_SetVariable` 0x2c1288, `PathX_ClearEvents`
  0x2c1380, `PathX_GetQueuedEvents` 0x2c1430, `PathX_GetCurrentEvent` 0x2c1500, `PathX_PostEvent` 0x2c15c8,
  `PathX_JumpToNode` 0x2c1890, `PathX_SetPitch` 0x2c1b98. `PathDriver_GetTrackBytes` 0x2231a8: for n > 0,
  `SndStream_CalcMemSize` + 0x20000, else 0.
- Music: `Song_GetPlayingNode` 0x224768 (the first word `PathX_GetPlaying` answers), `Song_IsBankReady` 0x2249c0
  (1 unless +0xfc is clear and the bank (+0xa3c table, 0x60 each) is loading with its handle's state, 0x2d14d0,
  not 1), `MusicSys_CheckSongBank` 0x2259d0 (the bank not loaded: +0xfc cleared, the system's +0x24, and with its low
  two bits clear `MusicSys_LoadSongBank`).
- Sound events: `SndEvent_Tick` 0x21ea48 (in use: the countdown down 10, under 5 the callback, direct or by vtable
  index; a nonzero answer clears the event), `SndEvent_SetTimes` 0x222ab8 (+4 and +8 the same value; from
  `SndEvent_Set` and `SndEvent_Clear`). `BankInstance_SetHandle` 0x20aba8 (+0xc the handle, +0x10 the program; from
  `SndSys_PlayPending`). `SndQueue_StartLastVoice` 0x2212a0 (from `WorldEmitter_Update`: `CrowdBox_StartSound` on the
  last queued entry, the handle `<< 8 |` the entry, the count down one; -1 without a table at +0x372c).
- Speech: `SpeechSys_DrainCutsceneRing` 0x230ff8 (from `CamScript_Update`), `Speech_TriggerIndexedLine` 0x2314e0
  (0x4008010 with the word at 0x3a2750 + 4i and the mode mask). From `cBoarder::vf10` 0x11a348:
  `Speech_OnPlaceChange` 0x233ba0 (event bit 0xc, (the rider, place before, place now); row E1b2g7d3, checked in
  `tests/speech.rs` op 52: a player's rider, roll 6, not the tutorial, no replay, the race object's (gApp+0x730 →
  +0x1c) +0x88 above 1, the listener; 0x1002049 with 1 when the game object's (gApp+0x730) +0xa4 is the rider, 2
  when its +0x124 is, else 0, the place mask and `Speech_WipeoutChance`; inferred: +0xa4 / +0x124 are players 1 and
  2's riders), `Speech_OnEventBit13Or14` 0x234558 (roll 0xe, 0x1002051 with 2 for bit 0x14, else
  1), `Speech_OnEventBit15` 0x234610 (roll 0xf, 0x1002053), `Speech_OnEventBit16` 0x233740 (roll 0x12, the listener,
  0x1002056), and the event's sound `Audio_SetEventBitSound` 0x21c0a0 (the music zones, below). The bits' meaning is
  not known, so the names say the bit.
- The music zones (row E1b2g7d1, proven; `musicsys::set_event_bit_sound` / `event_bit_off_timer`, checked in
  `tests/musicsys.rs` cases 36 and 37): `Audio_SetEventBitSound` 0x21c0a0 (the audio object, the rider, the event, on)
  takes race-line event bits 2..7: 2 / 4 / 6 are zones 1 / 2 / 3, 3 / 5 / 7 an inner part of the same zone. On, from
  the rider `Audio_GetListenerRider`(−1) gives (kept at +0x6e58 whatever the bit): a zone sets +0x6e5c to it and, with
  none playing (+0x6e50 = 0), plays it (+0x6e50 and the air loop's phrase +0x3704 the zone, `Audio_MusicEvent` 1 / 3 /
  5); an inner part sets +0x6e60 and, its zone playing, +0x6e54. Off, from the rider kept: if the zone is the one
  playing (inner: +0x6e54 is it) +0x6e5c (+0x6e60) is cleared and `Audio_ScheduleEventBitOff` 0x21c348 schedules
  `Audio_EventBitOffTimer` 0x21c370 1000 ms later (`SndSys_ScheduleEvent`, the doubleword 0x39f118, the bit as the
  event's second word, +0x1c). The timer: a zone the rider is back in (+0x6e5c / +0x6e60 the zone again) or, for a
  zone, an inner part marked (+0x6e54) stays; else +0x6e50, +0x3704 (and for an inner part +0x6e54) are cleared and
  `Audio_MusicEvent` 2 / 4 / 6 sent; it answers 1 (done). So the music's events 1..6 are the zones' in and out, and an
  inner part's end takes its zone's music out with it. Its jump tables: 0x39f0e0 (on), 0x39f100 (off), 0x39f120
  (timer). The app's music host (`musichost::MusicHost::event_bit_sound`) runs it for the race's riders, the player
  being the listener. Without the disc (row E1b2g7d6b), `src/pathmusic.rs`'s `WalkZones` runs the same ported
  `musicsys::set_event_bit_sound` 0x21c0a0 and `musicsys::event_bit_off_timer` 0x21c370 on a minimal memory image and
  1 s timer queue, feeding events `1..=6` into `Shared::events` and exposing `+0x6e50` through `PathMusic::zone()`.
- Not settled: 0x233e10 (roll 9, 0x1002046 with 1; its one caller 0x219258 has no callers and fires it when a
  value at +0x18 → +0x1c passes 0.875; `speech.rs` calls it `on_boost_full`, unproven), 0x223a90 (0x2d2d50 on a slot
  unless its byte +0xe is set; from `Path_OnDriverUpdate`), 0x2d14d0 (the sound library's bank-handle state, prefix
  unknown).

## Names from F1c batch 24 (proven)

- `AsyncSys_PopNext` 0x209aa0: `AsyncSys_PopQueue(sys, 0)`; the flag, when set, empties all four queues as well.
- `BankInstance_SetStream` 0x20abb8 (+0xc the stream, +0x10 its name, +0x50; from the bank manager's vf14),
  `BankInstance_SetHandleCopy1` 0x20abf8 (the same code as `BankInstance_SetHandle`; from `MidiSys_PlayPending`).
- `BankInstance_SetPan` 0x20ac50: only when the pan moved by 0x200 or more (+0xac the last); by kind +0: 1 sound
  (`SndHandle_SetPan`), 2 MIDI (`SndMidi_SetPan`), 3 stream (`Stream_SetPan`). From `BankInstance_UpdatePositional`.
- `Stream_SetPan` 0x229348 (`SND_Lock`, `SndStream_SetPan` on +4), `SndStream_SetPan` 0x2d2eb8 (stores the two
  values at +0xfc/+0xfe and calls `SndHandle_SetPan` on its handle; −8 without a stream).
- `SpuAlloc_PopRecord` 0x2266a8: takes a record (0x18 bytes from +0xc) off the sound manager's free list (+0x310,
  link +0x14); 0 when empty. From `cPS2SoundManager` vf3, the sound-memory allocator.

Still unclear: 0x20a268 (bank manager vf11's record setup), 0x21e7e0 / 0x2215a8 (`SND_Lock` around 0x2d6a18, which
sets each voice's byte +0x2b and recalculates its pitch), 0x229658 / 0x2296b0 / 0x22a1e0 (0x2d2d50 sets a stream
request's +0x28), 0x228b88 / 0x228c80 (speech slot +0x348; four triggers with 0x343708 set), 0x2168f8, 0x222ae0,
0x223128, 0x2248f8, 0x226e58, 0x2c2040; the front end's music cues 0x262ad0..0x262ca0 are calls to `cFE3DSound`
vf12..vf15 and vf20, whose meaning is still open.

## Names from F1c batch 25 (proven)

EA's sound library (the `SNDAUTHOR Dave Mercier` one, 0x2cf000..0x2e5000), named from its code and callers.

- Setup: `SND_GetConfig` 0x2cfeb0 (the first call fills the defaults with `SND_SetDefaultConfig`; then copies the
  0x108-byte config at 0x350fb8 out), `SND_SetConfig` 0x2d0080 (copies it back in). `SND_Init` calls both.
  `SND_BuildPanTable` 0x2d6618 (from `SND_Init`: the pan table at 0x351398, rows of 6 levels by speaker mode
  0x350ff3, through `Snd_PanCurve` 0x2d65f0 = 2x − x²/127), `SND_GetPanLevels` 0x2d68a8 (the row for pan >> 8, each
  level × 0x102). `SND_SetMasterVolume` 0x2d2f90 (0x351191, 0x7f at init; recalculates every playing voice).
- Ticks: `SND_Tick` 0x2d0698 (the default tick at 0x3511a0: counter 0x35119c + 1, then the `SND_AddTickCallback`
  list), `SND_RunTicks` 0x2d05a0 (from `SND_MixThread`: runs the tick until the counter catches up with
  calls × 100 / rate). `SND_StartStreamPoll` 0x2d0548 adds `SND_StreamPollTask` 0x2d0520 (`SND_RunStreamTasks`)
  as a poll task once.
- Memory: `SndMem_Alloc` 0x2d0b98 (16-byte aligned, from the heap at 0x351210), `SndMem_ClampSize` 0x2d0ac0.
  Sound RAM: `SpuMem_Alloc` 0x2de640 / `SpuMem_Free` 0x2de848 (kind 0x100 goes to `sceSifAllocIopHeap` /
  `sceSifFreeIopHeap`; otherwise 64-byte blocks in a sorted table at 0x353c80), `SpuMem_GetLargestFree` 0x2de998
  (returns the size, writes the address), `SpuMem_ClampRange` 0x2de5c8 (to 0x353c7a..0x353c7c). Thunks:
  `SND_SetSpuRange` 0x2d0a80 (`SpuMem_SetRange`), `SND_GetLargestSpuFree` 0x2d0aa0.
- Transfers to the IOP: `SndXfer_Queue` 0x2de108 (a 28-entry queue at 0x353328, 16 bytes each, with a priority byte
  +0xe; kind 0x100 is sent at once with `sceSifSetDma`), `SndXfer_Upload` 0x2de258 (in 0x1000-byte pieces),
  `SndXfer_Kick` 0x2de088, `SndXfer_StartNext` 0x2ddeb8 (highest priority, then lowest id: `sceSifSetDma` and
  `sceSifSendCmd`), `SndXfer_IsDone` 0x2de368, `SndXfer_OnDone` 0x2de3b8; `SND_OnIopReply` 0x2db690 (the IOP's reply:
  kind 2 = a transfer done, kind 0 = an RPC answer, signals the semaphore). Thunks `SND_Upload` 0x2dddc8,
  `SND_IsUploadDone` 0x2ddde8.
- Banks (slots of 0x10 at 0x3511fc): `SndBank_Register` 0x2d0f98 (from `BankSlot_Load`, `PathX_LoadBank`,
  `AsyncSys_Update`: uploads the bank's sample data, flag +0xc while loading), `SndBank_Unregister` 0x2d1200 (−1 =
  all; stops its voices first), `SndBank_Check` 0x2d13d8 (−8 bad slot, −18 still loading),
  `SndBank_GetResidentSize` 0x2d1428 (header +8), `SndBank_Relocate` 0x2d1448 (copies that part elsewhere and
  points the slot at it), `SndBank_IsPlaying` 0x2d14d0 (1 while a voice of the bank, voice +0x12, is alive).
  `musicsong.rs` calls 0x2d14d0 `SND_HANDLE_STATE`; the value it reads is this one (Rust left unchanged).
- Streams: `SndStream_Create` 0x2d24e0 (behind `SndStream_Open`; slots at 0x350768), `SndStream_CalcSize` 0x2d2a88
  (n × 0x2c + 0x124 + the voice's size), `SndStream_UpdateAll` 0x2d2270, `SndStream_ParseChunk` 0x2d20c8 (EA's
  chunks: `SCHl` → `SndStream_OnHeaderChunk` 0x2d1b70, `SCCl` → `SndStream_OnCountChunk` 0x2d1e30, `SCDl` →
  `SndStream_OnDataChunk` 0x2d1e88, `SCEl` → `SndStream_OnEndChunk` 0x2d2090), `SndStream_StartVoice` 0x2d17b0,
  `SndStream_RemoveQueued` 0x2d1960, `SndStream_ConsumeBytes` 0x2d1ab8, `SndFormat_BytesPerSecond` 0x2d1840 (rate
  × channels × bytes per sample × 256: 0x92 for codec 5 = PS2 ADPCM's 16 bytes per 28 samples, 0x200 for 8 = PCM16,
  0x88 for 10, 0x33 for 4), `SndStream_QueueHandle` 0x2d2db0 (`SndStream_Queue` mode 2: an existing request),
  `SndStream_SetLowWater` 0x2d2f50.
  - The prebuffer: `SndStream_Queue`'s second argument goes to the request's +0x28; `SndStream_IsPrebuffering`
    0x2d2178 holds the request while its buffered time (bytes × 1000 / rate) is under that many ms, then clears
    it. `SndStream_SetPrebufferMs` 0x2d2d50 sets it. Its callers, unclear in batch 24: `Stream_ClearPrebuffer`
    0x229658 (0 on the current request), `Stream_ClearRequestPrebuffer` 0x2296b0, `StreamSys_ClearRequestPrebuffer`
    0x22a1e0 (from `Sfx_PlayClipSound`), `PathX_SetTrackPrebuffer` 0x223a90 (its a1, unless the track's byte +0x16
    is set; `pf.rs` calls it with 0).
  - The stream's voice (table 0x358c38): `SndStreamVoice_CalcBaseSize` 0x2df238 (n × 0x20 + 0x7c),
    `_CalcMemSize` 0x2df248, `_Create` 0x2df278, `_Play` 0x2df3b0, `_AddBlock` 0x2df6f8, `_GetFreeBlocks` 0x2df840,
    `_GetQueuedBytes` 0x2df878, `_Stop` 0x2df8c8, `_Destroy` 0x2df978.
- MIDI: `SndMidi_RunEvents` 0x2d3f00 (from `SndMidi_Tick`; by status byte: 0x80 `SndMidi_NoteOff` 0x2d3b90, 0x90
  `SndMidi_NoteOn` 0x2d39c8, 0xb0 `SndMidi_OnController` 0x2d3c30, 0xc0 the program byte, 0xe0
  `SndMidi_OnPitchBend` 0x2d3e18, meta 0x2f end of track: `SndMidi_Stop` once `SndMidi_VoicesDone` 0x2d3938).
- Voices (0x88 each at 0x3511f8; each channel's work is done by the software mixer below):
  `SndVoice_StopChannels` 0x2dc340, `SndVoice_UpdatePitch` 0x2dc4e8, `SndVoice_UpdateVolume` 0x2dc8e8,
  `SndVoice_UpdatePan` 0x2dd560 (from `SndHandle_SetPan`), `SndVoice_UpdateFxSend` 0x2dc6f0,
  `SndVoice_CalcFxSend` 0x2dfef0 (+0x5c × +0x5d × the bus level at 0x351204/0x351205/0x351206 >> 14 into +0x5e/+0x5f),
  `SndHandle_SetFxSend` 0x2dfcf0, `SndVoice_SetLowpassHz` 0x2dcdf0 (Hz / (rate / 2)), `SndVoice_GetPosition`
  0x2dde08, `SndVoice_AddFx` 0x2deb38 / `SndVoice_RemoveFx` 0x2debf8 and their `SndHandle_` loops 0x2d3718 /
  0x2d3780. `SndPlayParams_SetDefaults` 0x2dfe78 (volume 0x7f, pan 0x40, +0x10 = 8), `Snd_RandRange` 0x2dff90
  (random ±x, x clamped to 0..0x10000).
- Software mixer (channels of 100 bytes at 0x358e80): `SoftMix_Init` 0x2e0348 (from `SND_LoadIopDriver`),
  `SoftMix_Shutdown` 0x2e0538 (from `SND_StopDriver`), `SoftMix_Mix` 0x2e09e8 (from `SND_MixThread`),
  `SoftVoice_Start` 0x2e0640 (picks the decoder by codec), `_Stop` 0x2e08e0, `_SetVolume` 0x2e0980, `_SetFxSend`
  0x2e1000, `_GetPosition` 0x2e1030, `_SetPitch` 0x2e1078 (adds a resampler, id 0xa0), `_SetLowpass` 0x2e12a0 (adds
  a one-pole filter, id 0x28, while the value is under 1.0), `_AddFx` 0x2e1360, `_RemoveFx` 0x2e13f8 (by id).
  `SndMix_ClampToPcm16` 0x2e3b2c (>> 7, clamped). Effects are pulled through `SndFxChain_*`: `SndFx_PcmOut_Init` /
  `_Pull` 0x2e3a48 / 0x2e39d0 (`Snd_FloatToPcm16`), `SndFx_Lowpass_Init` / `_Pull` / `_SetCoef` 0x2e3cc0 / 0x2e3c00
  / 0x2e3c90, `SndFx_Fir_Init` / `_Pull` / `_Process` / `_Design` 0x2e3e08 / 0x2e4280 / 0x2e3ce8 / 0x2e3fe0 (9 taps,
  symmetric; cut-off 2f / rate, at most 0.8; `_DesignUnity` 0x2e4238 gain 1.0, `_DesignGain` 0x2e4260),
  `SndFx_Resample_Init` / `_Pull` / `_Interp` / `_SetStep` 0x2e4a78 / 0x2e46e8 / 0x2e45a0 / 0x2e46c8 (16.16 steps).
  Maths: `SndMath_Sin` 0x2e3e40 / `SndMath_Cos` 0x2e3f10 (Taylor series, angle wrapped at 2π), `SndMath_ISqrt`
  0x2e4bd8. `SndBits_Write` 0x2d6c08 (the writer beside `SndBits_Read`).

Still unclear: 0x2bb090 (x << 2), 0x2cfe90 (`printf` of a1, no callers), 0x2d0e98 (runs the callbacks at 0x3511d4
for each of a record's pending items), 0x2d1570, 0x2d1680 / 0x2dd990 (bank layer fix-ups), 0x2d1a80, 0x2d2dd8
(`SndStream_Create` with a1..a5 moved and 1), 0x2d3358 (largest time left of a handle's voices), 0x2d3548 /
0x2d35f8 / 0x2dd188 / 0x2dd0d0 / 0x2dd278 / 0x2dd388 / 0x2dd3f0 (effect-bus setup, flags 0x10/0x20/0x40),
0x2d4ab0 / 0x2d4ae8 (voice picking), 0x2d4f58 / 0x2dacb0 (a voice's end), 0x2d59d8 / 0x2d5e18 / 0x2d60b0 (playing a
bank sound), 0x2d6910, 0x2d6a18 (voice +0x2b), 0x2dfda0 (from `SndMidi_NoteOff`), 0x2dd9c8, 0x2dcc88 / 0x2dcd40 /
0x2dced0 / 0x2e1138 / 0x2e11e8 / 0x2e4300 / 0x2e4480 / 0x2e4500 (two more per-channel effects), 0x2def00, 0x2df1d8,
0x2df8c0 (returns −15), 0x2df9b8 / 0x2dfc08, 0x2dffe8, 0x2e00e0, 0x2e0100, 0x2e0610, 0x2e0630, 0x2e0828, 0x2e08a8,
0x2e0c10 / 0x2e0c40 / 0x2e0c90 / 0x2e0ff0 (an effect with a 2000-tick timeout), 0x2e1130 and 0x2dc338 (empty), the
three decoders installed by 0x2e1530 / 0x2e1578 / 0x2e15c0 (0x2e1600..0x2e2848, 0x2e28c8, 0x2e2c50..0x2e3620), the
VU0 audio codec 0x2d6ad0..0x2da8d8 (0x2d6ad0 installs its three callbacks at 0x353d40), 0x2daee8, 0x2db3b8,
0x2db738.

## Names from F1c batch 26 (proven)

Read in Ghidra (`SLUS_203.26`) and checked against the ported Rust code where there is some.

- **Speech library voice and row logic** (`game/src/speechplay.rs`, which named them only by address and Rust
  function): `SpeechLib_FindVictimVoice` 0x2bbdd0, `SpeechLib_PickVoice` 0x2bc048, `SpeechLib_ClaimVoice` 0x2bc320,
  `SpeechLib_RunGroup` 0x2bc4c0 (no callers), `SpeechLib_StartVoice` 0x2bc5e0 (from `SpeechLib_Service` and
  `SpeechLib_StartVoice0`), `SpeechLib_CollectRows` 0x2bcb30, `SpeechLib_WeightSum` 0x2bcd08, `SpeechLib_OrderRows`
  0x2bcdd8, `SpeechLib_BuildEvent` 0x2bd078, `SpeechLib_ShuffleRows` 0x2bd218, `SpeechLib_NextCombo` 0x2bd2e8,
  `SpeechLib_FindCombo` 0x2bd370, `SpeechLib_SelectRow` 0x2bd430, `SpeechLib_SelectRows` 0x2bd6a8,
  `SpeechLib_FireParams` 0x2bd798 (callback 0x348de8), `SpeechLib_PlayRows` 0x2bd928 (callback 0x348de0),
  `SpeechLib_RunQueue` 0x2bdc98, `SpeechLib_ParamTest` 0x2bddf0, `SpeechLib_StartEvent` 0x2bde40,
  `SpeechLib_StartVoiceEvent` 0x2be140 (callback 0x348df0), `SpeechLib_HasValue` 0x2be218, `SpeechLib_GetRecord`
  0x2be2b0, `SpeechLib_RecordCallback` 0x2be310, `SpeechLib_ParamMasks` 0x2be468, `SpeechLib_GetRowInfo` 0x2bea48.
  Each one's callees, callers and globals match its doc comment in `speechplay.rs`.
- **The audio system's pending-sound queue** (`game/src/sndqueue.rs`):
  - `SndSys_PushEntry` 0x2210e8: `++count` and the entry's defaults (Rust `queue_push`), from `WorldEmitter_Update`.
  - Four out-of-line copies with no callers and no vtable word: `SndSys_PushEntryCopy1` 0x20d6b0 (the same code as
    0x2210e8), `SndSys_PushEntryKind` 0x20d4d0 (and kind +0xa40 = arg), `SndSys_PushEntryKindId` 0x20d2d8 (kind and
    id +0xa44), `SndSys_PlaySoundVolume` 0x20ce30 (kind, id, volume clamped 0..127 into the record and kept in +0x3c,
    then `SndSys_PlayPending`).
  - `cBankSys::PlaySound` 0x20d0d0 (was vf12; slot +0x6c of the vtable 0x39e878, also slot 12 of cController's):
    an entry with kind and id, then `SndSys_PlayPending`. `cBXAudio::PlayFESound` 0x20eaf0 overrides the same slot.
  - `SndSys_EchoCallback` 0x20c680 (made a function in Ghidra): the delay echo's scheduler callback (event words
    0x39e874 / 0x39ecf4), Rust `sndplay::echo`.
- **Music:** `Song_SetSoundDelay` 0x224a50 (the song's +0x11c/+0x120/+0x124 into words 1, 2, 0 of the entry's
  +0x74 row); `Music_AirLoopEvent` 0x225850 (the air-loop event's callback, word at 0x3a009c; calls the system's
  virtual +0x74). This settles 0x225850 from the batch 14 unclear list.

## Names from F1c batch 27 (proven)

- **The rider's loop sounds.** Each start function queues a loop at the rider (+0x140) with an update callback in
  the entry's +0x44 (a pointer-to-member word pair `0xffff0000, fn`; the same pairs sit at 0x39eb38..0x39eb58):
  - `Sfx_StartGlideLoop` 0x210048 (from `Sfx_StartRiderLoops` and its own update): the human's rider (+0x41c = 1)
    gets zboard program surface·8 + 4 with `Sfx_UpdateGlideLoop` 0x21b508 (made a function in Ghidra) and pending
    volume 40; an AI rider program surface·8 + 6 with `Sfx_UpdateAiGlideLoop` 0x21b628 and 50.
  - The updates, per tick: `Sfx_UpdateScrapeLoop` 0x21b440 (curves 5 and 6 of `Sfx_ImpactSpeed` while +0x424 = 2),
    `Sfx_UpdateGlideLoop` (GLIDE programs at cBXAudio +0x745c), `Sfx_UpdateAiGlideLoop` (AIGLIDE, +0x777c, only
    while +0x424 is 2 or 3), `Sfx_UpdateCarveLoop` 0x21b718 (CARVE, +0x7a9c; restarts `Sfx_StartCarveLoop` when
    the surface changes). The program's volume goes to the instance's +0x64 (divided by `Boarder_TickSfxFadeIn`,
    0 while +0x5ae4), its bend to `BankInstance_SetPitchBend` 0x21e7e0.
  - `BankInstance_SetPitchBend` 0x21e7e0: `SndHandle_SetPitchBend` 0x2d6a18 under `SND_Lock` (each voice of the
    handle: byte +0x2b = bend, then `SNDVoice_CalcPitchMult` and `SndVoice_UpdatePitch`; also from
    `SndMidi_OnPitchBend`). This settles 0x21e7e0 and 0x2d6a18 of the earlier unclear lists; 0x2215a8 (the same body
    on an object not proven to be a bank instance, no callers) stays open.
- `SndSys_UpdateQueuedSounds` 0x215658 (from `Audio_InGameUpdate`): each record of the ring `SndSys_QueueSounds`
  fills (+0x6e24 size, +0x6e28 words, +0x6e2c head, +0x6e30 tail; four words: owner, handle, end tick, flag) is
  taken off; one whose handle is 0 or still known to `BankMonitor_Find` goes back while its end tick is after the
  system's +0x80, else, with the flag set, its sound is stopped (`SndSys_StopBankSound`).
- `Sfx_PlayTakeoff` 0x216d58 (no callers): the human's rider's takeoff sound (program surface·8 + 2, volume
  impact·127/1000 kept within 64..127), the same as the end of `Sfx_OnAirEnter`.
- `Sfx_PlayClipBoardSound50` 0x21d9b0 / `Sfx_PlayClipBoardSound51` 0x21d680 (from `Sfx_PlayClipSound` for clip
  events 0xd0 / 0xd1): the human's rider only, kind 1, id 0x50 / 0x51, volume 127.
- The cues of `Music_UpdateMeterCues`, kind 5 on slot 6: `Music_PlayMeterCue1` 0x21ddc0 (id 1; handle kept at
  +0x7458; when the watched rider's +0x24 drops below 2.7), `Music_PlayMeterCue2` 0x21dfe8 (stops +0x7458, then id 2;
  when +0x24 reaches 0), `Music_RestartMeterCue` 0x21e248 (stops +0x7458 and plays kind 5 without setting an id, so
  the entry keeps the id word it had; when +0x58a8 went past the stored count).
- Queue entry copies: `SndSys_PushEntryCopy2` 0x227350 (the same code as `SndSys_PushEntry`), `SndSys_ResetEntry`
  0x227508 (the same without `++count`: the current entry back to its defaults). No callers.
- `MidiSys_PlayEventCallback` 0x222798 (word at 0x39fd84, before the cMidiSys vtable): a scheduled event (+0x18
  slot, +0x1c kind, +0x20 id, +0x24 volume) pushed with `MidiSys_PushEvent` and played; returns 1. The MIDI twin of
  `SndSys_EchoCallback`.
- `SpeechSys_PlayEventAnySlot` 0x228ae8 (from 0x227b24, not a function in Ghidra): `Speech_PlayEvent` on slot 0,
  then slot 1 (+0x3718); when the slot that played is +0x3724 the callback +0x3720 gets the result.
- Not settled: 0x215f18 (no callers: kind 0 id 0x32 at a rider, volume curve 3 of the length of the two objects'
  +0x150 sum, then `SndSys_QueueSounds`, like `Sfx_OnWallHit`), 0x219258 (pointer-to-member at 0x39eb5c),
  0x2215a8.

## Names from F1c batch 28 (proven)

- `SpeechEvt_Post8000` 0x22fae0 .. `SpeechEvt_Post8005` 0x22fca8: each zeroes a 0x50-byte event, sets the id
  0x8000..0x8005 and its argument words (one for 0x8000, two for the others) and calls `SpeechLib_PostEvent`,
  like the named `SpeechEvt_Post*` beside them. None has a caller.
- `SndEvent_ClearStreamPrebuffer` 0x22a2d0 (event, record): `SndStream_SetPrebufferMs`(record+0x1c, 0), returns 1.
  It is the callback word of the 8-byte record at 0x3a0420 (0, −1, 0x22a2d0) that `speechsys.rs` passes to the
  scheduler, so a delayed speech stream starts when its delay runs out.

## Names from F1c batch 29 (proven)

EA's sound library, from the batch 25 unclear list and the `sdk?` rows at 0x2e4c08..0x2e5528 (EA's code, not
Sony's):

- The software reverb (the effect-bus flag 0x10; "reverb" is our word for it, inferred from what it does:
  delay lines with feedback, damping and left/right gains):
  - `SoftReverb_Setup` 0x2e4ca0 (rate, preset): frees the old lines, then for each of 3 stages the preset's
    tap count (byte +4 + stage) and per tap (4 bytes from +8): pan as (b3·128/127, 128 − that) scaled by
    (preset byte 7 + 100) / 350, feedback ±(b2·128/127), and a delay of `SndMath_MsToPrimeSamples`(rate,
    big-endian 16-bit ms at the tap) samples, each line `SndMem_Alloc`ed and zeroed; ends in `SoftReverb_Clear`.
    Called from 0x2dd278 with preset 0x351208 (param 1) or 0x358b80, which then installs `SoftReverb_Process`,
    `SoftReverb_Clear` and `SoftReverb_AddInput` at 0x358cd0 / 0x358cc8 / 0x358ccc (all three cleared to 0
    when it is turned off).
  - `SndMath_MsToPrimeSamples` 0x2e4c08 (rate, ms): rate·ms/1000, at least 3, raised to the next prime (trial
    division up to `SndMath_ISqrt` + 1).
  - `SoftReverb_FreeBuffers` 0x2e4ec0: `SndMem_Free` of each of the 11 line buffers (0x35aba4, stride 0x24).
  - `SoftReverb_RunDelay` 0x2e4f98 (line, n, in, out): one delay line over n samples, 4 at a time after the odd
    ones: out = (in>>7)·g5 + delayed, written back = (out>>7)·g4 + in, then a one-pole damping
    (state = g8·(w>>7) + (state>>7)·g7) on the written sample.
  - `SoftReverb_Process` 0x2e0c90 (n): unless paused (0x358cd4), counts the idle ticks (0x35a6c0) and below
    2000 runs every line through the three input/output buffers (0x358ec0, 0x3596c0, 0x359ec0), wrapping
    at each line's length.
  - `SoftReverb_Clear` 0x2e0c10: idle count 2000 and the 0x800-byte input buffer 0x358ec0 zeroed.
  - `SoftReverb_AddInput` 0x2e0c40 (voice, …, channel): when the voice has samples (+8), the add hook
    (0x358e84, set by 0x2e0610 to 0x2e4af8) mixes them into the input buffer at the channel; idle count 0.
  - `SoftReverb_SetPaused` 0x2e0ff0: the 0x358cd4 word (from `SND_StopDriver` and 0x2db738).
- `SndMix_AddSat32` 0x2e4f18 (bytes, src, dst): dst += src with 32-bit saturating adds (`paddsw`), 64 bytes a
  loop (from `SoftReverb_Process`).
- `Snd_ReadBEInt` 0x2e5528 (bytes, n): an n-byte big-endian integer, sign-extended for n = 1, 2, 3.
- Voice groups (0x88-byte records at 0x3511f8; soft voices are numbered after the hardware ones, the counts at
  0x350fe3 / 0x350fe4): `SndVoice_GetHead` 0x2e5218 (the record's +0x28, or itself when −1) and
  `SndVoice_GetChannelIndex` 0x2e5250 (its place 1..5 in the head's list at +6; 0 when none);
  `SoftVoice_StartChannels` 0x2e52e8 (from `SndStreamVoice_Play`: for a voice with flag 4 and not 8 at +0x24,
  `SoftVoice_Start` on each of its +0x23 channels, then pitch, pan, effect send, 0x2dcc88 / 0x2dcd40,
  low-pass, 0x2dced0, and 0x2e0828 on each channel).
- `SoftVoice_StopAndNotify` 0x2e08a8: `SoftVoice_Stop` and the done hook 0x358cc0 (from `SoftMix_Mix`).
- `Mem_DeleteIfFlag5`..`9` (0x1956f0, 0x195710, 0x20a8c0, 0x2229b0, 0x260fa0): the same body as
  `Mem_DeleteIfFlag1` (`Mem_Delete` when bit 0 of the second argument), at the end of `ReplayMgr_Free` (two),
  `~cBankMonitor`, `~cMonitor` and `Course_FreeCollision`.

Still unclear: 0x2e5490 (the index in 0x358c38 of the entry whose voice validates to the argument), 0x2e00e0
(+8 = 1.5 · (+0xc · +4) / 32768), 0x2e0828, 0x2e0610, the three return-0 stubs 0x2e52d0 / 0x2e52d8 / 0x2e52e0
(from `SndStreamVoice_CalcMemSize`, `_Create`, `_Destroy`), 0x2dd278 (flags 0x20 / 0x40 paths), and the
earlier batch 25 list.

## Names from F1c batch 30 (proven)

- `Audio_SetMusicFx` 0x212270 / `Audio_GetMusicFx` 0x21e688: set / get the audio word +0x3844. Set by
  `Profile_ApplyAudioSettings` 0x161a98 and the sound options screen (`cFE3DSound` vf34 0x270b18, after the five
  volumes and the speech level; vf54 0x271130); read by `Sfx_SpinTrickStart` 0x218b78 (the spin sound 0x77 in
  slot 4 plays only when it is set), `Profile_SyncAudioSettings`, `cFE3DSound` vf53 and `Audio_TrickyTrigger`
  0x21c610. What the flag means is inferred (musichost.rs: "music on"; career.rs: "the output mode").
  `Audio_GetMusicFxThunk` 0x21e690: a wrapper with no callers.
- `SpeechLib_AddEventBank` 0x2bac78 (bank): a bank with the halfword 0x803 header; reads its kinds
  (`SpeechBank_GetKinds`), refuses (0) if one of the 8 slots {bank, word} at 0x348e08 has the same kinds (+9, +8),
  else stores it in the first free one and returns 1. `SpeechLib_RegisterEventBank` 0x2bad70 (bank, i): calls it
  only when i < 8 (speechload.rs REGISTER; caller `Speech_LoadEvents` 0x227d70). `SpeechLib_RegisterEventBank0`
  0x2bada0: (bank, 0), no callers.
- `SpeechLib_Printf` 0x2bec68: an empty variadic (stores its arguments and returns), no callers.
- `AsyncSys_CancelAll` 0x209a98 (sys): `AsyncSys_PopQueue(sys, 1)`, the flag that empties all four queues.
  Callers: `AsyncSys_Shutdown`, `Audio_Shutdown`, `Audio_ShutdownRace`, `Audio_StopMusicAndSpeech`.

## Names from F1c batch 31 (proven)

- Stream voices: `SndStreamVoice_GetBuffer` 0x2df9b8 (voice, channel, &addr, &flag): the stream record
  0x358c38[voice]; per channel a ring of buffers (+8 read index, +0x14 counts, +0x20 ring size, +0x24 master
  index); calls the record's +0x34 callback when a buffer is used up; returns the size or −1.
  `SndStreamVoice_Consume` 0x2dfc08 (voice, channel, n): for the master channel (+0x22) takes n from +0x2c and calls
  the +0x38 callback (voice, n, +0x3c).
- Soft-mixer decoders. `SoftVoice_Start` 0x2e0640 picks an init function from the table 0x358cd8[codec base +
  variant] and a state size from 0x358d44[...]. Codec base: 7 / 8 → 3, 9 → 0 (+0x14 flag 0: no copy), 10 → 6,
  4 → 9, 0xe → 12, 0xf → 15, 0x10 → 18, 0x40 → 21, else 0. Variant: one-shot 0, loop 1 (when the loop argument
  > 0), stream 2 (data from the stream voice). An init sets state +4 to the pull function and the args block's
  [8] to the position getter (kept at voice +0x48). Registered by `SoftMix_Init`:
  - PCM16, codecs 7 / 8 (`SoftMix_RegisterPcm16` 0x2e1530, states 0x20 / 0x24 / 0x28): `SndPcm_InitOneShot`
    0x2e1ab0, `SndPcm_PullOneShot` 0x2e19e8 (copies up to the length +0x18, pads with zeros, −1 when done),
    `SndPcm_GetPosOneShot` 0x2e19e0 (+0x14), `SndPcm_InitLoop` 0x2e1ba8, `SndPcm_PullLoop` 0x2e1af0 (from the end
    +0x1c back to the loop start +0x18), `SndPcm_GetPosLoop` 0x2e1ae8, `SndPcm_InitStream` 0x2e1d08,
    `SndPcm_PullStream` 0x2e1be8 (through `SndStreamVoice_GetBuffer` / `_Consume`).
  - XA ADPCM, codec 10 (`SoftMix_RegisterXa` 0x2e1578, states 0x6c / 0xb4 / 0x74). Proven by the coefficient
    table 0x35a700 = (0, 0), (240, 0), (460, −208), (392, −220) and frames of 1 header byte (coefficient index in
    the high nibble, shift = low nibble + 8) and 14 bytes = 28 samples, MMI `phmadh`, clamped to ±32767:
    `SndXa_DecodeFrames` 0x2e28c8. `SndXa_InitOneShot` 0x2e1fa8, `SndXa_PullOneShot` 0x2e1d80,
    `SndXa_GetPosOneShot` 0x2e1fa0 (+0x28), `SndXa_InitLoop` 0x2e24b8, `SndXa_PullLoop` 0x2e2280,
    `SndXa_DecodeToLoopEnd` 0x2e1ff0 (whole frames up to the loop end +0x30, then back to the loop start +0x2c;
    the samples left over are kept at +0x44), `SndXa_GetPosLoop` 0x2e24b0, `SndXa_InitStream` 0x2e27c0,
    `SndXa_PullStream` 0x2e2510, `SndXa_TakeBuffered` 0x2e2848 (copies min(n, kept) kept samples out, moves the
    rest down).
  - MicroTalk, codec 4 (`SoftMix_RegisterMicroTalk` 0x2e15c0, states 0xd6c / 0xd78; one-shot and stream only).
    `SndMt_ParseHeader` 0x2e3070 reads bits 1, 4 (0x20 − x), 4 (gain (x + 1) · 8.0) and 6 (64 gains, geometric
    with ratio 1.04 + 0.001 · x), clears the 12-entry arrays and the 324-float buffer. That this is EA's
    MicroTalk (UTK) is a lead from the known format; the constants are proven. `SndMt_DecodeFrame` 0x2e31e8,
    `SndMt_ReadExcitation` 0x2e2c50 (108 samples, Huffman tables 0x35a838 / 0x35aa38, or ± fixed / zero runs),
    `SndMt_InterpolateOdd` 0x2e2e98 (odd samples from 6 taps 0.59738594 / −0.11459156 / 0.01803268),
    `SndMt_RcToLpc` 0x2e2f10 (12 reflection coefficients → predictor), `SndMt_SynthSubframe` 0x2e3010 (RcToLpc,
    then 0x2e3620), `SndMt_LpcSynth` 0x2e3620 (synthesis: inferred from its arguments), `SndMt_InitOneShot`
    0x2e1760, `SndMt_PullOneShot` 0x2e1600, `SndMt_GetPosOneShot` 0x2e15f8 (+0xd68), `SndMt_InitStream` 0x2e1968,
    `SndMt_PullStream` 0x2e17d0.
- DTS output (sound mode 3). `Dts_InstallEncoder` 0x2d6ad0, called by `cPS2SoundManager` vf1 0x226168 only for
  mode 3 (which then sets manager +8 = 2): 0x353d40 = `Dts_GetWorkSize` 0x2d8de8, 0x353d44 = `Dts_Init` 0x2d8e78
  (both called by `SND_LoadIopDriver` at 0x2dbcac / 0x2dbd58 with a0 = 1 or 2 by config byte +0x3b == 5, a1 =
  config byte +0x3e) and 0x353d48 = `Dts_EncodeFrame` 0x2d9220 (called by `SND_MixThread` at 0x2dbb70 between
  `Vu0_SaveRegs` / `Vu0_RestoreRegs` when byte 0x350ff5 & 2 is set). Proven DTS by `Dts_WriteFrameHeader`
  0x2d6cc0: it writes with `SndBits_Write` the IEC 61937 preamble 0xF8724E1F, 0x000B3EE8 (data type 11 = DTS type
  I, burst length) and the DTS sync word 0x7FFE8001, then frame-header fields; the 6-bit channel arrangement is 8
  when config byte +0 == 1, else 9. `Dts_GetWorkSize` (a0 1 → ×2, 2 → ×4, else −1; a1 < 0x22 → 0xe0, < 0x43 →
  0x160, < 0x65 → 0x1e0, else −2) returns two sizes ((4·n + 0x3c)·k + 0xa8 and 4·(2n + 0x200) + 0xc00).
  `Dts_EncodeFrame` (buffers, flags, scratch): odd flags → −3; tables 0x351f00 / 0x352300 / 0x352900 by that
  0xe0 / 0x160 / 0x1e0 size (copied to the scratchpad with `Dma_ToScratchpad` when work +0xa3c is set); on a flag
  change writes a new header; per channel 0x2d7350 then 0x2d76d0 (config +0 == 1) or 0x2d7f38; finally 0x2d7af0
  or 0x2d8828. The stages and helpers are named in batch 32.

## Names from F1c batch 32 (proven)

- The DTS encoder's stages (`Dts_EncodeFrame` 0x2d9220, batch 31). Per channel:
  - `Dts_AnalyzeChannel` 0x2d7350: the channel's samples to floats (`Dts_Pcm16ToFloat` 0x2d9570: pextlh / psraw /
    vitof0) or copied in (`Dts_CopyBlocks` 0x2d9510, lqc2 / sqc2, 128 bytes a step), windowed by the frame size
    (config +4 0xe0 / 0x160 / 0x1e0 → `Dts_Window224` 0x2d95f0 / `Dts_Window352` 0x2d96d0 / `Dts_Window480`
    0x2d97e0, VU0 multiply-accumulate with the coefficient table at work +0xa24), then a chain of nine VU0 stages
    0x2d9930, 0x2d9a00, 0x2d9a90, 0x2d9bf0, 0x2d9cc0, 0x2d9d80, 0x2d9e90, 0x2d9fb0, 0x2da0d0 and 0x2da2d0, which
    writes the output with the table at work +0xa38. Those ten are left unnamed: butterflies of a filterbank, but
    which stage is which is not proven.
  - `Dts_QuantizeChannelQuad` 0x2d76d0 (config +0 == 1) / `Dts_QuantizeChannel51` 0x2d7f38 (else): 24 subbands,
    peaks from `Dts_FindPeaks` 0x2da510 (absolute max with pmaxw, 24 outputs); scale index = 7 bits from peak ×
    weight (config +0xc + 4i) through the scale table 0x351b60 (1, 1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 5, 6, 7, 7, 8,
    10, 11, 12, 14, 16, 18, 20, 23, ...) and the small-value table 0x353138. Quad: subbands 0..13 at 10 bits
    (`Dts_Quantize10Bit` 0x2da694, halves masked 0x3ff), 14..23 at 8 bits (`Dts_Quantize8Bit` 0x2da710, ppacb);
    the 5.1 version also uses `Dts_Quantize5Bit` 0x2da770 (bytes masked 0x1f).
  - Then for the frame: `Dts_PackScalesQuad` 0x2d7af0 / `Dts_PackScales51` 0x2d8828 pack the 24 7-bit scale
    indices of each channel (+4..+0x1b) into the frame as byte-swapped 16-bit words; the 5.1 one also runs
    `Dts_EncodeLfe` 0x2d7198 on the sixth buffer (param +0x14) and packs the LFE scale and 8 samples at frame
    +0x112.
  - `Dts_EncodeLfe` 0x2d7198: `Dts_DecimateLfe` 0x2da7e0 (three IIR stages, 13 coefficients at 0x353100, state at
    config +0x6c, one output per 64 inputs, 8 outputs), peak → scale index by the same table, samples × (1 / scale)
    × 28.571428 to bytes.
  - Inferred from the DTS format, not from the code: channel arrangement 8 = L, R, SL, SR ("Quad"), 9 = C, L, R,
    SL, SR (+ LFE, "51").
- `RingQueue_Destroy` 0x209b40: frees the ring's data (+4) and the ring itself when flag & 1. The ring {capacity
  +0, data +4, write +8, read +0xc} as `AsyncSys_PopQueue` reads it; used for `cAsyncSys`'s four queues (+0x9f0 /
  +0xa00 / +0xa10 / +0xa20) in `~cAsyncSys` and `~cBXAudio`, and by `Speech_FreeNarration` (+0x7dbc) and
  `Speech_FreeCharScriptSamples` (+0x7dd4).

## Names from F1c batch 33 (proven)

- `Audio_PlayFEVolumeTest` 0x2129f8: called by `cFE3DSound` vf9 0x270610 with −1, 0, 2, 3, 4 or 1. 2 and 3 play
  sound 0x40 of bank 0 on `SndMgr_GetSlot(slot)`; 4, 0 and −1 go to `Audio_PlayFESound11`; 1 plays nothing.
- `Audio_PlayPauseVolumeTest` 0x212e98: called by `PauseMenu_UpdateOptionsPage` with 0..4 when a slider's value
  (×50) changes; 1..4 play sound 0x70 on `Audio_GetVolumeSlot(n)` (audio+0x3848+0xc·n), 0 and −1 have no slot.
- Inferred: "volume test" (the sample played when a volume slider moves) is read from where they are called (the
  options pages); the sounds' contents were not listened to.

## Names from F1c batch 34 (proven)

The rest of EA's sound library (batch 25's "Still unclear" list), read in Ghidra. Voice records are the 0x88-byte
ones at 0x3511f8; the IOP shared block is 0x353314.

- **Bank sounds:** `SndPT_NextTag` 0x2dffe8 (EA's PT tag stream: skips 0xfc padding, 0xff ends, 0xfd / 0xfe are
  markers, else tag, size (0xff → 4-byte big-endian size), and the value when size < 5; also used by
  `SND_ParsePTLayer`). `SndSound_ParseHeader` 0x2d60b0 (from `SndBank_GetSoundInfo` and `SndStream_OnHeaderChunk`:
  defaults rate 0x5622 = 22050, 1 channel, codec 5; tags 0x84 rate, 0x82 channels, 0xa0 codec, 0x85 / 0x88 / 0x89 /
  0x94 / 0x95 / 0xa2 / 0xa3 sample offsets, 0x98..0x9b / 0xa4 / 0xa5 copied blobs, 0x14 up to four sub-records,
  0xa1 flags, 0x8c → play params +8; per-channel pan from 0x351214). `SndBank_GetSoundInfo` 0x2d1570 (parses one
  sound into the caller's three structs and frees the blobs again; −8 bad bank or sound).
  `SndBank_FixLayerAddrs` 0x2d1680 (from `SndBank_Register`: each layer whose flags match gets
  `SndLayer_SetSampleAddr` 0x2dd990 (its sample address = upload base + its offset from the first layer's) and
  `SndLayer_RunCallbacks` 0x2d0e98 (each of the layer's +0x17 pending items is passed, with a mode 0 / 1, to every
  callback in the list 0x3511d4, count 0x351196, set up by `SND_Init` and `SndStream_OnHeaderChunk`)).
- **Playing:** `SND_PlayBankSound` → `SndSound_PlayLayers` 0x2d5e18 (every layer whose key and velocity ranges hold
  the note gets `SndVoice_PlayLayer`; if none lives, stops them all; if more than one, they share a new group id at
  voice +0x2a and the last one gets +0x26 = 1) → `SndVoice_PlayLayer` 0x2d59d8 (for each speaker mask from
  `SndSpeaker_NextMask` 0x2def00 (the masks at 0x350ff8, count 0x350ff7, that match the layer's mask & 0x71c /
  & 0xe0): `SndVoice_Alloc`, then fills the voice: pan by `Snd_MidiPanToPan` 0x2d6910 (128 shorts at 0x351998),
  pitch in cents with random spread, volume ×param / 0x7f, envelope (+0x68 table, +0x3c slope), random picks,
  `SNDVoice_CalcPitchMult`, `SndVoice_CalcFxSend`, `SndVoice_CalcVolume`, and `SndVoice_Start`; on failure releases
  the channels and tries the next mask; −9 when no mask is left).
  `SndVoice_Alloc` 0x2d4ae8 (n channels in voices [lo, hi): first free ones (+0x65 == 0) by oldest +0x2c, then
  steals by lowest priority +0x4c (< 0x65), oldest first; `SndVoice_IsPicked` 0x2d4ab0 keeps a voice from being
  picked twice (list 0x351278); sorts the picks, stops what they played, links the extra channels to the first
  (+0x28 = first, the first's +4.. = the list), handle = counter 0x351270 (+0x100 per call) | first).
  `SndVoice_Start` 0x2dd9c8 (software voices (+0x24 & 4): `SoftVoice_Start` per channel, then pitch, pan, fx send,
  `SndVoice_SetFxA`, `SndVoice_SetDistortion`, `SndVoice_SetLowpassHz`, `SndVoice_SetFirHz`, `SoftVoice_SetPlaying`;
  flag 8 and flag 0x100 voices are hardware SPU voices: writes the start address with a sequence count
  (0x353c98 += 0x800000) into the IOP block). `SndVoice_HighestChannel` 0x2df1d8 (index of the largest channel
  number of a voice).
- **Ending:** `SndVoice_Release` 0x2d4f58 (clears +0x65 / +0x2a / +0x26 and stamps +0x2c; for a grouped voice, frees
  the group when it is the second of a pair or marks the leader +0x65 = 2), `SoftVoice_OnEnd` 0x2dacb0 (a software
  channel's end: `SndVoice_Release(channel + the two hardware voice counts)`), `SndVoice_ReapFinished` 0x2db3b8 (from
  `SND_MixThread`: hardware voices whose IOP slot reports done and which are older than 5 ticks are released),
  `SndHandle_Release` 0x2dfda0 (from `SndMidi_NoteOff`: each voice with envelope release stage +0x4f < 0 stops, else
  jumps to that stage), `SndHandle_GetTimeLeft` 0x2d3358 (largest time left of a handle's voices, from length −
  position, rate, pitch and +0x66; −7 none; `PathX_GetPositionMs`), `SndStreamVoice_StopUnsupported` 0x2df8c0
  (returns −15).
- **Effect buses (16 bytes each at 0x351200):** `SND_SetFxBus` 0x2d3548 (type, level, the two parameters; type 0
  forces level 0; then `SndFxBus_Configure` and `SND_ApplyFxBusLevels`), `SND_ApplyFxBusLevels` 0x2d35f8 (flags 0x10 /
  0x20 / 0x40 set the bus level bytes +5 / +6 / +4, `SndIop_SetFxLevel` 0x2dd3f0 (IOP block +0xb), and every voice's
  fx send), `SndFxBus_Configure` 0x2dd388 (keeps the flags at 0x353c8c and installs `SndFxBus_Apply` as the
  driver-start hook 0x353c84), `SndFxBus_Apply` 0x2dd278 (0x40 → `SndSpu_SetReverbMode` 0x2dd188 (EA's reverb ids 0,
  5, 10, 20, 30, 40, 50, 120, 110, 100 → SPU2 modes 0..9; work area end = (0x200000 − size from 0x358b98) >> 6 →
  0x353c7e; mode and the two depths into the IOP block +8..+10), 0x20 → `SndFxBus_SendConfig` 0x2dd0d0 (copies the
  bus's parameter block, or the default 0x358b80, into the shared block 0x353cdc with a change counter), 0x10 → the
  software reverb (`SoftReverb_Setup` and its three hooks, or `SoftReverb_FreeBuffers`)).
- **Software mixer:** `SoftVoice_Mix` 0x2e0100 (pulls up to 32 samples through the channel's effect chain, ramps
  each speaker level from +0x14.. to +0x2c.., mixes with the mixer hook 0x358e84, and feeds the reverb input),
  `SoftVoice_CalcGain` 0x2e00e0 (+8 = (+0xc × +4) >> 15 + >> 16), `SoftVoice_SetPlaying` 0x2e0828 (levels jump to
  their targets, state 2), `SoftMix_SetDefaultMixer` 0x2e0610 (hook 0x2e4af8, 0x358cc4 = 0x400),
  `SoftMix_SetResampleQuality` 0x2e0630 (0x358cc6; `SoftVoice_SetPitch` uses the better resampler above 0x18),
  `SoftMix_ShutdownStub` 0x2e00d8 and `SND_NoOpHook` 0x2dc338 (empty).
- **Per-channel effects:** `SndVoice_SetDistortion` 0x2dcd40 → `SoftVoice_SetDistortion` 0x2e1138 (adds effect id
  0x78: `SndFx_Distort_Init` 0x2e4500, `SndFx_Distort_Pull` 0x2e4300 (clips each sample to [lo, hi] then × gain >> 7),
  `SndFx_Distort_SetLevel` 0x2e4480 (l = x × 32000 >> 15; lo = l − 0x8000, hi = 0x7fff − l, gain = 0x3fde00 / hi);
  level ≤ 0 removes it). `SndVoice_SetFirHz` 0x2dced0 → `SoftVoice_SetFirHz` 0x2e11e8 (adds the 9-tap FIR, id 0x50,
  `SndFx_Fir_DesignUnity` at the mixer rate). `SndVoice_SetFxA` 0x2dcc88 → `SoftVoice_SetFxA` 0x2e1130 (empty in this
  build). All three act on software voices only (+0x24 & 4).
- **Config and driver:** `SND_ApplyConfig` 0x2daee8 (`SND_SetConfig`'s body: rates rounded to 24000 / 36000 /
  48000, speaker mode and voice counts clamped to the limits 0x350fbc..0x350fc0; before the driver runs it stores
  the config and the voice total 0x351198, after it only the live fields, and re-pans voices when the speaker
  mode changed), `SndIop_BuildSharedBlock` 0x2db738 (from `SND_LoadIopDriver`: lays out the uncached block at
  0x20355f80 (0x2c00 bytes) as tagged chunks 3, 2 (software reverb), 1 (mix buffers), 4, 5 (when 0x350ff5 & 2),
  6, 7, and records their addresses: 0x353314, 0x353318, 0x35331c, 0x353cdc, 0x353cd0, 0x353c9c..).
- **Misc:** `Snd_Printf` 0x2cfe90 (`printf(a1)`, no callers), `SndStream_ReleasePacketCb` 0x2d1a80 (installed by
  `SndStream_Create`: `Strm_ReleasePacket` on the stream's packet), `SndStream_OpenEx` 0x2d2dd8 (`SndStream_Create`
  with a0 moved to the sixth argument and mode 1; `SndStream_Open` passes 0, 0; used by the movie player vf1
  0x2ba560), `SndPan_ApplyQuadrantSigns` 0x2dd408 (from `SndVoice_UpdatePan`: flips the signs of the two levels by
  the quadrant of the position), `Vu0_RestoreFlags` 0x2da8d8 (from `Vu0_RestoreRegs`: rebuilds the saved VU0 status
  flags by a `vmul` of chosen ±1 / 0 / ±1e30 vectors).
- **DTS filterbank:** `Dts_AnalyzeChannel` runs ten passes between scratchpad buffers +0x600 / +0x800:
  `Dts_FbPass1`..`Dts_FbPass5` 0x2d9930 / 0x2d9a00 / 0x2d9a90 / 0x2d9bf0 / 0x2d9cc0 (VU0 add / subtract only),
  `Dts_FbTwiddle1`..`Dts_FbTwiddle4` 0x2d9d80 / 0x2d9e90 / 0x2d9fb0 / 0x2da0d0 (add / subtract and multiplies by the
  tables at work +0xa28..+0xa34) and `Dts_FbOutput` 0x2da2d0 (table +0xa38, writes 0x40 values to the output).
- Inferred only: the names; "distortion" for effect 0x78 (from the clip-and-gain maths); that the five add-only
  passes plus four multiply passes form a fast transform for the analysis filterbank; which IOP block chunk is
  which beyond the addresses recorded. lib-snd has no unnamed functions left (0x2bb090, x << 2, is ported).

## Names from F1c batch 35 (proven unless marked)

- `BankSlot_Configure` 0x20a268: `cBankManager` vf11 0x20a688 calls it on the record mgr+0xa3c + n·0x60: the
  global object *0x342c44's virtual +0x38, then +4 = a1, +0 = (a2 == 0), strcpy(+0x20, a3).
- `Sfx_PlayRiderBump` 0x215f18 (no callers, no data reference): when a rider is within 40 ahead and not queued,
  the volume is curve 3 (`Sfx_EvalCurve`) of |a1+0x150 + a2+0x150|, sound 0x32 is queued on `SndMgr_GetSlot(4)` at
  rider+0x140, then `SndSys_QueueSounds`. Built like `Sfx_OnWallHit` 0x2162f0. Name inferred.
- `Sfx_InstanceControllerVf26` 0x2168f8 (no callers): calls the controller node at a1+0xe4 through vtable +0xd8
  (`cControllerNode` slot vf26).
- `Sfx_MeterFullEvent` 0x219258: the pointer-to-member at 0x39eb5c. `Sfx_OnMeterAdd` 0x2191c0 schedules it for
  3000 ms (`SndSys_ScheduleEvent`); `Sfx_UpdateBoost`, `Sfx_OnBoost` and `Audio_CancelRaceEvents` cancel it. It
  calls `Speech_OnMeterFull` 0x233e10 when audio+0x6e3c is 0 and the rider's meter (+0x1c) is over 0.875.
- `Speech_OnMeterFull` 0x233e10: rider+0x418 < 0, `Speech_RollChance(9)`, 0x32de8c != 6 and no replay →
  `SpeechEvt_Post1002046` with 1 (our `speech.rs` calls it on_boost_full).
- `Audio_SetHandlePitchBend` 0x2215a8 (no callers): `SndHandle_SetPitchBend(obj+4, a1)` between `SND_Lock` /
  `SND_Unlock`; the same body as `BankInstance_SetPitchBend` 0x21e7e0. Its class is not proven.
- `Monitor_TickCallback` 0x222ae0: the SND tick callback that `cMonitor`'s constructor 0x222b10 adds and its
  destructor 0x222ba0 removes; calls the global monitor 0x343128's virtual +0x28 (vf4 0x222c30).
- `PathX_PollTask` 0x223128: `Sys_AddPollTask(0x223128, 5, 100)` in `PathX_Init`; calls the hook at 0x34313c
  (`PathX_Init`'s a0) when set. `PathX_StopDriver` calls it too.
- `SndSys_SetEntryCallback` 0x226e58: stores the 8-byte pointer-to-member a1 at entry +0x44 + [+0x20]·8.
- `SpeechSys_SetFollowStream` 0x228b88: speech slot (audio+0x3718)[n] +0x348 = a2, the stream the slot follows
  (from `Audio_FreeRaceStream` and `Audio_LoadFEConfig` with 0).
- `SpeechSys_FlushTriggers` 0x228c80 (no callers): `SpeechSys_ClearEvent` without its `SpeechSys_StopStream`:
  0x343708 = 1, `SpeechSys_Trigger` four times, then cleared. While 0x343708 is set, 0x227b00 answers −1 instead
  of `SpeechSys_PlayEventAnySlot`.
- `WorldInstance_GetSoundKeys` 0x22baf8: instance+0xf4 → +4 is a count and records of type 0..3 (7, 12, 12 and 6
  words); each record's word +1 goes into one of up to four outs. `WorldInstance_HasHitOnlyKey` 0x22e1b8 (from
  `Sfx_PlayInstanceHit` 0x22d508): one of the four keys is a hit-only key. `WorldEmitter_IsHitOnlyKey` 0x22e240:
  key 0x1c, 0x10 or 0x39; `WorldEmitter_Update` plays such an emitter only after `WorldEmitter_WasPlayed` (our
  `worldemitter.rs:288` calls it has_queued).
- `SoundId_IsAmbient` 0x22e388: ids 0x4f..0x60, 0x67..0x93, 0x9f..0xb2, 0xb7..0xb9, or `SoundId_IsAmbientExtra`
  0x22e3f0 (id 0x66). They are the ids `SoundId_ToBankProgram` puts in bank 6 program 0.
- `Speech_GetPlaceMask` 0x233ab0 (from `Speech_OnPlaceChange`, jump table 0x3a2e30 on the new place a2 < 6
  (unsigned), p = the old place a1 + 1): new 0 → 1 (p 6 → 0x101) | 0x400000; 1 → 2 (p 1 → 0x22) | 0x400000; 2 →
  0x400004; 3 → 8; 4 → 0x2000; 5 → 0x4010 (p 1 → 0x4090); else 0 (`speech::place_mask`, checked).
- `Song_DurationThunk` 0x2248f8 (`jal Song_GetLengthMs`, no callers); `Song_ClearBreak` 0x225948 (music+0x36f0 →
  +0xfc = 0, from `Music_CancelBreak`).
- `SpeechLib_ClearSpareHooks` 0x2baeb8 (clears 0x348df8/0x348dfc/0x348e00, read nowhere else);
  `SpeechLib_ClearCallbacks` 0x2baed0 clears the three speech callbacks 0x348de0 (row playing), 0x348de4 (param
  question), 0x348de8 (param values), from `SpeechLib_Init` / `Shutdown`.
- `Shape_PaletteFormatIndex` 0x2c2040 (from `VideoStream_AllocShape`): 0xf / 0x10 → 0x20, 0x12 / 0x18 → 0,
  0x20 → 0x21, else 0; the sibling of `Shape_PixelFormatIndex` 0x2c26d8.
- Stream voices: `SndStreamVoice_NoExtraMem` 0x2e52d0, `NoCreateHook` 0x2e52d8, `NoDestroyHook` 0x2e52e0 answer 0
  (from `CalcMemSize` / `Create` / `Destroy`). `SndVoice_FindStreamSlot` 0x2e5490: the index in the stream voice
  table 0x358c38 (count byte 0x350ff2) whose `SndVoice_Validate` matches a0, else −1 (from the MT, PCM and XA
  `InitStream`s).

## Names from F1c batch 36 (proven)

- `SpeechLib_BankTableBytes` 0x2bb090: `v << 2`. `SpeechSys` init (0x228898) calls it with 300 for the size of
  the table it allocates and hands to `SpeechLib_SetBankTable` 0x2bb098 with the same 300.

## The race's placing sound and cheer (row E1b2g7d3, proven, checked in `tests/sndqueue.rs`)

- `Sfx_OnPlacingChange` 0x219a48 (the audio object, the rider, the rider behind it, the rider ahead, the old place
  (t0), the new (t1)), from `Race_UpdatePlacingsAndRubberBand` when a place changes (`sndqueue::on_placing_change`):
  only for a local player's rider (+0x41c is 1) or the listener (`Audio_GetListenerRider` −1). Taking the lead (new
  0) with nothing queued (`SndSys_IsQueued` 0x2154e0 with 0): a queue entry inline (as `SndSys_PushEntry`) with
  sound 0x6d, kind 0, no volume, the slot `SndMgr_GetSlot`(4), played at once (`SndSys_PlayPending`) and its
  follow-ups queued (`SndSys_QueueSounds` 0x215998 with 0, the play's answer, +0x80 + 200, 0). Then always
  `Speech_OnPlacingChange` 0x2347c8: (the rider, the one behind) when new < old (signed), else (the one ahead, the
  rider). A rider at an end passes 0 for the missing one.
- `Audio_CheerForRider` 0x21e528 (the audio object, the rider), event bit 0x12 for the lead rider: when
  `Audio_GetListenerRider`(the rider's +0x38) is the rider, `Audio_PlayCrowdCheer` 0x221068(`DAT_00343050`, 2, the
  rider's +0x38, or 0 in a replay); that one plays `CrowdBox_PlayCheer` 0x2203a8 on box `who` (+0x372c + 400 · who)
  when the crowd table is there. (`sndqueue::cheer_for_rider`.)
- In the race (`race::Race::speech`, `race::SpeechCall`): the rider's `vf10` hooks (checkpoint, place, cheer, the
  three local lines) and `Race::places`' placing sound are queued in order for the app; the app does not run them
  yet (no speech system in the app: row E1b2g7d3b).
- The ring of queued sounds (row E1b2g7d3b5, proven, checked in `tests/sndqueue.rs` `sound_ring_matches_the_original`,
  30,000 cases over the three functions; `sndqueue::SoundRing`): `cBXAudio::cBXAudio` 0x20db18 makes it 0x50 words
  (+0x6e24), fills them with 0xdeadc0ed (+0x6e28) and sets head and tail (+0x6e2c, +0x6e30) to 0; one word is always
  left free. `SndSys_QueueSounds` 0x215998 (the system, owner, handle, end tick, flag) pushes the four words; on a
  full ring it first drops the oldest record: skips its owner, takes its handle and stops it
  (`SndSys_StopBankSound` 0x20c2a0: a0 the system, a1 the handle, a2 1, f12 0.0), skips the other two. A push that
  finds the ring full is dropped. `SndSys_IsQueued` 0x2154e0 (the system, owner) walks the records from the tail
  (every fourth word): a record of the owner whose handle is 0 or found by `BankMonitor_Find` 0x20c200 (a2 1) answers
  1. `SndSys_UpdateQueuedSounds` 0x215658 takes every record off (count = words used >> 2); one whose handle is
  ≥ 0 and is 0 or found goes back on while the system's tick (+0x80) is below its end (signed), else, with its flag
  set, its sound is stopped; the rest are dropped.
- The same constructor sets the speech cap +0x6e68 to 10 (the cap row E1b2g7d3b6 was looking for).
- In the app (`src/racespeech.rs`): the placing change runs through `sndqueue::on_placing_change`; the sound (kind
  0 is the main bank, zbxsfx; 0x6d is its program 109) is played from the bank's exported sample as `boardsound`
  plays it, kept on the ring under owner 0 with the race clock standing in for the tick, so a second lead change
  while it plays does not start it again. The passing line goes to `Announcer::on_placing_change` (it stays quiet
  until `SpeechSys_CanPlay` is ported, row E1b2g7d3b4). The cheer is not played: the app has no crowd boxes (row
  E1b2g7d3b7).

## The speech library's entry points (row E1b2g7d3b1; checked: `tests/speechlib.rs` `post_and_event_banks`, `tests/speechsys.rs` ops 23..27)

Proven (read in Ghidra and the disassembly):

- `SpeechLib_PostEvent` 0x2bba80 (`speechlib::post_event`; the event is 20 words: the u16 id, the bank's two kind bytes
  at +2 / +3, then the trigger's arguments): guarded by 0x3488fc (a post while one runs answers 0 and clears the
  guard). The entry (`SpeechLib_FindEvent`) and its bank's word (`SpeechLib_GetEventBankWord`: the voice group) must
  exist. An entry whose +0xa bit 5 is clear is "free": its chance byte +9 (signed) must be at least a draw of
  `SpeechLib_PickVariant(100, 0xffff)`, and the voice is asked for its size +4. A "linked" entry (bit 5 set) needs both
  of the group's limits (0x348e68 latest, 0x348e88 kept) below 16 and asks for the size of the kept voice's sound.
  `SpeechLib_AllocVoice(size, group, linked)`; none → a linked post releases the kept voice (`SpeechLib_FreeVoice`), 0.
  The voice (0x60 bytes from 0x348e48 + 0x60·v): +0x64 the clock (`SpeechLib_GetTime`), +0x68 the count of posts on
  the same clock value (0x349520, the last clock at 0x34951c), +0x6a 1 (in use), +0x6b the group, +0x6c linked,
  +0x6e −1 (next in chain; a linked post sets the group's latest voice's +0x6e to the new one), +0x70 the entry,
  +0x74 the twenty words. The group's latest becomes the voice; a free post also makes it the kept one and counts
  it (0x348e48 + 4·group). Answers 1.
- `SpeechLib_AddEventBank` 0x2bac78 (a bank, its word): only version 0x803 banks; refused when an open slot's bank
  has the same kind bytes (+8, +9); else into the first empty of the eight slots at 0x348e08 (bank, word); 1 when
  opened. `SpeechLib_RegisterEventBank` 0x2bad70 calls it for words below 8 (unsigned).
- `SpeechBank_Load` 0x227b38 (name, data or 0): with no data, the file "%s" formatted by 0x3a03b0 must exist
  (`FileSys_Exists` 0x2c7e38) and is loaded (`File_LoadAlloc` 0x2c8018); the record (0x8c bytes, filled 0xdeadc0de,
  `SpeechBank_Clear` 0x227c20) holds +0 the library's bank (`SpeechLib_RegisterBank`), +4 the name (strcpy), +0x84
  the data, +0x88 1 when it loaded the file itself. `SpeechSys_LoadBank` 0x2283a8 puts it in the slot's next bank
  (+0xf0, counted at +0xec and in 0x343704) when it loaded.
- 0x227b00 (no Ghidra function before; named `SpeechSys_LibPlayCallback`): the callback `Speech_InitLibrary` gives the
  library: −1 while 0x343708 is set, else `SpeechSys_PlayEventAnySlot` 0x228ae8 on `gSpeechSys`, which tries
  `Speech_PlayEvent` on slot 0 then slot 1 (+0x3718) and, when the slot that played is the one +0x3724 names, hands
  the handle to the function at +0x3720.

## The speech host and the speech files' MicroTalk (row E1b2g7d3b2; checked: `tests/speechhost.rs`, `tests/sndmt.rs`)

**The host** (`game/src/speechhost.rs`): checked against the original in the r5900 runner on the same memory
(`the_host_runs_as_the_original`): 600 posts (the 72 place-change combinations, then random events of the 51 ids
`speech.rs` posts with random arguments) each followed by `SpeechSys_UpdateAll` 0x228998; after each, the post's
answer, every library leaf call (target, arguments, answer) and the host's memory match byte for byte; 215 lines play,
40 of them two parts and one three. The leaves are the C library, allocation, SPEECH.INF, the files, the BIG walk and
the stream calls; the stream ones are stand-ins in the host and replayed to the original.

Proven, the stream system the stand-in models: `cBXAudio::vf14` 0x20e430 → `StreamSys_PlayFile` 0x229ed0 →
`Stream_PlayFile` 0x229770 → `SndStream_QueueFile` 0x2d2948 → `SndStream_Queue` 0x2d2728 appends a request (0x2c
bytes; capacity +0x15, count +0x16) so a line's parts play in turn. `Stream_GetState` 0x229870 is the request count
(`SndStream_GetStatus` 0x2d2b08 [0]); `Stream_IsPlaying` 0x229628 is the front request's `SndHandle_GetState`
0x2d2c10 being 2; `Stream_GetTimeLeftMs` 0x229578 its left ms, `Stream_GetPlayTime` 0x2296c0 played + left (both 0
unless state 2); `Stream_HasReached` 0x2295c0(ms) is ms ≤ the buffered ms. STANDIN: the host keeps a queue of parts
(handle, length from the app) instead of the IOP stream; "buffered" is the queue's total left.

**MicroTalk** (`game/src/sndmt.rs`, codec 4; every speech `.dat` part is EA `SCHl` / `SCCl` / `SCDl` / `SCEl`, 36000
Hz, the announcer's stereo, the riders' mono). Proven, and checked frame by frame against the original (all frames of
the first channel of the announcer lines the place-change events start, the decoder's whole 0xd40-byte state after
the header and after every frame):

- `SndBits_Read` 0x2e2b98 / `SndBits_Skip` 0x2e2c00: low bits first, refilled a byte at a time below eight.
- `SndMt_ParseHeader` 0x2e3070: one bit unused; threshold = 32 − 4 bits; gain 0 = (4 bits + 1) · 8, then 63 more
  each × (6 bits · 0.001 + 1.04); clears the coefficients, the filter history and the 324 floats of past excitation.
- `SndMt_DecodeFrame` 0x2e31e8: 12 coefficient indices (4 of 6 bits into the table 0x35a738, 8 of 5 bits + 16), each
  a quarter of the step from the old; the first index below the threshold picks the Huffman excitation. Four
  subframes of 108: lag (8 bits), pitch gain (4 bits / 15), gain (6 bits, the table), odd (1 bit), plain (1 bit);
  `SndMt_ReadExcitation` 0x2e2c50 fills every second value (plain: 2 bits ±2 or 1 bit 0; Huffman: two models of
  256 at 0x35a838, 29 symbols at 0x35aa38 (next model, bits, value), escapes 0/1 a unary value from 7 and a sign,
  2/3 a run of 7 + 6 bits zeros); not plain: `SndMt_InterpolateOdd` 0x2e2e98 fills the others (taps 0x3f18ee49,
  0xbdeaaefb, 0x3c93b945) and the gain halves; then value = pitch gain · past[216 + 108·s − lag + j] + gain ·
  excitation. The last 324 become the past; the filter runs four times, the coefficients stepped before each
  (`SndMt_SynthSubframe` 0x2e3010 over 12, 12, 12, then 396 samples): `SndMt_RcToLpc` 0x2e2f10, then
  `SndMt_LpcSynth` 0x2e3620 (hand-written on the FPU's accumulator: each sample adds `lpc[k]` · the output `k + 1`
  back, the newest term last except in each twelve's first sample).
- `SndMt_PullStream` 0x2e17d0: a block's first byte 0 goes on from the last block (bits restart at the next byte,
  the frame kept), else the header follows and the frame restarts. `Snd_FloatToPcm16` 0x2e3a5c clamps to
  −32768..32767 and cuts toward zero; it always writes one group of four after the remainder loop (up to four
  samples past the count; not ported, it writes past the output only).
- The EE's float rules matter: a dying filter reaches denormals, which the EE flushes to zero (`ps2f::F`); IEEE
  floats differ by an ulp after a few hundred frames.
- STANDIN: `sndmt::decode` walks a part's chunks itself (rate, channels, codec from the PT tags as
  `SndSound_ParseHeader` 0x2d60b0 reads them; channel offsets as `SndStream_OnDataChunk` 0x2d1e88 does) instead of
  the IOP stream reader.

The runner learnt COP1's `adda.s`, `suba.s`, `mula.s`, `madd.s`, `msub.s`, `madda.s`, `msuba.s`, `max.s`, `min.s`
(products rounded before the add, as PCSX2) and `addi` (no overflow trap).

## The speech system's calls the announcer makes (E1b2g7d3b4a, `game/src/speechsys.rs`, `sndqueue.rs`; checked: `tests/speechsys.rs`, `tests/sndqueue.rs`)

Proven (read from the code, each run against the original in the function runner):

- `SpeechSys_Trigger` 0x228bd8 (f12 the gain, the system, the slot, a2 the position, a3 the callback, t0 the voice):
  with the slot there, +0x350 the position, +0x354 the voice (written twice), +0x368 the gain only when above 0;
  a callback goes to +0x3720 with the slot at +0x3724; `SpeechLib_Service`(slot) 0x2bc548; then +0x3724 −1,
  +0x3720 0 and the slot's +0x368, +0x354, +0x350 cleared (the slot reread from the table). The library hands the
  callback each line's handle from `SpeechSys_PlayEventAnySlot` (`speech::BIG_SCORE_CALLBACK`, `CAM_LINE_CALLBACK`:
  the speech host keeps them and `SpeechHost::trigger` gives them back). `tests/speechsys.rs` logs what the
  library would see when serviced (both slots' +0x350/+0x354/+0x368, +0x3720/+0x3724, 0x343708).
- `SpeechSys_CanPlay` 0x228958: the slot exists and `SpeechSys_IsIdle`. `SpeechSys_SetSlotHold` 0x228bb0: the slot's
  +0x34c. `SpeechSys_GetBankId` 0x228e10: the slot's stream (+0), −1 with no slot (our name `slot_stream`).
- `SpeechSys_FlushTriggers` 0x228c80: four bare triggers (gain 0, nothing) with 0x343708 set, so the library's play
  callback (0x227b00) refuses what it starts. `SpeechSys_ClearEvent` 0x228d10 is the same loop inlined, then a
  tail call to `SpeechSys_StopStream` 0x2286e8.
- `Audio_FindRiderNear` 0x20f9b0 (f12 metres, the audio system, a position): the limit `(r·100)²` once, then for each
  view (`Audio_RiderCount` 0x21c078, asked each turn: the race's +0x298, 1 with no race) `Audio_GetRiderPos`
  0x21c010 (the race's +0xb0 + 0x80·i; with no race +0x80 of the object `FE3DWorld_FindByHash` finds for `Name_Hash`(0x39f0c8)) and
  `(dx² + dy²) + dz² < limit` (view minus position) gives its index; −1 for none. The announcer's radius
  `DAT_00343998` is 30.0.
- `cBXAudio::vf14` 0x20e430, the play call the speech's slots use (a1 the stream, a2 the name, a3 the line, t0 the
  position, t1 the start, t2 the voice, f12 the gain): `StreamSys_PlayFile`, then a pending sound set up (volume
  from the gain, 30.0 when not above 0; the voice into the pending +100 table; a position makes it 3D and
  `Audio_IsNearerPlayer2` picks the view) and `BankMonitor_AddInstance`(handle, 0x7f, 3), which `line_state`'s
  +0x80 reads back. Not ported: the host stands in for it (`LinePlay` now carries the rider, voice and gain).

In the app (`src/racespeech.rs`) the stand-ins are now these ports, plus: the view's position is the camera's
(STANDIN for the race's +0xb0, whose writer is not traced), the relation is `rivals::relation` (the table
`RelTable_Init` fills; nothing seen changing it in a race), and the line state and handle done are the host's
queue (a stream playing has a handle and its monitor; STANDIN). Still stand-ins: gApp+0x58 (0) and the records past
the new-record list.

## The announcer's calls from the riders (E1b2g7d3b4b, `src/racespeech.rs`, `game::rider::RiderSpeech`)

The app's rider keeps what it asks of the audio object (`DAT_00343050`) in `Rider::speech`; `racespeech` takes it
every frame (whatever happens, so it never grows) and runs it on the announcer.

Proven (read from the code):

- `Score_AnnounceTrick` 0x157088: for the focus player (`Score_IsFocusPlayer` 0x157c50: `Game_IsLeadOrFocusRider`
  on the rider's +0x460 and its +0x418 below 0, not over the line) `Speech_AnnounceTrick` 0x232498(the rider at
  +0x24c, the trick's id, `Score_CalcPoints` 0x155440 of the score) when no repeat or mode 6, else
  `Speech_OnTrickLanded` 0x2333e0; then its message. In the app the focus test is "not a computer rider, not
  finished" and the points are `score::calc_points(units, mult)` at that moment.
- `Boarder_Wipeout` 0x11d830: f21 = `Score_GetMultiplier` 0x155410(rider+0x5820); the boost cut only when it is
  above 0, the uber timer runs and not Tricky; then always `Sfx_OnWipeout` 0x2181e8(f12 that value, the rider) →
  (`sndqueue::on_wipeout`) for the listener's rider the crowd by the value and `Speech_OnWipeout` 0x233d38.
- `Audio_GetListenerRider` 0x20ed20(who): with no replay and who ≠ −1 the game object's rider word +0xa4 + 0x80·who;
  else the first lead or focus rider (`Game_IsLeadOrFocusRider`; in a replay `Camera_IsFocusRider`), rider 0 if
  none. One player: the player's rider either way.
- `Boarder_UpdateBoost` 0x11d038(rider, held, start): held with no meter (+0x1c ≤ 0) and `start`, while the race
  camera (game object +0x40) is absent or its state +0x20 is 0 or above 9, calls `Sfx_OnBoost` 0x2197d8; that one,
  for a rider with +0x41c 1, cancels the events (`SndSys_CancelEvents` 0x219258ffff0000), queues sound 0x6c on slot 4
  (volume 100, pitch fields 0x5a / 0x32), `SndSys_PlayPending`, then `Speech_OnBoost` 0x233e78.

Inferred / stand-ins: `start` is taken as "pressed this tick" (the pad's bit 4 in `CruiseControl_Update`); the
camera state test is not made; the sound 0x6c is the one `boardsound` already plays (sfx_108); the crowd's part of
`Sfx_OnWipeout` waits for the crowd boxes (row E1b2g7d3b7). Not wired yet (the app's rider does not run the ported
callers): `Speech_OnAirTime` 0x233448 (from `AirMotion_Update` at 0x109170), `Speech_OnAirEnter` 0x233950 (from
`Sfx_OnAirEnter` 0x2174f8), `Speech_OnTenSecondsLeft` 0x233ff0 (from 0x1a2064), the rider hits, grudges, Tricky,
resets, race lines and the nearby-rider lines.

### More of the announcer's callers (E1b2g7d3b4c)

Proven (read from the code):

- `Audio_TrickyTrigger` 0x21c610(audio, rider), called by `Boarder_AddMeter` 0x11b018 when the meter fills with the
  uber timer out (`boarder::Call::Tricky`): with the audio system's +0x3844, +0x36f0, +0x3700 set, no replay, the
  rider's +0x418 below 0 and the rider the listener's (`Audio_GetListenerRider`(−1)): +0x6e7c the rider, +0x6e84 0x7f
  (0x5a while +0x6e50), `Music_StartTricky`, `Speech_OnTricky` 0x2337c8 (under six ubers: +0x58a8, the score's +0x88).
- `cHUDOverlay::Update` 0x1a1f18 at 0x1a2064: `Speech_OnTenSecondsLeft` 0x233ff0 gets a1 = the first player's rider
  (race +0xa4 + 0x80·i) still racing; the function returns at once if that rider's +0x418 ≥ 0.
- 0x234058 is `Speech_OnTimeUp` (was `on_race_line` in `speech.rs`, now `on_time_up`): `cRaceHandler::Update` 0x113820
  in modes 3 / 5 counts +0x14 down by 1/60 a tick; at 0 it finishes every rider (`Boarder_Finish`) and, if one of
  them was still racing, calls it.
- `Boarder_RiderHit` 0x124920's knock-down (s1 the rider hit, s2 the other): `Boarder_Wipeout`(s1),
  `Rivals_OnKnockdown`(s1, s2), `Speech_RiderHitLine` 0x234d00(s2, s1, the other's clip ≠ 0x15, 1),
  `Speech_OnRiderHit` 0x233858(s1, s2). So `on_rider_hit`'s first rider is the one knocked down (the listener) and
  the second the one that did it (still racing: `SpeechRider::player` is "+0x418 < 0", not "a player").

In the app: the Tricky call goes through `Rider::speech` (the three audio flags taken as set; the music side stays
`pathmusic`'s, which still starts Tricky on `Boarder_IsTricky`'s edge, not on this call); `src/gamehud.rs` writes
the show-off's time left into the race handler's +0x14 so the ported HUD update makes the ten-second call; the
show-off's end in `src/main.rs` posts `SpeechCall::TimeUp`. Heard: with a 25 s limit (a local test) the time-up line (`Time_Run_Out.dat`) played; the ten-second call
was not heard then because the game's HUD (`src/gamehud.rs`) did not load on that machine (no HUD sheets). Since row
E1b2g7d3b4g the HUD loads from the disc alone. Heard: with the time left shortened in a local test, the HUD update
called `Speech_OnTenSecondsLeft` as the clock passed 10 s, and the announcer played `mc\Time_Running_Out.dat`. In a
real Garibaldi show-off, each checkpoint the rider passes adds 60 s (`Boarder_HitCheckpoint` 0x11e6f8, through
`race.bonus`), so the call comes well after 110 s. `TRICKY_EVENT=showoff` (or `freeride`) starts the app
in that event. The rider hits: `Rider::hit` (the port of `Boarder_RiderHit`) pushes `RiderSpeech::Hit` for a
stumble (`Speech_RiderHitLine`(other, rider, not a shove, 0); proven at 0x124d60..0x124d9c) and a knock-down (the
same with crash 1, then `Speech_OnRiderHit`(rider, other)), with the other rider's race index that `props::bump` and
the shoves in `src/main.rs` set in `Rider::hit_by` just before. The app's own wipe-out start (`Rider::fall`, our
stand-in for `Boarder_Wipeout` on a landing or a hit) pushes the wipe-out too. Still not called: air time, air
enter, grudges, resets, the nearby-rider lines (`Speech_OnCrashNearby` and the rest come through
`rider_hit_line`).

### The announcer's last callers (E1b2g7d3b4d)

Proven (read from the code):

- `Rivals_StartGrudge` 0x11ecf8 at 0x11ee08: a level-2 grudge → `Speech_OnGrudge` 0x2336b8(the rider holding it,
  the one it is against). `rivals::Grudge::hit` now says whether one began; `src/main.rs` pushes
  `RiderSpeech::Grudge { at: 0 }` (the app's grudges are only against the player).
- `Boarder_RiderCollisions` 0x123fc8's shove (at 0x124864..0x124898): `Boarder_RiderHit`, then
  `Sfx_OnRiderCollision` 0x216960(shover, shoved) and `Speech_OnRiderCollision` 0x233cb8(shoved), whether or not the
  hit knocked anyone down (`ridercol.rs` line 157). The app's two shoves push `RiderSpeech::Shoved` after the hit.
- `Boarder_UpdateBoost` 0x11d038 calls `Sfx_OnBoost` 0x2197d8 when the boost is held with an empty meter and its
  `start` is set, unless a replay plays back (gApp+0x730 → +0x40 the replay, its playback state +0x20 in 1..9; the
  board once called it the race camera's state). Its callers: `CruiseControl_Update` 0x103050 and
  `Gate2BaseControl_Update` 0x105dec (held pad bit 3, start bit 4), `PrewindState_Update` 0x1053c0 (start 0),
  `RailSlideControl_Update` 0x107410 (held bit 4, start 0), the exits (0, 0). So the app's ground control
  (`control_tick`, through `boarder::update_boost`) is the only `BoostEmpty`; the app's own in the air and on rails
  is gone (row E1b2g7d3b4e). With no replay in the app the test passes, as the game's does with none.
- `Sfx_OnRiderReset` 0x218eb0 (only from `Boarder_RequestReset` 0x118f10 at 0x118f70, for +0x41c == 1) calls
  `Speech_OnRiderReset` 0x233a18 first with its own a0/a1 (the audio system, the rider). The speech needs +0x6e50,
  the music zone playing (`Audio_SetEventBitSound` 0x21c0a0): `PathMusic::zone` reads it from the game's music
  system. The app's resets now run the game's reset state (row E1b2g7d3b4h, `port-notes/boarder.md`).
- `AirMotion_Enter` 0x108310 ends in `Sfx_OnAirEnter`(audio, rider, +0x428 == 0xd) (0x108330..0x108360): kind 1
  when the control state is 0xd (`NaturalAirControl`). `Sfx_OnAirEnter` calls `Speech_OnAirEnter` 0x233950(rider,
  kind) when +0x57f4 (the flight time `AirPredict_AtTakeoff` predicted) is over 5, then `Speech_OnAirNearby`
  0x235170(rider, kind). The app pushes `RiderSpeech::AirEnter` where it makes that prediction, kind from the rider's
  control state (`Rider::ctl`, row E1b2g7d3b4e). `Boarder_SetMotion` 0x11f610 exits and enters the motion at once,
  and `Boarder_TakeOff` 0x128470 sets the motion before its `Boarder_SetState`(0xd), as `JumpControl_Update` does
  from 0xa: so a take-off is kind 0, and kind 1 only when the state still is 0xd (proven: the order; inferred: the
  case is a rider touching down and leaving again before its control leaves the air's).
- `AirMotion_Update` 0x109114..0x109170: after `Score_LandTrick` and `Boarder_AddMeter`, when +0x58a8 (the uber
  count) went up, `Boarder_StartCelebrate`(100) and, Tricky on and the count before under 6, `Speech_OnAirTime`
  0x233448 (so the name means an uber trick landed in Tricky, not air time). The app pushes `RiderSpeech::AirTime`
  in its landing (not a rail's).

Heard in a Garibaldi race: take-offs reach the speech (`AirEnter`), a 4.7 s flight played a rider's line (stream 3,
`data\speech\char\13b2.dat`).

### The resets the announcer hears (E1b2g7d3b4f)

Proven (disassembly, `SLUS_203.26`; ghidra-mcp's `xref` tool group gives the callers):

- `Boarder_RequestReset` 0x118f10 is called by the control states `CruiseControl_Update` (0x103394),
  `ChangeFakieControl_Update`, `BumpControl_Update`, `JumpControl_Update`, `LandHardControl_Update`,
  `LandNormalControl_Update`, `Gate2BaseControl_Update`, `PrewindState_Update` (0x10557c), `GetUpState_Update`
  (0x108264) and two unnamed ones (0x10466c, 0x10817c): each with the reset button (pad bit 0, action 0x25, select
  in both `BTNMAP`s) or off the course (+0x290 = 0), storing +0x304 = `(pad ^ 1) & 1` (0 for the button) first;
  `NaturalAirControl_Update` (pad bit 1), `SpinState_Update` (bit 8) and `RailSlideControl_Update` store nothing;
  `cBoarder::vf7` 0x117198 three times (the two decays and the floor, +0x304 = 1); `TriggerScript_ExecOp` op 13
  (+0x304 = 1).
- The floor (0x117c48..0x117c88): +0x148 under *(gWorld 0x346488) +0xc less 10000. gWorld points at the `.ltg` as
  loaded; `ResolveTGroupHeader` 0x252470 only relocates +0x4c and +0x50, so +0xc is the file's box, its lowest z
  (`CourseGround::floor`).
- `Boarder_PlaceAt` 0x11cae8 (0x11cf40..0x11cf6c): `Score_BankPoints` 0x155aa8 (returns −0.12, 0xbdf5b343), and
  `Boarder_AddMeter` with it only when +0x304 is 0; else +0x304 cleared. So only the reset button (and a start,
  `cBoarder::vf8` 0x116ab8 stores 0) costs the meter; the port charged every respawn, and the app's reset key a
  second time on top.

In the app: `Rider::request_reset(flag)` (the store, then the reset state, which pushes `RiderSpeech::Reset` for a player); the
reset key and select set `Input::reset`, the pad word's select bit, so the snow's states (`control_tick`) and the
spin state ask for it as the game's; the decays, the floor (`Rider::below_world`), the controls off the course and
the wipe-out's `GetUpState` are `request_reset(Some(1))`. STANDIN: the button in the air and on rails and in the
wipe-out (their control states are not run, row G1i2), the out-of-bounds boxes (for op 13, row E9b2), the nine
seconds in the air and 30 m under the mesh without the course's files.

### The event sound heard (E1b2g7d5a)

Proven (live Ghidra, checked in `tests/sndqueue.rs` `ambient_banks_match_the_original`):

- `Audio_FindBankName` 0x21a640: `strcmp` of the name against all 200 entries of the swap list (+0x38e0, 0x40 bytes
  each, whatever the count +0x38dc), the first equal index, else −1.
- `Audio_LoadAmbientBank` 0x21a548 (system, index): unless the bank's flag (+0x6ae0 + 4·index) is set, the bank
  manager's slot 6 (system +0xa3c, 0x60 a slot, state +0x240) is emptied first when its state is 0 or 1
  (`Audio_ClearAmbientLoaded` 0x21a468 clears all 200 flags, `BankManager_UnloadBank` 0x20a508(system, 6)), or the
  call returns −1 while it is 2 (loading). Then state 1 returns 1 (in); state 0 sets the flag and asks
  `BankManager_LoadBank` 0x20a520(system, 6, the list entry, 0x10), −1; anything else −1. Ported as
  `sndqueue::AmbientBanks`.
- The swap list is BANKS.INF's `SWAP` keys of the course's section (`tricky_data::audiocfg::ingame_banks`); every
  course of the disc lists `Tunnel1.bnk` and `RiverSmall.bnk`. Bank slots by key: MAIN 0, BOARD 1, BANK 2, CROWD 3,
  AUX 4, TRICKY 5, the swap bank 6, songs from 8.
- Queue kind 2 (the event sound's kind 2, sound 9) is the course's `BANK` slot; only `megaplex1.bnk` has a sound 9.
  Kind 6 is the swap bank in slot 6.
- On the disc's race lines only event 0xe is placed (Garibaldi's side lines 7 and 12, Elysium's 12; the type 0x17 and
  0x18 events are on no course), so in a race only the tunnel's sound plays.

In the app (`tricky-rs/src/racespeech.rs`): the course's BANKS.INF section is read from the disc (key: the course's
archive name upper-cased, as for the music); the event sound plays the bank's sample exported by
`tools/bnk/levelaudio.py DATA/AUDIO/AUDIO.BIG audio/world` (`audio/world/<Bank>/<Bank>_<id>[_loop].wav`), looping
when the program loops, at the queue record's volume byte. Stand-ins: the bank manager (a load is in at once), the
sound driver `SND_PlayBankSound` 0x2d1718. Checked by hand with the calls forced: Tunnel1 and RiverSmall loops play at
volume 35 and stop on `Audio_StopEventSound`; kind 2 at volume 127, its record's header byte (below).

### The queue's header record (E1b2g7d5b)

Proven: the audio system's header (+8, 0x18 bytes), copied into each pending sound by `queue_begin`, is written once,
by `cSndPlayOpts::cSndPlayOpts` 0x226848, reached from `cBXAudio::cBXAudio` 0x20db18 through the base constructors
(`cController::cController` 0x21e8a0 → `cCrowdSys::cCrowdSys` 0x220850 → `SpeechSys_Init` 0x228728 → `MusicSys_Init`
0x224a98 → `StreamSys_Init` 0x229890 → `MidiSys_Init` 0x222080 → `BankSys_Init` 0x20c560 → `BankManager_Init`
0x20a2f0 → `AsyncSys_Init` 0x208950 → `BankMonitor_Init` 0x20bb98 → `cMonitor::cMonitor` 0x222b10 →
`cSndPlayOpts::cSndPlayOpts`). That one allocates the record stack (+0x24, 0x60 bytes = four records, filled with
0xdeadc0ed) and the queue arrays (+0x38.. +0x7c), pushes the header (+0x20 from −1 to 0, the record at 0 = +8),
clears the entry's arrays (+0x3c the record's volume, +0x74 row 100, 0, 0x5a, 0x32, +0x7c 1), runs
`SndPlayOpts_InitCurrent` 0x227708 → `SndPlayOpts_Init` 0x2d4a60 on that record, copies it back to +8 and pops.
`SndPlayOpts_Init` (checked, `play_opts_init_matches_the_original`): bytes 0..4 = 0x7f (volume), 0x40 (the bend: `SND_PlayBankSound` 0x2d1718 reads it so, the menu back and select sounds set 0x18 and 0x5c), 0x7f,
0x3c (root), 0x7f; half-words at 8..0x16 = 0, 0, 0x1000, 0x1000, 0x1000, 0, 0xffff, 0; bytes 5..7 untouched (0xc0,
0xad, 0xde from the fill). `sndqueue::play_opts_header` gives the header; the app's queue starts with it. Not ported:
the rest of the constructor (the arrays' other defaults; the app's `Queue` starts them at 0).

### The speech level and the volume presets (E1b2g7d3b6)

Proven (checked in `tests/career.rs` `volume_preset_and_speech_level_are_the_original`):

- `Audio_SetVolumePreset` 0x21bca8 (system, preset): +0x3834 = preset; presets 0..5 (unsigned test on the
  register, jump table 0x39f0b0) call `SndMgr_SetVolume` 0x211db0 on channels 1, 4, 2, 3, then the speech level and
  the output mode (`FUN_00212270`); preset 0 sets the mode first (its tail call is the speech level). Values (H =
  10/11, 0x3f68ba2f): 0: H H H H, speech H, mode 1; 1: H H 0 0, 0, 1; 2: 0 H H H, H, 1; 3: 0 H 0 0, 0, 1; 4: H 0 0
  0, 0, 1; 5: all 0, mode 0. `career::set_volume_preset`.
- `Audio_SetSpeechLevel` 0x212210: +0x383c clamped to 0..1 by EE float compares (a denormal is 0, exponent 255 the
  largest of its sign), a value inside stored as it came. `career::speech_level`. Nothing else writes +0x383c.
- `cBXAudio::cBXAudio` 0x20db18: channel 0 at H, `Audio_SetVolumePreset`(0), channels 5 and 6 at 1.0; +0x6e68 (the
  announcer's cap) 10.
- A new career takes the profile's levels from the sound manager (`Profile_SyncAudioSettings` 0x161928); a loaded one
  gives them to it (`Profile_ApplyAudioSettings` 0x161a98, speech at profile +0x1664).

In the app: `ui::AudioLevels` is the sound manager's levels as the constructor leaves them, handed to
`CareerFile::open`; the announcer reads its speech level each frame and has its cap of 10. STANDIN: the volumes are
kept as given (`SndMgr_SetVolume` not ported) and nothing plays by them yet.

### The announcer's riders (E1b2g7d3b6a)

Proven on `SLUS_203.26`:

- **`cGame+0xa4` / `+0x124` (`PlaceRace`, `Speech_OnPlaceChange` 0x233ba0):** `Game_IsLeadOrFocusRider` 0x17f1f0
  loops over `*(cGame + 0x298)` local players stepping `0x80` bytes from `cGame + 0xa4`, and `Audio_GetListenerRider`
  0x20ed20 indexes `*(cGame + 0xa4 + player * 0x80)` directly. Thus `+0xa4` is player 0's `cBoarder*` and `+0x124` is
  player 1's `cBoarder*` (`0` in 1P). `racespeech.rs` now passes `a4: rider_id(0), a124: 0` so `Speech_OnPlaceChange`
  posts `lead = 1` for the player instead of `0`.
- **Character entry fields (`+0x464` → `+0x38` character, `+0x64` voice, `+0x74` level):** `Career_SetupPlayerRider`
  0x16a9d8 writes `Career_GetPlayerLevel` 0x164840 (`0..9` from race + show-off medal points) to `+0x74`;
  `Career_SetupAIRider` 0x16ae68 always writes `0` to `+0x74`. Reading `gRider_Table` at `0x331ea8` (12 entries of
  `0x38` bytes) confirms `+0x34` (copied to `+0x64`, the voice byte) equals the character index `0..11` for all 12
  characters (`0xc` only when the character cheat sets `+0x80 != 2`). `racespeech.rs` now populates `level` from
  `CareerRes::player_level` (player) or `0` (AI), plus `slot`, `character`, `voice`, `vel` (`+0x150` in cm/s),
  `heading` (`+0x370`), and the rivalry/attitude records (`+0x50`, `+0x5c`, `+0x118`, `+0x120`) from `rivals::Grudge`.
- **Rider ids (`rider_id`):** across `speech.rs`, `sndqueue.rs`, and `speechhost.rs`, a rider's `cBoarder*` is only
  compared for identity/null (`== 0`, `== listener`, `== a4`, `== a124`), mapped to its position for
  `Audio_FindRiderNear` 0x20f9b0, or passed to `SpeechSys_Trigger` 0x228bd8 (`at`); it is never ordered, hashed, or
  written into an event word. Using non-zero `k + 1` is therefore exact for the speech layer.
- **No null rider in `Speech_OnPlacingChange` 0x2347c8 (`missing_rider` removed):** `cBoarder::vf8` 0x116ab8
  initializes every rider's place `+0x110` to `0`, and `Race_UpdatePlacingsAndRubberBand` 0x115100 only ever assigns
  `i ∈ 0..n`. Therefore `0 <= old < n` holds whenever `old != i`: moving up (`i < old`) implies `i < n - 1` so
  `next != 0`, and moving down (`i > old`) implies `i > 0` so `prev != 0`. `Sfx_OnPlacingChange` 0x219a48 therefore
  never passes a null rider to `Speech_OnPlacingChange`.

### The crowd boxes hosted (E1b2g7d3b7a, `game/src/crowdhost.rs`, `src/racespeech.rs`)

Proven on `SLUS_203.26`:

- `Audio_LoadInGameConfig` 0x211098 calls `Audio_LoadCrowd` 0x2209c8 with `DATA/CONFIG/CROWD.INF`, the upper-cased
  course archive name, `Audio_RiderCount` (1 in 1P), and bank kind `3` (`Crowd.bnk`). `REQ_WORDS` at `0x39fbd8` is
  `00 00 ff ff f0 13 22 00`.
- `Audio_PlayCrowdCheer` 0x221068 (`CrowdBox_PlayCheer` 0x2203a8, `TRICK` list), `CrowdSys_StartBoxCheer` 0x221088
  (`CrowdBox_StartCheer` 0x220538, `FALL` list), `Audio_ArmCrowdBox` 0x2210a8 (`CrowdBox_Arm` 0x2206c8, from
  `Sfx_OnAirEnter` 0x2174f8 when predicted air > 2.0 s), and `Audio_StopCrowdBox` 0x2210c8 (`CrowdBox_Stop` 0x2206e0,
  from `Sfx_OnWipeout` 0x2181e8 when `level <= 0.0`) all index `boxes + who * 0x190`.
- `cBXAudio::vf15` 0x20ea38 (vtable `+0x84`, `this` shift `+0x80` = 0, called by `CrowdBox_Update` 0x21efb0 when
  `box+0x180 != 0`) reads the listener rider's `rider+0x57b8` (time to land) and `Score_GetMultiplier` 0x155410
  (`rider+0x5820`), returning `0` (`< 0.25`), `1` (`< 0.5`), or `2` (`>= 0.5`) when `t_land <= 2.0 && mult > 0.0`,
  else `3` (none), leaving `sp+0x70`/`sp+0x74` at `0x1000`.
- `MidiSys_PushEvent` 0x222160 increments `audio+0x20` and writes `(bank_kind, file_handle)` at `*(audio+0xa48) + i * 8`;
  `MidiSys_PlayPending` 0x222358 reads it, plays via `SndMidi_Play` (row E1b2g7d3b7b), registers monitor engine `2`,
  and decrements `audio+0x20`.
- `WorldEmitter_IsSpecialKey` 0x22c638 matches keys `0x61..=0x63` (`WorldEmitter_Update` 0x22bf60 →
  `SndQueue_StartLastVoice` 0x2212a0 → `CrowdBox_StartSound` 0x21fc98). When no crowd emitter is in a box
  (`box+0xd4 == 0`), `CrowdBox_PlayCheer`, `CrowdBox_StartCheer`, and `CrowdBox_Update` return immediately.
- In the app: `tricky_game::crowdhost::CrowdHost` hosts `cCrowdSys` and its boxes in `pf::Mem` on `tricky_game::crowdbox`
  + `tricky_data::audiocfg::crowd_config` + `Rand_Fx`, wired into `src/racespeech.rs` for `SpeechCall::Cheer`,
  `Wipeout::crowd_off`/`crowd_level`, `AirEnter` arming, and `CrowdSys_UpdateBoxes` before `SpeechSys_UpdateAll`.
  Calls are logged under `TRICKY_SPEECHLOG`; `.eam` playback is row E1b2g7d3b7b, and world crowd emitters joining
  `CrowdHost::start_sound` await the ported `WorldEmitter_Update` host.

## The bank manager and its file loader (E1b2g7d5c, `game/src/banksys.rs`; checked: `tests/banksys.rs`)

Proven (38 functions 0x2086d8..0x20a6e0, every one run against the original in `tests/banksys.rs`, 60,000 random
cases, the calls out logged in order and the memory compared; five mutations caught):

- **cAsyncSys** (vtable 0x39e630, the global at 0x342c40) reads bank files one at a time. Layout: +4 vtable, +0x8e4
  the file being read (then the bank handle), +0x8e8 busy, +0x8ec the next of four name buffers (+0x8f0, 0x40 each,
  wraps after 3), four ring queues {size, data, write, read} at +0x9f0 (slot), +0xa00 (name buffer), +0xa10 (kind),
  +0xa20 (memory flags), all four entries long; +0xa30/+0xa34 the shared read buffer (`AsyncSys_AllocBuffer`
  0x208b78, `MemPool_Alloc` on the pool 0x345e48). `AsyncSys_QueueLoad` 0x208ed8 queues and starts when idle;
  `AsyncSys_StartNext` 0x208cb0 releases the slot (vtable +0x50) and reads: kind 1 into the slot's own memory
  (vtable +0x58 with size −1) or memory the reader allocates, kinds 0 and 2 into the shared buffer.
  `AsyncSys_Update` 0x209408 polls (`AsyncFile_IsDone` 0x2c6108: 0 busy, 1 done, else failed → pop), registers the
  bank (`SndBank_Register` 0x2d0f98); kinds 0/2 then move it to the slot's memory: relocated when the register answers
  7 (resident: `SndBank_GetResidentSize` / `SndBank_Relocate`), else unregistered, copied and registered again; the
  slot is told through vtable +0x60 (slot, handle or −1, 0 loaded / 1 cancelled / 2 failed, name, data, size).
  `AsyncSys_CancelBank` 0x209088 takes a slot's loads out of the queues (the one being read through
  `AsyncSys_PopQueue` 0x2086d8, which cancels, tells 1 when the cancel took else 2).
- **cBankManager** (vtable 0x39e6f8, the global at 0x342c44) is a cAsyncSys with +0xa38 the slot count and +0xa3c
  the slots (0x60 each, the count at slots−0x10): +0 state (0 empty, 1 loaded, 2 loading), +4 bank handle, +8 kind
  (0 dynamic memory, 1 static, 2 static with sound memory), +0xc sound-memory block, +0x10/+0x14 memory and size,
  +0x18/+0x1c a ring of linked slots (unloaded together), +0x20 the file name. `BankManager_LoadBank` 0x20a520
  queues unless that name is already in (`BankSlot_IsLoaded` 0x20a170 strcmp), so `Audio_LoadAmbientBank`'s
  state 2 is "being read". The memory goes through the object at `*gBankManager`+0 (its vtable +0x20 alloc sound
  memory, +0x28 free, +0x30 hand a block, +0x38 notify).
- Bugs kept: the manager's destructor (0x20a3d0) clears `gBankManager` before freeing the slots, so a static slot
  with sound memory reads its owner through null; cAsyncSys's destructor finishing a busy load calls through its own
  vtable, now cAsyncSys's pure-virtual slot (0x2f54e0).

Not yet: the app still stands in for the manager (`Slot6` in `tricky-rs/src/racespeech.rs`, row E1b2g7d5d).

## The bank sounds playing and their monitor (E1b2g7d5e, `game/src/bankmon.rs`; checked: `tests/bankmon.rs`)

Proven (read from the code, checked in the function runner on 60,000 random monitors with 64 random instances, 35
functions, 0x20a888..0x20c3e8, nine hand mutations all caught):

- The monitor (`cBankMonitor`, made by `BankMonitor_Init` 0x20bb98 on a `cMonitor` 0x222b10) keeps 64 instances of
  0xb0 bytes (EA memory, named at 0x39e790, the count at −0x10) at +0x8e0. An instance: +0 the engine (0 free, 1 a
  bank sound on EA's handles, 2 a MIDI player, 3 a stream), +4 the handle, +8 playing, +0xc / +0x10 the bank and
  the sound (or a stream and its name), +0x54 stopping, +0x58 kept, +0x5c the last distance (−1 unknown), +0x60
  the address of a volume scale, +0x64 the volume, +0x68 the address of its position (+0x70 a copy), +0x88 the
  fall-off distance (0 = 30), +0x8c the cull distance (0 = none), +0x94 not positional, +0x98 freed when done,
  +0x9c / +0xa0 a key, +0xa4 / +0xa8 / +0xac the pitch, volume and pan last sent.
- `BankMonitor_AddInstance` 0x20bd68 takes the n-th free instance (n = a counter at +0x8d0, so nested adds take
  different ones) for a sound just started from the monitor's queue: the volume scale, position, key, fall-off,
  cull and flags come from the queue's top record's arrays (a flag at +0x38 copies the position into the instance,
  16 bytes at the address rounded down to 16, as `lq` does). None free: the debug message at 0x39e7a8 and the sound
  stopped at once.
- `BankInstance_UpdatePositional` 0x20b700: a stream waits for its handle to play; with positions on (+0x8d8) and a
  position, the monitor's virtual +0x4c gives the squared distance (`sqrt.s`) and the listener's pan; a sound with a
  cull distance is stopped beyond it and started again within (`BankInstance_Start` 0x20b158, which pushes a record
  on the queue and plays it again); Doppler (+0x8d4) is (v + 8000) / 8000 with v the distance closed per second
  clamped to ±894.08; pitch and pan are sent only when they moved more than 0xff / 0x1ff; the volume falls as the
  square of the distance past half a metre to none at the fall-off distance, then is scaled.
- Stopping fades over 25 (hundredths) by `SndVoice_Stop` 0x20b0b8; `BankInstance_Stop` 0x20ba00 sets or fades to a
  volume (−1 stops; a stream stops at once). Pause sets pitch and volume to 0 and pauses MIDI;
  `BankMonitor_UnpauseAll` 0x20c040 resumes every instance (its pitch back to 0x1000) and clears the paused flag.
- `cBankMonitor::vf6` 0x20c148 resets the instances matching a 64-bit key in a1: the halfword at +0x9e against key
  bits 16..31, then the halfword at +0xa0 against bits 32..47 (unless bits 16..31 were −1) or the word at +0xa0
  against bits 32..63.

Not yet: the app plays bank sounds through `tricky-rs/src/racespeech.rs`'s `play_bank_sound` stand-in, not through
these (row E1b2g7d5d, with cBankSys, row E1b2g7d5f).

## cBankSys: the kind and id arrays and the plays (E1b2g7d5f, `game/src/banksys.rs`; checked: `tests/banksys.rs`)

Proven (checked in the function runner with the bank manager's test, eight more functions, mutations caught):

- `BankSys_Init` 0x20c560 makes the bank manager (`BankManager_Init` 0x20a2f0, its arguments passed on), sets the
  vtable 0x39e878 and `gBankSys` 0x342c48, and allocates the sound queue's kind (+0xa40) and id (+0xa44) arrays,
  0x10 bytes (four entries) each, filled with 0xdeadc0ed. `cBankSys::~cBankSys` 0x20c610 frees them, clears
  `gBankSys` and runs the bank manager's destructor.
- The queue pushes (`SndSys_PushEntryCopy1` 0x20d6b0, `SndSys_PushEntryKind` 0x20d4d0, `SndSys_PushEntryKindId`
  0x20d2d8) all make the same new entry as `sndqueue::queue_push` (header record copied, +0x3c the record's first
  byte sign-extended, envelope 100 / 90 / 50, +0x7c 1) and set the kind and id when they take them.
  `cBankSys::PlaySound` 0x20d0d0 is the kind-and-id push and `SndSys_PlayPending` 0x20c948;
  `SndSys_PlaySoundVolume` 0x20ce30 also keeps the volume whole at +0x3c and clamps it to 0..127 into the record.
- `StaticInit_SndSys` 0x20cdb0 writes the two curves `Sfx_EvalCurve` 0x20d928 reads (0x3d2988..0x3d29b0: 1.0,
  0.9645, 0 / 1.0, 0.4746, 0 / 1.0, 0.0758, 0.002).

## The rider's sound loops started (E1b2g7d5g, `game/src/sndqueue.rs`; checked: `tests/sndqueue.rs`)

Proven (checked in the function runner, 30,000 cases, eight mutations caught):

- `Audio_InitRiderSounds` 0x210a38 cancels the race's events (`Audio_CancelRaceEvents` 0x210b50), starts every
  rider's loops (`Race_GetRider` 0x1814a8 on `gApp` 0x337c58 +0x730; the count +0x1c → +0x88 read again after each
  rider) and clears the audio system's +0x38a0.
- `Sfx_StartRiderLoops` 0x210ad0 keeps the rider's motion (+0x424) in +0x788 / +0x78c and its surface sound type
  (`Sfx_SurfaceSoundType` 0x20f908) in +0x790 / +0x794, then starts the scrape, glide and carve loops.
- Each loop is a queue entry of kind 1, volume 0, the slot (`SndMgr_GetSlot` 4), the rider's emitter (+0x140), the
  rider as the owner (+0x64), +0x7c cleared, an update callback at +0x44 (a pointer to member: halfwords 0 and -1,
  then the function), `SndSys_SetPendingVolume`(v, -1.0), then played:
  - scrape (`Sfx_StartScrapeLoop` 0x20fce0, named `Sfx_StartAirLoop` until E1b2g7d5i): the player's rider only (+0x41c == 1), sound 0, the listener asked,
    40.0, `Sfx_UpdateScrapeLoop` 0x21b440;
  - glide (`Sfx_StartGlideLoop` 0x210048): the player's rider sound `surface*8+4`, listener, 40.0,
    `Sfx_UpdateGlideLoop` 0x21b508; any other rider sound `surface*8+6`, no listener, 50.0,
    `Sfx_UpdateAiGlideLoop` 0x21b628;
  - carve (`Sfx_StartCarveLoop` 0x2106c0): the player's rider only, sound `surface*8+3`, listener, 40.0,
    `Sfx_UpdateCarveLoop` 0x21b718.
- Not in the app yet: `src/boardsound.rs` still picks the board loops itself; the update callbacks are row
  E1b2g7d5h.

## The rider's sound loops' updates (E1b2g7d5h, `game/src/sndqueue.rs`; checked: `tests/sndqueue.rs`, `tests/sfxcalc.rs`, `tests/bankmon.rs`)

Proven (checked in the function runner: the four updates 40,000 cases, five mutations caught; the snow program
interpreter 60,000 random programs, three mutations caught; the pitch bend in the bank monitor's test):

- Each update gets the audio system and the loop's bank instance; the rider is the instance's +0x80, the volume goes
  to the instance's +0x64 and the bend (64 = none) to `BankInstance_SetPitchBend` 0x21e7e0 (`SND_Lock`,
  `SndHandle_SetPitchBend` 0x2d6a18 on the instance's handle +4, `SND_Unlock`; `bankmon::set_pitch_bend`).
- The end the scrape, glide and carve updates share: the rider's sound flag (+0x5ae4) set → volume and bend 0; then
  `Boarder_TickSfxFadeIn` 0x11f468 (+0x5af0 counted down) and, while its old value is above 0, the volume divided
  by it (integer). The AI glide has neither.
- `Sfx_UpdateScrapeLoop` 0x21b440 (named `Sfx_UpdateAirLoop` until E1b2g7d5i): on the ground (+0x424 = 2; 1 is the air) volume = `Sfx_EvalCurve`(5, impact) and bend =
  `Sfx_EvalCurve`(6, impact) of `Sfx_ImpactSpeed` 0x21a6a8; otherwise 0 and 64.
- `Sfx_UpdateGlideLoop` 0x21b508: a motion other than +0x788 is stored there and, unless it is 1, the music's
  break is cancelled (`Music_CancelBreak` 0x2257d8 with the audio system and 0). Off motion 1: a surface sound type
  other than +0x790 is stored there, the instance reset (`BankInstance_Reset` 0x20a9d8) and the glide loop started
  again (`Sfx_StartGlideLoop`, a new queue entry; the old instance still gets volume 0 / bend 64 this tick);
  the same surface runs its GLIDE program (`Sfx_RunSnowProgram` on cBXAudio +0x745c + surface·0x50).
- `Sfx_UpdateAiGlideLoop` 0x21b628: +0x788 follows the motion (no music call); only while the motion is 2 or 3, a
  changed surface (+0x790) resets and restarts the glide loop, and then, changed or not, the AIGLIDE program (+0x777c)
  runs. `Sfx_SurfaceSoundType` is asked once, three times on a change (each answer used where it is asked).
- `Sfx_UpdateCarveLoop` 0x21b718: off motion 1, a changed surface (+0x794) resets and restarts the carve loop,
  else the CARVE program (+0x7a9c) runs (the surface asked a second time for it).
- `Sfx_RunSnowProgram` 0x21ae90 (`sfxcalc::run_snow_program`, ported earlier, now checked): the record is
  [0] the program, [1..0x10] the stack, [0x11] pc, [0x12] sp, [0x13] the accumulator (kept between runs).
- In the app since E1b2g7d5i (below).

## The app's board loops on the ported loops (E1b2g7d5i, `src/boardsound.rs`)

- `RiderLoops` (a resource) keeps a queue (`sndqueue::play_opts_header`), the player's `LoopRider` and the playing
  loops. When a ride starts it calls `sndqueue::start_rider_loops` (as `Audio_InitRiderSounds` 0x210a38 does); each
  frame after that, `sndqueue::update_loop` on every loop with the callback word its queue entry carried (+0x44).
  The entries `SndSys_PlayPending` played become looping voices of `board_<sound>` (the bank's exported sample).
- Volume: the instance's +0x64 (0..127) / 127 on the program's own level; bend: the driver's pitch formula
  (`BoardSounds::pitch`, `SndHandle_SetPitchBend` 0x2d6a18 → `SNDVoice_CalcPitchMult`).
- The curves of `Sfx_EvalCurve` 0x20d928 are the executable's table at 0x343098 (`sfxcalc::CURVES`, checked
  against the binary by `tests/sfxcalc.rs`: slot 5 the scrape's volume, 6 its bend).
- `Boarder_SetSfxMuted` 0x11f440 ported (`control::set_sfx_muted`: +0x5ae4 set when it differs; cleared → +0x5af0 =
  5, the fade-in `Boarder_TickSfxFadeIn` divides by).
- `Music_CancelBreak` 0x2257d8 goes to the race's music (`PathMusic::cancel_break`).
- Renamed: 0x20fce0 `Sfx_StartAirLoop` → `Sfx_StartScrapeLoop`, 0x21b440 `Sfx_UpdateAirLoop` →
  `Sfx_UpdateScrapeLoop`: the loop sounds on motion 2, the ground (1 is the air), and plays zboard sound 0, the slow
  scrape.
- Stand-ins left (`STANDIN:` in `src/boardsound.rs`): the motion word read from the app's rider state (no
  `Boarder_EnterMotionState` 0x11c710); mute on wipe-out / recovery for `Sfx_MuteRiderLoops` 0x218318 /
  `Sfx_UnmuteRiderLoops` 0x218b68; the slot volume 0.8 for `SndMgr_GetSlot` 0x211f38; no fall-off distance
  (`SndSys_SetPendingVolume` 0x226dd8); the player's rider only (the AI glide loops wait on the bank monitor's
  distance fall-off, row E1b2g7d5j).

## The rider loops heard from the listener (E1b2g7d5j1, `game/src/sfxcalc.rs`, `game/src/sndqueue.rs`, `game/src/states.rs`, `src/boardsound.rs`)

Proven (read in Ghidra; the first two checked in the function runner):

- `cBXAudio::ListenerLocate` 0x20e730 (cBXAudio's vtable 0x39f200 +0x4c, the bank monitor's locate; was `vf8`;
  `sfxcalc::listener_locate`, 40,000 cases, four mutations caught): no race (gApp +0x730 = 0) → 1.0, the buffer
  untouched. Else the instance's position (+0x68 → x y z, w 1) through the matrix at race + 0xc0 + the instance's
  listener (+0x84) · 0x80 (vmulax / vmadday / vmaddaz / vmaddw), then x · 0.01, (y + 25) · 0.01, (z − 100) · 0.01;
  the answer is (x² + y²) + z² (metres²). With 0x32ca00 (the career's sound mode, +0x1668: 0 mono, 1, 2, 3 from the
  sound page's choices 8..11, `SoundOptions_Apply` 0x29f178) non-zero, the buffer's halfwords +8 = atan2(x, z) and
  +0xa = atan2(y, √(x² + z²)) (the inline atan2 around `Math_Atan`), each × 10430.378 truncated; mono writes both
  0. The race's view blocks: +0xb0 + 0x80·i the view's position (`Audio_GetRiderPos`), +0xc0 its matrix.
- `SndSys_SetPendingVolume` 0x226dd8 (f12 cull, f13 far, a0 the audio system; `sndqueue::set_pending_volume`, 5,000
  cases): the top entry's +0x70 = cull, +0x6c = far, or cull when far < 0 (−0.0 counts as not below). The loops pass
  (40, −1) or (50, −1): fall-off and cull both 40 (50 for the AI glide).
- The mutes on a motion change (`states::motion_change_sfx_mutes`): `Boarder_ChangeMotionState` 0x11c648 calls
  `Boarder_ExitMotionState` with a1 still the new motion; `WipeoutMotion_Exit` 0x10d680 unmutes unless it is 6,
  `WipeOutRecoverMotion_Exit` 0x110290 unmutes, `WipeoutMotion_Enter` 0x10c198 mutes, `GroundMotion_Enter` 0x109858
  unmutes (`Sfx_MuteRiderLoops` 0x218318 / `Sfx_UnmuteRiderLoops` 0x218b68 are `Boarder_SetSfxMuted`(rider, 1 / 0)).
  So the loops stay muted from the wipe-out through the recovery. Also seen: `WipeoutMotion_Enter` keeps the surface
  (+0x290) in +0x310 and sets +0x290 = 10 (the loops' surface sound type is then 7).

In the app (`src/boardsound.rs`): each loop's voice is heard as the monitor's positional update hears it
(`BankInstance_UpdatePositional` 0x20b700 with `bankmon::doppler_pitch` and `instance_distance_volume`): culled beyond
40 m, the volume falling off as the square to none at 40 m, the Doppler pitch on the voice's pitch. Stand-ins: the
listener is the app's camera in the game's view axes as we read them (x right, y down, z ahead: inferred, not
proven), the pan is off; the motion word still comes from the app's rider state (row E1b2g7d5j3).

Since E1b2g7d5j2 every race rider's loops run (`Audio_InitRiderSounds` 0x210a38's order: the player's rider, then
the opponents): an AI rider (+0x41c not 1) gets only the AI glide loop (sound surface·8 + 6, no listener so view
0, fall-off and cull 50, `Sfx_UpdateAiGlideLoop`), heard from the camera at its own position. The snow programs'
records are the audio system's (one per table and surface), so all riders' runs share them, as in the game.

## The sound manager's channels (E1b2g7d5j3a, `game/src/sfxcalc.rs`, `src/ui.rs`)

Proven (`SndMgr_SetVolume` 0x211db0 checked in the function runner, 30,000 cases, four mutations caught):

- A channel's slot is 12 bytes at the audio system's +0x3848 + 0xc · ch: +0 the volume (`SndMgr_GetVolume` 0x211f20),
  +4 the volume on its mix level, +8 what plays (`SndMgr_GetSlot` 0x211f38 points here; `SndSys_PlayPending` and
  `BankInstance_UpdatePositional` multiply by it).
- `SndMgr_SetVolume`(sys, ch, f12): the volume held to 0..1 (not below 1 → 1); a jump table (0x39ed00) for 0..6:
  0 the master: +4 and +0 = v, and the old +8 · 127 (truncated, a signed byte) to `SND_SetMasterVolume` 0x2d2f90;
  1 the music: · 0x343058, then 0x2256a0(sys); 2 · 0x343060 (PA speech); 3 · 0x34305c (rider speech); 4 · 0x343054
  (effects); 5 · 0x343064 (jukebox); 6 · 0x343068 (uber); channels 7 and up keep neither +0 nor +4. Then
  +8 = +4 · the channel's scale (+0x38a8 + 4 · ch; `cBXAudio::cBXAudio` sets the seven to 1.0).
- The mix levels 0x343054..0x343068 are 1.0 in the executable until `Audio_LoadVolumeLevels` 0x21ca20 reads AUDIO.INF
  (`tricky_data::audiocfg::levels`); it ends by setting channels 0..6 again to their own volumes.

In the app: `ui::AudioLevels` keeps the seven slots through `sfxcalc::set_volume`; `src/racespeech.rs` reads
AUDIO.INF from the disc (TRICKY_DISC) with BANKS.INF and applies `IGLEVELSCALING` and the course's section when a
course starts; the board loops' volume is multiplied by slot 4's float and truncated, as the monitor scales an
instance (+0x60). Not made: the master volume's and the music's calls (STANDIN in `src/ui.rs`).

## EA MIDI sequencer & `.eam` files (E1b2g7d3b7b1, `data/src/eam.rs`, `game/src/sndmidi.rs`)

Proven (`SLUS_203.26`, every function checked word-for-word in the R5900 function runner, `tests/sndmidi.rs`, and
all 9 crowd `.eam` files from `DATA/AUDIO/AUDIO.BIG` replayed start-to-EOT bit-for-bit):

- **`.eam` format (`tricky_data::eam`)**: `"MD"` (LE `u16` `0x444d`) skips 8 bytes, `"MIDx"` (LE `u32` `0x7844494d`)
  skips 4 bytes, otherwise raw stream at offset 0 (`SndMidi_Play` 0x2d4440). All 9 files referenced by `CROWD.INF`
  (`Ahh10..30.eam`, `Anticipation10..30.eam`, `Cheer10..30.eam` in `DATA/AUDIO/AUDIO.BIG`) use `"MIDx"`.
- **Event records (`SndMidi_RunEvents` 0x2d3f00)**: packed 3- or 4-byte records `[delta: u8, status: u8, data1: u8,
  (data2: u8)]` where `delta` is the **post-delay** in MIDI ticks to wait after running the event (`+0x27` starts at
  `1`, so the first event runs on MIDI tick 1). Commands (`status & 0xf0`, channel `status & 0x0f`):
  - `0x80` Note Off (4 bytes): consumes velocity, calls `SndHandle_Release` 0x2dfda0 on the first active voice with
    matching `(slot, chan, note)` and `vel >= 0`, then marks `voice+7 = 0xff`.
  - `0x90` Note On (4 bytes): scans the 24 MIDI voices at `0x350ef0` round-robin from `0x3507e8` for a free voice
    (`SndVoice_Validate` 0x2d50f0 `< 0`), builds `SndPlayOpts` (`SndPlayOpts_Init` 0x2d4a60) with `vol = (ch_vol *
    master_vol_hi) >> 7`, `pan = ((ch_pan << 6) + master_pan) & 0xffff`, `bend`, `pitch`, `vel`, uses `drum_bank`
    (`+0x2e >= 0`, `note = 0x3c`, `prog = data1`) on channel 9 else `main_bank` (`+0x2c`, `prog = i8(ch+3)`), calls
    `SND_PlayBankSound` 0x2d1718, and stores `(handle, slot, chan, note, vel)`.
  - `0xb0` Control Change (4 bytes): `7` channel volume (`0..127`), `10` pan via `Snd_MidiPanToPan` 0x2d6910 (128-entry
    `u16` table at `0x351998`), `0x14` loop start (`+0x0c = ptr`), `0x1e` loop end (`+0x26 >= 0x7f` reloads count from
    `data2`, non-zero decrements and jumps to `+0x0c`), others skip `data2`.
  - `0xc0` Program Change (3 bytes): sets channel program byte `ch+3 = data1` (`Ahh`: `0x10`, `Anticipation`: `0x11`,
    `Cheer`: `0x12` on `Crowd.bnk`).
  - `0xe0` Pitch Bend (4 bytes): `bend = (((msb << 7) + lsb) / 128) & 0x7f` (signed round toward zero).
  - `0xf0` with `data1 == 0x2f` (3 bytes): End of Track — waits until `SndMidi_VoicesDone` 0x2d3938 returns 1, then
    calls `SndMidi_Stop` 0x2d4368. Any other status (3 bytes, e.g. `0xff 0xf8` in all 9 crowd files for 255-tick wait
    extensions) is a no-op that waits `delta` ticks (~2000 ticks = 20 s per crowd `.eam`).
- **Clock (`SND_RunTicks` 0x2d05a0 → `SND_Tick` 0x2d0698 → `SndMidi_Tick` 0x2d4108)**: `SND_Tick` runs at **100 Hz**.
  Each playing slot (`state == 3` in the 16 × `0x70`-byte table at `0x3507f0`) updates any active linear fade
  (`SndMidi_UpdateFade` 0x2d3838), computes `target = (ticks * tempo) / 100` (unsigned `divu`, `tempo = (opts_speed *
  100) >> 12`, `100` at default `0x1000`), and calls `SndMidi_RunEvents` while `midi_ticks <= target`.
- **`cMidiSys` (`0x222080..0x222798`)**: `MidiSys_Init` 0x222080 sets up `cBankSys` + `SndMidi_Init` + 32-byte
  `MIDIBANKS` queue at `+0xa48` and `gMidiSys` `0x343124`; `MidiSys_PushEvent` 0x222160 queues `(bank_kind, file_data)`;
  `MidiSys_PlayPending` 0x222358 scales volume, starts `SndMidi_Play` when cull == 0.0 and bank state == 1, registers
  with `BankMonitor_AddInstance` (engine 2) + `BankInstance_SetHandleCopy1`, and schedules delay echoes via
  `MidiSys_PlayEventCallback` 0x222798 (`0x39fd80`).

## Hosting `SndMidi` and `Crowd.bnk` in the app (E1b2g7d3b7b2, `data/src/bnk.rs`, `game/src/crowdhost.rs`, `src/racespeech.rs`)

- **`tricky_data::bnk`**: parses EA `BNKl` sound banks (`SND_ParsePTLayer` 0x2d5410) directly from the disc and decodes
  PS2 SPU2 VAG ADPCM (`0x5`), signed 8-bit PCM (`0x9`), and EA-XA (`0x0a`). Verified on `|data\audio\Crowd.bnk` from
  `DATA/AUDIO/AUDIO.BIG`: 6 mono VAG programs — beds `0..=2` (looping) and one-shots `16` (`Ahh`), `17`
  (`Anticipation`), `18` (`Cheer`).
- **`CrowdHost` (`game/src/crowdhost.rs`)**: `load_crowd_with` loads each `CROWD.INF` `.eam` file into `EAM_ARENA` in
  `pf::Mem`, `ENTRY_PLAY` calls `SndMidi_Play` 0x2d4440, `VOICE_STOP` calls `SndMidi_Stop` 0x2d4368 (fade 0) or
  `SndMidi_Fade` 0x2d4978 (`(fade * 100.0) as i32`, target `-1`, per `BankInstance_Stop` 0x20ba00), `MONITOR_SET`
  calls `SndMidi_SetPitch` 0x2d45a8, and `tick_midi` steps `SndMidi_Tick` 0x2d4108 at 100 Hz, emitting
  `MidiVoiceAction`s. Pitch uses `sndlib::pitch_ratio` 0x2d51f8 (`pitch_speed`).
- **`src/racespeech.rs`**: loads `Crowd.bnk` off-thread alongside `CROWD.INF`, decodes its 6 programs into Bevy
  `AudioSource`s, steps `CrowdHost::tick_midi` at 100 Hz, and drives `CrowdPlayer` `AudioSink`s (volume scaled by
  `ui::AudioLevels::slot(4)`, speed from `pitch_speed`, reaping finished one-shots via `mark_voice_done` so
  `SndMidi_VoicesDone` finishes at EOT).

## World crowd emitters wired to `CrowdHost` (E1b2g7d3b7c, `game/src/crowdhost.rs`, `src/racespeech.rs`)

Proven (`SLUS_203.26`):
- `Boarder_GatherWorldEmitters` 0x1166f0 passes the view position (`race+0xb0 + 0x80*i`) and view index `i` (0 in 1P)
  to `WorldEmitter_GatherForListener` 0x22b370.
- `WorldEmitter_IsSpecialKey` 0x22c638 matches `key - 0x61 < 3` (`0x61..=0x63`); `SoundId_ToBankProgram` 0x22d8a8 maps
  `0x61 -> (bank 3, prog 0)`, `0x62 -> (bank 3, prog 1)`, `0x63 -> (bank 3, prog 2)`.
- `WorldEmitter_Update` 0x22bf60 starts new crowd emitters via `SndQueue_StartLastVoice` 0x2212a0 ->
  `CrowdBox_StartSound` 0x21fc98 (setting `box+0xd4 > 0`), updates active emitters via `Audio_SetVoiceVolume` 0x221000
  (`(int)(falloff * 127.0)`), and `WorldEmitter_Stop` 0x22c5a0 stops out-of-range emitters via `WorldEmitter_StopById`
  0x220f98 with fade `0.25` s (`CrowdBox_StopSlot` 0x2201f8).
- `crowdhost::extract_crowd_emitters` binds each course's `|data/models/<course>.adl` against `.pbd` instances
  (`pbd.hash.lists[1]`, `AudioTGroups_Bind` 0x22a5f0); `WorldCrowdTrack::tick` runs in `src/racespeech.rs` every frame
  before `CrowdSys_UpdateBoxes` 0x220968. Verified on Garibaldi (`gari.pbd` + `gari.adl`) in
  `crowdhost::tests::world_crowd_emitters_from_disc_drive_crowd_box_and_cheers`.

## Hosting `cBankSys` and `SndSys_PlayPending` in `racespeech.rs` (E1b2g7d5d, `game/src/bankhost.rs`, `src/racespeech.rs`)

Proven (`SLUS_203.26`):
- `Audio_CreateSystem` 0x20daac constructs `cBXAudio::cBXAudio(this, 0xe, 4, param_1)` -> **14 bank slots** (`0..=13`)
  and queue depth 4 (`BankSys_Init` 0x20c560).
- `Audio_LoadInGameConfig` 0x211098 calls `AsyncSys_AllocBuffer(this, 0, 0)` (0x21123c), loads `BANKS.INF` slots
  `0..=5` synchronously via `BankManager_LoadIfChanged` 0x20a460 (`MAIN` 0 `zbxsfx.bnk`, `BOARD` 1 `zboard.bnk`,
  `BANK` 2 course bank, `CROWD` 3 `Crowd.bnk`, `AUX` 4, `TRICKY` 5), allocates static fixed buffers on slot 6
  (`0x19000` ambient swap, kind 1) and slot 8 (`0x89800`, kind 1), and links slots `9..=11` to slot 8
  (`BankManager_LinkSlots` 0x20a608).
- `Audio_UpdateSystems` 0x21eb70 ticks `AsyncSys_Update` 0x209408 before `CrowdSys_UpdateBoxes` 0x220968.
- `BankHost` (`tricky-rs/game/src/bankhost.rs`) hosts `banksys` + `sndplay::play_pending` 0x20c948 on `pf::Mem`
  with the 7 `SndMgr_GetSlot` 0x211f38 channel volume floats (`audio+0x3848 + 12*ch + 8`), decoding `.bnk` files
  directly from `TRICKY_DISC` via `tricky_data::bnk`. In `tricky-rs/src/racespeech.rs`, `BankHost` replaces `Slot6`,
  `kind_bank`, `play_bank_sound`, `play_top`, the `audio/world/` stand-in path, and the `get_slot` stand-ins; slot 3
  also feeds `Crowd.bnk` directly into `crowd_progs`. Verified on real disc `BANKS.INF` + Garibaldi banks + slot 6
  async swap + `SndSys_PlayPending` volume scaling (`bankhost::tests::*`, `racespeech::tests::*`).

## Rider loops' motion word, listener view axes, career pan & bank monitor slots (E1b2g7d5j3b1, `game/src/rider.rs`, `game/src/career.rs`, `src/boardsound.rs`)

Proven (`SLUS_203.26`):
- **Listener view matrix axes (`Game_UpdateCameras` 0x17f390 → `race + 0xc0 + 0x80 * view`)**: builds camera basis
  in game world space (`+Z` up, cm): forward `F` from rotating `(0, -1, 0)` by yaw/pitch, up `U` from rotating
  `(0, 0, 1)` by yaw/pitch/roll and orthogonalizing `U = normalize(U - (U·F)F)`, right `R = F × U`, forms
  `[R, -R·C; U, -U·C; F, -F·C; 0, 0, 0, 1]` on VU0 (`0x17fe58..0x17fea4`) and **transposes** it (`pextlw`/`pextuw`/
  `pcpyld`/`pcpyud` at `0x17fec8..0x17ff04`) into `race + 0xc0 + 0x80 * view`. Thus `cBXAudio::ListenerLocate`
  0x20e730 computes `lane(0) = R·(p - C)` (`+X` right), **`lane(1) = U·(p - C)` (`+Y` up, NOT down as previously
  inferred)**, and `lane(2) = F·(p - C)` (`+Z` ahead), before applying `(0, +25, -100)` cm. Fixed in
  `boardsound::listener_matrix`.
- **Career pan flag (`DAT_0032ca00`)**: `CAREER_BASE 0x32b390 + 0x1670` (equivalently `(career + 8) + 0x1668` in
  `cFE3DSound::vf34` 0x270b18 / `SoundOptions_Apply` 0x29f178; default `2` in `Career::new`), exposed via
  `Career::sound_mode()` and passed into `sfxcalc::listener_locate(..., pan_on)`.
- **Rider motion word `+0x424` and wipe-out surface `10`**: `Boarder_EnterMotionState` 0x11c710 (`1` air, `2` ground,
  `3` rail, `4` reset/stationary, `5` wipe-out, `6` recovery) and `WipeoutMotion_Enter` 0x10c198 (`+0x310 = +0x290;
  +0x290 = 10`, yielding `Sfx_SurfaceSoundType` `7`). Now tracked on `tricky_game::rider::Rider` (`motion`,
  `prev_surface`, `Rider::set_motion`) and read directly in `src/boardsound.rs`.
- **Bank monitor 64-slot allocation and update order**: `cController::vf7` 0x21e9d0 iterates slots `0..64`
  (`bankmon::COUNT`) calling `BankInstance_Update` 0x21e8f0 (callback then `BankInstance_UpdatePositional` 0x20b700);
  `BankMonitor_AddInstance` 0x20bd68 allocates the lowest free slot via `BankMonitor_FindFreeInstance` 0x20bce8.
  `RiderLoops` now uses a 64-slot array with lowest-free-slot allocation and `0..64` update order.
- **Exact camera listener matrix (E1b2g7d5j3b2)**: `src/boardsound.rs` now reads `CamRes.0.view_matrix`
  (`Game_UpdateCameras` `0x17f390`, `race + 0xc0`) directly via `boardsound::listener_view` whenever the exact
  chase camera (`E11d`) drives the view (`*mode == Mode::Ride && exact_cam.1`), removing the `STANDIN (row
  E1b2g7d5j3b2)` in `boardsound.rs` and avoiding the Bevy `Camera3d` transform round-trip and `DrawLerp` shift.
  `boardsound::listener_matrix` stays only as fallback when an override camera (menu orbit, intro director,
  free cam, `TRICKY_ORBIT`/`TRICKY_CAM`) is on screen. Verified in
  `boardsound::tests::exact_cam_view_matrix_feeds_listener_locate_directly`.

## World ambient & spectator chant RNG (`Snd_Rand`, `Snd_RandRange`, `Audio_LoadWorldTriggerBanks` `case 0x66`; row E1b2r2, proven)

- **`Snd_Rand` 0x2d6928 & `Snd_RandRange` 0x2dff90** (`game/src/sndlib.rs`, checked in `tests/sndlib.rs`):
  - `Snd_Rand` is EA `lib-snd`'s six-word carry-add PRNG at `0x351a98..0x351aac`, initialized in `.data` to
    `[0xf22d0e56, 0x883126e9, 0xc624dd2f, 0x0702c49c, 0x9e353f7d, 0x6fdf3b64]` (never reseeded).
  - `Snd_RandRange(range)` clamps `range` to `0..=0x10000`, draws `u = Snd_Rand()`, and returns
    `(((u & 0x7fff) - 0x4000) * range) >> 14` (signed, in `[-range, +range)`). `SndVoice_PlayLayer` 0x2d59d8 calls
    it only when the BNK layer's `pitch_rand` (tag `0x11`, `layer+0x06`) is non-zero, then converts total cents
    via `Snd_CentsToPitchMult` 0x2d51f8 (`sndlib::pitch_ratio`).
- **Spectator chant banks (`Audio_LoadWorldTriggerBanks` 0x22c648 `case 0x66`, `Audio_LoadChantBanks` 0x22dce0;
  `game/src/fxrand.rs`, checked in `tests/worldemitter.rs`)**:
  - Draws from `cBXAudio::vf3` 0x21e6c0 (`Rand_Fx` 0x23d4a8) via `segment_pick(r, n) = (r & 0x7fff) * n / 0x7fff`:
    - `place < 2` (1st–2nd): `Rider(k)` from `n_rider` (`0x4104`), returning `0` if `k >= n_rider`;
    - `place < 4` (3rd–4th): draws `segment_pick(r, 101)`: if `< 50` picks `Rider(k)` from `n_rider`, else
      `Generic(k)` from `n_generic` (`0x4108`);
    - `place >= 4` (5th–6th): `Generic(k)` from `n_generic`.
- **App wiring (`src/worldsound.rs`)**: removed the xorshift `seed`/`rand()` stand-in completely. `WorldSounds::tune`
  now uses `sndlib::snd_rand_range` (only when `pitch_rand != 0`) and `sndlib::pitch_ratio`; `WorldSounds::pick_speech`
  loads `speech_groups` (`general` + per-character) from `worldsounds.json` and uses `fxrand::world_chant_pick` on
  `rand::rand_fx`; finished one-shot emitters stay silent until the listener leaves their sphere (matching
  `WorldEmitter_Update` 0x22bf60: `BankMonitor_Find == 0` returns without clearing `e+0x30`, no repeat timer).

## Stream & speech system tail (`cSpeechSys`, `Stream_*`, `StreamSys_*`, `SpeechLib_RegisterEventBank0`; row G10q, `speechsys.rs`, `speechlib.rs`, checked: `tests/stream_speech_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`cSpeechSys::~cSpeechSys` 0x2287d8 / `SpeechSys_SetFollowStream` 0x228b88** (`speechsys.rs`): destructor restores
  vtable `0x3a0470` at `+4`, frees `*(this+0x3718)` via `Mem_Free` `0x14a040` if non-null, clears `gSpeechSys`
  `0x343700`, and tail-calls `cMusicSys::~cMusicSys` `0x224c90`; `SetFollowStream` forwards non-null slot entries
  to `0x2286d8`.
- **14 `Stream_*` methods (`0x228fb0..0x2297f0`)** (`speechsys.rs`): `Stream_Init` `0x228fb0` captures base volume
  byte (`+8`) and scale pointer (`+0xc`) from the top queue entry, scales/clamps the queued volume & record byte when
  scaled, allocates `SndStream_CalcMemSize(8, 300) + extra` via `MemPool_Alloc` (flag bit 30) or `EAMem_Alloc`
  (mask `0x03ff_ffff`), fills with `0` (bit 31) or `0xdeadc0ed`, and opens via `SndStream_Open` `0x2d2888`;
  `Stream_Open` `0x2292e8` opens BIG archives (`File_OpenBig`) into `+0x70`; `Stream_UpdateVolume` `0x2293e0` stops
  streams with `+0x7c >= 121` or updates scaled volume `0..=127` under `SND_Lock`/`SND_Unlock`; `Stream_GetStatus`
  `0x229490`, `Stream_GetPlayInfo` `0x2294d8`, `Stream_GetPlayedMs` `0x229530`, `Stream_IsQueued` `0x2295f8`,
  `Stream_ClearPrebuffer` `0x229658`, `Stream_GetHandle` `0x229680`, `Stream_ClearRequestPrebuffer` `0x2296b0`,
  `Stream_Freeze` `0x229710` (pitch `0`), `Stream_Unfreeze` `0x229740` (pitch `0x1000`), `Stream_PlayFile` `0x229770`,
  and `Stream_OpenInBig` `0x2297f0` (`BIG_Find` + `SndStream_QueueFile`).
- **11 `StreamSys_*` + `SndHandle_IsPlaying` + `SndEvent_ClearStreamPrebuffer` (`0x229890..0x22a2d0`)**
  (`speechsys.rs`): `StreamSys_Init` `0x229890` (`MidiSys_Init`, vtable `0x3a0598`, zeroed `4*count` pointer array
  at `+0xa50` filled `0xdeadc0ed` before zeroing), `StreamSys_CreateStream` `0x2299f8` (`0x80`-byte object filled
  `0` or `0xdeadc0de` + `Stream_Init`), `StreamSys_StopAll` `0x229d98` (actually iterates `Stream_UpdateVolume`),
  `StreamSys_FreezeAll` `0x229e00`, `StreamSys_UnfreezeAll` `0x229e68`, `StreamSys_PlayFile` `0x229ed0`, `StreamSys_Play`
  `0x229f18`, `StreamSys_IsSlotQueued` `0x22a088`, `SndHandle_IsPlaying` `0x22a120` (`state == 2 && rc >= 0`),
  `StreamSys_ClearRequestPrebuffer` `0x22a1e0`, `StreamSys_SetVolume` `0x22a228`, `StreamSys_GetStream` `0x22a2b8`,
  and `SndEvent_ClearStreamPrebuffer` `0x22a2d0`.
- **`SpeechLib_RegisterEventBank0` 0x2bada0** (`speechlib.rs`): calls `SpeechLib_RegisterEventBank(bank, 0)`.
- Checked bit-for-bit across 7,520 cases in `tests/stream_speech_tail.rs` (reducing `audio` `not started` from 110
  to 80).

## `AudioTGroups` & `WorldTriggerMgr` tail (row G10r, `worldemitter.rs`, checked: `tests/worldtrigger_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`AudioTGroups_*` (`0x22a470..0x22a6d8`) & `AudioTGroup_GetShapeBounds` (`0x22acc0`)**: `Init` zeros `+0x00..=+0x30`;
  `Free` releases `+0` via `EAMem_Free`, `+0x18` and `+0x2c` via `Mem_Free`; `Delete` calls `Free` and conditionally
  `Mem_Delete`; `Load` checks `FileSys_Exists`, records `File_GetSize` / `File_Load` + `AudioTGroups_Bind`, and
  always runs `BuildGrid`. `BuildGrid` reads grid dimensions/origin/cell size from `gWorldGrid` (`0x346488`), fills
  each `0x14`-byte cell's `(min_x, min_y, max_x, max_y, head)` (using `iy` for X and `ix` for Y), allocates a
  temporary `count * 32`-byte node pool (`"TEMP GRID NODES"`, flags `0x10`), populates via `AudioTGroups_AddToGrid`
  (`0x22b008`), compacts into `"GRID NODES"` (`used * 8` bytes), rebases node `next` and cell head pointers, and
  deletes the temp pool. `GetShapeBounds` handles sphere/cylinder/cone (`0, 2, 3`: `center ± radius`) and oriented
  box (`1`: right-handed basis from `u` and `(0, 0, 1)`, un-absoluted `center ∓ (u*hx + v*hy + w*hz)`).
- **`WorldInstance_GetSoundKeys` (`0x22baf8`)**: walks up to 4 shapes at `inst->+0xf4->+4` (strides `0x1c`, `0x30`,
  `0x30`, `0x18` for kinds `0..=3`), zeros all four out words, and copies each shape's `+4` key while checking
  `ptrs[0]`'s kind on every iteration (preserving the original's un-incremented `$t3`).
- **`WorldTriggerMgr_*` / `WorldEmitter_*` / `SoundId_IsAmbient*` (`0x22be88..0x22e3f0`)**: `Init` allocates the
  `0xc90`-byte array (`"m_aWorldTriggerInstances"`, cookie `40` at `+0`, 40 `0x50`-byte emitters from `+0x10` built
  with `WorldEmitter_Construct`); `Destroy` destructs `gWorldTriggerMgr` (`0x34370c`) with flags `3` and clears it;
  `Acquire` updates an active matching emitter or populates the first free slot (`still_wanted = 1`, `pos.w = 1.0`);
  `StopKey` clears and stops every `state == 1` emitter matching `+0xc`; `MarkPlayed` checks the cached played list
  (`WorldEmitter_WasPlayed` `0x22e270`), appends up to 200 IDs at `+0x410c`, and invalidates `+0x4434 = -1`; `Reset`
  resets `+0x442c..=+0x4444`; `SoundId_IsAmbient` / `SoundId_IsAmbientExtra` match `[0x4f..=0x60]`, `0x66`,
  `[0x67..=0x93]`, `[0x9f..=0xb2]`, and `[0xb7..=0xb9]`.
- Checked bit-for-bit across ~3,100 cases in `tests/worldtrigger_tail.rs` (reducing `audio` `not started` from 80
  to 63).

## `cPS2SoundManager`, `cSoundSys`, `cSndPlayOpts` & `SndSys` tail (row G10s, `sndqueue.rs`, checked: `tests/soundmgr_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`Audio_GetSongState` (`0x225e98`)**: forwards `*(this+0x36f0)` to `PathX_GetSongState` (`0x224620`), or returns
  `-1` when null.
- **`cPS2SoundManager` (`0x225fa8..0x226678`), `Audio_CreateSoundManager` (`0x226370`), `SpuAlloc_PopRecord`
  (`0x2266a8`)**: allocates `0x320` bytes (`"PS2SoundManager"`, `0xdeadc0de`-filled) with vtable `0x3a01f8`; `vf0`
  allocates `0x32000` bytes (`"mSoundHeap"`, `0xdeadc0ed`-filled), starts stream polling, calls `vf1` (`SND_GetConfig`
  / `SND_SetConfig` with mode `0`/`1` stereo, `2` surround, `3` DTS via `Dts_InstallEncoder`, returning `1` on
  incompatible PCM↔DTS switch else `2`), calls `SND_Init(heap, 0x32000, 0x21)`, and initializes 32 `0x18`-byte SPU
  records at `+0xc`. `vf3` allocates from the `+0x318` free list (splitting from the high end; preserving the
  original's un-updated head on exact first-block reuse) or carves downward from `+0x30c` if unlocked (`+0x31c == 0`)
  and `SND_GetLargestSpuFree` fits; `vf4` reclaims frontier blocks at `+0x30c` into the `+0x310` pool stack or inserts
  sorted by `+4` into `+0x318`; `vf5`/`vf6` lock/unlock the SPU range via `SND_SetSpuRange`.
- **`cSoundSys` (`0x227960..0x227a48`), `cSndPlayOpts::~cSndPlayOpts` (`0x226cc0`), `SndSys_SetEntryCallback`
  (`0x226e58`), `SndSys_PushEntryCopy2` (`0x227350`), `SndSys_ResetEntry` (`0x227508`), `SndPlayOpts_InitCurrent`
  (`0x227708`)**: `cSoundSys` sets `gSoundSys` (`0x3436f8`) and owns the `cPS2SoundManager` at `+0`; `cSndPlayOpts`
  frees all 11 queue arrays before delegating to `cSoundSys::~cSoundSys`; `PushEntryCopy2` / `ResetEntry` copy the
  24-byte header at `+8`, sign-extend byte 0 into `+0x3c[idx]`, zero the 8-byte callback at `+0x44+idx*8`, and set
  default 3D attenuation `(100, 0, 90, 50)` and flags.
- Checked bit-for-bit across `tests/soundmgr_tail.rs` (reducing `audio` `not started` from 63 to 43).

## `cController`, `cCrowdSys`, `IniReader`, `Monitor` & `PathX` tail (row G10t, `crowdbox.rs`, checked: `tests/crowd_pathx_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`cController` (`0x21e8a0`/`0x21e8d8`), `cCrowdSys` (`0x220850`/`0x2208e0`/`0x2213c8`/`0x2214a8`),
  `CrowdSoundList_Destruct` (`0x21ece0`), `CrowdSoundSet_Destruct` (`0x221538`)**: `cCrowdSys` constructs
  `cSpeechSys`, zeros `+0x3728`/`+0x372c`, sets vtable `0x39fc40`, initializes 3×3 `CrowdSoundList`s at `+0x3730`
  (stride `0x54`), and publishes `gAudio` (`0x343120`); destructor tears down in reverse and tail-calls
  `cSpeechSys::~cSpeechSys`. `cController` chains to `cCrowdSys` with vtable `0x39fad0` and zeros `+0x382c`.
- **`SoundId_Split` (`0x220f80`), `Audio_SetHandlePitchBend` (`0x2215a8`), `IniReader_ParseFloat` (`0x221d58`),
  `Monitor_TickCallback` (`0x222ae0`)**: `SoundId_Split` outputs `packed & 0xff` and arithmetic `packed >> 8`;
  `Audio_SetHandlePitchBend` wraps `SndHandle_SetPitchBend(*(obj+4), bend)` in `SND_Lock`/`SND_Unlock`;
  `IniReader_ParseFloat` skips space, reads token into `+0xc`, and calls `sscanf(..., "%f", &out)`;
  `Monitor_TickCallback` dispatches virtual `+0x2c` on `gMonitor` (`0x343128`).
- **`PathX_*` (`0x222fb0..0x223128`)**: `PathX_FindFreeSlot` scans 24 `0x3c`-byte slots at `0x343158` for a
  negative first word; `PathX_ReadFile` reads a file into `"PATHXbnk"` (`EAMem_Alloc0`) via sync file ops;
  `PathX_LoadBank` registers it (`SndBank_Register`), relocating resident header (`"PATHXbkh"`) on status `7` and
  returning `-0x27` if read fails; `PathX_PollTask` calls `*(0x34313c)` if non-null and returns `0`.
- Checked bit-for-bit across `tests/crowd_pathx_tail.rs` (reducing `audio` `not started` from 43 to 27).

## `cBXAudio`, music fade & misc audio tail (row G10u, `sndqueue.rs`, checked: `tests/bxaudio_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`cBXAudio::~cBXAudio` (`0x20ddb0`), `PlayFESound` (`0x20eaf0`), `vf1_212280`, `vf2_21bc60`**: destructor restores
  vtable `0x39f200`, deletes the 3×10 snow-program buffers (`+0x745c/+0x777c/+0x7a9c`), frees narration and char
  script samples, destructs all 30 `SnowProgram`s in reverse, destroys the `+0x6e24` ring queue, and tail-calls
  `cController::~cController`. `PlayFESound` pushes a default entry (`SndSys_PushEntryCopy2`), sets `(kind, id)`,
  binds volume slot 4 (`SndMgr_GetSlot`), and calls `SndSys_PlayPending`. `vf1_212280` forwards to `cSoundSys::vf1`
  and records mode at `+0x3838` on return `2`; `vf2_21bc60` is a no-op.
- **`Audio_PlayBigAirWind` (`0x20f630`), `Audio_CancelMusicDuck` (`0x20f8c0`), `Audio_SetMusicMode` (`0x20f998`),
  `Audio_GetVolumeSlot` (`0x211f50`), `Audio_FadeMusicTo` (`0x211fb8`), `Audio_UpdateMusicFade` (`0x212018`),
  `Audio_SetMusicState` (`0x21d610`)**: `PlayBigAirWind` starts sound `(0, 0x20)` with slot `+0x38a0` and callback
  `0x0021_b438_ffff_0000` when `+0x38a4 == 0`; `CancelMusicDuck` invokes virtual `+0x3c` with the same callback and
  clears `+0x38a4`/`+0x38a0`. `FadeMusicTo` / `UpdateMusicFade` linearly ramp `+0x38d4` at 60 Hz across five
  channel-mask modes (`0..=4`); `SetMusicState` triggers a 1 s fade to `1.0` via `Audio_MusicStateToMode` (`0x20d9f0`)
  when entering state `4` with `+0x7444 != 0`.
- **`Audio_FreeRaceStream` (`0x2151c8`), `Sfx_InstanceControllerVf26` (`0x2168f8`), `Sfx_MeterFullEvent` (`0x219258`),
  `Audio_ListBankNames` (`0x21a498`), `Audio_LoadFEGlobalBankList` (`0x21ce78`), `Audio_ScheduleWorldTriggersOn`
  (`0x21e498`), `Audio_GetMusicFxThunk` (`0x21e690`)**: `MeterFullEvent` checks `*(rider+0x18)->+0x1c > 0.875`
  (`0x3f60_0000`) when `+0x6e3c == 0` and passes `*(rider+0x18)` to `Speech_OnMeterFull`; `ListBankNames` copies
  `*(+0x38dc)` 64-byte names and fills up to 200 with `"Unused bank %d"`; `LoadFEGlobalBankList` reads `[GLOBAL]`
  from the INI into `+0x6e9c` (count `+0x6e98`); `ScheduleWorldTriggersOn` schedules `0x0021_e4c0_ffff_0000` in
  250 ms; `GetMusicFxThunk` returns `*(this+0x3844)`.
- Checked bit-for-bit across `tests/bxaudio_tail.rs` (reducing `audio` `not started` from 27 to 9).

## Final 9 `audio` functions (`Audio_StopQueuedSounds`, `Sfx_PlayRiderBump`, `Sfx_PlayTakeoff`, `Sfx_PlayClipBoardSound50`/`51`, `Music_*MeterCue*`; row G10v, `sndqueue.rs`, checked: `tests/audio_final_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`Audio_StopQueuedSounds` (`0x215c28`)**: iterates `(write - read + cap) % cap` times on the `+0x6e24` ring queue,
  popping 4 words `(key, handle, expiry, flag)` per step; matching `key` stops `handle` via `SndSys_StopBankSound`
  when `flag != 0`, while non-matching entries are pushed back.
- **`Sfx_PlayRiderBump` (`0x215f18`)**: gates on `Audio_FindRiderNear` (`40.0`), `Audio_AnyRiderNearAhead` (`40.0`),
  and `!SndSys_IsQueued`, sums 4D velocities at `+0x150` and takes their VU0 4D length into `Sfx_EvalCurve(3, len)`,
  plays sound `(0, 0x32)` with 40 m pending volume on slot 4, and queues `(rider1, handle, tick + 0x32, 0)`.
- **`Sfx_PlayTakeoff` (`0x216d58`), `Sfx_PlayClipBoardSound51` (`0x21d680`), `Sfx_PlayClipBoardSound50` (`0x21d9b0`)**:
  player-only (`rider+0x41c == 1`) bank-1 sounds on slot 4 (`rider+0x140` emitter, `Audio_GetRiderListener`).
  `Sfx_PlayTakeoff` evaluates the nested macro clamp of `Sfx_ImpactSpeed(rider) * 127 / 1000` into `[64, 127]`
  (preserving every re-evaluation of `Sfx_ImpactSpeed`) and plays `surface * 8 + 2`; `ClipBoardSound51`/`50` play
  `0x51`/`0x50` at volume `0x7f`.
- **`Music_UpdateMeterCues` (`0x21c6d0`), `Music_PlayMeterCue1` (`0x21ddc0`), `Music_PlayMeterCue2` (`0x21dfe8`),
  `Music_RestartMeterCue` (`0x21e248`)**: cancels Tricky music when `+0x3708 != 0 && *(+0x6e7c)->+0x24 <= 0`, then
  drives the `+0x6e80` rider's bank-5 cues (`0` restart on `+0x58a8 > +0x6e94`, `2` on `+0x24 <= 0.0`, `1` on
  `+0x24 < 2.7`) on volume slot 6, stopping the live `+0x7458` handle under `SND_Lock`/`SND_Unlock` before cues `0`/`2`.
- Checked bit-for-bit across `tests/audio_final_tail.rs` (**bringing the entire 791-function `audio` system to 0
  `not started`!**).

## `lib-snd` software DSP, FX, resampler & math (row G10w, `libsnd_dsp.rs`, checked: `tests/libsnd_dsp_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **`SndMix_ClampToPcm16` (`0x2e3b2c`)**: EE MMI loop (`lq`/`psraw 7`/`pminw 0x7fff`/`pmaxw -0x8000`/`ppach`/`sq`)
  processing 16 `i32` samples per iteration in a do-while loop (runs at least once even for `count <= 0`); added
  `pmaxw`, `pminw`, `ppach`, and `psraw` to `tools/r5900/src/exec.rs`.
- **Math (`SndMath_Sin` `0x2e3e40`, `SndMath_Cos` `0x2e3f10`, `SndMath_ISqrt` `0x2e4bd8`)**: `Sin`/`Cos` reduce
  `x > 2π` (`0x40c90fdb`) by repeated subtraction and evaluate 6-term odd/even Taylor polynomials; `ISqrt` loops
  `i = 0, 1, ...` comparing `i*i` against `n` (`-1` for `n < 0`).
- **Lowpass (`SndFx_Lowpass_Init` `0x2e3cc0`, `SetCoef` `0x2e3c90`, `Pull` `0x2e3c00`) & PCM out (`SndFx_PcmOut_Init`
  `0x2e3a48`)**: `Lowpass_Init` sets pull `0x2e3c00` and inner loop `0x2e3bb0`; `SetCoef` stores `cvt.w.s(c*32768)`
  at `+0x16` and `0x8000 - v` at `+0x14`; `Pull` swaps buffers for upstream `*(prev+4)`, copies `count*2` bytes via
  `Snd_MemCopy` (`0x2decac`), and calls `*(node+0x18)`.
- **9-tap symmetric FIR (`SndFx_Fir_Init` `0x2e3e08`, `Design` `0x2e3fe0`, `DesignUnity` `0x2e4238`, `DesignGain`
  `0x2e4260`, `Process` `0x2e3ce8`, `Pull` `0x2e4280`)**: windowed-sinc Hamming design (`max_norm = 0.8`, spectral
  inversion `+1` at tap 4, alternating-sign normalization) and float MAC loop with `[-32768, 32767]` clamping and
  post-write reload of `*src` into delay slot `+0x24`.
- **Distortion (`SndFx_Distort_Init` `0x2e4500`, `SetLevel` `0x2e4480`, `Pull` `0x2e4300`)**: `SetLevel` fills 8-lane
  tables at `+0x10/+0x20/+0x30` with `min = s - 0x8000`, `max = 0x7fff - s`, `gain = 0x3fde00 / max` (`s = level *
  0x7d00 >> 15`); `Pull` clamps 4 samples/iter to `[min, max]` and scales by `gain >> 7`.
- **Resampler (`SndFx_Resample_Init` `0x2e4a78`, `SetStep` `0x2e46c8`, `Interp` `0x2e45a0`, `Pull` `0x2e46e8`)**:
  16.16 fixed-point phase stepping 4 samples/iter (`a + (((b - a) * frac) as u32 >> 16)`), unity-step (`0x10000`)
  fast pass-through with overlap history at `+0x2c`, and general resampled pull with fractional phase retention.
- Checked bit-for-bit across all 21 functions in `tests/libsnd_dsp_tail.rs` (reducing `lib-snd` `not started` from
  264 to 243).

## `lib-snd` software codecs (`SndMt_*`, `SndPcm_*`, `SndXa_*`; row G10x, `libsnd_codecs.rs`, checked: `tests/libsnd_codecs_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **MicroTalk (`SndMt_GetPosOneShot` `0x2e15f8`, `PullOneShot` `0x2e1600`, `InitOneShot` `0x2e1760`, `InitStream`
  `0x2e1968`)**: `PullOneShot` tracks sample position at `+0xd68`, length at `+0xd60`, remaining decoded samples
  in the `0x1b0`-sample float buffer (`+0x690`) at `+0xd64`, converts slices via embedded `SndFx_PcmOut` at
  `+0xd50`, decodes frames via `SndMt_DecodeFrame` (`0x2e31e8`), and zero-pads past EOF (`-1` once `pos >= total`).
- **PCM16 (`SndPcm_{GetPos,Pull,Init}OneShot` `0x2e19e0..0x2e1ab0`, `{GetPos,Pull,Init}Loop` `0x2e1ae8..0x2e1ba8`,
  `{Pull,Init}Stream` `0x2e1be8..0x2e1d08`)**: copies 16-bit samples via `Snd_MemCopy` (`0x2decac`) when the active
  flag (`+0x1c`/`+0x20`/`+0x24`) is non-zero, wraps `pos > loop_end` to `loop_start` (`+0x18`), and streams blocks
  via `SndStreamVoice_GetBuffer`/`Consume` (`0x2df9b8`/`0x2dfc08`) with `memset` zero-fill on mid-pull EOF.
- **EA XA ADPCM (`SndXa_DecodeFrames` `0x2e28c8`, `TakeBuffered` `0x2e2848`, `{Pull,GetPos,Init}OneShot`
  `0x2e1d80..0x2e1fa8`, `{DecodeToLoopEnd,Pull,GetPos,Init}Loop` `0x2e1ff0..0x2e24b8`, `{Pull,Init}Stream`
  `0x2e2510..0x2e27c0`)**: `DecodeFrames` decodes 15-byte / 28-sample frames using the 4-entry predictor table at
  `0x35a700` (`(0,0)`, `(240,0)`, `(460,-208)`, `(392,-220)`) via EE MMI `phmadh` (`MMI2 sa=0x11`), `pextlh`
  (`MMI0 sa=0x16`), `pminw`, `pmaxw`, and `add`/`sub` (added `phmadh`, `pextlh`, and `SPECIAL` `add`/`sub` to
  `tools/r5900/src/exec.rs`). `PullLoop` switches its pull fn at `+4` to `SndXa_DecodeToLoopEnd` once within 28
  samples of `loop_start` (saving `[h0, h1]` at `+0x3c/+0x3e`), and `DecodeToLoopEnd` handles both 28-aligned and
  unaligned `loop_start` via a 28-sample stack frame buffer. `PullStream` reads 4-byte `[h0, h1]` block headers,
  trims partial tail frames, and buffers overshoot into `+0x3c`.
- Checked bit-for-bit across all 23 functions in `tests/libsnd_codecs_tail.rs` (reducing `lib-snd` `not started`
  from 243 to 220).

## `lib-snd` `SoftMix` / `SoftVoice` / `SoftReverb` / `SndFxChain` controls & registration (row G10y, `libsnd_softmix.rs`, checked: `tests/libsnd_softmix_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Globals (`gSoftMix` `0x358cb8`, `gSoftReverb` `0x358ec0`)**: `SoftMix_SetDefaultMixer` (`0x2e0610`) sets
  `mix_fn = 0x2e4af8` (`+0x1cc`) and block size `0x400` (`+0x0c`); `SoftMix_SetResampleQuality` (`0x2e0630`)
  writes `+0x0e`; `SoftReverb_SetPaused` (`0x2e0ff0`) writes `+0x1c`; `SoftMix_RegisterPcm16`/`Xa`/`MicroTalk`
  (`0x2e1530`/`0x2e1578`/`0x2e15c0`) populate init fn pointers at `+0x2c..+0x4c` and state sizes at `+0x98..+0xb8`.
- **Reverb input (`SoftReverb_Clear` `0x2e0c10`, `SoftReverb_AddInput` `0x2e0c40`)**: `Clear` sets idle counter
  `+0x1800 = 0x7d0` and zeroes `0x800` bytes; `AddInput` skips when `voice+8 == 0`, else invokes `mix_fn(count,
  gain, src, gSoftReverb + offset*4)` and clears `+0x1800`.
- **Sorted FX chain & voice controls (`SndFxChain_{Insert,Remove}` `0x2e1480`/`0x2e14e0`, `SoftVoice_CalcGain`
  `0x2e00e0`, `SetFxSend` `0x2e1000`, `GetPosition` `0x2e1030`, `SetPitch` `0x2e1078`, `SetFxA` `0x2e1130`,
  `SetDistortion` `0x2e1138`, `SetFirHz` `0x2e11e8`, `SetLowpass` `0x2e12a0`, `AddFx` `0x2e1360`, `RemoveFx`
  `0x2e13f8`)**: `0x64`-byte voice structs at `*(0x358e80)` keep FX nodes sorted ascending by `i16` priority at
  `node+0x0c` (`0x28` lowpass, `0x50` FIR, `0x78` distort, `0xa0` resample). `CalcGain` sets `voice+8 = (vol * send
  >> 15) + (vol * send >> 16)`. `SetPitch` clamps step to `<= 0x40000` and picks linear interpolation when
  `gSoftMix+0x0e > 0x18`.
- Checked bit-for-bit across all 21 functions in `tests/libsnd_softmix_tail.rs` (reducing `lib-snd` and total
  `not started` from 220 to **199**).

## `lib-snd` `SoftMix` / `SoftVoice` / `SoftReverb` engine (row G10z, `libsnd_softmix.rs`, checked: `tests/libsnd_softmix_engine_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Lifecycle (`SoftMix_Init` `0x2e0348`, `SoftMix_Shutdown` `0x2e0538`)**: copies 12-byte config into `gSoftMix`
  (`0x358cb8`: `+4 = num_voices`, `+5 = num_ch`, `+8 = stop_notify_fn`), locks via `SND_Lock`, allocates two
  `0x107e` scratch/PCM buffers (aligned to 64B after `+4` into `+0x100/+0x104`), `num_ch` `0x840`-byte mix buses
  (64B-aligned into `+0x120..`), and `num_voices * 0x64` zeroed voice records (`+0x1c8`), unlocks, registers
  PCM16/XA/MicroTalk + default mixer, and zeroes each `0x800`-byte mix bus.
- **Voice start/play/volume/stop (`SoftVoice_Start` `0x2e0640`, `SetPlaying` `0x2e0828`, `SetVolume` `0x2e0980`,
  `Stop` `0x2e08e0`, `StopAndNotify` `0x2e08a8`)**: `Start` maps `codec_id` (`7/8 -> 3`, `9 -> 0` with `active=0`,
  `10 -> 6`, `4 -> 9`, `14/15/16/0x40 -> 12/15/18/21`) + `mode` (`1` oneshot/loop by `loop_end > 0`, `0` stream)
  into the `gSoftMix+0x20`/`+0x8c` codec tables, allocates and initializes the codec node at priority `0xf0`, and
  sets state `1`. `SetVolume` scales each channel target (`+0x2c..`) by `pan[ch] * vol >> 15` and sets dirty flag
  `+1 = 1`. `Stop` ramps down via `SoftVoice_Mix(voice, 0x200)`, tears down and frees the entire `+0x44` FX chain,
  and clears state to `0`.
- **Mixing (`SoftVoice_Mix` `0x2e0100`, `SoftMix_Mix` `0x2e09e8`)**: `SoftVoice_Mix` pulls up to 32 samples,
  linearly ramps per-channel volumes (`+0x14..`) and master volume (`+0x0c`, calling `SoftVoice_CalcGain` +
  `rev_add` on the last channel), then snaps to target volumes. `SoftMix_Mix` mixes all state-2 voices (ramp
  prefix + steady remainder, calling `SoftVoice_StopAndNotify` on `< 0`), runs `gSoftMix+0x18` reverb callback,
  clamps each bus via `SndMix_ClampToPcm16` (`0x2e3b2c`), and zeroes each bus.
- **Reverb (`SoftReverb_Process` `0x2e0c90`)**: copies & clears `gSoftReverb` (`0x358ec0`) immediately when
  `gSoftMix+0x1c != 0`; otherwise increments idle counter `+0x1800` (returning once `>= 0x7d0`), steps 3 delay
  stages (`0x35ad28`, taps at `0x35ab98` stride `0x24`) across `+0`/`+0x800`/`+0x1000` via `SoftReverb_RunDelay`
  (`0x2e4f98`), routes odd/even channels (skipping LFE `ch == 5`) via `SndMix_AddSat32` (`0x2e4f18`, when
  `num_voices != 0`) or `Snd_MemCopy`, and zeroes `gSoftReverb`.
- Checked bit-for-bit across all 10 functions in `tests/libsnd_softmix_engine_tail.rs` (clearing all `lib-snd`
  `not started` functions `>= 0x2e0000`; reducing `lib-snd` and total `not started` from 199 to **189**).

## `lib-snd` `SndStreamVoice`, stream tasks, 64-bit math, bank & FX-send helpers (row G10z1, `libsnd_streamvoice.rs`, checked: `tests/libsnd_streamvoice_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Copy, tasks & 64-bit math (`Snd_MemCopy` `0x2decac`, `SND_{Add,Remove,Run}StreamTask*` `0x2dedc0..0x2dee88`,
  `Math_UMul64` `0x2defe8`, `Math_UDiv64by32` `0x2df100`)**: `Snd_MemCopy` aligns `dst` to 16B then copies
  128B (`lq`/`sq`), 8B (`ld`/`sd`), and tail bytes (`len <= 0` no-op); stream tasks live at `gSnd+0x204` (count
  `i8` at `+0x1dd`, enable flag `+0x1d8`); `Math_UDiv64by32` runs a 32-step restoring binary shift-subtract loop.
- **Speaker, bank & FX send (`SndSpeaker_NextMask` `0x2def00`, `SndBank_{FindFreeSlot,GetSound}`
  `0x2df158`/`0x2df198`, `SndVoice_HighestChannel` `0x2df1d8`, `SndStream_FindRequest` `0x2dfc70`,
  `SndHandle_SetFxSend` `0x2dfcf0`, `SndPlayParams_SetDefaults` `0x2dfe78`, `SndVoice_CalcFxSend` `0x2dfef0`)**:
  `NextMask` matches `gSnd+0x40` `u16` speaker masks on low (`0x71c`), high (`0xe0`), and mono-only (`0x80` when
  `req+3 != 1`) bits; `CalcFxSend` scales `s0 * s1` (`+0x5c`, `+0x5d`) against `gSnd+0x24c..0x24e` (`>> 14`) into
  `+0x5e..+0x60` (choosing `+0x24e` over `+0x24d` for `+0x5f` when `gSnd+0x37 != 0`).
- **Stream voices (`SndStreamVoice_*` `0x2df238..0x2dfc08`)**: slots in `0x358c38` (count at `0x350ff2`), ring
  of `0x20`-byte block descriptors at `sv+0x5c` (`max_blocks = (mem_size - extra - 0x7c) >> 5`, capacity `max - 1`
  usable). `AddBlock` packs 31-bit length + bit-31 flag into `blk+4`; `GetBuffer` returns `0` on underrun and
  `0xffff_ffff` when a valid block has a null channel pointer, driving release callbacks (`+0x34`) and byte
  accounting (`+0x28` queued, `+0x2c` active) on the highest channel (`+0x22`); `Consume` decrements `+0x2c` and
  invokes `+0x38`.
- Checked bit-for-bit across all 26 functions in `tests/libsnd_streamvoice_tail.rs` (clearing all `lib-snd`
  `not started` functions `>= 0x2decac`; reducing `lib-snd` and total `not started` from 189 to **163**).

## `lib-snd` `SndXfer`, `SpuMem`, scratchpad/SIF DMA & voice-FX dispatch (row G10z2, `libsnd_xfer.rs`, checked: `tests/libsnd_xfer_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Transfer queue (`SND_Upload` `0x2dddc8`, `SND_IsUploadDone` `0x2ddde8`, `SndXfer_{StartNext,Kick,Queue,Upload,IsDone,OnDone}`
  `0x2ddeb8..0x2de3b8`)**: 28-slot priority queue at `gSndIop+0x168` (`0x3531c0 + 0x168`, stride `0x10`, count
  `+0x164`, active index `+0x165`, busy `+0x166`, seq `+0x160`). `Queue` rounds size up to 64B, bypasses directly
  via `sceSifSetDma` for IOP heap `kind == 0x100`, else inserts and calls `Kick(0)`. `Upload` splits into
  `<= 0x1000` chunks and waits while `< 5` slots remain free; `StartNext` picks highest-priority / lowest-ID slot,
  flushes cache, DMAs to `*(gSndIop+0x32c)`, and sends the `0x24`-byte SIF command. Added COP0 `mfc0` (Status = 0)
  in `tools/r5900/src/exec.rs` for the `di; sync.p; mfc0 $12` spin-wait.
- **SIF & Scratchpad DMA (`Sif_SendDma` `0x2de418`, `SndDma_{To,From}Scratchpad` `0x2de4c8`/`0x2de548`)**:
  `ToScratchpad`/`FromScratchpad` drive EE DMAC channels 9 (`0x1000_d400`) and 8 (`0x1000_d000`) and optionally
  spin on CHCR bit 8 when `flags & 0x10000 != 0`; updated `tools/r5900/src/lib.rs` to auto-clear DMAC ch9 STR at
  `0x1000_d400`.
- **SPU heap (`SpuMem_{ClampRange,Alloc,Free,SetRange,GetLargestFree}` `0x2de5c8..0x2de998`)**: sorted 64B-block
  table at `*(gSndIop+0xac0)` (count `+0xab8`, range `[+0xaba, +0xabc]`, hard limit `+0xabe`, `kind == 0x100`
  forwards to `sceSifAllocIopHeap`/`sceSifFreeIopHeap`). Preserves the original `SpuMem_GetLargestFree` `i == 0`
  quirk storing `block[0].start` with length `block[0].start - 0x141` before clamping.
- **Voice FX dispatch (`SndVoice_{AddFx,RemoveFx}` `0x2deb38`/`0x2debf8`)**: checks soft-voice bit `0x4` at
  `voice+0x24` (`AddFx` returns `-7` when clear, `RemoveFx` returns `0`), translating each channel's HW voice ID
  by subtracting `gSnd+0x2b + gSnd+0x2c` and calling `SoftVoice_{Add,Remove}Fx`.
- Checked bit-for-bit across all 18 functions in `tests/libsnd_xfer_tail.rs` (reducing `lib-snd` and total
  `not started` from 163 to **145**).

## `lib-snd` voice control, lock semaphore & FX-bus config (row G10z3, `libsnd_voice.rs`, checked: `tests/libsnd_voice_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Voice control (`SND_NoOpHook` `0x2dc338`, `SndVoice_{StopChannels,UpdatePitch,UpdateFxSend,UpdateVolume}`
  `0x2dc340..0x2dc8e8`)**: dispatches on `vrec+0x24` mask (`& 8` SPU, `& 0x100` IOP, else soft voice; stride
  `0x88` at `*(gSnd+0x240)`). SPU voices write shared IOP block (`*(gSndIop+0x154)`) at `hw*8+0x10..0x17` and
  64-bit FX bitmask at `shared+0`, mirroring to `hw+0x18` when `gSnd+0x3d == 2` (with quad `gSnd+0x3b == 4`
  pan offsets `(6,0,4,2)` vs 5.1 `(8,2,6,4)` from `G_SND_PAN_TABLE` `0x3534f8`, stride `0x14`), and clamp pitch
  to `0x3fff`. IOP voices write `shared + (hw - gSnd+0x2c)*0xc + 0x190..0x19b` (expanding `ch_mode == 1` to 2
  volume channels). Soft voices subtract `gSnd+0x2b + gSnd+0x2c` and invoke `SoftVoice_{Stop,SetPitch,SetFxSend,
  SetVolume}`.
- **Soft-voice FX setters (`SndVoice_{SetFxA,SetDistortion,SetLowpassHz,SetFirHz}` `0x2dcc88..0x2dced0`)**:
  guard on `vrec+0x24 & 4`; `SetLowpassHz` computes `(hz as f32) * (1.0f32 / (soft_sr as f32 * 0.5f32))` and
  passes it in `$f12` to `SoftVoice_SetLowpass`.
- **Recursive lock semaphore (`SND_{Init,Delete}LockSema` `0x2dcf80`/`0x2dcfd8`, `SndSema_{Lock,Unlock}`
  `0x2dd000`/`0x2dd060`)**: initializes `G_SEMA_PARAM` (`0x403b70`, `+4 = 0x14`, `+8 = 1`) and stores sema id /
  owner thread / recursion count at `gSndIop+0xb30/+0xb34/+0xb38`; `Unlock` clears owner at count 0 and signals
  whenever count `<= 0`.
- **FX-bus & SPU reverb (`SndFxBus_{SendConfig,Apply,Configure}` `0x2dd0d0`/`0x2dd278`/`0x2dd388`,
  `SndSpu_SetReverbMode` `0x2dd188`, `SndIop_SetFxLevel` `0x2dd3f0`)**: `SetReverbMode` remaps modes
  `{0,1}->0, 5->1, 10->2, 20->3, 30->4, 40->5, 50->6, 100->9, 110->8, 120->7`, updates `gSndIop+0xabe` from
  `0x358b98`, and writes `shared+8..+0xa`. `SendConfig` increments `0x358bc0`, sets softmix reverb hooks, and
  copies `(n0+n1+n2)*4 + 8` bytes to `*(gSndIop+0xb1c)+4`. `Apply` handles flag bits `0x40` (SPU), `0x20` (IOP),
  and `0x10` (soft reverb setup/free gated by `gSnd+0x37`) inside `SND_Lock`/`SND_Unlock`.
- Checked bit-for-bit across all 18 functions in `tests/libsnd_voice_tail.rs` (reducing `lib-snd` and total
  `not started` from 145 to **127**).

## `lib-snd` IOP driver, config, voice reaper & voice pan/start/pos (row G10z4, `libsnd_iop.rs`, checked: `tests/libsnd_iop_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Pan, start & position (`SndPan_ApplyQuadrantSigns` `0x2dd408`, `SndVoice_UpdatePan` `0x2dd560`,
  `SndLayer_SetSampleAddr` `0x2dd990`, `SndVoice_Start` `0x2dd9c8`, `SndVoice_GetPosition` `0x2dde08`)**:
  `UpdatePan` handles mono (`0x6000` L/R, zeroing LFE channel 5), single-channel (Dolby Surround phase flip via
  `ApplyQuadrantSigns` + `pan_row+0x10/+0x12` history, or 5.1 SPU rear lookup at `angle - 0x8000`), and
  multi-channel mixing tables (`0x358bc8/be0/bf8/c10/c20`) before calling `SndVoice_UpdateVolume`. `Start`
  dispatches SPU (`& 8`, sequence high bits `+0x0080_0000` at `gSndIop+0xad8`, mirroring `hw+0x18` when
  `gSnd+0x3d == 2`, stereo ch1 offset `(len << 4) / 28`), IOP (`& 0x100`), and soft voices (calling
  `SoftVoice_Start`, then updating via `first_hw = *(i16*)(vrec+4)`, then `SoftVoice_SetPlaying`).
- **Config & voice reaper (`SND_IopRpc` `0x2dac38`, `SoftVoice_OnEnd` `0x2dacb0`, `SND_GetVoiceRange` `0x2dace0`,
  `SND_SetDefaultConfig` `0x2dad58`, `SND_ApplyConfig` `0x2daee8`, `SndVoice_ReapFinished` `0x2db3b8`,
  `SND_OnIopReply` `0x2db690`, `Str_Cat` `0x2db6f0`)**: `ApplyConfig` clamps `soft_sr`/`iop_sr` to
  `{24000, 36000, 48000}`, enforces DTS (`& 2` -> `spu=24, ch=4`) and stereo (`& 1` -> `ch <= 2`) rules, aligns
  user scratchpad buffer up to 16B, and re-pans active voices (`vrec+0x65 == 1 && vrec+0x28 < 0`) on live
  channel-mode change. `ReapFinished` releases SPU (`pos == 0`) and IOP (`pos == -1`) voices once `tick > start+5`.
- **Shared IOP block & driver lifecycle (`SndIop_BuildSharedBlock` `0x2db738`, `SND_MixThread` `0x2dbab8`,
  `SND_LoadIopDriver` `0x2dbc10`, `SND_StopDriver` `0x2dc1f0`)**: `BuildSharedBlock` lays out typed sections
  `0..7` in the uncached `0x2035_5f80` (`0x2c00`B) block (`+0x154` shared voice block padded to 16B, optional
  reverb section 2, PCM channel buffers at `+0xadc`, FX-bus config `+0xb1c`, optional DTS 0x800B output `+0xb10`,
  and SIF DMA descriptor at `+0xb20..+0xb2c`). `MixThread` waits on `gSndIop+0xac8`, runs ticks/reaper/`SoftMix_Mix`,
  optionally encodes DTS (with VU0/scratchpad save/restore) or copies mono L->R, flushes cache, and kicks SIF DMA.
  `LoadIopDriver` allocates SPU/DTS/ring buffers, loads `libsd.irx`/`snddrv.irx` (with `host0:` fallbacks), spawns
  `SND_MixThread` (priority 6, stack `0x353f60`), binds RPC `0x00534e44`, and sends init RPC `0x00072300`.
- Checked bit-for-bit across all 17 functions in `tests/libsnd_iop_tail.rs` (clearing all `lib-snd` `not started`
  functions `>= 0x2dac38`; reducing `lib-snd` and total `not started` from 127 to **110**).

## `lib-snd` voice allocator, playback, pan-table, handle & FX-bus controls (row G10z5, `libsnd_alloc.rs`, checked: `tests/libsnd_alloc_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Master volume, stop-all, FX-bus & handle helpers (`SND_SetMasterVolume` `0x2d2f90`, `SND_StopAll` `0x2d32b8`,
  `SndHandle_GetTimeLeft` `0x2d3358`, `SND_SetFxBus` `0x2d3548`, `SND_ApplyFxBusLevels` `0x2d35f8`,
  `SndHandle_{Add,Remove}Fx` `0x2d3718`/`0x2d3780`)**: `SetMasterVolume` updates `gSnd+0x1d9` and recalculates +
  pushes volume for every active primary voice; `GetTimeLeft` scans group voices via `SndVoice_NextInGroup`,
  skips looping voices (`+0x18 > 0`), returns `0x7fff_ffff` when `pitch_mult < 0x11`, else `((rem*100/rate)<<12 /
  pitch_mult)<<12 / tempo`. `SetFxBus`/`ApplyFxBusLevels` default empty flag bits (`& 0xf8 == 0`) to `0xf8`,
  store FX bus slots at `gSnd+0x248 + (bus<<4)`, and propagate sends to all voices when `gSnd+0x1d8 != 0`.
- **Voice allocator, release & groups (`SndVoice_{IsPicked,Alloc,Release,CalcVolume,NextInGroup,NextGroupId}`
  `0x2d4ab0..0x2d5960`)**: `Alloc` picks `nch` voices in `[start, end)` from free voices (oldest tick `+0x2c`),
  stealing voices with priority `+0x4c <= 100` (lowest priority, then oldest tick) when needed, bubble-sorts
  `G_VOICE_PICKED` (`0x351278`), stops stolen owners (following secondary `+0x28` parent links), and assigns
  sequence handle `G_VOICE_SEQ | v0`. `Release` defers leader (`+0x26 != 0`) teardown to state `2` while other
  group members remain active, then frees both when the last sibling finishes. `CalcVolume` computes
  `base*f1*f2*master / 0x1f417f`, optional LFO table (`+0x74`), and volume curve (`+0x6c`).
- **Layer playback & pan tables (`SndVoice_PlayLayer` `0x2d59d8`, `SndSound_PlayLayers` `0x2d5e18`,
  `Snd_PanCurve` `0x2d65f0`, `SND_BuildPanTable` `0x2d6618`, `SND_GetPanLevels` `0x2d68a8`)**: `PlayLayer`
  iterates speaker masks via `SndSpeaker_NextMask`, populates voice pitch/pan/vol/env/LFO fields (preserving the
  `layer+0x1e != 0` modulo by `layer+0x1d` quirk), and starts hardware/soft voices. `PlayLayers` parses PT
  layers, filters by velocity/key range, stops all handles on error, filters dead handles, and assigns shared
  `grp_id` (marking the last valid voice as leader `+0x26 = 1`). `Snd_PanCurve(x) = 2x - x^2/127`;
  `SND_BuildPanTable` builds the `256 x 6` byte pan table at `0x351398`; `SND_GetPanLevels` scales each byte
  by `0x102`.
- Checked bit-for-bit across all 18 functions in `tests/libsnd_alloc_tail.rs` (reducing `lib-snd` and total
  `not started` from 110 to **92**).

## `lib-snd` timers, init/shutdown/config, tick callbacks, `SndMem` heap & `SndBank` (row G10z6, `libsnd_core.rs`, checked: `tests/libsnd_core_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **FPU & hardware Timer 2 (`Fpu_RestoreRegs` `0x2cf8e8`, `Timer_{IrqHandler,GetTicks,Delta,SetAlarm,WaitAlarm,
  AlarmExpired}` `0x2cf9f0..0x2cfb80`)**: `Fpu_RestoreRegs` restores 32 FPRs from 8B-strided slots; `Timer_IrqHandler`
  saves FPU regs, re-arms EE Timer 2 (`T2_COMP = T2_COMP + period - T2_COUNT`, `T2_COUNT = 0`, `T2_MODE |= 0x400`),
  increments `gp-0x7e64`/`gp-0x7e60` (`0x3bba8c`/`0x3bba90`), invokes up to 8 callbacks at `0x350688`, and restores
  FPU regs. `AlarmExpired` uses signed wrap-safe `(now - alarm) >= 0`.
- **Lifecycle, config & callbacks (`Snd_Printf` `0x2cfe90`, `SND_{GetConfig,SetConfig,Init,Shutdown}`
  `0x2cfeb0..0x2d0430`, `SND_{StreamPollTask,StartStreamPoll,AddTickCallback,RemoveTickCallback,SetSpuRange,
  GetLargestSpuFree}` `0x2d0520..0x2d0aa0`)**: `SND_Init` touches `*(0x358c34)` (`"SNDAUTHOR"`), zeroes and
  initializes the `SndMem` pool, loads defaults if `gSnd+0x1e0 == 0`, allocates voice (`n*0x88`) and bank (`n*16`)
  arrays, installs `SND_Tick` (`0x2d0698`), loads the IOP driver (stopping/cleaning up on failure), initializes the
  2/3/4/5/6-channel speaker angle tables at `gSnd+0x268..+0x2a2`, and calls `SND_BuildPanTable`. `SND_Shutdown`
  clears FX bus 0, calls subsystem teardown hooks (`+0x22c/+0x238/+0x23c/+0x234/+0x230`), stops voices & IOP driver,
  frees voice/bank arrays, deletes the lock sema, and returns `SndMem_UsedPercent()`.
- **`SndMem` pool allocator (`SndMem_{ClampSize,Init,UsedPercent,Alloc,Free}` `0x2d0ac0..0x2d0dd0`)**: 16B-aligned
  payload growing upward from `((pool+0x18)+15)&!15` with sorted 8B `[offset, len]` descriptors growing downward
  from `pool + size - 8` (negative count at `hdr+0x14`, available bytes `hdr+0x0c`, minimum-free watermark `hdr+0x10`).
- **Layer callbacks & banks (`SndLayer_RunCallbacks` `0x2d0e98`, `SndBank_{Check,GetSoundInfo,FixLayerAddrs}`
  `0x2d13d8..0x2d1680`)**: `RunCallbacks` drains `layer+0x17` from back to front, dispatching `[kind, +0x34[i],
  +0x44[i]]` to all `gSnd+0x1de` callbacks at `gSnd+0x21c`; `GetSoundInfo` validates bank/sound, runs
  `SndSound_ParseHeader`, and frees/zeroes temporary `aux+0x18[0..n]` allocations; `FixLayerAddrs` walks PT layers
  matching `mask` at `layer+0x18` and runs `SndLayer_SetSampleAddr` + `SndLayer_RunCallbacks(..., 0)`.
- Checked bit-for-bit across all 27 functions in `tests/libsnd_core_tail.rs` (reducing `lib-snd` and total
  `not started` from 92 to **65**).

## `lib-snd` high-level `SndStream_*` manager & format rates (row G10z7, `libsnd_stream.rs`, checked: `tests/libsnd_stream_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Format & sizing (`SndFormat_BytesPerSecond` `0x2d1840`, `SndStream_{CalcSize,CalcMemSize}`
  `0x2d2a88`/`0x2d2ac0`)**: `BytesPerSecond` maps codecs `{5: 0x92, 10: 0x88, 4: 0x33, 8: 0x200}` as
  `(rate * nch * factor) >> 8`, `14 -> nch * 12`, `15 -> nch << 3`, else `0`.
- **Stream lifecycle (`SndStream_{Get,CountOpen,Create,Open,OpenEx,Close,CloseAll,Stop,QueueFile,QueueHandle,
  SetPrebufferMs,SetPan,SetLowWater}` `0x2d18c8..0x2d2f50`)**: `G_STREAMS` (`0x350768`, up to `gSnd+0x3a` slots)
  holds `0x124`-byte stream records followed by `max_reqs * 0x2c` request entries, `SndStreamVoice` memory, and
  `Strm_Create` ring buffer. `Create` registers `SndStream_UpdateAll` (`0x2d2270`) as a stream task and sets
  `gSnd+0x23c = SndStream_CloseAll` on the first open stream (preserving the original `Create` quirk passing
  `s->strm_handle` to `SndStream_SetLowWater`), and `Close` removes them when the last stream closes.
- **Chunk parser & playback state machine (`SndStream_{StartVoice,RemoveQueued,ReleasePacketCb,ConsumeBytes,
  OnHeaderChunk,OnCountChunk,OnEndChunk,ParseChunk,IsPrebuffering,UpdateAll}` `0x2d17b0..0x2d2270`)**:
  `ParseChunk` dispatches EA `SCHl` (returns 0), `SCDl`, `SCCl`, `SCEl` (increments `s+0x17`), and unknown
  chunks. `OnHeaderChunk` calls `SndSound_ParseHeader`, drains `s+0xd4`/`s+0xe4` callbacks (`kind = 3`), and
  either starts the voice (`state = 1`) or defers a format switch (`state = 2`) until `UpdateAll` sees
  `GetQueuedBytes == 0`. `IsPrebuffering` clamps buffered bytes to `0x3d0900` (`4_000_000`), clearing `req+0x28`
  once buffered ms reaches the target or `Strm_GetState == 2`. `ConsumeBytes` advances `req+0x14`/`+0x1c`,
  removing completed requests and spilling leftover bytes into the next queued request (capped at 200 iterations).
- Checked bit-for-bit across all 26 functions in `tests/libsnd_stream_tail.rs` (clearing all non-DTS `lib-snd`
  `not started` functions; reducing `lib-snd` and total `not started` from 65 to **39**).

## `lib-snd` DTS 5.1 / Quad encoder control, bitstream & VU0 / scratchpad save-restore (row G10z8, `libsnd_dts.rs`, checked: `tests/libsnd_dts_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Encoder vtable & DMA (`Dts_InstallEncoder` `0x2d6ad0`, `Dma_{To,From}Scratchpad` `0x2d6b08`/`0x2d6b88`,
  `SND_{Save,Restore}Scratchpad` `0x2daae0`/`0x2dab88`)**: installs `Dts_GetWorkSize`/`Dts_Init`/`Dts_EncodeFrame`
  at `0x353d40..+8`. `Dma_{To,From}Scratchpad` program EE DMAC ch9 (`0x1000d400`) / ch8 (`0x1000d000`) with
  optional sync wait (`flags & 0x10000`). `SND_{Save,Restore}Scratchpad` save/restore 7 ch8/ch9 registers at
  `gSndIop+0xb3c..+0xb54` around `SndDma_{From,To}Scratchpad` (`*(0x35100c)`, `*(gSndIop+0xb58)`,
  `(*(u16*)(gSndIop+0xace)) >> 4`, `0x10000`).
- **Sizing, init & frame header (`Dts_GetWorkSize` `0x2d8de8`, `Dts_Init` `0x2d8e78`, `SndBits_Write` `0x2d6c08`,
  `Dts_WriteFrameHeader` `0x2d6cc0`)**: maps `opt` (`[0..33] -> 0xe0`, `[34..66] -> 0x160`, `[67..100] -> 0x1e0`,
  else `-2`) and `mode` (`1 -> 4ch Quad`, `2 -> 5ch+LFE 5.1`, else `-1`). `Dts_Init` 16-byte-aligns `DtsCtx` at
  `0x403b00`, allocates per-channel state + history buffers, zeros 6 LFE history words (`+0x6c..+0x80`), and
  populates `ctx+0x0c[0..24]` thresholds and `0x351e40[0..24]` scaled filterbank outputs from `0x351b00[0..24]`.
  `SndBits_Write` packs big-endian bitfields into 16-bit byte-swapped (`byte_idx ^ 1`) output bytes.
- **Frame encode, analysis, quantization & scale packing (`Dts_EncodeFrame` `0x2d9220`, `Dts_AnalyzeChannel`
  `0x2d7350`, `Dts_EncodeLfe` `0x2d7198`, `Dts_QuantizeChannel{Quad,51}` `0x2d76d0`/`0x2d7f38`,
  `Dts_PackScales{Quad,51}` `0x2d7af0`/`0x2d8828`)**: rejects odd `out_buf` or non-16-byte-aligned channel PCM
  with `-3`; detects scratchpad `work_mem` (`& 0x70000000 == 0x70000000`) to DMA window/twiddle tables and
  history buffers via ch8/ch9. Preserves the original `Dts_PackScales51` signed shift quirk (`sll 24; sra 29; or`)
  on negative 8-bit LFE samples and EE `cvt.s.w` chop rounding in scale-index lookup.
- **VU0 register & flag save/restore (`Vu0_RestoreFlags` `0x2da8d8`, `Vu0_SaveRegs` `0x2da980`,
  `Vu0_RestoreRegs` `0x2daa20`)**: `Vu0_RestoreFlags` synthesizes read-only VU0 MAC flags (`vi17`) via
  `vmul.xyzw vf1, vf1, vf2` using `0.0`, `1.0`, `0x0da24260` (underflow), and `0x7149f2ca` (overflow) with
  sign-negated `vf2` lanes. `Vu0_SaveRegs` saves `vf1..vf31`, `vi17`, `ACC` (`vmaddx vf1, vf0, vf0`), and
  preserves the original `ctc2 $t1, vi16` quirk (`0x2da99c`); `Vu0_RestoreRegs` restores `ACC`, `vf1..vf6`,
  calls `Vu0_RestoreFlags` (clobbering `vf1`/`vf2` as in the original), then restores `vf7..vf31` and `vi16`.
  Added VU0 `vi16`/`vi17` (`cfc2`/`ctc2`) and macro-mode MAC/status updates to `tools/r5900`.
- Checked bit-for-bit across all 19 functions in `tests/libsnd_dts_tail.rs` (reducing `lib-snd` and total
  `not started` in `SLUS_203.26` from 39 to **20**).

## `lib-snd` DTS VU0-macro DSP kernels & zero-stub end-to-end DTS 5.1 / Quad encoding (row G10z9, `libsnd_dts_dsp.rs`, checked: `tests/libsnd_dts_dsp_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Block copy & PCM16-to-float (`Dts_CopyBlocks` `0x2d9510`, `Dts_Pcm16ToFloat` `0x2d9570`)**:
  `Dts_CopyBlocks` copies `count >> 5` blocks of `0x80` bytes (8 quadwords) via `lqc2`/`sqc2`;
  `Dts_Pcm16ToFloat` converts `count >> 4` blocks of 16 `i16` samples using `pextlh` + `psraw 8` + `vitof0`
  (scaling each signed 16-bit PCM sample by `256` into 24-bit fixed-point float units).
- **Polyphase analysis windows (`Dts_Window{224,352,480}` `0x2d95f0`/`0x2d96d0`/`0x2d97e0`)**:
  16 iterations of 4/6/8-tap VU0 `vmula`/`vmadda`/`vmadd` dot products over history stride `0x80` and coeff
  stride `0x100`, followed by an EE MMI 4×4 transpose (`pextlw`/`pextuw`/`pcpyld`/`pcpyud`) into `0x400`-byte
  filterbank scratch.
- **32-band DCT / QMF filterbank (`Dts_FbPass1..5` `0x2d9930..0x2d9cc0`, `Dts_FbTwiddle1..4`
  `0x2d9d80..0x2da0d0`, `Dts_FbOutput` `0x2da2d0`)**: 5 vec4 add/sub butterfly passes, 4 twiddle-factor
  butterfly stages (`0x351d80..0x351e3f`), and 24-band scaled output (`0x351e40..0x351e9f`) written with caller
  byte stride `0x40` (16 subband samples per band across 4 subframes).
- **Peak search, quantization & LFE decimation (`Dts_FindPeaks` `0x2da510`, `Dts_Quantize{10,8,5}Bit`
  `0x2da694`/`0x2da710`/`0x2da770`, `Dts_DecimateLfe` `0x2da7e0`)**: `Dts_FindPeaks` clears sign bits via
  `pand 0x7fffffff` and reduces 24×16 bands with `pmaxw` + MMI 4×4 transpose; `Dts_Quantize{10,8,5}Bit` run
  `vmulx` + `vftoi0` + `ppach`/`ppacb` + bitmasks (`0x3ff`, 8-bit, `0x1f`); `Dts_DecimateLfe` runs a 3-stage
  cascaded COP1 `mula.s`/`madda.s`/`madd.s` biquad IIR filter (`0x353100`, 13 coeffs, 6 state floats) with 64×
  decimation (512 PCM16 inputs -> 8 LFE floats). Added EE MMI `psrlw` and `ppacb` to `tools/r5900/src/exec.rs`.
- Checked bit-for-bit across all 20 individual kernels AND full zero-stub end-to-end multi-frame
  `Dts_EncodeFrame` (Quad & 5.1, all 3 window lengths `224`/`352`/`480`) in `tests/libsnd_dts_dsp_tail.rs` —
  clearing `lib-snd` and the ENTIRE `SLUS_203.26` binary to **0 `not started` functions**!

## `lib-snd` checked core timer, radix sort, tick/lock, bank & stream functions (row X3a, `libsnd_check.rs`, checked: `tests/libsnd_check_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Timer, radix sort & tick engine (`Timer_WaitTicks` `0x2cfbb0`, `Sort_Radix16` `0x2cfc00`, `SND_RunTicks`
  `0x2d05a0`, `SND_Tick` `0x2d0698`, `SND_{Lock,Unlock}` `0x2d0908`/`0x2d0938`)**: `Sort_Radix16` performs a
  2-pass **descending** 16-bit radix sort on the low 16 bits of each `u32` (bucket 255 down to 0). `SND_RunTicks`
  resets `gSnd+0x1e4`/`+0x2ac` on rate change, increments deferred ticks at `gSnd+0x2b2` while locked
  (`gSnd+0x1db`), and catches up `*(gSnd+0x1e8)` while `tick_count <= (calls * 100) / hz`. `SND_Tick` runs
  `SND_NoOpHook`, `gSnd+0x1dc` tick callbacks, and per-voice pitch/volume LFO wrap, fade clamping (stopping at
  `< 0`), and envelope segment advancement (`dur < 0 -> 0x7fffffff`, stop past final segment).
- **Sound banks (`SndBank_{Register,Unregister,GetResidentSize,Relocate,IsPlaying}` `0x2d0f98..0x2d14d0`,
  `SND_PlayBankSound` `0x2d1718`)**: `Register` writes `SndBank_Unregister` to `gSnd+0x230`, allocates SPU2
  (`0x100`, `+0x40` pad) and RAM (`8`, `+0x30` pad) regions, uploads in `0x1000`-byte chunks polling
  `SND_IsUploadDone`, runs `SndBank_FixLayerAddrs`, and returns `7` (resident samples) / `8` (empty) / `-6` (OOM).
  `Unregister(-1)` recursively unregisters all `gSnd+0x24` slots; per-bank unregister stops matching voices,
  drains PT layer callbacks (`kind = 2`), and frees SPU2/RAM allocations.
- **Stream chunking & control (`SndStream_{OnDataChunk,Queue,GetStatus,SetVolume,FadeVolume,SetPitch}`
  `0x2d1e88..0x2d2f10`)**: `OnDataChunk` trims `0x1e1` samples on the first `0x480`-multiple MicroTalk (`0xf`)
  packet, tags `ch0[-4] = chunk` and `chunk[0] = req_id`, and packs `(is_cont << 31) | samples` for
  `SndStreamVoice_QueuePacket`. `Queue` handles file (`mode 0`), handle (`mode 1`), and raw (`mode != 0,1`)
  requests with `'SCEl'` end-tag and negative-wrap sequence reset (`+0x100`). `GetStatus` converts queued
  samples (`* 1000 / rate`) with clamped (`0x3d0900`) buffered-byte fallback.
- Checked bit-for-bit across all 18 functions in `tests/libsnd_check_tail.rs` (reducing `lib-snd` `ported`
  from 119 to **101**, total `ported` from 808 to **790**).

## `lib-snd` checked handle, PT parser, MicroTalk stream & PCM output functions (row X3b, `libsnd_check2.rs`, checked: `tests/libsnd_check2_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Voice handle API (`SndVoice_Validate` `0x2d50f0`, `SndHandle_{GetState,Fade,SetVolume,SetPitch,Stop,
  IsDead,SetPan,SetPitchBend,Release}` `0x2d2c10..0x2dfda0`)**: `Validate` checks `handle >= 0`,
  `(handle & 0xff) < gSnd+0x1e0`, `vp+0x65 != 0`, and `*(vp) == handle`. `SetVolume`/`SetPitch`/`SetPitchBend`
  short-circuit returning `0` on unchanged values (and `SetPitchBend` when `vp+0x7e == 0`); `SetPan` clamps
  distance to `[-0x4000, 0x3fff]` and adds `vp+0x4a` base angle; `Release` stops voices with `vp+0x4f < 0`
  or jumps to envelope segment `vp+0x4f` when `vp+0x4e < vp+0x4f`. `GetState` classifies stream requests into
  states `0` (unstarted), `1` (queued, rate `s+0x20`), `2` (active, rate `s+0x1c`), and `3` (finished).
- **EA PT header & layer parsers (`SndPT_NextTag` `0x2dffe8`, `SND_ParsePTLayer` `0x2d5410`,
  `SndSound_ParseHeader` `0x2d60b0`)**: `SndPT_NextTag` skips `0xfc` padding, terminates on `0xff`, treats
  `0xfd`/`0xfe` as bare tags, reads 4-byte big-endian extended lengths when `len == 0xff`, and sign-extends
  1/2/3/4-byte big-endian values via `0x2e5528`. `ParsePTLayer` collects tags `< 0x26` and `0x80..0xa7` into
  a `0x90`-byte layer struct, remaps `0xa1` flags when `!= 1` and `flags == 8`, applies `gSnd+0x25c` speaker
  pan offsets, and returns `1` on `0xfe` / `0` on `0xff`. `ParseHeader` initializes defaults via
  `SndPlayParams_SetDefaults`, copies aux blobs (`0x98..0x9b`/`0xa4..0xa5`) via `SndMem_Alloc` + `Snd_MemCopy`,
  and relocates channel addresses by `bank_base` (`flags & 4`) and tag `0x8a` (`flags & 0x308`).
- **MicroTalk stream & float-to-PCM16 (`SndMt_PullStream` `0x2e17d0`, `SndFx_PcmOut_Pull` `0x2e39d0`,
  `Snd_FloatToPcm16` `0x2e3a5c`)**: `PullStream` consumes the previous pull's count via `SndStreamVoice_Consume`,
  fetches packets via `SndStreamVoice_GetPacket` (byte 0 != 0 -> `MtInitDecoder`, else inline bitstream ptr
  at `pkt+2`), decodes `0x1b0`-sample frames, and zero-fills remaining output on underrun. `FloatToPcm16`
  clamps via COP1 `max.s`/`min.s` to `[-32768.0, 32767.0]` and `cvt.w.s`, processing `count & 3` first then
  4-sample blocks.
- Checked bit-for-bit across all 16 functions in `tests/libsnd_check2_tail.rs`, clearing **all** non-`SpeechLib`
  `lib-snd` functions to 100% `checked` (`lib-snd` `ported` 101 -> **85**, total `ported` 790 -> **774**).

## `lib-snd` `SpeechLib` 100% checked milestone (row X3c, `speechlib.rs`, checked: `tests/libsnd_speech_tail.rs` + `tests/speech{lib,pick,play,rows,start,sys}.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Direct runner check of the 4 remaining `SpeechLib_*` functions (`tests/libsnd_speech_tail.rs`)**:
  - `SpeechLib_ClearBankTable` (`0x2bb078`): zeroes both bank-table pointer (`0x348dcc`) and count (`0x348dd0`).
  - `SpeechLib_BankTableBytes` (`0x2bb090`): returns `count << 2` (wrapping 32-bit `sll`).
  - `SpeechLib_FindEventBank` (`0x2bb650`): scans the 8 slots at `0x348e08` (8B stride) for non-null `bank`
    with `bank[9] == ev[2] && bank[8] == ev[3]`, writing the matching slot address to `*out_slot` and returning
    `1`, or leaving `*out_slot` untouched and returning `0`.
  - `SpeechLib_GetTime` (`0x2bebb0`, `speechlib::get_time`): loads the clock hook at `0x348e00`, invoking it via
    `jalr` and returning its `i32` result if non-null, or `0` if null.
- **Full `SpeechLib` suite verification**: re-ran all 6 existing randomized runner test suites
  (`tests/speech{lib,pick,play,rows,start,sys}.rs`, 35 tests) plus `tests/libsnd_speech_tail.rs` (3 tests)
  against `SLUS_203.26` — all 38 tests pass bit-for-bit across all 85 `SpeechLib_*` functions
  (`0x2bb018..0x2bebb0`).
- **`lib-snd` is now 100% `checked` (423 `checked`, 0 `ported`, 0 `not started`; total `ported` 774 -> 689,
  total `checked` 5,456 -> 5,541).**

## `audio` `IniReader_*`, `SpeechLib_Clear*`, `Shape_PaletteFormatIndex` & verified existing suites (row X3d, `audio_ini_check.rs`, checked: `tests/audio_ini_tail.rs` + `tests/{sfxcalc,crowdbox,crowdreq,crowdcfg,worldemitter,chantload}.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **All 18 `IniReader_*` functions (`0x221668..0x221fd8`, `audio_ini_check.rs`, `tests/audio_ini_tail.rs`)**:
  - `IniReader_Open` (`0x221668`): clears `+4/+8`, queries file size via `0x2c7ec8`, returns early if 0;
    allocates `size + 1` via `0x23d3b0` (when `flags & 0x4000_0000 != 0`) or `0x2ccf70` (`flags & 0x03ff_ffff`),
    memsets `0` when `(flags as i32) < 0` else `0xdead_c0ed`, reads via `0x2c82f0`, sets cursor `+8 = buf` and
    NUL-terminates `buf[size] = 0`.
  - `IniReader_Close` (`0x221788`): frees `this+4` via `0x114f80` and frees `this` when `delete_flags & 1 != 0`.
  - Low-level scanners & KV parsers (`GetChar`, `SkipSpace`, `SkipComment`, `SkipToNextSection`, `SkipLine`,
    `NextSection`, `FindSection`, `FindSectionMatching`, `ReadQuoted`, `ReadToken`, `ParseInt`, `Expect`,
    `AtSectionEnd`, `ReadString`, `ReadFloat`, `ReadInt`): `SkipSpace` skips `#`/`;` comments and
    `0x20/0x09/0x0a/0x0d`, returning `1` on NUL or `'['`; `Expect` increments its pattern index in the NUL
    branch delay slot so an exact EOF match returns `0` while a short EOF returns the next expected byte;
    `FindSectionMatching` accepts a prefix match in either direction (`strstr(pat, sec) == pat || strstr(sec, pat) == sec`).
  - Verified bit-for-bit without needing `TRICKY_CONFIG_DIR`.
- **`SpeechLib_Clear*` (`0x2badc0`, `0x2baeb8`, `0x2baed0`) & `Shape_PaletteFormatIndex` (`0x2c2040`)**:
  - `ClearIdCounts` initializes 8 8-byte slots at `0x3494b0` (`u16 0xffff` at `+0`, `u32 0` at `+4`);
    `ClearSpareHooks` zeroes `0x348df8..0x348e04`; `ClearCallbacks` zeroes `0x348de0..0x348dec`;
    `Shape_PaletteFormatIndex` maps `0x0f | 0x10 -> 0x20`, `0x20 -> 0x21`, all else `-> 0`.
- **Re-verified existing suites (25 tests across 6 suites with zero env skips)**: `tests/sfxcalc.rs`
  (`Audio_Volume{Up,Down}`, `Sfx_Get{DragAmount,SteerAmount,SnowInput3,SnowInput4}`), `tests/crowdbox.rs`
  (`CrowdSoundList_{Construct,Add}`), `tests/crowdreq.rs` (`VoiceTable_SetSlotVolume`, `CrowdBox_StartSound`),
  `tests/crowdcfg.rs` (`Sfx_LoadTrickConfig`), `tests/worldemitter.rs` (`Audio_LoadWorldTriggerBanks`,
  `WorldEmitter_{UpdateAll,StopAll}`), and `tests/chantload.rs` (`Audio_LoadChantBanks`).
- Checked bit-for-bit across all 37 `audio` functions (`audio` `ported` 179 -> **142**, total `ported` 689 ->
  **652**, total `checked` 5,541 -> **5,578**).

## `audio` `Stream_*`, `cStreamSys`, `SndSys_OpenStream`, `StreamSys_*` & `SndHandle_IsDone` (row X3e, `audio_stream_check.rs`, checked: `tests/audio_stream_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Stream lifecycle & controls (`Stream_Delete` `0x229268`, `Stream_SetPan` `0x229348`, `Stream_SetVolume`
  `0x229398`, `Stream_SetPitch` `0x2293a0`, `Stream_Stop` `0x229868`)**: `Delete` closes `this+4` via
  `0x2d28a8` and frees `this+0` via `0x14a040` when `this+0 != 0`, frees `this+0x70` via `0x2ccfc0` when
  non-null, and frees `this` via `0x114f80` when `delete_flags & 1 != 0`. `SetPan` (`0x2d2eb8`) and
  `SetPitch` (`0x2d2f10`) wrap `SND_Lock`/`SND_Unlock`; `SetVolume` stores `u8` at `this+8`; `Stop`
  tail-calls `0x2d2968(this+4)`.
- **Stream state & timing queries (`Stream_GetTimeLeftMs` `0x229578`, `Stream_HasReached` `0x2295c0`,
  `Stream_IsPlaying` `0x229628`, `Stream_GetPlayTime` `0x2296c0`, `Stream_GetState` `0x229870`,
  `SndHandle_IsDone` `0x22a0c8`)**: `GetTimeLeftMs`/`IsPlaying`/`GetPlayTime` query `0x2294d8(this, &info, 0)`
  and treat `info[0] == 2` as playing (`GetTimeLeftMs` returns `info[2] as i32 as f32`, `GetPlayTime` returns
  `(info[1] + info[2]) as i32 as f32`). `HasReached`/`GetState` query `0x229490`; `HasReached` returns
  `info[2] >= ms`. `SndHandle_IsDone` locks, calls `SndHandle_GetState` (`0x2d2c10`), unlocks, and returns
  `1` if `info[0] == 3 || ret < 0`.
- **`cStreamSys` & `SndSys_OpenStream` (`cStreamSys::~cStreamSys` `0x229948`, `SndSys_OpenStream` `0x229ae8`,
  `StreamSys_SetFile` `0x229d18`, `StreamSys_StopStream` `0x229fa0`, `StreamSys_GetSlotHandle` `0x22a278`)**:
  `~cStreamSys` writes vtable `0x003a_0598` at `+4`, deletes each non-null slot in `this+0xa50[0..this+0xa4c]`
  with `Stream_Delete(slot, 3)`, frees `this+0xa50` via `0x14a040`, and tail-calls `0x222100`. `OpenStream`
  pushes stack depth `this+0x20`, copies 24 bytes from `this+8..0x20` into `arr24[depth]`, sign-extends its
  first byte into `arr3c[depth]`, zeroes the 8-byte slot at `this+0x44 + depth*8`, initializes `arr74[depth]`
  to `[100, 0, 90, 50]` and `arr7c[depth] = 1` / `arr40[depth] = a2`, calls `0x2299f8(this, a1, a3, t0)`, and
  decrements `this+0x20`.
- Checked bit-for-bit across all 16 functions in `tests/audio_stream_tail.rs` (`audio` `ported` 142 -> **126**,
  total `ported` 652 -> **636**, total `checked` 5,578 -> **5,594**).

## `audio` `cMonitor`, `PathX_*`, `PathDriver_*` & `StreamSlot_*` (row X3f, `audio_pathx_check.rs`, checked: `tests/audio_pathx_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **`cMonitor::{cMonitor,~cMonitor}` (`0x222b10`, `0x222ba0`)**: constructs/destructs base `cSndPlayOpts`
  (`0x226848`/`0x226cc0`), installs vtable `0x0039_fe68` at `+4`, constructs 48 `0x2c`-byte entries at
  `+0x90..+0x8d0` forward via `0x222998` (and destroys them in reverse via `0x2229b0`), registers/unregisters
  tick callback `0x0022_2ae0` via `0x2d0968`/`0x2d09a0`, and updates global `0x0034_3128`.
- **PathX driver lifecycle & helpers (`PathX_Init` `0x223648`, `PathX_StopDriver` `0x223710`, `PathX_TimeMs`
  `0x223158`, `PathDriver_GetTrackBytes` `0x2231a8`, `PathX_OpenSong` `0x2231d8`, `PathX_FreeTrack` `0x223450`,
  `PathX_GetPositionMs` `0x2235a0`, `PathX_SetTrackPrebuffer` `0x223a90`)**: 24 `0x3c`-byte slots live at
  `0x0034_3158`; `Init` clears all 24 slots, stores driver globals `0x34313c..0x343144`, registers `0x223128`
  timer (`5`, `0x64`), and records `libs/pathxSND.c` (`0x39fef0`) / line `0x17d`. `OpenSong` copies 24-byte
  opts (or initializes defaults via `0x2d4a60`), walks backward from NUL stripping `'.'` until `'\\'`/`'/'`/`':'`
  or buffer start and formats `p + 1` via `sprintf(base+0x17, "%-8s", ...)` (preserving the original's `+1`
  even when no path separator exists), then opens stream (`a3 > 0`, `0x2d2888`) or bank (`a3 <= 0`, `base+0x16=1`,
  `0x222fe8`). `TimeMs` computes `((ticks as f32) / (gTimerFreq as f32)) * 1000.0` truncated to `i32`.
- **`StreamSlot_*` (`IsDone` `0x2234e0`, `GetPosition` `0x223780`, `Play` `0x223950`, `Fade` `0x223ac0`,
  `SetVolume` `0x223b70`, `SetPitch` `0x223b78`, `Stop` `0x223c40`)**: dispatch between bank-voice mode
  (`base+0x16 != 0`: `0x2d1570`/`0x2d1718`/`0x2d3358`/`0x2d3048`/`0x2d31b8`/`0x2d3260`) and stream mode
  (`base+0x16 == 0`: `0x2d2b08`/`0x2d2c10`/`0x2d2948`/`0x2d2968`/`0x2d2e50`/`0x2d2f10`), with bank
  `GetPosition` converting `u32` samples to `f32` via MIPS half-shift-doubling when bit 31 is set and
  converting `pos * 10` ms.
- Checked bit-for-bit across all 17 functions in `tests/audio_pathx_tail.rs` (`audio` `ported` 126 -> **109**,
  total `ported` 636 -> **619**, total `checked` 5,594 -> **5,611**).

## `audio` `WorldEmitter`, `WorldTriggerMgr`, `AudioTGroups`, `CrowdBox`, `SndQueue` & `cSndPlayOpts` (row X3g, `audio_world_check.rs`, checked: `tests/audio_world_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Crowd boxes & voice helpers (`WorldEmitter_StopById` `0x220f98`, `Audio_SetVoiceVolume` `0x221000`,
  `Audio_PlayCrowdCheer` `0x221068`, `Audio_ArmCrowdBox` `0x2210a8`, `Audio_StopCrowdBox` `0x2210c8`)**:
  guard on `this+0x372c != 0` (and `handle >= 0` for the first two); `StopById`/`SetVoiceVolume` unpack
  `(box_idx, slot)` via `0x220f80` and dispatch to `0x2201f8(box_ptr, slot, f12)` / `0x21fc68(box_ptr, slot, vol)`
  with `0x190`-byte box stride; the three crowd-box helpers tail-jump to `0x2203a8`/`0x2206c8`/`0x2206e0`.
- **Sound queue & `cSndPlayOpts` (`SndSys_PushEntry` `0x2210e8`, `SndQueue_StartLastVoice` `0x2212a0`,
  `cSndPlayOpts::cSndPlayOpts` `0x226848`)**: `PushEntry` increments `this+0x20`, copies 24 bytes from `this+8`
  into `arr24[idx]`, sign-extends byte 0 (`lb`) into `arr3c[idx]`, zeroes `this+0x44+idx*8` (8 bytes via `0x2fb468`),
  and writes `arr74[idx] = [100, 0, 90, 50]` / `arr7c[idx] = 1`. `StartLastVoice` calls `0x21fc98(box_ptr, this, a1)`,
  packs `(res << 8) | box_idx` when `res >= 0`, and decrements `this+0x20`. `cSndPlayOpts::cSndPlayOpts` calls
  base `0x227960`, installs vtable `0x003a_02f8`, allocates 11 arrays via `0x2ccf70` (filling non-null blocks with
  `0xdeadc0ed` via `0x2cc808`), pushes entry 0, calls `0x227708`, copies 24 bytes back to `this+8`, and decrements
  `this+0x20`.
- **World triggers, grid & hit SFX (`AudioTGroups_AddToGrid` `0x22b008`, `WorldTriggerMgr_Create` `0x22be18`,
  `WorldTriggerMgr_ToBankProgram` `0x22c610`, `WorldEmitter_IsSpecialKey` `0x22c638`, `Sfx_PlayInstanceHit` `0x22d508`,
  `WorldTriggerMgr_OtherKeyPlaying` `0x22dc38`, `WorldTriggerMgr_HasSameSound` `0x22dc88`,
  `WorldEmitter_IsHitOnlyKey` `0x22e240`, `WorldEmitter_WasPlayed` `0x22e270`, `World_ResetAudio` `0x22e338`,
  `WorldTriggerMgr_SetActive` `0x22e400`)**: `AddToGrid` computes cell ranges `(((v - origin) + cell) / cell) as i32 - 1`,
  clamps to `[0, (*0x346488 +0x2c/+0x30) - 1]`, and prepends 8-byte pool nodes onto `0x14`-byte grid cells (`+0x10`).
  `ToBankProgram` takes 5 args (`_this` overwritten with `*0x34370c`) and forwards to `0x22d8a8`. `Sfx_PlayInstanceHit`
  tracks last instance at `this+0x4430`, resolves bank/program (`0x22d8a8` with `rider=1`), pushes onto `*0x343050`,
  clamps `vol` to `[0, 0x7f]`, attaches optional rider (`+0x140`, `0x20fc60`), and starts via `0x20c948`.
  `SetActive` tail-jumps to `0x21e498(*0x343050, active, stop_now)` without writing `this+0x443c` when both `active`
  and `stop_now` are non-zero, otherwise stores `this+0x443c = active`.
- Checked bit-for-bit across all 19 functions in `tests/audio_world_tail.rs` (`audio` `ported` 108 -> **89**,
  total `ported` 618 -> **599**, total `checked` 5,612 -> **5,631**).

## `audio` system-lifecycle & race-audio (`0x193c68`, `0x20da50..0x212270`, row X3h, `audio_sys_check.rs`, checked: `tests/audio_sys_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **System lifecycle & `cBXAudio` (`Replay_StartRiderSounds` `0x193c68`, `Audio_CreateSystem` `0x20da50`,
  `Audio_DeleteSystem` `0x20dad0`, `cBXAudio::cBXAudio` `0x20db18`, `Audio_Shutdown` `0x20f578`,
  `SndMgr_GetVolume` `0x211f20`, `SndMgr_GetSlot` `0x211f38`, `Audio_SetMusicFx` `0x212270`)**:
  `CreateSystem` allocates `0x7de0` bytes (zero-filled via `0x2cc808`) and constructs `cBXAudio(p, 0xe, 4, lang)`
  into `0x0034_3050`. `cBXAudio::cBXAudio` installs vtable `0x0039_f200`, allocates `0x50*4` bytes at `+0x6e28`
  (`0xdeadc0ed` fill), zeroes the 3×10 `0x50`-byte surface tables at `+0x745c`/`+0x777c`/`+0x7a9c`, sets 7
  channel volumes at `+0x38a8` to `1.0`, and configures channels `0` (`0x3f68ba2f`), `5` (`1.0`), `6` (`1.0`)
  plus `*0x343088` speaker mode.
- **Voice/listener/update (`cBXAudio::vf14_20e430` `0x20e430`, `cBXAudio::vf15_20ea38` `0x20ea38`,
  `Audio_GetListenerRider` `0x20ed20`, `Audio_InGameUpdate` `0x20ee58`)**: `vf14` opens a stream (`0x229ed0`),
  pushes a queue entry, sets range `(f12 <= 0.0 ? 30.0 : f12, -1.0)` via `0x226dd8`, attaches optional emitter,
  and binds via `0x20bd68`/`0x20abb8`. `vf15` maps listener rider's `0x155410(+0x5820)` score (when `+0x57b8 <= 2.0`)
  to crowd tier `0..=3`. `InGameUpdate` manages speech/stream ducking (`+0x743c..+0x7444`) and switches on
  `+0x6e34` (jump table `0x39ea50`, cases `2..=6`: intro fade, course-intro segment queue with sequential wrap
  `8..15` on courses `{3, 7, 8, 11}`, and Pathfinder race-intensity `0..99` from place or speed).
- **Frontend & race audio transitions (`Audio_StartFrontendMusic` `0x20f430`, `Audio_StopMusicAndSpeech` `0x20f530`,
  `Audio_CancelRaceEvents` `0x210b50`, `Audio_RaceInit` `0x2116d8`, `Audio_ShutdownRace` `0x211960`,
  `Audio_FreeCourseAudio` `0x211b18`, `Audio_StopRaceAudio` `0x211b58`)**: `CancelRaceEvents` cancels 6
  64-bit member-callback handles (`0x39eb38..0x39eb60`). `RaceInit` branches on replay (`+0x4c`), mode `6`
  (`0x32de8c`), or normal race, advances song `rand(0..21)` times via `0x225660`, and computes `+0x6e68` from
  human riders' career level (`+0x464 -> +0x74`). `ShutdownRace` drains `+0x6e48` via `0x20c200`/`0x20ee58(1/60)`,
  unloads banks `0..13` (skipping `13`), frees all 30 surface-config buffers (`0x114f80`), and calls `0x230d78`.
- Checked bit-for-bit across all 19 functions in `tests/audio_sys_tail.rs` (`audio` `ported` 89 -> **70**,
  total `ported` 599 -> **580**, total `checked` 5,631 -> **5,650**).

## `audio` front-end, menu & load-screen sounds (`0x212300..0x214dd0`, row X3i, `audio_fe_check.rs`, checked: `tests/audio_fe_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **FE & screen sounds (`Audio_PlayFESound32Gated` `0x212300`, `Audio_PlayFESound30` `0x212348`,
  `Audio_PlayFESound12` `0x2123c8`, `Audio_PlayFESound32` `0x2123f8`, `Audio_PlayFERiderChange` `0x212428`,
  `Audio_PlayFESound11` `0x212680`, `Audio_PlayFEScreenSound20` `0x2128d8`, `Audio_PlayFEScreenChange` `0x212960`,
  `Audio_PlayTextCursorSound` `0x214dd0`)**: `32Gated`/`30`/`12`/`32`/`ScreenSound20`/`ScreenChange`/`TextCursor`
  dispatch through vtable slot `+0x68`/`+0x6c` (`cBXAudio::PlayFESound`); `32Gated` gates on `+0x3714 >= 4`,
  `ScreenSound20` on `+0x3714 != 0`, and `ScreenChange` on `+0x3714 != 0 || +0x7454 != 0` (stopping any live
  handle at `+0x7438` via `0x2d0908`/`0x2d3338`/`0x2d0938` + `0x20c2a0(0.0)` and clearing `+0x7454`).
  `RiderChange` (`0x10` -> `+0x7430`) and `Sound11` (`0x11` -> `+0x7434`) stop any prior voice, push a bank-0
  slot-4 entry (`0x211f38(4)`), and play via `0x20c948`.
- **Volume tests (`Audio_PlayFEVolumeTest` `0x2129f8`, `Audio_PlayPauseVolumeTest` `0x212e98`)**: both switch on
  `channel + 1 < 6` (jump tables `0x39ed20` and `0x39ed40`). `FEVolumeTest` maps `-1|0 -> ch 4 -> Audio_PlayFESound11`,
  `2|3 -> bank 0 prog 0x40 slot 0x211f38(ch)`, `1 -> noop`. `PauseVolumeTest` maps `-1|0 -> bank 0 prog 0x70`
  (no slot lookup) and `1..=4 -> bank 0 prog 0x70 slot 0x211f50(ch)`.
- **Menu & load-screen sounds (`Audio_PlayMenuTickSound` `0x213b38`, `Audio_PlayMenuMoveSound` `0x213d60`,
  `Audio_PlayMenuBackSound` `0x213f88`, `Audio_PlayMenuErrorSound` `0x2141d0`, `Audio_LoadLoadingScreenBank`
  `0x214878`, `Audio_PollLoadScreenBank` `0x2148c8`, `Audio_PlayLoadScreenLoop` `0x214910`,
  `Audio_StopLoadScreenLoop` `0x214d10`, `Audio_UnloadLoadScreenBank` `0x214d78`)**: menu sounds play bank 0
  slot 4 (`0x7c`, `0x70`, `0x70` + `arr24[idx][1]=0x18`, `0x71` with prior stop) storing handle at `+0x6e48`.
  Load-screen uses bank `0xd` (`0x28000` bytes, `0x0039_ed58`), state at `(*+0xa3c)+0x4e0`, loop prog `0`/`1`
  on slot `1` stored at `+0x744c`, and fade `8.0`/`3.0` on stop.
- Checked bit-for-bit across all 20 functions in `tests/audio_fe_tail.rs` (`audio` `ported` 70 -> **50**,
  total `ported` 580 -> **560**, total `checked` 5,650 -> **5,670**).

## `audio` race-control, gameplay SFX & board-config (`0x214e00..0x21c078`, row X3j, `audio_sfx_check.rs`, checked: `tests/audio_sfx_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Race control & pause (`Audio_SetMusicMode4` `0x214e00`, `Audio_StopIntroStream` `0x214e08`,
  `Audio_StartRaceMusic` `0x215220`, `Audio_OnRaceGo` `0x215288`, `Audio_UpdateCrowdBoxes` `0x215370`,
  `Audio_PauseAll` `0x2153f8`, `Audio_PlayPauseSound` `0x215458`, `Audio_UnpauseAll` `0x215488`,
  `Audio_PlayCountdownBeep` `0x216930`, `Audio_GetRiderPos` `0x21c010`, `Audio_RiderCount` `0x21c078`)**:
  `StopIntroStream` stops stream 2 and queues fade `0x3e8`/seg `0x10` when `+0x7448 != 0`, then sets mode 5.
  `StartRaceMusic` opens Pathfinder song `0x225ce0()+8` on slot 1, seeks 0, sets intensity `0x50`.
  `OnRaceGo` clears `+0x3830`, fades channel 4 to `1.0`, sets mode 6, cancels events, starts/resumes race music,
  resets world audio, and latches `race+0x18` at `+0x7ddc`. `PauseSound` (`0x7e`) and `CountdownBeep` (`0x4e`)
  dispatch via vtable `+0x68/+0x6c`.
- **Gameplay SFX (`Sfx_MuteRiderLoops` `0x218318`, `Sfx_PlayWipeoutSlide` `0x218700`, `Sfx_UnmuteRiderLoops`
  `0x218b68`, `Sfx_SpinTrickStart` `0x218b78`, `Sfx_OnGrabHeld` `0x218e20`, `Sfx_SpinTrickStop` `0x218e28`,
  `Sfx_OnMeterAdd` `0x2191c0`, `Sfx_UpdateBoostStop` `0x219760`, `Sfx_OnBoost` `0x2197d8`,
  `Sfx_PickupMultiplier` `0x219d70`, `Sfx_PickupTime` `0x219fc0`, `Audio_PlayScoreTick` `0x21a210`)**:
  `PlayWipeoutSlide` gates on `rider+0x5ae8 < 0` and (for non-humans) `0x20f9b0(40.0) >= 0`, maps speed
  through `0x20d928(7, spd)` clamped to `[0, 0x7f]`, queues bank 0 prog `0x33` with `arr7c = 0` and callback
  `0x0021_8ad0_ffff_0000`, storing handle at `rider+0x5ae8`. `PickupMultiplier` maps `<3 / <5 / >=5` to
  `0x74 / 0x75 / 0x76`; `PickupTime` maps `<5 / <10 / >=10` to `0x71 / 0x72 / 0x73`; `ScoreTick` stops live
  `+0x742c` and plays `0x4d`.
- **Big-air ducking & `SNOW.INF` compiler (`Audio_BigAirMusicDuck` `0x21b828`, `Sfx_LoadBoardConfig` `0x21a7c8`)**:
  `BigAirMusicDuck` tracks `0x34308c`/`0x343090`, ducks music toward floor `0x32` (course 7) or `0x10` (others)
  for `air_time > 1.5`, computes `+0x389c` (crowd) and `+0x38a0` (wind * slot 4), and fires `0x20f630` / `0x20f8c0`
  on big-air entry/exit. `Sfx_LoadBoardConfig` verified directly via `Sfx_LoadSurfaceConfig` `0x210c38` against
  `tricky_data::snowsfx::compile_all` on synthetic in-memory `SNOW.INF` covering every opcode (zero external files).
- Checked bit-for-bit across all 25 functions in `tests/audio_sfx_tail.rs` (`audio` `ported` 50 -> **25**,
  total `ported` 560 -> **535**, total `checked` 5,670 -> **5,695**).

## Final 25 `audio` functions (`0x21c4d0..0x235b70`, row X3k, `audio_final_check.rs`, checked: `tests/audio_x3k_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **FE held sounds, jukebox & Tricky music (`Music_EndTricky` `0x21c4d0`, `Audio_PlayFEHeld{20And00,01,02,32}`
  `0x21c808..0x21c8e8`, `Audio_PlayFESound01` `0x21c930`, `Audio_PlayFESound11ThenScreen` `0x21c960`,
  `Audio_StopFEHeld` `0x21c9a8`, `Jukebox_Open` `0x21cf38`, `Jukebox_PlayTrack` `0x21cfa0`,
  `Music_StopStreamAndFade` `0x21d078`, `Sfx_OnMeterFilled` `0x21dce0`, `Audio_ResumeAfterSpeech` `0x21e4f0`,
  `Audio_GetMusicFx` `0x21e688`, `cBXAudio::vf3_21e6c0` `0x21e6c0`)**: `Music_EndTricky` calls `0x225318(n<<1)`
  and clears `+0x6e54/+0x6e50/+0x3704`. `FEHeld*` dispatch via vtable `+0x68/+0x6c` and store handle at `+0x7450`;
  `StopFEHeld` fades live `+0x7450` over `0.5s`, clears `+0x7450`, and sets `+0x7454 = 1`. `Jukebox_Open` fades
  music to `0` (`0.5s`), opens stream 2 (`slot 5`, `0x10`, `0x37000`), and mounts `0x0039_f1a8`; `PlayTrack`
  checks `idx < +0x6e98` and `strcmp(name, "") != 0` before calling `0x229ed0(2, 0x7d0, name, 0)`.
- **Bank instance & controller update (`BankInstance_Update` `0x21e8f0`, `cController::vf7_21e9d0` `0x21e9d0`,
  `Audio_UpdateSystems` `0x21eb70`)**: `BankInstance_Update` skips when `0x20aa20(inst) != 0` or `dt <= 0.0`,
  dispatches pointer-to-member callback at `+0x9c/+0x9e/+0xa0` (virtual when `idx > 0`, direct when `idx < 0`),
  then calls `0x20b700(inst, owner, dt)`. `vf7_21e9d0` updates all 64 `0xb0`-byte instances at `*+0x8e0` (with
  `dt = 0.0` when `+0x8dc != 0`).
- **Speech cues & character-script samples (`Speech_OnScriptCue47` `0x2340b8`, `Speech_OnScriptCue48` `0x234308`,
  `Speech_InitCharScriptSamples` `0x2355c8`, `Speech_FreeCharScriptSamples` `0x2356a0`, `Sfx_OnClipPlay`
  `0x235778`, `Sfx_PlayClipSound` `0x235780`, `SpeechSys_StopCharScript` `0x235b70`)**: `Cue47`/`Cue48` queue
  bank 0 prog `0x73`/`0x72` on slot 4 and call `0x22ee88(&2)` / `0x22eed8(&1)`. `InitCharScriptSamples` allocates
  a 20-slot ring buffer at `+0x7dd4`; `PlayClipSound` routes `<0x80` to bank 7 slot 3 (`0x226dd8(*0x343998, -1.0)`),
  `0xd0`/`0xd1` to `0x21d9b0`/`0x21d680`, and `>=0x3e8` to `0x235ba8` or the ring-buffer drain loop terminated by
  `-2`.
- Checked bit-for-bit across all 25 functions in `tests/audio_x3k_tail.rs` (**`audio` is now 100% `checked`:
  `0` ported, `0` not started**; total `ported` 534 -> **509**, total `checked` 5,696 -> **5,721**).

## The last by-ear shots (X6g, irregulur/lynx, 2026-12-06)

Proven (disassembly):
- `Audio_PlayCountdownBeep` 0x216930 (zbxsfx 0x4e through the audio system's vf +0x6c) has two callers: the tail jump
  of `cCountdownHandler::Update` 0x113600 (0x113724: the handler's clock +0x14 goes up 2 a tick from below 0 and beeps
  when it is a multiple of 60, i.e. each half second) and `cHUDOverlay::Update` 0x1a1f18 (0x1a2070: in show-offs, game
  modes 3 and 5, each of the last ten whole seconds of the clock, once, when a rider of the race still has +0x418
  below 0, i.e. has not finished; at 10 `Speech_OnTenSecondsLeft` 0x233ff0 first). A `jal` scan misses the first:
  look for `j` too.
- GO: at clock ≥ 0 the countdown tail-jumps to `Audio_OnRaceGo` 0x215288 (its only caller besides
  `RaceMenuOverlay_SetState`), which sets the music state and mode, cancels the race events, frees the race stream,
  resumes or starts the song, resets the world triggers, `Audio_InitRiderSounds`, `Speech_OnRaceGo`: no effect of its
  own.
- The boost meter's thirds (0x3f2a7e78, 0x3eaad18b) are read only by `cBoarder::vf7` (the speed caps 0x452e4d6e,
  0x4551338e, 0x45400245, 0x453746e1), `Boarder_UpdateBoost`, `Boarder_Wipeout`, `BoarderRender_RecordStreaks`,
  `Circuit_ScoreEventResult`, `HudOverlay_InitTables` and `Sfx_UpdateBoost` (the boost start sound 0x78/0x79/0x7a):
  no sound when the meter passes a third.

Port: the HUD state's env (`src/gamehud.rs` `StateEnv`) counts the 0x216930 calls into `GameHud::beeps`, which
`sound::sound` plays as the countdown program. The `go` and `levelup` shots are gone. Left: `glass` (row X6i).

Broken glass (X6i, proven): the game has no glass sound of its own. `cCrackedNode`'s `Update` 0x1455a0 (runs the
object's event script, `Instance_GetEventScript` 0x25fe78, as a `cScriptNode`), `Finish` 0x1456c0, `Kill` 0x145740
and `ApplyImpact` 0x145808 call no sound. A pane is heard through its hit sound (its `.adl` zone's word 0,
`Sfx_InstanceCollision` 0x216c50: Merqury's `Mdl_WindowsA*` 0x38, `Mdl_ParlamentShatterWindow_0` 0x3f; Megaplex's
`Mdl_Glass_*` have no zone) and its scripts' SoundPlay (op 8, X6f). The hit-only keys 0x10, 0x1c, 0x39 are not
glass (Merqury's fire hydrants carry 0x1c). `sound.rs`'s `glass` shot is gone.

## The landing sound and the crowd at a landing (row X6j, irregulur/lynx, 2026-12-06)

Proven: `AirMotion_Update` 0x108378 calls `Sfx_UpdateAir` 0x217d50 (score, the audio system, the rider) once per
clean landing, after the landing puffs. Its calls (read from the binary): `Replay_IsPlaying` 0x21bfd0,
`Audio_GetListenerRider` 0x20ed20, then for the listener's rider `Audio_StopCrowdBox` 0x2210c8 (score <= 0) or
`Audio_PlayCrowdCheer` 0x221068 with level 0 / 1 / 2 (score < 0.25 / < 0x3f266666 / above); then, for the player's
rider or one within 40 m of the view (`Audio_FindRiderNear` 0x20f9b0), the board bank's (kind 1) program
`Sfx_SurfaceSoundType` 0x20f908 × 8 + 1 (the player's) or + 5 (the others'), its volume `Sfx_EvalCurve` 0x20d928 of
curve 0 (the player's) or 1 (the others') on +0x798, the speed into the snow (cm/s, as an integer), placed on the
rider (+0x140).

In the app (`sndqueue::update_air`, checked earlier): the air tick (`rider/air_tick.rs`, `AirEnv::sfx_update_air`)
pushes `RiderSpeech::AirLanded { score, fall, sound }`, with the surface's sound group read at the call as the original
reads it; `racespeech.rs` runs `update_air` with `AirSfx` (the crowd boxes of `CrowdHost`, the queue and
`BankHost::play_from_queue` on the disc's BOARD bank, slot 1). A placed sound starts silent in `SndSys_PlayPending`
0x20c948 and the bank monitor sets its volume (`BankMonitor_AddInstance` 0x20bd68 with no fall-off set, so 30 m and
never culled; `BankInstance_UpdatePositional` 0x20b700): the app sets it once at the start from the camera's
distance (`bankmon::instance_distance_volume`, then channel slot 4). Since row X6h6 the monitor's update runs on it
every frame (`panned::update_placed`, with the rider's place). STANDIN: the camera for the listener in
`find_near` (as the speech's). `boardsound.rs`'s own landing sound
now only plays without the disc (STANDIN). Heard with `TRICKY_SPEECHLOG=1` (lines `air: rider k landed ...`): the
player's landings play program 1 (snow) at curve 0's volume, the others' program 5 when near.


### The pause in the app (rows X1b, X1c)

Proven (disassembly of `SLUS_203.26`):

- Opening the pause menu (`PauseMenu_PushPage` 0x1ac410, its first page) calls `Audio_PauseAll` 0x2153f8 (+0x3830 1,
  +0x8c 1, `BankMonitor_PauseAll` 0x20bfe8, `MusicSys_PauseSong` 0x225240, `StreamSys_FreezeAll` 0x229e00), then
  `Audio_PlayPauseSound` 0x215458 (front-end program 0x7e through the system's virtual +0x6c). Closing its last page
  (`PauseMenu_PopLevel` 0x1ac580) calls `Audio_UnpauseAll` 0x215488 unless the game's +0x54 is 1 (the results shown:
  `cGame::Init` 0x17e148 clears it, `Game_UpdateOrShowResults` 0x180e00 runs the race while it is clear).
- The main page's buttons (`PauseMenu_UpdateMainPage` 0x1ace00): back (0x120) `Overlay_PlayBackSound` 0x1a8658 →
  `Audio_PlayMenuBackSound` 0x213f88; up/down `Overlay_PlayMoveSound` 0x1a8648 → `Audio_PlayMenuMoveSound` 0x213d60;
  select (0x800) `Overlay_PlaySelectSound` 0x1a8668 → `Sfx_PlayMenuSelect` 0x2138f0. All three are program 0x70 of
  bank 0 on slot 4; back and select set the record's byte 1, the bend (`SND_PlayBankSound` 0x2d1718 reads byte 1 as
  the bend), to 0x18 and 0x5c.
- While paused the audio update runs with dt 0 (`cController::vf7` 0x21e9d0 reads the monitor's +0x8dc) and the tick
  (+0x80, `cMonitor::vf4` 0x222c30) stands still (+0x8c).

In the app: `panned::pause_all` (pauses every playing sink but one fading out, plays them on after),
`sound::game_sfx` / `game_bend` (the four sounds), `ui::PauseButton` (which button left the menu). The app's pause
opens only while the race runs, so it always unpauses on the way out; a restart or quit in the game unpauses too
(`Audio_RaceInit` 0x2116d8, `Audio_ShutdownRace` 0x211960).
