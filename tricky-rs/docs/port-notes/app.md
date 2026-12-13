# The application and the game object

Notes for the board's E1 rows: `cApplication` (the game's `gApp` at 0x337c58), the modules it runs, and `cGame`.
Addresses are `SLUS_203.26`.

## E1a2: the app's world on the game's tick (`src/main.rs` `GameTick`)

The game moves its world once a 1/60 s tick (the race clock counts 60 a second, race+0x18; E1a1 put the riders
on it). The app now banks the frame's time once a frame (`game_tick`, after `smooth_dt`) and runs it as whole
ticks, at most 0.1 s of them after a hitch, the rest carried over. Every system that moves the game on runs those
`n` ticks and nothing moves the game by the frame's time:

- `ride`: the riders, the race and the props (as in E1a1); the AI's time scale moves 0.008446341 a tick (as the
  same total over the frame, since its target is fixed within it).
- `chase_camera`: the director (the course's camera scripts) steps a tick at a time; the chase camera (a stand-in,
  E11d) steps by the frame's ticks; the riders' scenes count the ticks.
- `world_anim`: the scripts' waits and the doors by the ticks; the controllers once a tick (it had its own
  60 Hz bank before, apart from the riders').
- `animate_objects`, `move_movers`: the objects' and spline riders' clocks by the ticks.
- `particles`: the emitters' clocks; `spray`: a tick at a time; `snow`: the snowfall manager once a tick (its own
  bank before).

STANDIN (ours): drawing between ticks. The PS2 draws once a tick; a faster screen would see the world stand still
for a frame or two. What is drawn is where things were `1 − alpha` of a tick before their last tick (alpha: how far
the frame is into the next tick), between their last two ticks, as `DrawLerp` does for the riders since G21:
the props (position and turn, `move_props`; not when they jumped 5 m or more), the objects' clocks (not when they
wrapped or turned), the director's shot (not across a cut), the emitters' clocks and the spray's flakes (their
velocity back). The chase camera follows the rider as drawn.

Checked on Garibaldi from the disc (TRICKY_SCREEN=play, TRICKY_AUTOPLAY, TRICKY_G21, 144 fps): the drawn rider's
and the camera's frame-to-frame spread 0–12 % at speed (the last tick's 118 %), the intro's fly-through 0 %
(TRICKY_INTRO=1). `TRICKY_G21` now prints the camera's spread too (`g21_camera`). The level scripts' objects
(keyframed objects, spline riders, emitters) come only from a levels folder, which this check had not: they build
but were not watched.

Left on the frame's time (gap rows): the riders' bodies (`animate_visuals`: the clips' clock, G5), the HUD's and
menus' timers, the sounds' and music's fades.

## E1a3: the HUD on the game's tick

- `gamehud::game_hud` runs the game's HUD (the race's tick count world+0x18, the placings, `hudstate::update`, the
  overlay manager's update and draw) the frame's `GameTick` ticks; it had its own bank of at most 4 a frame before.
- The boost meter as shown (`ui::hud`, `hudsprites::hud_sprites`) slews 0.005 a tick toward the meter (it was
  0.3 a second of the frame's time); the multiplier's flash (`sfnfont::sfn_text`) counts the ticks' time.
- The riders' bodies (`animate_visuals`) stay posed once a frame by the frame's time: the pose is ours (STANDIN,
  for G5's animation state machine) and only drawn; nothing the game runs reads it. When G5 ports the animation, it
  runs on the ticks and is drawn between them like the rest.
- The sounds are left on the frame's time: E1a4 (how the game calls each audio update: once an EE frame, or on the
  IOP's own clock).

## E1a4: the audio's clocks

Proven (code):

- The race's draw `cGame::vf6` 0x1811a0 calls `Audio_InGameUpdate` 0x20ee58 once a drawn frame with
  `(float)game+0x50 / 60`: the ticks run since the last draw (0x181438 clears +0x50 after its call). The front end's
  callers (0x186620, 0x265398) pass 0.02 (0x3ca3d70a); `Audio_ShutdownRace` 0x211960 passes 1/60 (0x3c888889).
- `Audio_InGameUpdate` → `Audio_UpdateSystems` 0x21eb70: `AsyncSys_Update`, `CrowdSys_UpdateBoxes`, the audio
  system's +4 virtual at vtable +0x44 with that time (`cController::vf7` 0x21e9d0, vtable 0x39fad0: unless +0x8dc is
  set, `BankInstance_Update` on the 64 instances of 0xb0 bytes at +0x8e0, the time handed on), `Audio_UpdateSongVolume`,
  `SpeechSys_UpdateAll` 0x228998 (no time), `StreamSys_StopAll`.
- The sound scheduler's 10 ms ticks (`cController::vf4` 0x21eb10) take no time argument and are not called from
  this update; inferred: a timer drives them (real time), as `musichost::frame` keeps them on the frame's time.

So in the app:

- `boardsound::board_sound` runs the rider loops' bank instances (`RiderLoops::frame`, whose Doppler divides the
  distance closed by this time, `SndVoice_DopplerPitch` 0x20ab48) once a frame that ran ticks, with the ticks' time;
  a frame that ran none leaves them (before, the frame's time: at 144 fps two frames in three closed no distance).
- Left on the frame's time: the music system's frame (`pathmusic`: its scheduler is on a timer; the song volume and
  Pathfinder's update need no time), the speech streams (`racespeech`: the host's count of what the speakers have
  played, real time), and the app's own fades, cool-downs and one-shot timing in `sound.rs`, `worldsound.rs` and
  `boardsound.rs` (ours: they go with the rows that port those sounds).

## E1c: the course table and the app's small helpers (`game/src/app.rs`, `tests/app.rs`)

- **Constructors.** `cAppMan`'s constructor (0x17c530) makes the object the game's `gApp`. It keeps the execution
  manager it is handed at +0x28 and sets +0x14 to 10 and +0x18 to 1.0.
  - `cApplication`'s constructor is 0x17b748; the index calls it `App_LoadFonts`. It does the manager's part, sets
    its table and clears +0x34..+0x4c. It then makes an empty course table at +0x64 and the course archives at
    +0x698 (`BigArchive_Init`), and two fonts (0x3c bytes each) at +0x5c and +0x60.
  - `Game_Main` hands both constructors the execution manager.
- **The course table** (`CourseTable_*`, 0x186218..0x186440) holds a count, then 0x84-byte records: a path at +4,
  the course's file name at +0x44 and its number at +0x84.
  - `Course_OpenModelsBig` fills it from the courses at 0x332f28 (0x1c bytes each), all but the front end's.
  - `_FindByName` answers the count when no record matches; `_FindById` answers -1.
  - `_GetId` answers 13 for any number of 14 or more.
  - The app's `App_GetCourseId` / `_FindCourseById` / `_GetCourseInfo` go to the table at +0x64.
- **Strings.** `Loc_Load` frees the strings, then makes a buffer at least the strings file's size: the larger of
  that size and the size kept at +0x54, which the free has just cleared. `Loc_GetUnquotedString` steps past an
  opening wide quote and cuts a closing one.
- **The effects loader.** `App_CreateEffectsLoader` copies the loader's fog colour words into the renderer's fog
  record. It reads them through `gApp`'s +0x30, which is the loader it has just made.
- **Copies.** 0x186170 and 0x1861b0 are copies of the pool-or-heap free (0x267f18). They were missing from the index.

The test runs 400 cases of each of the 27 functions. The table's own functions run for real; `strcmp` matches
about half the time.

Of the 43 mutants, 41 are caught. The two survivors are equivalent:

- The course's file name read from +0x14 instead of +0x10: every course holds the same pointer at both.
- `_GetId`'s limit of 13 instead of 14: a number of 13 answers 13 either way.

## E1d: the game object (`game/src/game_main.rs`, `tests/game_main.rs`)

`cGame` is the module the application runs for a race and the screens around it.

- **Frame.** `cGame::Update` runs the lesson's update and the world's object lists (three while paused, eleven and
  a pass otherwise). Then:
  - It updates the pause menu when that is open.
  - Otherwise, when the game can pause, it looks for a rider whose controller's +4 is clear; that rider's player
    pauses. Without one, the pause button pauses for a player in the race.
  - The pause goes to the race menu when the overlay manager's page is up. Otherwise it goes to the pause menu,
    which is opened for the player with its page (the overlays' page 6 when it has none).
  - Last come the cameras and the frame count.
- **Pause test.** `Game_CanPause` refuses while the overlays are busy, and in modes 1 and 6. It allows every mode
  but 5; in mode 5 it allows only a lesson step from 1 to 9.
- **Results switch.** `Game_UpdateOrShowResults` runs the frame while the race runs. Once the race is over it makes
  the next module, once:
  - the quit module, when the career goes back;
  - otherwise, by the career's flags (+0x3710, +0x3704, mode 6, +0x370c, +0x3708, mode 1) and whether two players
    are playing, the front end (with 1 or 0) or one of five results modules.
- **Draw.** The draw (vf6) draws the race frame while racing. On the results it sets up the whole display: the
  viewport takes the renderer's sizes as unsigned words, through the EE's round-toward-zero `cvt.s.w`; then the
  depth range, fog, the font's scale and so on.
- **Destructor.** The destructor (vf0) waits for the renderer twice. It tears down about twenty objects in the
  game's order and resets the lesson object.
- **`Game_Main`.** It makes the execution manager, then the application (0x7cc bytes, zeroed) on it, runs it, and
  destroys it.
- **Index.** 0x181878 (the lesson-pause frame) and 0x180df0 (the leave) were missing from the index.

The test runs 500 cases of each of the 16 functions. The game's own functions and the application's constructors
run for real. The pause button writes a player; the race and the +0x2a0 object have their own stand-in table.

Of the 50 mutants, 49 are caught. The survivor is equivalent: `(v >> 1) | (v & 1)` without the low bit converts
to the same float, because `cvt.s.w` chops and the sticky bit never changes a chopped result.

## E1e: the application's start, shutdown and main loop (`game/src/app.rs`, `tests/app_loop.rs`)

- **Start.** `cApplication` vf1 (0x17ba50) makes the world, the renderer (+0x724), the fades (+0x72c) and 200
  records at +0x728. Each record is reset to -1, 1, 1, 0, 0, 1, 1. It then loads the strings and starts the career
  and the sound.
- **Next module.** vf3 (0x17bbd8) picks the next module by the app's stage at +0x73c:
  - 0: the start screen;
  - 1: the archives opened, then the front end;
  - 2: a film when the career's +0x3260 bit 5 asks for one (the bit is then cleared); otherwise the front end when
    any of the other bits are set; otherwise the race set up from the career's chosen course, mode and player, and
    the game;
  - 3: the game.
- **Shutdown.** vf2 (0x17bf48) and the two destructors tear the app down in the game's order.
- **The vsync mode.** While a module is pending at +4, the vsync interrupt (`App_VSyncTick`) runs it.
  - The interrupt moves the fraction at +0x1c on by the rate at +0x18. It steps the input through every whole frame
    the fraction crosses, then acts on the vsync stage at +0xc:
    - 1: enter the module, then stage 2;
    - 2: tick;
    - 3: ask whether it is done (stage 0), else tick.
  - `App_StopVSyncMode` sets stage 3 and waits for the stage to change. It then destroys the pending module.
- **Main loop.** `App_MainLoop` enters each module and stops the vsync mode, then runs frame by frame:
  - After the display's wait, it leaves the module when the app is quitting or a pending module is ready, provided
    the module agrees.
  - Otherwise each pending input frame updates the module and, unless paused, draws it. At most the app's +0x14
    frames run at a time.
  - When the module is left, the next one comes from the app's +0x20 virtual.

The test runs 400 cases of each of the 15 functions. In the test, the display's wait stands in for the vsync
interrupt: it sometimes hands over a pending module and sometimes sets the quit flag (to 1 or 2). The heap starts
as junk, so a missing clear shows.

Of the 51 mutants, 50 are caught. The survivor is equivalent: the front end's test of the career's bits without
bit 5, which has already been handled just above.

## E1f1: the start screen's module (`game/src/start_screen.rs`, `tests/start_screen.rs`)

The start screen is the module the application opens first. `cStartScreenSingle` is the one-player screen built on
`cStartScreen`.

- **Making it.** `StartScreenSingle_Create` (0x184318) makes it: 0x3cc8 bytes, then its font at +8 and its text box
  at +0x48. It keeps going even when the allocation fails.
- **Start.** vf4 (0x182dd8) makes the memory card object (+4) and sets the renderer white with alpha 0. It clears
  the counters, makes the start module (0x410 bytes) and switches the app to it.
  - The single screen's vf4 also clears its state, its wait and the card's answers.
- **Enter.** vf1 loads the font (sized 1.8 by 1.4) and picks sprite set 0x2c9. It starts the blink at 1/60 with a
  step of 1.
- **Leave.** vf2 does nothing until +0x44 is set. It then draws one last black frame on a 640 by 480 screen and
  waits for it. Then it frees the card and switches the app. It starts the career unless the card has already
  loaded one (+0x3cb0), and releases the font.
- **Draw.** vf6 sets up the same screen. It draws a white rectangle and sprite 0x28 of the sets over the whole
  screen, then the screen's own +0x40 while it runs.
  - The single screen's vf6 is this draw, answering 0.
- **Small functions.**
  - 0x1843a8 resets the record at 0x3cdd28 (-1, 1, 1, 0, 0, 1, 1).
  - 0x1843e0 draws a sprite with its size scaled by the set's +4 and +8.
  - 0x184528 and 0x184580 set a colour (0x184580 is a copy of `Color_SetRGB`).
  - 0x1844a0 is a copy of the module's destructor; 0x184538 is a copy of the pool-or-heap free.
  - Eight of these small functions were missing from the index.

The test runs 400 cases of each of the 19 functions. The module's destructor and `Color_SetRGB` run for real.

Of the 46 mutants, 45 are caught. The survivor is equivalent: the sticky bit in the unsigned conversion, which
never changes a chopped `cvt.s.w` (as in E1d).

## E1f2: the single start screen's state machine (same file, `tests/start_screen_state.rs`)

The single start screen checks the memory card for a saved career before the front end opens. Its state at +0x3cc4
(28 states) drives that check through the card object's virtuals.

- **`StartScreenSingle_SetState`** (0x1850e8) keeps the state and does its entry work:
  - the timer at +0x14b8 (75, 120 or 180 frames) or the wait at +0x14c4 (15 or 120);
  - the card's questions in state 2: is a card there, is it formatted wrong, is there a save, is it damaged;
  - the save's file name in states 3 and 9: the game code and a tag, put together with `sprintf`;
  - reading the block into +0x14d0 in state 5.
  It calls itself for the state it picks.
- **The frame** (vf5, 0x1845e0):
  - It moves the blink between 0.2 and 1, turning it back past either end. Nothing more runs once +0x44 is set.
  - It updates the card, counts the timers down and reads the new buttons.
  - Outside the states that wait on the card, a changed card makes it pick a state again (the same questions as
    state 2, mapped a little differently).
  - Then the state's own step: the button answers (0x880 back, 0x120 yes), the card's file count and room, and so on.
  - In state 6 a block whose CRC matches the one kept at +0x3c9c is copied into the career. Then the audio is set up
    again when the system changed, and the brightness is set from the block (+0.5, kept from 0 to 2).
  - The index gives this function as 968 bytes; it is 0xb08.
- **The message** (vf7, 0x185430) resets the text box and draws the state's message in the card's box. The message
  is one or two localised strings, some with the size or count put in.
- **`Input_GetAnyNewButtons`** (0x1834a8) is ported here on the game's bytes: the buttons that are down now and were
  not before, on any device.
- **0x1858c0** is a static initialiser: three colours and a record. It was missing from the index.

The test runs 3,000 cases of each of the 5 functions. `SetState` and `Loc_GetUnquotedString` run for real. The
stand-ins that fill a buffer write four words into it. `sprintf`'s stand-in also logs where the name's parts lie,
so a moved buffer shows.

All 83 mutants are caught. Six were first missed by gaps in the test; the cases now cover them:
- the buffer offsets;
- a blink landing exactly on its limit;
- a sound answer of 2;
- a career block that starts as random words;
- four files on the card;
- counts other than 1 and 2.

## E1f3: the memory card messages (same file, `tests/start_screen_msg.rs`)

- **`MemCardMsg_DrawBox`** (0x183538) draws a message box.
  - It places the screen's text box at (112, 96), 416 wide and four font lines high. The line height is a word
    turned into a float by the chopping `cvt.s.w`.
  - It sets the text, centres it, lays it out, and draws it white.
  - Then it draws the buttons when the message has any.
- **`Overlay_DrawDontRemoveCard`** draws string 0x15e at (112, 230.4) in the colour of the blink.
- **`MemCardMsg_Draw`** (0x183c20) draws up to three groups of buttons:
  - the groups: 1 or 2; 4 or 0x20; 8, 0x10 or 0x40;
  - each button is a sprite with its string beside it;
  - while waiting, the buttons go in a row centred on 320, measured first by `_DrawOptions`; otherwise down a
    column at x 160, 30 apart from y 340.
- **The game's row.** In the three-group row, each step moves x on by the running total of the widths so far. So
  the first button's width counts twice. The port does the same.
- **One group.** With flag 1, its button is drawn, and then the other flags are still checked.
- **`_DrawButtonPrompt`** picks the button's sprite: 0x51, 0x50, 0x4f or 0x52. For a button without one it uses
  whatever the caller left in a3; the game's own callers never pass such a button.

The test runs 4,000 cases of each of the 5 functions. They run for real together; the strings, widths, sprites and
the text box are stand-ins.

Of the 44 mutants, 43 are caught. The survivor is equivalent: in the two-group row, button 2 instead of 1 for the
first group. Both use sprite 0x51.

`cStartScreenSingle` vf7 still calls the box through the call seam (`DRAW_BOX`), as it was checked in E1f2.

## E1g: the boot films and the execution manager (`game/src/boot.rs`, `tests/boot.rs`)

- **`cVideoModule`** plays one boot film.
  - Its constructor copies the film's name to +0xc and keeps the word after it at +0x10c.
  - Its enter makes the video player (+8), and its start hands the player the name.
  - Its frame ticks the sound (0.02 s) and runs the player until it has finished. Then, once (+0x110), it makes the
    next module. The choice is by the career's flags, the same tests as `cApplication` vf3's: the front end, or one of
    the six results modules.
  - Its draw runs the player's +0x20 between the renderer's checks.
- **`cVideoLoadModule`'s** virtuals do nothing, or answer 1.
- **The static initialiser** 0x186a00 is 0x1858c0's again, 0x50 bytes on. Both now go through one function,
  `start_screen::colours_init`.
- **`cPS2ExecutionMan`** runs the game's frame timing.
  - vf1 makes the frame semaphore (+0xc) and the vsync semaphore (+0x4024, counting to 0x400). It starts the vsync
    thread (+0x4020): 0x1825e8, on the 0x4000-byte stack inside the manager, one priority above the main thread's.
    Then it adds a handler for interrupt 3.
  - That handler (0x1825d0) signals the vsync semaphore. The thread waits on it and runs `App_VSyncTick`, forever.
  - vf3 waits for a frame and then drains the semaphore; vf4 signals it while something waits (+0x10).
  - vf2 undoes vf1.
- **The stack canary.** `Stack_FillCanary` keeps the stack's top, bottom and end, and the stack pointer's page. It
  fills from the bottom to the top, and from the end to 1 KiB under the stack pointer, with 0xdeafc0ed.
  `Mem_PrintStackUsage` counts how much of each is still the canary and prints it.
- **`Iop_RebootAndLoadModules`** runs the boot's steps in order:
  - it reboots and syncs the IOP, retrying until each takes;
  - it loads the six IOP modules, each retried until it loads;
  - it seeds the effects' generator from the clock and prints the date (BCD);
  - it lays out the main heap: 2 KiB past the 64-byte line after a probing 1 KiB `malloc`, up to the heap's end. The
    heap is filled with 0xdeafc0de (one letter off the canary) and the canary is laid.
  - `PS2ExecutionMan_Create` calls it, then makes the 0x4030-byte manager.
- **Calls out.** Everything that talks to the kernel, the SDK or the IOP stays a call out.

The test runs 1,200 cases of each of the 28 functions.
- **The vsync thread.** It never returns. The test stops it at its fifth wait: the stand-in points the return
  address at the runner's sentinel, and the port's side unwinds.
- **Stand-ins that write.** The thread's status, the clock and `memset` write their buffers. `malloc` answers near a
  small heap whose end the stand-in picks.
- **Index.** 0x1825d0, 0x1825e8 and 0x186a00 were missing from it.

Of the 66 mutants, 65 are caught. The survivor is equivalent: the PS2 manager's destructor stores its table just
before the base destructor overwrites it. Three were first missed and are now covered: the results path for two
players, and a canary run that reaches the stack's bottom (twice).

## E1k1: the boot films and the attract film in the app (`src/bootfilms.rs`, played by `src/movie.rs`)

What the game does (proven, from `cFE3D` vf4 0x2637a0, vf5 0x265398 and `cPS2VideoPlayer` vf2 0x2ba9f8):
- **The boot films are the front end's, not `cVideoModule`'s.** The career's +0x3260 is 1 on a first start
  (`Career_InitNewGame` 0x1617a0, and `cFE3D::cFE3D` 0x263280 when the app's stage 1 makes the front end with 1).
  `cFE3D` vf4 then makes two video screens (`cFE3DStateVideo`, 0x160 bytes): `data/video/eabig.mpc` (0x3a8d60, its
  word +0x158 0) pushed first, and `data/video/ssxintro.mpc` (0x3a8d48, its word 1) as its next screen; the
  intro's next is the title (0x3471fc). +0x3260 becomes 2, so the front end made again after a race plays neither.
  `cVideoModule` (E1g) is the other film path: a film the career asks for after a race (its +0x3260 bit 0x20).
- **The skip.** The screen's word goes to the player's +0xc. While it is set, vf2 reads each input frame still
  pending (`InputRecorder_Playback` 0x17a740, at most 10) and the two devices' keys (+0x2c, `Input_GetDevice`
  0x17a830): 0xd (start) or 0x64 (X with no shoulder held, `PadDevice_UpdateRepeat` 0x17a958) finishes the film
  (+8 1). So the EA logo plays whole, the intro can be skipped.
- **The attract film.** With no film up (+0xf8 0), a key from either connected pad (the front-end player's +0, the
  device's key) clears the idle count +0xf4. Otherwise, while the top screen's kind (its +0x70 virtual) is 0, the
  count goes up a frame; at 0xe11 (60 s) a video screen of `ssxintro.mpc` (word 1, no next screen) is pushed. The
  video screen's `Deactivate` clears the count. The kinds: title 0, mode select 1, event select 2, players 3,
  character select 4, accept 5, modify 6, trick book 7, venue 8, difficulty 9, user name 0xa, DVD content 0xb,
  video 0xc, the others (options, custom body and board, hint book, rider profile) 0xf. Only the title counts.

In the app:
- At start, with the app on its menus and `TRICKY_DISC` set, the two films are queued (the app's menus stand for
  the front end's stage 1; the start screen and loading screen before it are rows E1k2 and E1k3).
- Each game tick the first pad and the keyboard (as `padhost::bevy_to_record` maps them) go through
  `PadDevice::read` and `KeyRepeat::update`, so the skip and the idle count see the game's keys.
- The idle count runs while the app's flow is on its title (`fe_flow::Screen::Title`).
- While a film is up the menus take no input (`ui::menus`), as the video screen is on top of the stack.

Stand-ins (`STANDIN:` in the code): `TRICKY_NOBOOT=1` (and `TRICKY_MOVIE`) leaves the boot films out; the menu
song is held back while a film plays, until the music under the video screens is read (row E1k4). Corrected on the
way: `fe_manager::fe_start`'s names and the frontend note had the two films swapped (the code was right).

## E1k2b: the start screen in the app (`game/src/starthost.rs`, `tests/starthost.rs`, `src/startscreen.rs`)

`StartHost` runs `cStartScreenSingle` (E1f) on the executable's bytes (its `PT_LOAD` segments in a 32 MB memory)
the way `App_MainLoop` 0x17c6e8 runs the app's first module: `StartScreenSingle_Create` 0x184318, +0x10 (enter)
and +0x28 (start) once, then each frame +0x18 (may it leave? the next module, `cFirstLoad`, is always ready here),
else +0x30 (frame) and +0x38 (draw). `gApp` (0x337c58) is built in an arena: +0x24 the input (+0x14 one device,
the device's +0xc / +0x10 the buttons last frame / now), +0x50 the strings, +0x724 the renderer (its table at
+0x10 answered by slot: 640 × 480, ready, the texture made from a shape by name, the sheet and layer bound),
+0x728 the sprite sets; `gAudio` (0x343050) answers 0. Every function the screen reaches is answered by address
with its port (the card driver through `memcard::call` and `libmc::VirtualCard`, the text box, the fonts, the
wide strings, the sprite sets); a function nobody answers is logged once (`env.unknown`; the tests check it stays
empty).

Proven on the game's bytes and the disc (TRICKY_ELF, TRICKY_DISC):
- an empty card: states 0, 1, 3, 9, 0x16, 0x1b and the screen leaves with no button pressed; `Career_Start`
  0x163358 is called (+0x3cb0 0). It draws "Checking for / Memory Card (PS2) / in MEMORY CARD slot 1." (the
  language file's strings through the text box) and binds `fe_1`, `fe_2`, `ps2c`, `dvd1` from the sprite set's SSH.
- a card with a save the game's driver wrote (`BASLUS-20326-SET1`, its `icon.sys` and icon): states 0, 1, 3, 5, 6,
  7, 8, 9, 0x16, 0x1b; state 6 copies the block over the career's saved part (`Career` +8) and sets +0x3cb0.
- the screen takes a block only when its +0x169c (career +0x16a4, 1 from `Profile_ResetNewGame` 0x161b40) is set,
  and its CRC is the word at +0x27cc; otherwise it clears 0x32ca34 (no block) or goes to 0x12 (bad CRC).
- the driver checks each save folder's `icon.sys` and icon against the icon it loads (`+0x4c0` + `"/ssx1.ico"`,
  the folder `"data/icon/settings"` 0x391f20 or `"data/icon/replay"` 0x391f08, on the disc as
  `/DATA/ICON/SETTINGS/SSX1.ICO` and `/DATA/ICON/REPLAY/SSX1.ICO`): a folder without them is flagged (+0x19c /
  +0x1a0, the screen's +0x1b8) and the screen says the save is damaged (0x12). So saves must be made through the
  driver; a copied block alone is not read.

The app (`src/startscreen.rs`): with `TRICKY_DISC` and the app opening on the menus, the screen runs first, on the
virtual card `memcard/` next to the program (STANDIN for the card in slot 1). The pad's game bits go to the
device. Its quads and strings are drawn as UI nodes over black (the renderer's clear, inferred); the strings in the
menu font at the scale the screen gives. The boot films (`bootfilms::Boot::held`), their music and the menus wait
until it leaves. When it leaves with a career, the career's saved part takes the block and its audio settings are
applied (state 6: `Mem_Copy`, `Audio_ApplySettings`); otherwise the app keeps `tricky-career.sav` (STANDIN:
`Career_Start` would start a new career, but the app still saves to `tricky-career.sav`, not the card: row E1k2d).

Stand-ins left: the heap only grows (`EAMem_Alloc`); `Object_Delete` 0x23d738 of the driver is not run; the next
module (`cFirstLoad` 0x2455c0) is not made (E1k3). The draws of the screen (the box: `ss::draw_box`, a 1 × 1
textured rect and sprite 0x28) are drawn as the screen asks; how the PS2's renderer turns them into GS
primitives is the host's.

## E1k2d: the career saved to the virtual card (`game/src/cardsave.rs`, `tests/cardsave.rs`, `src/startscreen.rs`)

`CardSave` runs the front end's settings save on the executable's bytes, over the same hosted memory as the start
screen (`starthost::boot`, `starthost::Env`): the career's bytes at `gCareer` 0x32b390, `cMCOverlayManager`
0x1ce490 made with its owner's table (`fe_mcard::SECOND_TABLE`) at +0x428, its card (`MemCardOp_Create`
0x1cee68), then `MemCardOp_StartSave` 0x1ce778 with operation 1 (the options) and `MemCardOp_Update` 0x1ceee0
once a frame with the pad's bits. `Career_SaveToCard` 0x1d2078 (ported in `memcard::career_save_to_card`,
proven from its disassembly): the one-shot flag 0x33efbc set, the profile's audio synced (0x161928), the saved
part's +0x27cc cleared and +0x27d0 = 0x12300003, its CRC (`Mem_Crc16` 0x2ce04c over 0x27d4 bytes) in +0x27cc, the
name `"%s-%s%04d"` 0x391ef8 (game code, `"SET"`, 1) and `MemCardOp_StartWrite` 0x1d1d80 with the part.

Proven on the game's bytes and the disc (TRICKY_ELF, TRICKY_DISC): an empty card goes through states 0, 2, 3, 6,
7 (the slot), 0xd, 0xf, 0x10, 0x11, 0x12, 0x13 (the end) to 1, with the game's own messages ("Checking for Memory
Card (PS2) in MEMORY CARD slot 1.", "Reading Memory Card...", "Saving SSX Tricky Game/Options, please wait."); the
folder and file `BASLUS-20326-SET0001` with `icon.sys` and `ssx1.ico`, the file equal to `Career::save_image`.
Saving again asks to overwrite (9) and deletes the old file (0xe) first. The start screen then reads the save back.

The owner's screen (`cFEStateMCOverlay`, table 0x3b1398) runs without its widgets (STANDIN: its pad read is the
host's buttons, its message the manager's `MemCardUI_SetMessage` text kept as a string, its draws none) until the
front end's card screen is shown (G9y4). The player's answers: accept on states 7, 9 and 0x13
(`CardSave::run_confirmed`, STANDIN). `Profile_SyncAudio` 0x161928 is not run in the host: the app syncs the career
before (`Career::save_image`).

The app: `CareerRes::save` (`src/ui.rs`) syncs the career and calls `startscreen::card_save`, which opens the disc
(`TRICKY_DISC`) and runs the save to its end on `memcard/`; without a disc nothing is saved. `CareerRes::load`
reads `memcard/BASLUS-20326-SET0001/BASLUS-20326-SET0001` straight (STANDIN, for when the start screen does not
run), else the old `tricky-career.sav` once; that file is no longer written.

## E1k2e: the card save's questions shown over frames (`game/src/cardsave.rs`, `game/src/starthost.rs`, `src/startscreen.rs`, `src/ui.rs`)

`CardSave::run_confirmed` (the E1k2d STANDIN that auto-pressed accept in a loop) is removed. `CardSave` now runs
the front end's memory card overlay input and state screen frame by frame:

- **Proven (ported and checked in `fe_mcard.rs` / `tests/fe_mcard.rs`, now hosted in `starthost.rs`):**
  - `CardSave::new` sets up the front end's pad key-event pointers (`gApp+0x734` -> `fe`, `fe+0x74` -> `p1`,
    `fe+0x78` -> `p2`). `CardSave::frame_key(key)` writes the key from `KeyRepeat::update` (`PadDevice_UpdateRepeat`
    0x17a958) to `p1` and ticks `MemCardOp_Update` 0x1ceee0 once.
  - `starthost::Env` answers `cFEStateMCOverlay` vf2 0x290de0 with `fe_mcard::pad_buttons` (and its `FEInput_Is*`
    callees 0x26cde8..0x26ce88): in state 9 (overwrite confirm), Start (`0x0d`) is ignored so only Cross (`0x64`)
    confirms overwrite and Triangle (`0x62`) returns to state 7.
  - `starthost::Env` captures `cFEStateMCOverlay` vf54 0x2917b0 (`fe_mcard::on_state`), `FEMemCard_ShowDialog`
    0x291e00 (button bitmask -> sprite `0x51`/`0x50` and `AMERICAN.LOC` string id), `FEMemCard_ShowPrompt` 0x292638
    (card `+0x1a0` -> `0x15e` or `0xdeb`), and `FEMemCard_LayoutMessage` 0x292e70 (`card +0x1e0` header / `+0x1b0`
    detail) into `CardScreen` (`CardSave::view()`), including the state 7 slot list, state 9 overwrite dialog,
    saving progress messages/prompts, and state 19 (`0x13`) save-complete dialog (`0x1bf`).
  - Verified on `SLUS_203.26` and `SSX Tricky (USA).iso` in `tests/cardsave.rs`: first save reaches state 7 (`Slots`),
    accepts via Cross (`0x64`), reaches state 0x13 (`Dialog`, 1 button), confirms to `DONE`; second save reaches
    state 9 (`Dialog`, 2 buttons), ignores Start (`0x0d`), cancels back to state 7 on Triangle (`0x62`), then
    overwrites on Cross (`0x64`) with `env.unknown` empty.
- **App (`src/startscreen.rs`, `src/ui.rs`):** `CareerRes::save` queues a save request (`request_card_save`);
  `CardSaveOverlay` (`run_card_save`, running before `ui::menus`) starts `CardSave` when not in start screen, boot
  films, or active riding, steps one frame per `GameTick` from the pad/keyboard, blocks `ui::menus` while active,
  and renders `CardScreen` with `SfnText` until `DONE`/`FAILED`. The 2D Bevy UI layout for the overlay panel
  stands in for the 3D front-end widget renderer (`cFEStateMCOverlay` builder 0x28f3e0) until `cFE3D` draws widgets.

## E1k4: front end music under a video screen (`game/src/musichost.rs`, `src/panned.rs`, `src/pathmusic.rs`)

Proven from `SLUS_203.26` (already ported and checked in `rendertail.rs`, `videoman.rs`, `fe_video.rs`, `fe_sound.rs`,
`audio_final_check.rs`, `audio_sfx_check.rs`, `fe_manager.rs`):

- **`cPS2VideoPlayer` (`0x2ba098`, `0x2ba190`, `0x2ba560`, `0x2ba810`, `0x2ba998`) and `cVideoStreamMan`
  (`0x1ff6f0..0x200300`) do NOT touch the front end's menu music.** `cPS2VideoPlayer` only opens/closes its own
  `.MPC` audio stream (`SND_StreamOpenEx` / `SND_StreamClose`); `cVideoStreamMan` plays silent `.SSS` textures.
- **The front end's video screen (`cFE3DStateVideo`) pauses and resumes all game audio around playback through
  `cFE3DSound` (`fe+0xa4`, vtable `0x3ad9d8`):**
  - `cFE3DStateVideo::Activate` `0x2ab9f8` calls `cFE3DSound::vf32` (`+0x108` = `0x270af8`) → `0x21e4f0`
    (`Audio_ResumeAfterSpeech` in `symbols.txt`, though it actually pauses): calls `SpeechSys_ClearEvent(audio, 0)`
    `0x228d10` and tail-calls `Audio_PauseAll` `0x2153f8` (`BankMonitor_PauseAll` `0x20bfe8`, `MusicSys_PauseSong`
    `0x225240`, `StreamSys_FreezeAll` `0x229e00`).
  - `cFE3DStateVideo::Deactivate` `0x2aba30` clears `fe+0xf4` and calls `cFE3DSound::vf33` (`+0x110` = `0x270b08`)
    → `0x21e520` (tail-calls `Audio_UnpauseAll` `0x215488`: `StreamSys_UnfreezeAll` `0x229e68`, `Audio_ResumeSong`
    `0x225260`, `BankMonitor_UnpauseAll` `0x20c040`).
  - On first boot, `cFE3D::vf4` `0x2637a0` pushes `eabig.mpc` → `ssxintro.mpc` ahead of `cFE3DStateTitle`, so the
    title screen's menu music does not start until the boot films finish; when a video screen is pushed later (e.g.
    the attract film after `0xe11` idle frames on the title), `Activate`/`Deactivate` pause and resume the playing
    song right where it was.
- **App (`src/panned.rs`, `src/pathmusic.rs`, `game/src/musichost.rs`):** `panned::pause_all` now runs
  `Audio_PauseAll`/`Audio_UnpauseAll` when `films.showing() || movie.is_playing()` as well as when paused;
  `MusicHost::pause_song` (`0x225240`) and `MusicHost::resume_song` (`0x225260`) drive `pm.engine`'s pause state
  (`tests/musichost.rs`), and the `STANDIN` in `src/pathmusic.rs` is removed.

## E1k3: the first loading screen in the app (`game/src/loadscreen.rs`, `src/startscreen.rs`)

Proven from `SLUS_203.26` (`cFirstLoad` vtable `0x3a52d8`, ported and checked in `game/src/loadscreen.rs` /
`tests/loadscreen.rs`):

- `cFirstLoad::cFirstLoad` `0x2455c0` sets both fade colours (`+0x94`, `+0xa4`) to opaque black (`[1.0, 0, 0, 0]`
  in PS2 `[a, r, g, b]` layout) and `+0x40c = -1`.
- `cFlakeSpinnerLoad::vf1` `0x243ea0` / `vf2` `0x243f00` + `cFirstLoad::StartAssetLoad` `0x245680` /
  `PollAssetLoad` `0x2456b8` load `data/textures/hud.ssh` (`map4`), `data/fonts/title.sfn`, `data/fonts/menu.sfn`,
  and `data/textures/splash.ssh` (`0x3a4ca8`, shape `spla` `0x3a4cc8` -> `+0x40c`).
- `cFirstLoad::DrawBackground` `0x245760` draws `splash.ssh` full-screen (`640 × 480`) in white;
  `cFirstLoad::DrawOverlay` `0x245838` is empty (`jr ra; nop`).
- `cFlakeSpinnerLoad::vf6` `0x244b20` draws `LOC(0x175)` (`"LOADING..."`) at `(28.0, 430.0)` with
  `PRINTF_SHADOWED_A` `0x19d568` at step 4, then a full-screen fade rect at `+0x8c` alpha (`-1/60` per tick over 60
  frames on entry; `+1/30` per tick over 30 frames on exit via `vf3` `0x244490`).
- **Host & app:** `loadscreen::FirstLoadHost` runs the ported `cFirstLoad` / `cFlakeSpinnerLoad` functions on `Mem`
  and emits `FirstLoadFrame`. `FirstLoadOverlay` in `src/startscreen.rs` starts when `StartScreen` leaves (keeping
  `boot.held = true`), displays `DATA/TEXTURES/SPLASH.SSH` + `LOC(0x175)` + the fade overlay over frames, and calls
  `boot.release(first_start)` once `vf3` finishes fading to black, putting the startup sequence in the exact PS2
  order: `cStartScreenSingle` → `cFirstLoad` → boot films (`eabig.mpc`, `ssxintro.mpc`) → Title.

## E1k2c: the app's stage 1 after the start screen (`game/src/starthost.rs`, `tests/stage_one.rs`)

`StartHost` now takes its modules from `cApplication` vf3 0x17bbd8 (`app::next_module`) as `App_MainLoop` 0x17c6e8
does: at stage 0 (`gApp` +0x73c) it makes the start screen (`StartScreenSingle_Create` 0x184318) and sets stage 1;
when the screen agrees to leave (+0x18), stage 1 runs: `App_OpenBigFiles` 0x17bdf8 (`game_helpers::open_big_files`)
and `cFE3D::cFE3D` 0x263280 with 1 (`fe_manager::fe_ctor`, 0x130 bytes), stage 3 next. What the two reach is answered
with its port: `BigFile_ClearTable` 0x23be28, `Course_OpenModelsBig` 0x186268's table, the front end's lists
(`List_Init` 0x2abfb0), the lesson's animation block (`AnimData_Init` 0x158d18 on 0x3211a8, 0x7d3e8 bytes),
`Career_CountProfiles` 0x164288 on the hosted career.

Proven on the game's bytes and the disc (TRICKY_ELF, TRICKY_DISC), over an empty card: the start screen runs and
leaves with **no archive mounted** (everything it loads is loose on the disc: the font, `fe_1.ssh`'s set, the card
icons, the strings); stage 1 then mounts the seven archives the disc has into the app's words (+0x4c speech, +0x44
audio, +0x38, +0x3c, +0x34, +0x40 the character archives, +0x48 music); the front end has its table (0x3a90c0) and the
career's +0x3260 is 1 (first start), so the front end's start (`cFE3D` vf4 0x2637a0) plays the boot films. Every call
is answered.

The app: the start screen's files are the disc's with no archive mounted (`startscreen::disc(false)`); when it
leaves, `Boot::release` lets the films go on when the hosted career says first start (and drops them otherwise).
STANDIN: the file system (`FileSys_Exists` 0x2c7e38, `FileSys_MountBig` 0x2c8f50, its queue) is `tricky_data::big::Files`
through `starthost::HostFiles`, an archive's handle its number in the mount order; the start screen is not destroyed
before stage 1 (the heap only grows); the front end made here is not run (the app's menus stand for it).

## E1k2g2a/b: the static constructors and the front end's course (`game/src/crt.rs`, `game/src/courseload.rs`, `tests/fe_start.rs`)

Proven (disassembly of `SLUS_203.26`):
- `Game_Main` 0x1820b0 runs `__main` 0x2f44c0 first: once (flag 0x406b80, set before), `__do_global_ctors`
  0x2f4410. Its list is at 0x348698: the count first (0x89: 137 constructors; −1 would mean "up to the first 0"),
  run from the last (`StaticInit_VideoPlayer` 0x2bac00) to the first (`StaticInit_SpinControl` 0x102e00). The
  start host skipped them all before; it now runs `__main` before `App_Run`.
- The world `gWorld` 0x346488 is made by one of them, `StaticInit_World` 0x260ea8: seven 16-byte vectors at
  0x3d2d88..0x3d2de8 set ((1, 0.9645, 0), (1, 0.4746, 0), (1, 0.0758, 0.002), (0, 0, 0.5), (0, 0, 1),
  (0.5, 0, 0.5), (1, 0, 1); the words 0x3f76e979, 0x3ef2fec5, 0x3d9b3d08, 0x3b03126f), then
  `cCourseResolve::cCourseResolve` 0x25ece8 on it (its table 0x388350 at +0x10). `cCourseResolve_PS2`'s constructor
  0x2555a8 is the common one (0x2521e8), its own table 0x3a7638, then `vf1` 0x252278 again.
- `Course_LoadRenderData` 0x25edf0 (w, course; −1 the front end), in its order: the visible list cleared, +0xac8
  0 and +0x2c8..+0xac4 −1; the specular textures (`data/textures/specmap.ssh`, the table 0x346f60: per course row
  two 12-byte entries "<4 letters>s" / "<4 letters>e" and a word, the row from the course by a jump table: 0..8 as
  they are, Tokyo 9 → 11 (the front end's "fends"/"fende"), 10 → 9, 11 → 10, the front end 12 → 11) given to the
  renderer's +0x150, else the loader's +0x8c / +0x90, kept at the renderer's +0x644 / +0x648; the names
  `|data/models/<name><ext>` ("ssxfe" for the front end; `.sop` instead of `.aip` in modes 3 and 5; the lightmaps'
  `<name>_L`, a name of 7 letters or more cut to 6); the patch cache with 1 record (front end) or 0x50 (courses 1,
  6, 7, 8, 10) or 0x28; the `.ltg` and `.pbd` loaded and resolved (the world's virtual +0x28 = `Resolve`
  0x252350), the `.ssf` (0x25f598), the models' DMA when the resolve gave 0 (0x255df0), the remaps (0x2606f8 /
  0x260898), the sky (layers reset, then the course's skies past the front end), the light manager's +0x18 and
  +0x28 (`cPS2LightMan`'s do nothing); then the AI paths and the world's sound past the front end, or for the front
  end the flags 0x102 and 2 on every object's +0xe8 (both halves); last the UV scrollers' registry (0x149a88).

In the start host (`tests/fe_start.rs`, on the game's bytes and the disc): the world (+0x10 0x388350) and the sky
are made by their static constructors; the light manager by `PS2LightMan_Create` 0x1db9f0; `Course_LoadRenderData`
runs for the front end: `specmap.ssh`, `|data/models/ssxfe.ltg` and `.pbd` loaded, the specular textures set, the
patch cache's one record. Row E1k2g2c answers the static constructors that have ports: the 40 header-vector and 4
wide ones (`statics.rs`), 16 colour and table set-ups, `StaticInit_VideoPlayer` 0x2bac00 (its frame table's
registration `__register_frame_info_table` 0x2f86d8 is nothing to the host). Proven from the disassembly and checked
byte for byte in the runner (`tests/statics.rs`): 66 more only store constants (`statics::BLOCK_INITS`), built of the
header's vectors, a colour record (-1, 1, 1, 0, 0, 1, 1), the path headers' axes ((0, 0, 0.5) (0, 0, 1) (0.5, 0, 0.5)
(1, 0, 1)), the sphere trees' cube corners (0x3439d0) and single words (the lists' and pools' constructors 0x17d2e0,
0x19b0d0, 0x23d148 are only stores); `StaticInit_GroundMotion` 0x10af18 also divides 0x31d304 by 30 into 0x31d308;
`StaticInit_PS2FogVolume` 0x1cad38 stores nothing. Row E1k2g2c2 answers the last 6, which also construct objects
(`statics::OBJECT_INITS`; proven from the disassembly, checked byte for byte on the game's whole image in the runner,
`tests/statics.rs`): `StaticInit_CheatCodes` 0x26d260 (the widgets' event record 0x347e10: +0 0, +0x3c 1, the byte
+0x34 0, +0x38 1, +0x40 / +0x48 / +0x4c 0, `FE3DPlayer_ClearPick` 0x265bb8), `StaticInit_Camera2` 0x178e40 (the eight
`CamAnimation` tables at 0x3366a0) and `StaticInit_Cam` 0x177c60 (`BxCamera_Init` 0x173820 on 0x3368b0 / 0x335730; its
`CamScript_Stop` 0x175eb8 on the memory, `camscript::stop_mem`), `StaticInit_RaceScene` 0x169d58
(`PreRaceSel_BuildSceneIndex` 0x168360 on 0x32ecf0: the selection cleared, the scene index 0x3cc028 built from the
ids 0x37ab50, rows 0x37b260 and counts 0x37b2d8; `RaceScene_Construct` 0x169640 on 0x32edc0), `StaticInit_Career`
0x167180 (`Career_Construct` 0x161730 on 0x32b390: `Career_InitStaticTables` 0x169e38 twice, the second through
`Circuit_Construct` 0x16bb70; the tables 0x3cd0e0 / 0x3cd620 written while 0x335258 is set), `StaticInit_AnimLayer`
0x15a990 (`AnimData_Construct` 0x158c38 on 0x3211a8: its archive `cAsyncBigFile::cAsyncBigFile` 0x23bd10, whose first
makes the archives' lock, `RecMutex_Create` 0x2cf468 on the kernel's `CreateSema` 0x3067e0, whose ids the host hands
out in order; the archive's vf1 / vf2 do nothing). Row E1k2g2d hosts the world's resolve (`Resolve` 0x252350 and every step it
reaches, `course_resolve::answer`; see files.md): the front end's grid and data are resolved in place. Row E1k2g2e
hosts the `.ssf` (`sphload.rs`): `Course_LoadSphereTrees` 0x25f598 on its 0xb0-byte frame, `SphereTree::SphereTree`
0x239ba8, `SphTree_Load` 0x239340 on its 0x50-byte frame, the trees' cache made and destroyed on the loader's frame
(`rendertail`'s 0x238af0 / 0x23b520). Proven (read from the code, checked byte for byte on all 12 courses in
`tests/sphload_game.rs`): every object first gets `gCourse_DefaultPhys` 0x3d2d70 (1000.0, 0.5, flags 0x30000, −1,
halfwords +0x12 / +0x14 −1) at +0xec and its flags at +0xe8, then, when the `.ssf` is there (+4 0x1500, +0x3c the
objects' count; else freed), its own record from the file's +0x38 table (bit 0x2000 of the flags' top half sets 0x10
in the object's +0xc0 +0x10); the spline segments get +0x18 / +0x24 from the +0x48 pairs; the sphere trees ("SphereTrees"
blocks, 0x150 bytes each, `bxSphereTree`'s table 0x3a4018 over `SphereTree`'s 0x3a40b8) and the poly models ("Poly
Models" blocks, 0x14 bytes each) are made on the game's heap and kept at w+0x18 / +0x1c and w+0x20 / +0x24. Not
proven: the constructor's own 0x10-byte frame (where it builds the (0, 0, 0, 1) it stores at +0x90) is not written
by the port; the game reads the halfword at 4 when `File_Load` gives 0 for a file that exists (the port treats it as
a wrong file). Row E1k2g2f hosts the rest of the world's load (`texremap.rs`): the models' DMA when the resolve gave 0
(`CourseDma_TryResolveModels` 0x255df0, `course_dma`), `World_LoadTextures` 0x2609d0 (frame 0x90: each shape of the
`.ssh` handed to the renderer, +0x154 with "wrld" 0x3a7d48 and 0, the answers in a "texidmap" 0x3a7d38 table filled
first with 0xdeadc0ed), `Course_RemapTextures` 0x2606f8 (frame 0x60: the materials' four halfword numbers, their
+0x44 lists and the patches' numbers of kind 1, 3 bits each in +0x1ac, made the renderer's) and
`Course_RemapLightmapTextures` 0x260898 (frame 0x80: the patches' numbers of kind 5, or −1 without the file).
Proven (read from the code, checked byte for byte on all 12 courses with the lightmaps there and not, in
`tests/texremap_game.rs`); the halfword numbers take the low half of the table's word. Not proven: when the `.ssh`
is not there `Course_RemapTextures` still reads its frame's first word as the table (whatever the stack held) and
frees it when not 0; the port does the same on the host's stack.

## E1k2g2g: the start script (`game/src/trigscript.rs`, `tests/trigscript_game.rs`, `tests/fe_start.rs`)

The front end's world script (`World_RunScript` 0x13bad8 on its `.ssf` function, from the front end's vf1) runs on
the game's memory in the start host (`trigscript::answer` before the host's own calls). `World_FindScript` 0x260dd8
(the `.ssf`'s functions, 0x18 bytes at +0x30, count +0x2c, `stricmp` on +8), `World_DeleteScriptObject` 0x13bbc0
(the first thread of list 3, type 0x3e9, on the same record, vf0 with 3), the thread (`cScriptNode`, 0xf0 bytes
of 0xdeadc0de from the block pool 0x345e48, its constructors 0x13b978 by name / 0x13b8c0 effect on an object /
0x13bc78 by number; 0x13b978 leaves +0xe4 as the block was), `TriggerScript_Run` 0x13be78 (= `cScriptNode::Update`
0x13bd38: the wait at +0x40 counted down by 0.016666668, ops run until 0 waits or −1 stops, the thread deleted
after) and `TriggerScript_ExecOp` 0x13bfd0 (27 ops by the jump table at 0x36b630: 0 controller, 1 camera node,
2 effect, 3/9 the controller's vf +0xc4, 4 wait, 5 tests, 6 points, 7 an effect's thread on an object, 8 sound,
10/11 the controller's vf +0xb4 / +0xbc, 0xd reset, 0xe..0x12 pickups and boosts, 0x15/0x1a a function's thread,
0x17 camera shake, 0x18 teleport, 0x19 rail). Of the controllers (`TriggerScript_Op0_SpawnController` 0x13c5d0)
and effects (`TriggerOp_SpawnEffect` 0x13d130) only what the front end's script makes is ported: the texture flips
(type 0xb: `cTexFlipNode` 0x142e90, `cTexFlip` 0x142ac8, `TexFlip_Init` 0x142af0, `TexFlip_SetFrame` 0x142c78) and
the particle emitters (type 0: `cEmitterNode` 0x147cf8, `ParticleSys_Create` 0x1d8490 through `emitter::create`);
every other constructor and the rider's, sound's and camera's calls go to the host by address. Proven: read from
the code and checked byte for byte against the game in the function runner on the start host's own memory (the
script makes 57 effect threads: 45 texture flips on list 3 and 12 emitters on list 4, all threads done and
deleted). Not proven: op 5's rider-distance test (VU0 `vadday`/`vmaddaz`/`vmaddw` then `vsqrt`, x²+y²+z²+w² of the
rider's +0x150) is ported with the FPU's rounding; `TexFlip_Init` writes its three 0xffff halfwords at +0x36 for
every mesh, not at the mesh's copy (kept as the game does). Not hosted yet (the first call left unanswered): the fog
`cFogObjMan::cFogObjMan` 0x1c9b20 (E1k2g3).

## E1k2g3: vf1's steps 6 and 7 (`game/src/starthost.rs`, `game/src/boarder_obj.rs`, `tests/boarder_obj_game.rs`)

The front end's vf1 after the start script, on the game's memory in the start host: the fog (`cFogObjMan` 0x1c9b20,
`fog::manager_construct`), the sprites' dummy textures, the riders' two `cMemoryBigFile`s (0x23c9d0, its dtor
0x23ca08, vf1 0x23ca70, vf2 0x23caa0), the async archive and the rider loader (`AsyncBdrLoad_Init` 0x201b50,
`AsyncBdrLoad_SetMode` 0x201788, `AsyncBdrLoad_SetManagers` 0x201c10), the 12 characters (`FE3DCharacter_Init`
0x265ed8 through `fe_scene::character_init`, the choice restored `FE3DCharSel_RestoreChoice` 0x267b18 on
`fe_character::Look`) and the camera (`cFE3DCameraCombined::cFE3DCameraCombined` 0x26b3f8, `fe_scene::combined_ctor`). What these reach and are now answered on the game's bytes:

- the career: `Career_InitNewGame` 0x1617a0 (the riders' relation table `gRelTable` 0x3352b4 made once: 0x900 bytes
  of 0xdeadc0de from the heap, then `RelTable_Init` 0x167208 = `rivals::rel_table_init`, 12×12 entries of tolerance,
  attitude, cap, relation; the new profile with the random streams 0x345e58/0x345e70 and the language gApp+0x58),
  `Career_AssignPlayerRider` 0x1635b8, the profile's sound settings 0x161928 / 0x161a98 (through the sound object's
  calls, which the host answers as no sound system: volumes 0, sets dropped);
- the rider object: `cBoarder::cBoarder` 0x116828 (`boarder_obj::construct`: the ease records 0x122f10/0x1230e0,
  the broad phase proxy, the skin, the animation controller, the outfit list, the air prediction, `Score_Init`
  0x1553a8 with `Score_Reset` 0x155a20 and `Score_BankPoints` 0x155aa8 on `score::Score` in memory, the body's
  skeleton) and its skin memory (`Boarder_InitSkinMem` 0x116a88); `AnimIds_Init` 0x15aec0, `MdfMemBank_Init`
  0x203e98, the outfit's load (`BdrLoad_LoadRider` 0x2010c8) and `cBdrLoad::~cBdrLoad` 0x202478;
- the camera's shot: `CamAnimFrame_Create` 0x1482c0, `AnimFrame_Clear` 0x1cb150, the course's camera animation by
  hash (0x255150), and `cCameraNode::EvalFrame` 0x148550 (named here: the last virtual of `cCameraNode`'s table
  0x36c6b0, +0x64; `lwc1 f12,0x14(a0)` then a jump to `cCamAnimFrame::vf1` 0x1cb768 with a0 + 0x1c, so
  `cAnimFrame::vf1` 0x1cb300 on the node's frame at its time);
- the block pool's `MemPool_Alloc` 0x23d3b0 and `strncmp` 0x2fd478.

Proven: `RelTable_Init` against the game in the function runner over random bytes (`tests/rivals.rs`);
`cBoarder::cBoarder` and `Boarder_InitSkinMem` byte for byte against the game in the function runner on the start
host's memory at their first call (`tests/boarder_obj_game.rs`); `tests/fe_start.rs` checks the archives, the 12
characters, the camera and the relation table. Not checked against the game: `Career_InitNewGame` with a sound
system (the host has none; E1k2g3b). The start screen's freed block is taken again by the relation table, so
`tests/stage_one.rs` no longer finds the module's table there. Row E1k2g3a: the camera and the characters' group
put on the front end's drawn list (fe+0x80: `List_PushBack` 0x2ac140; its head at +8, its tail node at +0x10 with
the last at +0x14), the group's rotation added (`FE3D_AddWidget` 0x2abc68) and `cFE3DThing` vf3 0x2accf8 / vf4
0x2accf0 (+0x10 / +0x14 set), all on existing ports (`fe_helpers::push_back`, `fe_wbar::add_widget`,
`fe_wgroup::thing_set`). Not hosted yet (the first call left unanswered): the screens' models (0x269a70, E1k2g4).

## E1k2g4: vf1's steps 8 to 10 (`game/src/starthost.rs`, `tests/fe_start.rs`, `tests/texflip_node.rs`)

The rest of the front end's vf1 on the game's memory in the start host, every call answered: the screens', the
platforms' and the medals' models bound to the course's instances (`FE3DGeometry_BindInstance` 0x269a70 through the
instance hash `course_lookup::find` 0x2550c8, `FE3DGeometry_GetPos` 0x269ad0, `cFE3DGeometry::~cFE3DGeometry`
0x26cc40, `FE3DNode_RefreshModel` 0x269be8), the 10 movie screens pushed on the drawn list, the scene's sound
(`cFE3DSound::cFE3DSound` 0x2702e0 and its vf34 0x270b18), and the title screen (`cFE3DStateTitle::cFE3DStateTitle`
0x293390, its vf11 0x293528 builds it: the menu `cFE3DMenu::cFE3DMenu` 0x26d3b8, its texts 0x2b1138, the help bar
`FE3D_BuildButtonBar` 0x2719c0 and the layout 0x2742e8) shown through its +0x60. All of these and the widgets',
menus', lists' and entries' virtuals they reach were already ported (`fe_helpers`, `fe_menu`, `fe_wlist`,
`fe_wentry`, `fe_widget`, `fe_wgroup`, `fe_builders`, `fe_title`, `fe_sound`, `fe3dstate`) and are now answered by
the start host; the list helpers 0x2abec0..0x2ac3b0 too.

New here: `cTexFlipNode::OnMessage` 0x1433d8 on memory (`trigscript::tex_flip_node_on_message`; `texanim.rs` has it
on its own structs): each model refreshed (`FE3DNode_RefreshModel` 0x269be8: kind 2 for the screens and medals, 4
for Marty's screen) sends its instance's controller, a flip node, that message. Proven against the game in the function runner, kinds 1 to 4 over random nodes (`tests/texflip_node.rs`).
The front end's ports hand the float the game passes in f12 on as a third word (`fe_scene::thing_set_param`), so the
host reads it from there. `cListFE3DOffsetOp` vf1 0x2699e8 (the item's virtual +0x70 with the op's vector, 0) is
ported in `fe_wgroup::offset_op_apply`, and every list operation's destructor (`fe_menu::OPERATOR_DTORS`) answered by
`fe_menu::operator_dtor`.

Before the menu's constructor was hosted the start host saw calls to 0 and 2: virtual calls through the menu's
arrows (+0x148) still 0xdeadc0de, from the heap's fill. With the constructor answered they are gone. Still a
stand-in: the front end's music (`Audio_StartFrontendMusic` 0x20f430) dropped with the rest of the sound system
(E1k2g3b). `tests/fe_start.rs` checks the movie screens on the drawn list, the scene's sound, the title screen as
the first screen (0x3471fc), the app's step 10 and that no call is left unanswered.

## E1k2g4a: vf1's steps 8 to 10 checked against the game (`tests/fe_title_game.rs`, `tests/game_check/`)

`tests/game_check/mod.rs` (shared by such tests): the start host run to the first call of a function, then that
function by the game in the function runner (its callees allowed; `quiet` ones answered 0, as the host's stand-ins
do) and by our port through the start host on a copy of the memory, every word below the runner's stack compared,
and no call of ours left unanswered. Debugging aids: `TRICKY_DISCOVER=1` lists the callees still to allow,
`TRICKY_WATCH=addr,..` prints which of the game's calls first sees a watched word change, `TRICKY_DUMP=1` dumps the
words around the first difference. Checked so: the scene's sound (`cFE3DSound::cFE3DSound` 0x2702e0, with
`Audio_LoadFEConfig` 0x20f160 and `Audio_StartFrontendMusic` 0x20f430 quiet, E1k2g3b), the title screen's
constructor (0x293390) and its build (vf11 0x293528, 66 callees run by the game).

Found and fixed: the start host handed `cFE3DState` vf22 0x2758c0 the screen itself as the screen going (the port
takes the two screens, the game's a1 and a2, and not `this`), so the title menu's chosen item never got its colour
tween started (`cFE3DWidget` vf7 0x2ad2c0, not answered either). The widgets' remaining virtuals in `fe_widget`
(tweens, colour sets, flags, events, destructors) are now answered by the host. `Loc_GetString` 0x2c5160 and
`Loc_MapId` 0x2c50b0 run on the game's memory (`game_helpers::loc_get_string`, on the strings file
`Loc_LoadForRegion` 0x17c150 loaded at gApp+0x50) instead of a copy of each string made in the heap: the texts now
point into the strings file as in the game. Checked against the game for every id 0..0x1200 and a few past the ends.
`tests/fe_start.rs` also runs vf1 in the career's mode 16: the fade in (`FE3DTransition_Start` 0x1ff648; 0 in, 1 s
held, 0.5 s out) started on gApp+0x72c.

## E1k2h2: the front end's frame in the start host (`game/src/starthost.rs`, `tests/fe_start.rs`)

Proven: after vf1 and vf4, `cFE3D` vf5 0x265398 (`fe_manager::update`) run frame by frame on the game's memory with
no input plays the EA logo (eabig.mpc) and the intro (ssxintro.mpc) through their `cFE3DStateVideo` screens, then
pops to the title (`cFE3DStateTitle`, table 0x3b3350); after 0xe11 idle frames the title pushes the attract film
(name at 0x3a8d48), and the title is back on top when it ends. Every call the frame makes is answered by our ports
(`tests/fe_start.rs` `the_front_ends_frame_plays_the_boot_films_then_the_title`).

New ports, checked against the game in the function runner: `cTexFlipNode::Update` 0x1430b8
(`trigscript::tex_flip_node_update`, `tests/texflip_node.rs`, every mode, direction and random flag) and
`cCameraNode::Update` 0x1484c8 (`camera_misc::node_update`, `tests/camera_misc.rs`). Ghidra had no function at
0x1484c8 (it is the node's table entry +0x18); it was read from the disassembly, and its name is in
`ghidra/symbols.txt` (create the function at 0x1484c8 before applying). Fixed on the way: `cCheatCodes::Update`
0x26cf60 calls `FE_RumblePad` 0x26d1f0 on every frame with input (the rumble function checks the player's +0x48
itself), not only when a rumble was due.

Stand-ins left (each `STANDIN:` in `starthost.rs`):
- `cPS2VideoPlayer` vf1 0x2ba560: the film is not decoded here; its path is kept in `Env::films` and the player
  marked finished, for the app to play (row E1k2h3).
- `InputRecorder_Playback` 0x17a740 answers no queued frame; the pad is the host's (`StartHost::frame`), row
  E1k2h2a.
- `Audio_ResumeSong` 0x225260, `Music_SetFEEvent0`..`5` 0x225a90..0x225be8 and `Speech_PlayFELine` 0x22e5a8 do
  nothing while the start host's sound system is a stand-in (row E1k2g3b).

## E1h: `cGame::Init` (`game/src/game_main.rs`, `tests/game_init.rs`)

`cGame::Init` (0x17e148) sets the race up.
- **Progress.** The app keeps the game at +0x730 and counts its progress at +8, from 0 to 10. The load screen reads
  that count.
- **Before the objects.** It resets the world and sets each pad's vibration from the career's settings (+0x1678,
  +0x167c). It seeds the game's generator from the career's +0x2b04, then sets up the pool, the world's lists and
  the lesson.
- **The objects,** in the game's order:
  - the replay node (+0x14) and the race (+0x1c): the race gets its own table and eleven part tables, and three
    lists;
  - a node (+0x18), then the riders (+0x40; none in mode 6): they are given the career's list and how many of its
    entries are in use;
  - the world (+0x24), the tricks (+0x30) and the course (+0x10, found by number in the course table);
  - the courses (+0x28): this course's record (+0x2c, the index kept from 0 to 12) gives the fog colour (/255, at
    +0x5c);
  - the HUD's fades, the overlays, the snow, the speech, the lesson helper (mode 6), three more objects, the
    controllers, the shadows and the race menu (+0x2a0).
- **The attract flag** (+0x74) is set when an effects random draw falls under the course's chance (+0x54). It is
  only drawn outside modes 2 and 4, with fewer than two players and fewer than three AI.
- **The snow's rate** is 0.05 plus 0.15 of a draw, kept at +0x78. Its drift is a draw plus 5, and 7 less a draw.
- **The end.** The two fonts are sized (1.3 by 1.4, 1.4 by 1.8), and the second is the pause menu's. Then the
  course's archive and world are opened, the music is picked by the course's name upper-cased, the HUD option and
  viewport mode are set again, the brightness likewise, the archives closed, and the game restarted.

The test runs 3,000 cases.
- **Run for real:** the checked course table look-ups, the archive's open and close, the effects loader and the
  restart.
- **Stand-ins that act:** the fill stand-in really fills; the node constructor leaves the race its player and AI
  counts; the courses' constructor fills its records; `strcpy` copies a short string.
- **The race's table** is the game's (0x364738); its two virtuals are stood in for.
- **The progress count** at app+8 is logged with every call, so each step shows.

Of the 51 mutants, 50 are caught. The survivor is the fill skipped when an allocation fails. The test's allocator
never fails: a failed one would write the tables at address 0 on both sides. Two gaps were first missed: the
progress steps, and the pads' settings (any nonzero is on). A third, the attract draw landing exactly on the chance,
is now covered by draws of exactly 0, 0.25 and 0.5.

## Names from F1c batch 20 (proven)

- The vsync thread (settles the batch 18 gap 0x1825e8): `App_OnVSync` 0x1825d0 (the interrupt handler:
  `iSignalSema` on gApp+0x28's +0x4024), `App_VSyncThread` 0x1825e8 (`WaitSema` on the same, then `App_VSyncTick`,
  forever). Both made with `create_function`.
- `cGame::vf2` 0x180df0 (the vtable 0x386980 slot at +0x1c; `game_main.rs` calls it the leave): +0xc = 0, return 1.
- `SpriteSet_DrawScaled` 0x1843e0 (`Sprite_DrawAnchored` with w, h scaled by the set's +4 and +8),
  `Color_SetRGBFromVec` 0x184528, `Color_SetRGBCopy1` 0x184580 (a copy of `Color_SetRGB`). `TextBox_DrawLines`
  0x195a48.
- Not settled: 0x1843a8 (resets the record at 0x3cdd28), 0x184578 (empty), 0x1858c0 / 0x186a00 (static
  initialisers), 0x11f488, 0x257dc0.

## E1i: the game's and the app's small helpers (`game/src/game_helpers.rs`, `tests/game_helpers.rs`)

- **Pause tests.** `cGame::IsPaused` is true for any of: the game's own flag (+0x48), the pause menu, the lesson
  (when there are riders) or the speech. `Game_IsMenuOrOverlayActive` is the same without the lesson.
- **Setters.** `Game_SetHudOption`, `Game_SetViewportMode` and `Render_SetBrightness` keep their value in the career
  (+0x16b0, +0x1688, +0x16b4) and set the settings-changed flag (+0x3258) only when it changes.
  - The viewport mode also sets +0x29c to the other mode and lays the views out.
  - The brightness reads the display's colour, sets the renderer's +0x67c to the value + 0.5 (kept from 0 to 2,
    as in E1f2's state 6), and sets the colour again. It compares as floats, so -0 and +0 are the same.
- **The race restart and the camera reset** share a start: the race's restart call, each camera reset, the camera
  script stopped and reset, the riders restarted. They also share an end: the replay, the speech, the sound and the
  pads' latch.
  - The restart calls the race's +0x80; in mode 7 it takes the career's course record (+0x2b08 its +0x10).
  - The camera reset calls the lesson helper and the race's +0x88.
- **Views.** `Game_RestoreViews` sets as many views as cameras; `Game_UseSingleView` sets one. Both lay the views
  out.
- **The app.**
  - `App_SetMode` keeps the module pending and enters it.
  - `Loc_LoadForRegion` makes the strings' buffer and loads region 0's or region 1's strings file.
  - `App_OpenBigFiles` opens the seven archives (three only when their file is there) with the quiet flag at
    0x3bb978 cleared. It then fills the course table and writes the build string.
- **0x182170** is the interrupt wrapper. It keeps every float register over the handler's call and ends with `ei`,
  which the runner does not run, so it is ported but not checked.
- **`cPS2Device`** (the pads, on structs in `controls.rs`) stays with the input rows.

The test runs 1,000 cases of each of the 15 functions. `Loc_Load` and the course table's fill run for real. The
course table's `sprintf` is logged with three arguments and the build string's with four. The archive stand-in logs
the quiet flag.

Of the 52 mutants, 51 are caught. The survivor is equivalent: the brightness compared as plain floats, where -0 and
+0 are equal too. Two were first missed: the speech test's answer of 2, and the quiet flag.

## Names from F1c batch 30 (proven)

- `Gfx_ResetVif1IrqCounts` 0x1c0990: zeroes the three pairs +0xc / +0x10 of the VIF1 interrupt record 0x33d7b0
  (from `Gfx_StartVif1Irq` 0x1c0920; `Gfx_Vif1Interrupt` 0x1c0c70 counts +0xc and writes VIF1_FBRST = 8 when
  VIF1_STAT & 0x400). `Gfx_UpdateVif1Irq` 0x1c09c8: empty, called each frame by `cPS2GraphicsMan` vf15 0x1dd4f0
  (at 0x1dd5a4) with 0x33d7b0.

## Names from F1c batch 32 (proven)

Empty functions, named by where they are called (the verbs are inferred):
- `App_PreInit` 0x17bdf0: the first call of `cApplication` vf1 0x17ba50.
- `Loc_OnRegionLoaded` 0x17c1d0: the last call of `Loc_LoadForRegion`, given the app's strings (+0x50).
- `StartScreen_OnClose` 0x1843a0: in `cStartScreen` vf2 0x182ed0, after `Career_DefaultPlayerName`.

Also: `AnimData_LoadFileList4` 0x159140 = `AnimData_LoadFileList(this, 4, arg)`, called by `AnimData_OpenBig` when
its mode is 0.

Left open: the MockupEditor's empty item callbacks 0x1d41c8 (button 0x40 on the current item, args +0x109c,
+0x10a0, item), 0x1d4d08 (button 0x10, every item), 0x1d41d0 / 0x1d4d78 (button 0x20, every item).

## Names from F1c batch 35 (proven unless marked)

- `Boarder_State4PastHalf` 0x11f488 (from `cBxCamera` vf1): 1 when +0x1ec ≥ 1, or +0x1e8 is 4 and anim layer 0's
  phase (+0x46c0) is ≥ 0.5.
- `Draw_ResetZ` 0x1818c0 (renderer +0x108 slot, 0x337ff8 = 0.002; name inferred), `Model_IsBoxCulled` 0x19aa18
  (renderer +0x280 slot on the min / max at +0x58 → +0xcc..+0xe0, answers != 1), `Item_NotifyIfEnabled` 0x1c0148,
  `MaskedList_Draw` 0x238980 (renderer +0x268 slot on +0x20, then each 0x20-byte item whose bit in +0x24 is set).
- `ParticleSys_CalcBounds` 0x1d5b60 (from `ParticleSys_Create`: min / max over the emitter's corners),
  `ParticleMan_DrawSlot` 0x1d9700 (`cParticleMan` vf2; slot stride 0xf0).
- `Gfx_DispatchDisplayMode` 0x1e0680 (jump table 0x393370, 59 cases, from `Gfx_SetDisplayMode`),
  `Gfx_ProgramDisplay` 0x1e4288 (from `Gfx_FlipDisplay` / `Gfx_RenderThread`: waits on VIF1 / GIF / GS, writes
  PMODE, SMODE2, DISPFB1, DISPLAY1, BGCOLOR and the GIF packet at 0x3d1070).
- `MeshChunk_ScalePositions` 0x2049b0 / `Model_ScalePositions` 0x204f28 (positions ×= a float when flag 0x100),
  `CourseDma_RebuildChain` 0x240c78 (from `CourseDma_ResolveMeshContext`: copies a DMA chain, cnt tags copied, ref
  tags matching a1 / a2 / a3 turned into nops or spliced, ends at the end tag), `SkelSeq_DtorMember34` 0x203d40,
  `OwnedBuf_Delete1` / `2` 0x21e788 / 0x235e70 (free +4, delete on flag 1), `MemCard_FlagSlot` 0x23ed48 (slot
  record ·0x70 +0x19c = 1, from `cPS2MemCard` vf2).
- `Game_InitVenueTable` 0x257dc0 (from the game's Init 0x17e5c0: 13 records of 0x94 bytes of defaults, then
  per-record values; "venue" inferred), `Game_EmptyHook` 0x259028 (`cGame` vf0), `Misc_EmptyStubA` 0x256100,
  `CacheBuffer_EvictThunk` 0x2520a0, `Replay_NoOpHook` 0x18ebc8, `Replay_KeyframeHookA` / `B` 0x193058 / 0x193060
  (empty), `MockupItem_StubA` / `B` 0x1d41c8 / 0x1d41d0 (empty) and `MockupEditor_ForEachA` / `B` 0x1d4d08 /
  0x1d4d78 (each item, stride 0xd4).

Row X3c (proven, 2026-11-24): `ParticleSys_CalcBounds` 0x1d5b60 takes the longest life as `base + (spread + spread)`
(the spread doubled first, `add.s f2, f0, f0` at 0x1d5bb4: one rounding), not `(base + spread) + spread`; the two
part by one ulp on rare records (the emitter test's case 134: the box's min y 0xc36a388b against 0xc36a388a). Fixed in
`emitter::calc_bounds`; `tests/emitter.rs` passes again.

## E1m: `MockupEditor` and `SnowProgram_Destruct` (`game/src/mockup.rs`, `game/src/copies.rs`, `tests/game_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **`MockupEditor`** (`0x1d3b88..0x1d4de8`, 25 functions): a 20-item HUD layout mockup tool (`+0` selected index,
  `+4` count, `+8..+0x1098` twenty `0xd4`-byte `MockupItem` records, `+0x1098` open flag, `+0x109c/+0x10a0` target
  coords). `MockupEditor_Update` `0x1d47f0` polls pad 0 (`Input_GetDevice(gApp+0x24, 0)`), opens on held `0x400` +
  pressed `0x100`, computes step count (`1` or `3` with `0x200`, `+8` with `0x1000`), edits x/y (axes `0/1`) when
  `cur & 0x2400 == 0` or sx/sy (axes `3/4`) when `cur & 0x400 != 0`, switches items on `0x2000` + `4/8`, invokes
  empty item hooks on `0x10/0x40/0x20`, and closes on `0x80`. `MockupEditor_DrawItemInfo` `0x1d3c00` sets renderer
  state `+0x1d4` (0x13), copies colour `+0x2c` to `0x337fe8`, steps blink counter `0x33f010` (`0..=40`, dimming
  selected alpha ×`0.4` when `>= 31`), and draws kind 3 sprites (`SpriteSet_GetRect` + `Sprite_DrawRectScaled`,
  defaulting scale to `(1, 1)` when `sx == -1` or `sy == -1`) or kind 1/2 aligned shadowed text.
  `MockupEditor_DrawItems` `0x1d4de8` adds four demo items when `mode == 0`.
- **`SnowProgram_Destruct` 0x21e738** (`copies::snow_program_destruct`): calls `Mem_Delete(*(u32*)p)` (`0x114f80`),
  then `Mem_Delete(p)` when `how` has bit 0.
- Checked bit-for-bit in `tests/game_tail.rs` (2,600 cases across all 26 functions); `game` is now at 0
  `not started`.

## X3s runner check (proven, SLUS_203.26)

All 12 remaining `game` functions (`Game_ResetWorld` `0x115dc0`, `Game_LayoutViewports` `0x180350`, `App_VSyncIntcHandler` `0x182170`, `Game_DrawFrame` `0x1c72e8`, `EffectsLoader_LoadTextures` `0x1caef8`, `ScreenAnim_Delete` `0x1f1128`, `LoadScreen_AddStatBar` `0x1f11c0`, `LoadScreen_InitSpriteTable` `0x1f7f28`, `App_SendVu0InitChain` `0x2575b8`, `Game_SendVu0InitChain` `0x257630`, `Game_InitVenueTable` `0x257dc0`, `Game_EmptyHook` `0x259028`) are ported 1:1 in `tricky-rs/game/src/game_x3s_check.rs` and checked bit-for-bit against `r5900::Runner` in `tests/game_x3s_tail.rs` (`game` 100% `checked`).

## X3t runner check (`lib-eamem`, proven, SLUS_203.26)

All 3 remaining `lib-eamem` functions (`Sys_RunPollTasks` `0x2ced00`, `Sys_InitMainThread` `0x2ceec0`, `Timer_Init` `0x2cf648`) are ported 1:1 in `tricky-rs/game/src/hud_eamem_x3t_check.rs` and checked bit-for-bit against `r5900::Runner` in `tests/hud_eamem_x3t_tail.rs` (`lib-eamem` 100% `checked`/`host`: 37 checked, 48 host).

## E1k2h1: the front end's start (vf4) in the start host (`tests/fe_start.rs`, `tests/bdrload_skin_game.rs`)

`cFE3D` vf4 0x2637a0 (`fe_manager::fe_start`) runs on the game's memory after vf1, every call answered: the twelve
riders through the front end's async rider loader (`FE3DCharacter_LoadRiderAsync` 0x266320, `cFE3DCharacter` vf12
0x266df8, `cAsyncBdrLoad` 0x201788..0x202478), the archives' virtuals (`cAsyncBigFile` 0x23bea8..0x23c8d0,
`cMemoryBigFile` 0x23ca50..0x23cdb8, `BIG_Lookup` 0x2cbdc0), the locks (`RecMutex_Lock` 0x2cf4d0, `RecMutex_Unlock`
0x2cf550), `Boarder_SetRiderInfo` 0x116a68, the career's board and outfit words (0x16b1d0..0x16b270), the
animation (0x15ee30, 0x15f390, 0x15f700, 0x15f7c8, 0x15fcf8, 0x15ff40), the boot films' screens (0x2abb58,
0x2aba70, `FE_PushState` 0x275b10, `cFE3DStateVideo::Activate` 0x2ab9f8) and `cFE3DSound`'s forwards.

`BdrLoad_BuildSkin` 0x201138 is ported (`bdrload::build_skin`, with `MpfFile_AddPart` 0x208488) and checked
against the game on the start host's memory at the first rider (proven: the game's own code in the runner, 37
callees, writes the same words). `tests/game_check` now also runs vf4 to reach a call, and answers the start host's
renderer in the runner as the host does (640 × 480, ready, the next texture index).

Found: the host's async loads (`AsyncFile_Load` 0x2c5e20) took the handle `0x100 + loads in flight`, so a load
could get a handle a request still held; two requests then freed one read buffer (`cAsyncBigFile` vf12's take) and
the heap's free list broke. Each load now has its own handle.

STANDIN (row E1k2h1a): the host's async loads read the file at once and the callbacks (`AsyncFile_SetCallback`
0x2c6070) are run at the vsync wait (0x2ced00), for the game's async file layer (`asyncfile`, row E2t) on its file
system's queue. STANDIN: the sound system's pause and resume around a video (0x21e4f0, 0x21e520) do nothing while
the start host's sound system is a stand-in (row E1k2g3b).

