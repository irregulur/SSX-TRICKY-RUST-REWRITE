# Trick Tutorial (the `trick` course, game mode 6)

Read from SLUS_203.26 by trailrig/heron for board row C11. "Proven" = read from code.

## What the `trick` course is

`FE_SetupRaceFromMenu` 0x2657a8 sets it up: in game mode 6 it writes course `DAT_0032de88 = 10` and one entry (`gRace_EntryCount = 1`) before `Career_PrepareRace`.

Course 10 in the course table is "Trick Tutorial" (`trick`, no show-off time). It is the stage of the **Trick Tutorial**
(game mode 6, the "Lesson" mode): `cGame::Init` creates the lesson manager (`LessonMan_Init` 0x14aaa0, a
`cBxObjNode` subclass `cLessonMan`, vtable 0x36e570) when `DAT_0032de8c == 6`, and the loading screen is
`cTrickTutorialLoad` (0x250068: `StartAssetLoad` 0x24d968 loads the loading-screen sound bank and the icon table 0x2cc;
`PollAssetLoad` 0x24d9b0; `TrickTutorialLoad_SetTitle` 0x24e228). It is neither freeride nor practice: those use the
other courses. (Proven.)

## Data it reads

- `data/tutorial/<rider>.big` (format string 0x31df58, `<rider>` = `gRider_Table[rider][2]`), opened with `BigArchive_Open`
  (C11c2, read on the disc): a `C0FB` archive holding exactly the rider's 30 recordings (below), RefPack-packed; nothing
  else (no sounds, no speech). Twelve archives, one per rider (`BROD`, `EDDI`, `ELIS`, `JP`, `KAOR`, `LUTH`, `MAC`,
  `MARI`, `MOBY`, `PSYM`, `SEEI`, `ZOE`).
- `data\tutorial\<rider><NN>.inp` (0x31df38; `<rider>` from 0x331eb0 by rider, which is `gRider_Table` 0x331ea8 + 8, the
  same short name as the archive's, not a board; `NN` = trick index + 1): the recorded pad input of the demonstration
  of each trick, played back by the preview. The buffer (0x4d598 bytes) is the lesson manager's +0x46c; each file
  unpacks to exactly that size (`File_LoadUnpackInto2`).
- `data/textures/tb_<rider><n><suffix>` (0x31df70): 6 pages x 5 trick pictures per rider (`.ssh`), loaded in the
  constructor into +0x470 .. (30 handles; entry `Shape_GetEntry(sheet, 0..4)` named `%02d`).
- `data/tutorial/trickdef.dat` is the trick book (see frontend.md, scoring.md); the page is `lesson+0x50c` (0..5),
  `TrickBook_PageFirstTrick(page)` gives its first trick; the chosen trick is `lesson+0x4e8`.
- The pad map (C11c2, `input::LessonPads`, checked: `tests/lesson_pads.rs`): `LessonMan_Init` keeps the player's
  `cInput` tables (`Pad_GetConfig` 0x17a290: +4 pressed, +0xa8 looked-at, +0x14c axes into lesson +0xdc / +0x180 /
  +0x224), loads the **default** button map (`Pad_LoadButtonMap` with 0, whatever map the player chose) and binds it over
  them with `Input_BindButton` / `Input_BindAxis` alone (the 15 grabs to the rider's trick slots from 0x333098, the 14
  buttons to 0x1b..0x28, the 16 axes; the shown buttons untouched; if the map fails to load nothing is bound), keeps
  that as the lesson's (+0x2a4 / +0x348 / +0x3ec) and puts the player's back (`Pad_SetConfig` 0x17a2f8).
  `cLessonPreviewHandler::Enter` 0x14e138 puts the lesson's in (`Pad_SetConfig` on race +0x8c's controller +0x870) and
  `Exit` 0x14e2b0 the player's back: only the preview plays on the default map.

## The lesson manager

`cLessonMan` fields (proven): +0xc state, +0x10 requested state, +0x14 previous state, +0x48 current handler, +0x4c
previous handler, +0x50 ticks in state, +0x54 "attempt done" flag, +0x58 menu choice, +0x60, +0x64 "trick input seen",
+0xa0/+0xa4 = 20.0, +0xa8 the archive, +0xac, +0xb0 menu level (0 page, 1 trick, 2 action), +0xb4/+0xb8 list window,
+0x46c recording buffer, +0x4e8 trick, +0x510 rider, +0x50c page, +0x514 a `cGameTrickInfo`.

`vf1` (0x14b9b8, the per-tick Update): does nothing while the HUD dialog (`FUN_001a7c58` +0x42c) or the menu manager is
active; counts ticks in state; a requested state (`LessonMan_SetState` 0x14baa8 stores it at +0x10) runs the switch
`LessonMan_SwitchState` 0x14bb08 (if it differs from +0xc: old state to +0x14, old handler to +0x4c, new state to +0xc
and its handler slot to +0x48; outside 1..11 both 0); then, while +0x14 differs from +0xc, `vf1` calls the old handler's
`Exit`, zeroes the tick count and calls the new one's `Enter`; then every tick the handler's `Update`. Eleven handlers,
one per state (slots +0x18..+0x44, 0 is none):

| State | Class | Meaning |
|---|---|---|
| 1 | cLessonInitHandler | set up |
| 2 | cLessonIntroHandler | intro |
| 3 | cLessonStartHandler | start |
| 4 | cLessonWaitHandler | the menu (pages, tricks, actions); Update 0x14dcc0 |
| 5 | cLessonPreviewHandler | demonstration: plays the `.inp` (Enter 0x14e138: `Lesson_SetupRider`, `Speech_LessonLine(1)`, sound, load the `.inp`, HUD item 10 hidden, 0xe shown) |
| 6 | cLessonPreviewEndHandler | after the demonstration |
| 7 | cLessonPerformHandler | the player tries the trick (`Speech_LessonLine(2)`, clears the replay) |
| 8 | cLessonPracticeHandler | free practice: Update 0x14e7c0 goes to state 9 when the attempt is done (+0x54), sets +0x64 when the trick text is non-empty |
| 9 | cLessonPracticeEndHandler | |
| 10 | cLessonEndHandler | result menu: 0 retry (reset scene, menu level 1), 1 `LessonMan_EndAttempt`, 2 exit |
| 11 | cLessonExitHandler | leave (`Camera_ForceCutFade`, hides HUD item 10) |

`LessonMan_EndAttempt` (0x14b638): reset the scene, hide HUD 10, show 0xe, then next state by the current one: 5/7/8
-> `Lesson_SetupRider`; 6 -> 5; 9 -> 8; 10 -> 7; else 5.

The Wait menu (proven): menu level 0 = pages (left/right through 0..5), 1 = tricks of the page (window of 5), 2 = actions
0 preview (state 5, `.inp` of the trick), 1 perform (7), 2 practice (8), 3 exit with a three-string dialog
(strings 0x146, 0x1d6, 0x188) then state 11. The buttons are the masks 0x100008 (up), 0x80004 (down), 0x800 (accept),
0x20 (back) from `Lesson_HandleMenuInput` (0x14d6e0).

`Lesson_SetupRider` (0x14b768): clears +0x54, +0x64, +0xac; for page 5 (Master) sets the rider's speed fields to
(1.0, 20.0), else 0, 0. `Lesson_ResetScene` 0x14d7d0, `Lesson_RestartRider` 0x14d898.

Overlays: `cLessonOverlay`, `cLessonControllerOverlay` (0x1be4a0..); the results page for a lesson is
`Results_BuildLessonPage` (0x1b1aa8: strings 0xe47 title, 0x191 and 0x18e as the two rows). `Boarder_StartLessonWait`
0x11afe8, `Speech_LessonLine` 0x231398.

## Handlers, all read (C11b)

Ported as `tricky-rs/game/src/lesson.rs` (`Lesson`, `Env`; unit-tested against the decompiled flow, not runner-checked).
Flow: Init (1, set by the constructor, handler does nothing) -> Intro (2: speech line 0, camera script `RaceInBlocks2`,
HUD 10 shown; Update requests Start) -> Start (3; Update waits for `CamScript_IsRunning` to end, then Wait) -> Wait (4).
From Wait: Preview (5) loads `.inp`, swaps in the lesson pad map (restored in its Exit), speech line 1, ends when the
recording is played (`rec[0] >= rec[1]`) in PreviewEnd (6, menu 0x22c 0x195 0x191 0x18e: retry list, perform, end
attempt, exit). Perform (7): speech line 2, clears the replay; Update waits for the attempt-done flag, then End (10); Exit
speaks line 4 if a trick was seen (+0x64) else 5. Practice (8): `Rand_Fx % 3` picks a camera from {577, 579, 306} (+0xac),
ends in PracticeEnd (9, menu 0x22c 0x191 0x18e). End (10): same three-item menu, panel y 330.0 (PreviewEnd/PracticeEnd 240.0,
Wait 435.0). Exit (11): sets the game object's done flag (+0x54), hides HUD 10 and 0xe.

## The recorded input (C11c)

Read from `cPlayer::GetControls` (calls `LessonMan_PreviewLoadPad` 0x14b7c8 before and `LessonMan_AdvanceAndRestorePad` 0x14b8a8 or `LessonMan_RestorePad` 0x14b958 after the controls
when the lesson manager exists), `cLessonPreviewHandler::Enter/Update`. Ported as `tricky-rs/data/src/inp.rs` (`Inp::parse`,
`Playback`), checked on all 360 recordings of the disc (C11c2, `tricky-rs/data/tests/inp_disc.rs`).

- The 0x4d598-byte buffer is a six-word header (word 0 position, zeroed after loading; word 1 frame count; words 2..5
  unread) and up to 7200 records of 44 bytes (24 + 7200 x 44 = 0x4d598): a 12-byte control record, then the 32-byte state of
  the pad device (previous buttons, buttons, six stick floats, read by `Pad_ReadAxis`).
- On the disc (C11c2): every file is the whole buffer; word 0 is the frame count (the recorder's position left at the
  end, which the game zeroes on load), words 2..5 are 0; 1000 to 1068 frames (about 17 s); each frame's previous
  buttons equal the frame before's buttons (proving the pad state at record offset 12); the six sticks are bytes over
  255; the control record's first word ranges over small values and pad-like words (0..0x1a, 0x1a0.., 0xf800..).
- Preview (state 5): before the controls are read the pad's state is saved (to lesson +0xbc, 32 bytes) and replaced by the
  frame at the position; after, the position advances while below the count and the live state is put back. Perform (state 7)
  only advances the position. The preview ends when the position reaches the count.
- The game's own replay system is a different thing: `Replay_*Input` keep run-length coded input words
  (`Replay_ReadInput` 0x192998: 0x1999 words at +0, run counts at +0x6664, count +0x8000, play index +0x8004).
- The recorder (`InputRecorder_Playback` 0x17a740, `Input_ReadDevices` 0x17a668) is a ring of device states per frame
  (frame size [1], capacity [2], read [3], write [4], devices from [6]): how the `.inp` files were made is probably that.

## The race's lesson states (C11b2)

The race object (`gApp+0x730 -> +0x1c`) is a state machine too: `Race_CreateHandlers` 0x1125c8 names 1 PreRace, 2 StartRace,
3 Countdown, 4 Race, 5 EndRace, 6 LoadLesson, 7 PreLesson, 8 RestartLesson, 9 SelectLesson, 10 EndLesson, 11
ReplayEndRace (handler slots +0x24.. and +0x48..+0x5c, the name at +0x68, the state at +0x1c; slot +0x54 of its vtable is the
state change). In the tutorial:

- `cLoadLessonHandler` (6): Enter sets the load flag (+0x4f8); Update runs the texture loader (`FUN_00112920`) and when it
  is done: `Lesson_RestartRider`, lesson state Intro, race state 7. This is who leaves the lesson's Init state.
- PreLesson (7) and SelectLesson (9) do nothing: the lesson manager is in charge.
- RestartLesson (8): Enter puts the lesson in Intro (2); Update moves the race to 9. The lesson's retry choices call it.
- Countdown (3): what `set_mode(3)` is: the race clock counts up 2.0 a tick (to 0), then Race (4) and the rider rides.
- EndLesson (10): clears the pad device's +0x2c; Update adds 1/60 to the race clock.
- Names (F1c, proven): `Race_GoToEndLesson` 0x1117f0 is the race object's state change (vtable +0x54) to 10, from the
  three lesson end handlers' Enter. `Lesson_SetAttemptDone` 0x14d930 sets the lesson's +0x54 to 1 when it is 0, on the
  rider's finish event (10, `cBoarder::vf10`); `Lesson_OnBoarderEvent` 0x14d928 (event 0x10) is empty.

## Checked against the original (row C11b3)

`tests/lesson.rs` runs the real `cLessonMan::vf1` and handlers in the function runner with the outside stubbed and
logged, against `lesson.rs` on a scripted `Env` (200,000 random steps). (The functions it runs for real, its allow list, are marked checked in the function index since 2026-11-24.) It found one difference, now fixed: the Wait
menu's refresh (`FUN_0014daa8`) at the page and trick levels does not clear the string list, only sets the first
string (the action level clears all seven), so the strings left from an earlier menu stay. Also read there: the
Practice Enter writes 0 to byte +0x5a70 of the game's focus rider (gApp+0x730 → +0xa4), and `Replay_Clear` runs only
when the game object has a replay (+0x40).

Row C11b5 (proven): rider+0x5a70 is the score object's (+0x5820) +0x250, the trick name `Score_AnnounceTrick` formats
(`Score_GetTrickName` 0x157978 returns its address; no other code in the binary stores to rider+0x5a70). So the
Practice Enter (0x14e74c, after the camera pick and before the speech is cleared) empties the trick name, and the
Practice Update's `strlen` of it sets "trick seen" (+0x64) only for a trick named during the practice. Ported as
`Env::clear_trick_text`; `tests/lesson.rs` now runs `Score_GetTrickName` for real on the rider's memory and checks the
name's first byte each step (dropping the clear fails at step 12,092).

The start-up as a whole (`LessonMan_Init` 0x14aaa0, `Lesson::start`, checked in `tests/lesson_pads.rs`): the rider
(+0x510) is the focus rider's character (stats +0x38); the files are named by its short name (`gRider_Table` +8:
Eddi, Kaor, Luth, Mac, Moby, Zoe, Jp, Elis, Psym, Seei, Brod, Mari): the six sheets `data/textures/tb_<name><page>.ssh`
first (each sheet's five entries added to the renderer as "01".."05" and the sheet freed), then the archive
`data/tutorial/<name>.big`; +0xa0 / +0xa4 = 20.0; the recording buffer's position and count 0; `LessonMan_Reset`
0x14b5a8 also sets +0x84..+0x9c to 1. The preview's recording is `|data\tutorial\<name><NN>.inp` (0x31df38; the `|`
sends the open to the mounted archives).

The race side (row C11b4, `lesson::RaceLesson`, `race_lesson_modes_match_the_original`): modes 6 to 10 of `cAI`
(`Race_CreateHandlers` 0x1125c8 makes the handler for a mode; `vf9` 0x1125a0 notes the mode the handlers last ran for
and the handler before it; `vf1` 0x1126f0 runs `Exit`, `Enter`, `Update`). One quirk: LoadLesson's Update goes to mode 7
with `Race_CreateHandlers` itself, not `vf9`, so nothing is noted and the next tick enters PreLesson with no `Exit`
before it; RestartLesson's Update goes to 9 through `vf9`. 120,000 steps of random mode requests matched. The lesson modes' handlers it runs for real (Load 0x14eca0 / 0x14ecb0 / 0x14f4b0, PreLesson 0x14ed30 /
0x14ed38 / 0x14f458, Restart 0x14ec48 / 0x14ec60 / 0x14f400, Select 0x1150a8 / 0x115098 / 0x1150a0, End 0x14ed40 /
0x14ed68) are marked checked in the function index (2026-11-23, irregulur/lynx); `vf1`, `vf9` and `Race_CreateHandlers`
stay ported only: the test covers modes 6..10, not 1..5.

## Not read yet

- `Lesson_ResetScene` 0x14d7d0's callees, the overlays and the load
  screen (C11d), the texture loader `FUN_00112920`.

`cLessonMan::~cLessonMan` 0x14b520 (proven, `aiobj::lesson_destruct`, checked in `tests/aiobj.rs`, 5 of 5 mutants with
`PadCfg_Destruct`): the table 0x36e570 back at +8; the recording buffer (+0x46c) `Mem_Delete`d if any; an open lesson
archive (+0xa8) `BigArchive_Close`d, then (read again) `BigArchive_Delete(…, 3)` and +0xa8 cleared; the trick info
(+0x514) destroyed with 2; the node's destructor with the caller's argument. `PadCfg_Destruct` 0x14f550 deletes the
pad map only when its argument has bit 0.

## The lesson manager's draw (row C11d1, proven)

`tricky_game::lesson_draw`, checked in the function runner (`tests/lesson_draw.rs`: 7,600 cases over the 19
functions from the same stack pointer, every callee a stand-in; 31 of 32 mutants caught, the one left re-reads
the pad config between two stand-ins that write nothing).

- `cLessonMan::vf2` 0x14bbe8 is the lesson's 2D pass: renderer state kept (+0x1d8), the 2D view (+0xb0 with 0, 0,
  640, 480, 0, 1000), the font colour's scale (0x337ff8) 0.15, the pad picture in states 5 and 7, the state back.
- `LessonOverlay_DrawButtons` 0x14bd98: the pad picture (sprite 0x60) at lm+0xa0/+0xa4; once the recording
  (lm+0x46c) has more than 120 records its **last** record's buttons are lit: record +4 bits map through the pad
  config's (race+0x1c, +0x8c, +0x870) words at +0x70 (14), record +8 bits through +4 (26, -1 skipped), record +0x10
  low nibble as is; of the bits in the config's +0x84 mask only the lowest stays when two or more are set. The 14
  buttons (0x31df88: x, y, sprite, bits) are in `lesson_draw::BUTTONS`.
- `LessonOverlay_DrawPage` 0x14c098 picks by state (jump table 0x36e4e0): 2 and 3 nothing (`DrawPage2`/`3` are
  empty), 4 the trick book page, 5 and 7 the pad picture, 6 the trick page, 9 the tip page, 10 the instructions;
  nothing at all while the pause menu (+0x42c, +0xc) or the menu manager 0x337e08 is up. With the lesson overlay's
  dialog up (+0x328) the screen is darkened (0.8, 0.1, 0.1, 0.1) and the dialog drawn.
- `LessonOverlay_DrawTrickBookPage` 0x14c2d0: five boxes at 0.166..0.833 of 640, 90×70 at y 215; with lm+0xb0 = 1
  the picked one (lm+0xb4) scales by `pulse·0.97` and drops by `(1−s)·45`; the pulse (0x31e068) steps by 0x31e06c
  (±0.004), turning past 1.05 or under 0.95. It formats "done/per page" (0xe6b) into a buffer it never prints.
  Arrows: sprites 0x2b/0x2c at pulse·1.2.
- `Lesson_DrawMenu` 0x14d5e0(lm, flag) calls `Overlay_DrawMenuList` with ten arguments (the last two, `flag` and
  lm+0x84, on the stack). `Lesson_GetString` 0x14ed88(lm, id) is `Loc_GetString(id)`.
- `cTrickInfo` vf1/vf3/vf5 do nothing, vf4 answers 0.0, its destructor sets the table 0x36fad0 at +0x24.
- `cGameTrickInfo` and `Trick_GetInfo` (row E1j, proven, `tricky_game::lesson_draw`, checked in
  `tests/trick_info.rs`: 6,780 cases across all 8 functions, including 720 populated-table cases run against
  real ELF `EAMem_Set` and `sprintf`/`vfprintf` in regular and goofy stance, and 500 custom + 500 real-vtable
  `vf5` draw cases verifying icon, `'('`/`')'`, `'+'`, space, and text branches):
  - `Trick_GetInfo` 0x154638(`rider`, `trick`) returns `0x31e210 + rider * 0x348 + trick * 0x1c`.
  - `cTrickInfo::vf2_154688` 0x154688(`info`, `pad_cfg`, `rider`, `trick`) stores `rider` (+0x8) and `trick`
    (+0xc), dispatches virtual `vf4` (+0x28/+0x2c) with `(info + adj, pad_cfg)`, and stores the width float at +0x10.
  - `TrickInfo_BuildText` 0x1546c8(`pad_cfg`, `out`, `entry`) zeroes `out[..0x30]` (`EAMem_Set`), negates the
    spin count (`entry+0xa`) if the player in `race+0x8c` (`0..race+0x7c`) whose `+0x870 == pad_cfg` has
    `boarder+0x464 -> +0x40 != 0` (goofy), then formats spin (`a`/`d` + `180*n`), flip (`+` if original spin
    non-zero, `x`/`w` + `360*n`), rail (`" RAIL"` and `" %d"` for `((entry+0x4 >> 4) & 0xf) * 180`), `' '`,
    grab 1 (`entry+0x14 != 0x1a` -> `pad_cfg + 0x1cc + 4*g` unless `-1`, mapped via the 12 `(mask, ch)` entries
    at `0x31e090`), tweak 1 (`entry+0x10 != 0` -> `"+"` + `pad_cfg+0x24c` bits wrapped as `(aORb)` when 2+),
    grab 2 (`entry+0x18 != 0x1a` -> `" TO "` + mask), and tweak 2 (`entry+0x12 != 0`).
  - `cGameTrickInfo::cGameTrickInfo` 0x154d20 sets vtable `0x36fa98` (+0x24), defaults `+0x14 = 240.0`,
    `+0x18 = 20.0`, `+0x20 = 1.0`, clears `+0x0`/`+0x4`; `cGameTrickInfo::~cGameTrickInfo` 0x155058 sets
    vtable `0x36fa98` and tail-calls `cTrickInfo::~cTrickInfo` 0x1550f8.
  - `cGameTrickInfo::vf3_154d60` 0x154d60(`info`, `x_ptr`, `idx`; `y`) draws icon `idx` from the 12 `0x18`-byte
    records at `0x31e0f0` (`char`, `1.0`, `dx`, `dy`, `advance`, `sprite_id`) via `SpriteSet_GetRect` 0x1f9e50 +
    `Sprite_DrawRectScaled` 0x14eed0 at `(*x_ptr + dx, y + dy)` and adds `advance` to `*x_ptr`.
  - `cGameTrickInfo::vf4_154e20` 0x154e20(`info`, `pad_cfg`) builds the prompt into `sp - 0x80` and sums icon
    advances (`0x31e0f0 + 0x10`), `8.0` for `' '`, and `font+0x18 * Font_GetGlyphWidth(font, ch) * info+0x20 + 1.0`.
  - `cGameTrickInfo::vf5_154b18` 0x154b18(`info`, `pad_cfg`; `x`, `y`) calls virtual `vf1` (+0x10/+0x14), sets
    `cur_x = x - info+0x10 * 0.5` at `sp - 0x70`, builds the prompt into `sp - 0xb0`, and draws icons via `vf3`
    (+0x20/+0x24), spaces as `+8.0`, and text characters via `Font_PrintfShadowed` 0x19d3f0 (y offset `-1.0` for
    `'('`/`')'`, `-2.0` for `'+'`, `0.0` else) + `Font_GetGlyphWidth` 0x19d9e0.
- `cLessonOverlay::Draw` 0x1b8548(ov) is `DrawPage(race+0x34, ov)` (the overlay is the font set);
  `cLessonControllerOverlay::Draw` 0x1b8560 does nothing. Both in the same test.

## Trick Tutorial in the app (row C11e, done 2026-11-24)

- `tricky-rs/game/src/rider.rs`: added `Rider::pad_tables: Option<PadTables>` (`Pad_SetConfig` 0x17a2f8 override
  applied in `Rider::button_map`) and `Rider::trick_slots()` (`TRICK_SLOTS[ch][board_class][k][0]` 0x333098).
- `tricky-rs/src/padhost.rs`: exposed `PadHost::config(idx)` so `TutorialHost::start` always reads `BTNMAP0.DAT`
  (`Pad_LoadButtonMap(0)`) regardless of which map the player picked.
- `tricky-rs/src/tutorial.rs`: `TutorialHost` drives `RaceLesson` (`cAI::vf1` 0x1126f0 modes 6..10) and `Lesson`
  (`LessonMan_Init` 0x14aaa0 -> `Lesson::start`, `cLessonMan::vf1` 0x14b9b8), mounts `data/tutorial/<rider>.big`
  from `TRICKY_DISC` and unpacks `|data\tutorial\<rider><NN>.inp` (`tricky_data::inp::{Inp, Playback}`), swaps
  `Rider::pad_tables` via `LessonPads` on `State::Preview` Enter (`0x14e138`) / Exit (`0x14e2b0`) and tutorial exit,
  feeds recorded `PadDevice` frames (`0x14b7c8` / `0x14b8a8`) during Preview, applies `Lesson_SetupRider` (`0x14b768`:
  page 5 -> `boost = 1.0, uber_timer = 20.0`, else `0.0, 0.0`), draws `fxrand::lesson_path_var` (`Audio_OnRaceGo`
  `0x215288` mode 6), and renders localized `Loc_GetString` (`0x2c5160`) + `TRICKDEF.DAT` tutorial menus/dialogs.
- `tricky-rs/src/{ui,main,gamehud,worldanim}.rs`: added `ui::Event::Tutorial` (`CareerRes::mode == 6`,
  `courses::Mode::Tutorial`, `event_of(6)` -> `Event::Tutorial`, `TRICKY_SCREEN=tutorial` / `TRICKY_EVENT=tutorial`,
  and front-end `fe_flow` `game_mode == 6` switching onto course 10 `trick` from the disc `E3a4`), wired `ui::trick_book`
  to pass `tutorial.active_trick()` into `Book::check_career` (`Score_TrickBookCheck` 0x1579e0 -> `Lesson_SetTrickSeen`
  `0x14c2a8` without ticking career bits during tutorial), and signalled `Lesson_SetAttemptDone` (`0x14d930`) on finish.
- Verified on real `TRICKY_DISC` in `tutorial::tests` (`trick` course + `CourseGround`, `BTNMAP1` -> `BTNMAP0` ->
  `BTNMAP1` swap, `Mac.big` -> `Mac01.inp` full playback to `PreviewEnd`, Perform `Score_TrickBookCheck` lesson gate,
  and page 5 uber boost/timer).

## X3r runner check (proven, SLUS_203.26)

All 9 remaining `tutorial` functions (`LessonMan_Reset` `0x14b5a8`, `LessonMan_PreviewLoadPad` `0x14b7c8`, `LessonMan_AdvanceAndRestorePad` `0x14b8a8`, `LessonMan_RestorePad` `0x14b958`, `Lesson_SetTrickSeen` `0x14c2a8`, `Lesson_ResetScene` `0x14d7d0`, `Lesson_RestartRider` `0x14d898`, `Lesson_OnBoarderEvent` `0x14d928`, `Lesson_SetAttemptDone` `0x14d930`) are ported 1:1 in `tricky-rs/game/src/small_sys_x3r_check.rs` and checked bit-for-bit against `r5900::Runner` in `tests/small_sys_x3r_tail.rs` (`tutorial` 100% `checked`, 35/35).
