# Cameras: how the original works

Part of the port notes (index: [README.md](README.md)); units and wording as described there.

## Chase camera (`cBxCamera_EvalNamedCam` 0x174888)

- CML record 0x194 bytes at name−0x10; body = name+0x10 is the camera object (position node 0x120, target node).
- Modes: 1 reverse, 2 board, 3 eyes, 4 near, 5 far, 6 over; the user cycles 0..3 → board, near, far, over.
- | cam | D cm | base pitch | slope div down/up | pos lag | look z | pitch off | FOV | look lag | roll div |
  | far | 500 | −0.70 | 2/1.5 | 15 | 100 | +0.03 | 1.65 | 5 | 8 |
  | near | 180+30·r130 | −0.50 | 2/1 | 16 | 100 (+35 base z) | −0.16 | 1.65 | 5 | 4 |
  | board | 150 | −0.50 | 1.5/1 | 6 | 0 (bone 0) | +0.27 | 1.20 | 4 | 2 |
  | over | 1000 | −0.85 | 2/2 | 15 | 100 | +0.15 | 1.65 | 25 | 4 (off) |
- Direction d = norm(0.95d + 0.05·norm(v)) per tick (board forward under 10 cm/s; 0.99/0.01 while tumbling).
  e = atan2(d.z,|d.xy|); p_t = base + e/div; p += (p_t−p)/lag; yaw += wrap(y_t−yaw)/lag;
  C = P + D(cos p sin y, −cos p cos y, −sin p) (behind and above). Collide pivot→camera, push 40 cm off.
- Wipe-out blend b: +0.0291667/tick to 0.98 in motion 5/6, else −0.003/tick; C = C_old + (C_new−C_old)(1−b).
- Look at T = P+(0,0,100): angles from C to T plus pitch offset; roll on the ground = ±acos(z⊥·u)/div.
  Output: Ps = 0.8Ps + 0.2C per tick; heading/pitch += Δ/L (L = look lag, or 10+20b while b>0); roll += Δ/25.
- Landing dip: hard landings (>1000 cm/s into the snow) drop T.z by ≤200 cm for 5 ticks.

## Camera scripts (CML)

- Regions in the track CML files are replay-only (live-race flag 0) on Garibaldi and Snowdream; in a race the CML
  only drives the intro: PreLoad → fly-through (50/50 of two) → staging scene → gate shot (5 s) → chase camera.
- Director script ops: 0 cut, 1/0x1C linear blend, 2/3 orbit blend, 5/6 chase near/far, 0xA random branch,
  0xB call, 0xD back to chase, 0xE scene, 0x20 end. Blend curves 0 linear, 1–3 Hermite variants.

## Replay (`Replay_*`, gApp+0x730 → +0x40)

- Recording keeps a linked list of keyframes (+0x10 next, +0x14 prev, +0x20 frame, +0x18 pin refs, +0x1c keep);
  one every 60 frames (`Replay_Update` 0x191298), with an input stream per player (`ReplayInput_*`, 0x800c bytes,
  run-length frame bytes at +0x6664, count +0x8000). Full keyframe pool → `Replay_EvictKeyframe` drops the oldest
  unpinned one.
- Highlights: per rider up to 10 clips (+0x394c count, +0x3dc8 list); a clip is [keyframe, length, …]. Pins
  (`ReplayPin_*`, 4 slots at +0x3920) hold the best clips by two scores.
  `ReplayPin_GetQuota` 0x193250: how many pins a kind may hold (kind 1 +0x3944, kind 2 +0x3948, else 0);
  `ReplayPin_PickSlot` 0x1935d8 takes a free slot, else, while this kind is below its quota − 1, the other kind's worst slot when that kind is at or over its quota;
  at or over it, its own worst slot if the new clip scores at least as well.
- Playback state +0x20 (1 play, 2 marking a highlight, 3 paused, 4–8 stepping, 9 start, 0xb reset world, 0xd idle); command +0x28
  handled by `Replay_DoCommand` (1 rewind, 2 to end, 3 step back, 4 step forward, 5 play, 6 toggle pause, 7 pause,
  8 mark highlight, 9/10 restart). A playlist (+0x391c, `ReplayPlaylist_*`) plays clips back to back.
- Camera tracks: one per rider (0xe24 bytes at +0x5c), up to 128 cuts {preset, chase params, frame};
  `ReplayCamTrack_Generate` records them from a dry run with `Camera_SetReplayMode(1, rider)`.
- Saving (`ReplaySave_Step`, 17 stages, 0x4000-byte blocks, byte-sum checksum): header 0x12300003 (0x44 bytes),
  camera tracks, keyframes (0x11111113 + compressed body), highlights (0x11111115), input streams (0x11111112,
  compressed), pins (0x11111114), zero padding to 0x7f6d8 bytes, then the 8-byte checksum/length tail.

## Presets, chase parameters, modes and focus (E11g)

`tricky_game::camera_ctl`, on the game's bytes. It covers the race camera at 0x3368b0 and the globals around it:
0x3368a0 the preset, 0x337770 the chase camera's rider, 0x337774 the replay's camera flag, 0x337788 the second
camera.

- **Named cameras:** `CamCamera` finds a block by name (`Cml_FindObject`). `GetView` gives the block, `GetLens` its
  +0x120. Each stores its own address in that part (+0x11c, the lens's +0x44).
  - So when `Camera_SelectPreset` copies a preset's view (0x120 bytes) and lens (0x48 bytes) into "replay cam", the
    copy's self pointers point at the preset's block until the next `GetView` / `GetLens`.
- **Presets** (the table at 0x336608, up to id 13): 1 chase reverse, 2 board, 3 eyes, 4 near, 5 far, 6 over, 8
  "replay start". 7 and anything outside 1..8 take "replay start" too, by another copy of the string (0x383910).
  - Selecting a preset sets it as the main camera's mode, stops its script, copies the preset, and cuts.
  - `Camera_NextPreset` goes 1..8 and skips 3.
- **Chase parameters,** in "replay cam": +0xdc the heading, +0x100 the pitch, +0xcc the distance, the lens's +0x20
  the height ratio, plus the rider's index.
  - Setting them clamps the pitch to ±1 and the distance to 200..1200. The height ratio is raised to 300 / distance
    when it would put the camera under 300, then clamped to 0.5..1.9 (0x3ff33333).
  - Then the main camera's focus is set (`Camera_SetFocusRider`) and the index kept.
- **`Camera_AdjustChase`** (step, which):
  - 0 / 1 the heading and 2 / 3 the pitch, by 2° × step (0x3d0efa35);
  - 4 / 5 the next or previous rider, wrapping over the race's riders, with a cut of both cameras;
  - 6 / 7 the height ratio by step / 180;
  - 8 / 9 the distance by 5 × step.

  It also calls `Math_AngleDiff(heading, 0)` and drops the result.
- **Modes:** the camera's +0x428 is 2, 4, 5 or 6 for the pad's index 0..3 at +0. Anything else maps to index 1 /
  mode 4. Mode 3 is looking back, which keeps the previous mode at +0x14. Look-back does nothing while a script runs
  (+0x34) or the replay's camera is on. A change of mode asks for a cut (+4, +8).
- **Focus** (`Camera_SetFocusRider`): another camera first sets the main one's.
  - Slot 0 (+0x4e8) is the focus. Slots 1.. hold the other riders in race order. Slots 10 / 11 hold the riders
    before and after the focus. Slots 14..25 hold each rider by its character (+0x464 → +0x38).
  - `Camera_RiderSlotIndex` gives a slot's race index (0 when none). `Camera_IsFocusRider` compares a rider's +0x460
    with the chase index.
- **`Camera_Reset`:**
  - applies the mode index;
  - clears the state: +0x14 back to 4, +0x444 to 1.5;
  - copies the first record (+0x42c..) into the second (+0x488..) in the game's order. Some of the source words were
    cleared just before, so their copies are 0.

  `CamControl_Reset` sets the index to 1 first.
- **`Camera_UpdateRiderTracks`:**
  - keeps the 26 slots as last frame's (+0x340 on);
  - tracks each rider (`Camera_TrackRider`);
  - puts the focus and its +0x57c0 point in slot 8;
  - resets slots 4..19 from their riders (`Camera_ResetRiderTrack`: +0x4ad0.. the position, +0x1b0);
  - keeps the slots as the cut's (+0x680 on) while the camera's +0xc is below 3.
- **Checked in the runner** on 45,000 random cases over the 22 functions. The main camera and a second one, the
  named cameras' blocks, riders and characters were random, with every call (find, cut, script stop, rider, track,
  cut-to) and all memory compared. The tests caught 11 of 12 mutants; the one left (`<` vs `<=` at exactly 300)
  recomputes the same ratio.

## The camera's frame and the game's cameras (E11h)

`tricky_game::camera_ctl` (`CamFrameEnv`, `CamLifeEnv`).

- **`cBxCamera::Update`** (vf1, 0x177078), each frame:
  1. The rider tracks are updated.
  2. **At a cut** (+0xea8 1, +0xeb0 clear) the region scan runs. It goes through the camera files 0x336688,
     0x336690 and 0x336698; in each, the first region of kind 4 that passes all of these starts a script:
     - the region is on (+0x164; or, with the replay's camera, +0x168 while the mode is 7);
     - its rider (slot +0x154) isn't held back. Each of these holds it: +0x16c with the rider's +0x418 negative,
       +0x170 with the rider's +0x114 zero, +0x172 with 0x11f488 false. A missing rider isn't held;
     - its trigger fires (`CamRegion_CheckTrigger` with the slots and last frame's).

     Trigger kind 0 (+0x15c) starts the script named at +0x120, kind 1 (+0x158) the one at +0x12f. Kind 2 (+0x160)
     starts the one at +0x13e, when not already running, unless the camera's script is running under that name
     (`strcmp` with +0x50). Either way, that ends the file's scan.
  3. The clock (+0x10) goes on by 1/60.
  4. The script, its path and the cast's clips are stepped. While a replay is paused or at its end with no cut
     pending, only the cut fade runs instead.
  5. If a script was running and has started another this frame, nothing more.
  6. **The look-back ease** (+0x20), when not in mode 1 or the replay's camera: unless the focus rider's +0x428 is
     0x12, it rises by 0.029 to 0.98 while the rider's motion is 5 or 6 (and +0xeb4 is clear). Otherwise it falls by
     0.003 to 0. +0xeb4 is cleared outside motions 5 and 6.
  7. **The mode's named camera** is cut to when idle:
     - modes 1..6: the preset's (or "replay cam" with the replay's camera);
     - mode 8: "replay cam";
     - mode 10: "manual target", first given the focus point of the camera at 0x3365f0 (its view's +0x3c / +0x68 /
       +0x94, and its lens's +0x20 from the point's seventh word);
     - modes 7, 9 and anything else: "chase far".

     The focus rider is read without a null check, as the game does.
- **`Game_CreateCameras`:**
  - one camera for one player, two for two or three (+0x298, copied to +0x294);
  - the camera control (12 bytes, `cCamControl` with 9) at +0x84;
  - each camera: allocated (0xec0 bytes, zeroed) and set up (`BxCamera_Init`); the players' saved mode indexes
    (0x32ca38 / 0x32ca3c) set; registered (0x337780 counts the list at 0x337788);
  - each camera given its rider. A player's camera takes the rider with the smallest player slot (below 4) above
    the previous camera's. The others count back from the end of the race's list at +0xc4;
  - the rider's +0x38 set to the camera's number, and the camera focused;
  - then the viewports are laid out.
  - When the first camera finds no player slot, the game stores whatever a register held. The port uses 0
    (STANDIN), and the test keeps every player's slot in 0..3.
- **`Game_AssignCameraRiders`** swaps the viewport chosen at +0x68 into the first. That is the 0x7c bytes from +0x90,
  less +0xa8 / +0xac. It then numbers and focuses each camera's rider the same way, without the player-slot search,
  and clears +0x68.
- **`BxCamera_Init`:**
  - sets the vtables: the camera 0x3830a8, its path 0x3814c0, its scene 0x382180, the eight animations 0x37ee70;
  - sets both records' 1.6 and 100.0 (+0x444 / +0x448, +0x49c / +0x4a0);
  - clears the three slot sets' trackers and the globals 0x3365f4..0x336600;
  - then runs `CamControl_Reset`.
- **The rest:**
  - `Game_DeleteCameras` runs each camera's and the control's virtual destructor with 3.
  - `Game_CutAllCameras`, `Game_GetCamera` (0 past +0x294) and `Game_RegisterCamera` do what their names say.
  - 0x1739f0 sets the focus record from the main AI path's start.
  - `Game_UpdateCamerasStep` updates the camera nodes (`BxList_UpdateAll` 0x337c60, 9) and the cameras, then
    counts the frame (+0x50).
- **Checked in the runner** on 39,000 cases: 20,000 frames over random cameras, regions, riders and replay states,
  plus the set-up, teardown, assignment and helpers. Every call and all memory were compared. The tests caught 10 of
  11 mutants; the one left (`<` vs `<=` at the 0.98 cap) writes the same value.
- **Left:** `Game_ResetCameras` 0x180b58 (a race reset beyond the cameras), the destructors and the CML loading.

## The camera files' lookups (E11i)

`tricky_game::cml` follows the game's own lookups on the loaded files. `tricky_data::intro`'s `Cml::find` (a
case-insensitive walk of a kind's list) stays for the app's intro until it moves to these.

- **A handle** is a word holding a loaded file's base, or 0. The game keeps three: the course's (0x336688),
  `commonob` (0x336690) and `scripts` (0x336698). All offsets are from the base (`Cml_ResolveOffset`).
- **The file's +4 + 4 × kind** is its first record of the kind (-1 none). Kind 6 (+0x1c) is the root of the node and
  scope trees.
- **A record** is a 0x20-byte header: +0 the next of the kind, +8 the body, +0xc the name's hash, +0x10 the name.
  `CmlFile_FirstOfType` / `_NextOfType` give bodies; the next is read from the header at body − 0x20.
- **`Cml_HashName`:** for each character, signed, the hash becomes (hash << 23) ^ (hash >> 7, arithmetic) ^ the
  character. An optional limit caps the count.
- **Trees** are searched depth first, left, right, then the node:
  - a node by its hash at +0x10;
  - a scope by its hash at +0xc and its name at +0x24.

  Neither search checks for a missing file.
- **A scope's objects** are listed from its +8: each has +4 the next, +8 the body, +0xc the hash, +0x10 the name.
- **`Cml_FindObject`** (name, kind) tries the three files in order. `Cml_FindObjectInScope` (name, scope, kind) tries
  each file's scope, then falls back to `Cml_FindObject` with the kind.
- **`Cml_FreeHandle`** 0x179068 (F1c, proven): `Mem_Delete` of the handle's word; `~cCamControl` calls it on the three.
- **Setters** (F1c, proven): `CamView_SetTarget` 0x1703a0 writes x, y, z to the view's +0x3c / +0x68 / +0x94 (through its
  self pointer +0x11c); `CamLens_SetHeight` 0x1730c0 writes +0x14..+0x1c and the height ratio +0x20 (through +0x44).
  They are the "manual target" set-up's two calls (0x1775ac, 0x1775c4).
- **Checked in the runner:** 20,000 cases of three random files, one sometimes missing. They had random records,
  trees and scope lists, and names with right and wrong hashes, one with high bytes. Every lookup's result was
  compared. The game's own `strcmp` runs too; the runner learnt its `PSUBW` / `PSUBB` / `PNOR` / `PAND` for it.
  The tests caught the 8 mutants tried.

## Names from F1c batch 17 (proven)

- `cCameraNode::cCameraNode` 0x148218 (from `TriggerOp_SpawnCameraNode`): `cCamAnimFrame` at +0x1c (vtable at
  +0xa8), `cBxTypeObjNode` at +0xac (type 1000), vtable 0x36c6b0 at +0xb4, +0xc4 = `Course_GetCamera`(course,
  record +0x18), then `CamAnim_SetShot`(this, record + 8).
- The vtable 0x36c6b0 (entries of 8 bytes, delta 0xff54 = −0xac): `__tf` 0x1493e8, `~cCameraNode` 0x148478 (was
  listed wrongly as `cCollideEmitterNode::vf12`), then 0x1484c8 and 0x1493c0, which Ghidra has no function at
  (gap: make them functions and name them).
- `CameraNodeState_Destruct` 0x149448: destroys the state's `cCamAnimFrame` (+0x1c); deletes it if flag & 1.
- `Course_GetCamera` 0x254b78: the `.pbd` hash table's camera list (+0x78) by index; `ResolveHashTable` resolves the
  camera list with it.
- Ghidra: the HTTP rename cannot set a namespace, so 0x148218 / 0x148478 and the class methods of this batch carry
  the plain method name in Ghidra; running `ApplySsxSymbols.java` on `ghidra/symbols.txt` moves them into their class.

## Names from F1c batch 26 (proven)

`Camera_FocusFromMainPath` 0x1739f0 (Rust `camera_ctl::focus_from_main_path`): +0x42c..+0x434 from the main AI path's
+0xc..+0x14 (`AIPathSet_GetMainPath` 0x337fb8). No callers in Ghidra.

## Names from F1c batch 30 (proven)

- `CamCamera_Update` 0x16ddd0 (no callers in Ghidra): calls `CamView_Update` 0x1703b8 on the camera's view (+4,
  what `CamCamera_GetView` 0x16dda8 returns), then jumps to `CamLens_Update` 0x1730d8 on the view's lens (+4 +0x120,
  `CamCamera_GetLens` 0x16ddb8). Both are empty (`jr ra`) in this build; the verb is inferred from their place.
  0x1730d8 was not a function in Ghidra (8 bytes after `CamLens_SetHeight` 0x1730c0); made one.

## Exact chase camera in the app (row E11d; `game/src/camera_host.rs`, `game/src/race.rs`, `src/main.rs`, `data/src/intro.rs`)

- Replaced `race.rs`'s hand-written `ChaseCam` stand-in with `camera_host::ExactCam`, re-exported as
  `race::ChaseCam`.
- **Parameter blocks (`DATA/CAMERA/COMMONOB.CML`)**: `tricky_data::intro::Cml::raw_camera` returns the raw
  `0x174`-byte camera body (`CamP` `+0x00..+0x120`, `LookP` `+0x120..+0x168`, `f168` near plane, `w170` latch flag)
  parsed by `CamBlock::parse`; verified against `COMMONOB.CML` on the disc (`chase board`, `chase near`, `chase far`,
  `chase over`, `chase reverse`, `chase eyes`, `replay cam`, `replay start`).
- **26-slot rider list**: `ExactCam::update_riders` builds slots `0` (focus rider), `1..8` (opponents in race order),
  `8` (focus rider's predicted landing point `+0x57c0`), `10`/`11` (prev/next in race order), and `14..26` (by
  character index), matching `Camera_SetFocusRider` 0x173c50 / `Camera_UpdateRiderTracks` 0x174010, and steps each
  slot through `camera::track_rider` (`Camera_TrackRider` 0x173270). `Rider::air_enter` now retains `land_point`
  (`+0x57c0`) and `land_vel` (`+0x57d0`) from `AirPredict_AtTakeoff` 0x123b10 so `CamCamera_EvalLookAt` 0x1722e8
  computes the exact landing dip.
- **Per-tick pipeline (60 Hz)**: `cBxCamera::vf1` 0x177078 clock (`+0x10`) & wipe-out blend (`+0x20`) ->
  `camscript::cut_to` 0x174c98 / `goto_named` 0x174888 -> `camera::eval_position` 0x16e900 (with the 189-float shake
  table from `SLUS_203.26` `0x337798` and `camera::collide_world` 0x16fe60 / `collide_push` 0x16fb08 backed by
  `CourseGround::ray_cast` + `CourseGround::query_instances` matching `World_IsBlocked` 0x25c690) ->
  `camera::eval_look_at` 0x1722e8 -> `camera::smooth_output` 0x174238 -> `camera_update::update_cameras` 0x17f390
  (producing both the Bevy camera `Transform` rotation basis and the exact 4×4 transposed view matrix at `race+0xc0`,
  unblocking row E1b2g7d5j3b2).
- **Stand-in left**: fallback `COMMONOB.CML` preset blocks in `camera_host::fallback_presets` when no `Cml` file is
  loaded (headless unit tests without disc/folder `.cml`).

## The camera's small functions (row E11j; `game/src/camera_misc.rs`, `tests/camera_misc.rs`, proven)

Checked in the runner (8,400 cases, the calls out logged, 22 of 22 mutants):
- `cOfflineObject::~cOfflineObject` 0x16dcc0 (its table 0x37f350, deleted on bit 0); `CamDirector`, `CamPath` and
  `CamRegion`'s destructors (0x16e7c0, 0x1713d8, 0x171fb0) are only a jump to it.
- `CamView_Update` 0x1703b8 and `CamLens_Update` 0x1730d8 are empty; `CamCamera_Update` 0x16ddd0 calls both on its
  view (+4) and the view's lens (+0x120).
- `Cam_SetShakeParams` 0x16e8f0(c, f12, f13): the view at `c`+0x11c gets f13 at +0xc4, then f12 at +0xb8.
- `Camera_LoadCmlOnce` 0x1782d0: `Camera_LoadCmlFiles` when 0x33777c is 1, then 0x33777c = 0. `Cml_FreeHandle`
  0x179068 deletes the block a handle holds.
- `cCamAnimFrame` (table 0x391ae0, at +0x8c of the frame): constructor 0x1cb718(f, t) = `AnimFrame_Init`, table,
  vf1 0x1cb768 (a jump to `cAnimFrame::vf1` 0x1cb300, the curves at `t`); destructor 0x1cb8b0 sets the table and
  jumps to `cAnimFrame::~cAnimFrame` 0x1cba40.
- `cCameraNode` 0x148218(n, list, rec) (spawned by `TriggerOp_SpawnCameraNode`): +0xa8 `cAnimFrame`'s table
  0x391b10, `AnimFrame_Clear(n+0x1c)`, +0xa8 `cCamAnimFrame`'s, the list node at +0xac (type 1000), +0xb4 0x36c6b0,
  +0xc4 the course camera `rec`+0x18 (`Course_GetCamera` on the world 0x346488; `rec`+0x18 is read even when `rec`
  is 0), the shot `rec`+8 (0 without a record). Its destructor 0x148478 and `CameraNodeState_Destruct` 0x149448 undo
  it in reverse.
- `cBxCamera::~cBxCamera` 0x177dd8: table 0x3830a8 at +0xeb8, the eight objects of 0x40 at +0x220 destroyed last
  first (their own destructor, slot +8/+0xc, with 0), the scene (+0x214) and the path (+0x1e8) with 2, deleted on
  bit 0. `Camera_StaticDtor` 0x178dc8: the static camera 0x3368b0, then the eight objects at 0x3366a0 last first.
- `Course_GetCamera` 0x254b78(w, i): `[[w+4]+0x78][i]`, 0 when either is 0. The course loader's
  `ResolveCameraPointers` 0x2542a8 (message 0x3a6f10; the `n` words at `p` get `base` added) and `ResolveCameras`
  0x254318 (message 0x3a6f30; each of `n` size-prefixed records handed to the loader's virtual at +0x100/+0x104 of
  `o`+0x10's table) answer 1.

## The camera's last unchecked functions (row E11k; `game/src/camera_rest.rs`, `tests/camera_rest.rs`, proven)

The index had 29 `camera` functions `ported` but not `checked`. Four were already compared with the game by earlier
rows and only needed marking: `Camera_Cut` 0x177db0 and `CamPath_EvalStart` 0x170510 (E11f, `tests/camscript.rs`,
run natively under `CamScript_StartPath`), `cBxCamera::EvalNamedCam` 0x174888 (`tests/camscript_cut.rs`, natively
under `CamScript_CutTo`) and `cCourseResolve_Common::ResolveCamera` 0x254398 (E3a, `tests/pbd.rs`: every course's
cameras resolved by the game and compared with `tricky_data::pbd`). The other 25 were only named by call-outs or
comments (the tests that reach them stub them), so they are ported in `camera_rest.rs` on the game's bytes (`Mem`,
call-outs through `FeEnv`, floats as bits):

- **The camera-file objects**: `CamAnimation` 0x16d990, `CamCamera` 0x16dd68, `CamDirector` 0x16e6b0, `CamPath`
  0x170470 and `CamScene` 0x1720c0 write their vtable (0x37ee70, 0x37f558, 0x380200, 0x3814c0, 0x382180) and keep
  `Cml_FindObject(o, name, kind)` (kinds 1, 0, 2, 3, 5) at +4 (`CamPath` +0x24, `CamScene` +8);
  `CamAnimation_InitScoped` 0x16d9d0 uses `Cml_FindObjectInScope(o, scope, name, 1)`. Their destructors (0x16dcb8,
  0x16ded0, 0x172238) only jump to `cOfflineObject::~cOfflineObject` 0x16dcc0.
- **`TriggerOp_SpawnCameraNode` 0x13d0b8**: 0xc8 bytes from `MemPool_Alloc(0x345e48, 0xc8, 0x40000000, 0x36bbf0,
  0, 0)`, filled with 0xdeadc0de when given, then `cCameraNode::cCameraNode(node, 3, op)`, called on a null node too.
- **`CamAnimFrame_Create` 0x1482c0** and **`CamAnim_SetShot` 0x148350**: the frame's parts (`AnimFrame_Clear` at
  +0x1c, the vtables 0x391b10 then 0x391ae0 at +0xa8, `cBxTypeObjNode(o + 0xac, a1, 1000)`, its vtable 0x36c6b0 at
  +0xb4). The shot looks up its animation by name hash (`Course_FindCamAnimByHash` in the course's world 0x346488)
  into +0xc4. Then: start and end frames (+8 and +0xc) are the shot's +0 and +4 over 30, or the animation's length
  (+0x50) over 30 when negative. The rate (+0x10) is the shot's +8 / 30 × 0.016666668. When the shot's +0xc is 1 the
  rate is negated and the end goes to +0x14 (else the start). Last, +0x18 = 0, the length (+0x54) at +0x64, and its
  own virtual +0x60.
- **`Cam_StageAreaToWorld` 0x1777d0** (area, point, yaw): areas 1 and 2 are course instances named at 0x383068 /
  0x383080 (`Name_Hash`, `Course_FindInstanceByHash`). It sets the point's w to 1.0 and transforms the point through
  the instance's matrix with VU0 (`vmulax`, `vmadday`, `vmaddaz`, `vmaddw`; the port sums the rows in that order,
  each step to nearest). The yaw is the angle of the matrix's x row (the transform of (1, 0, 0, 0)):
  `Math_Atan(y / x)` ± π when x < 0, ±π/2 when x is 0, and y's own bits when both are 0. Returns 1, or 0 without an
  instance. Area 0 returns 0. **Inferred, not ported**: any other area reaches the hash test with whatever v1 the
  caller left. The game's callers pass the area from a camera-file record (0..2); the port treats it as area 0.
  `CamScene_GetActorPosition` 0x172100 feeds it actor `i`'s position (record of 0x30 bytes at the block's +8,
  position +0x20, area +0x1c).
- **`Cam_Shake` 0x177758** (cam, p3, p2): a `CamCamera` local on the camera's name (+0x24) in its frame (sp − 0x40),
  its view asked twice (`CamCamera::GetView` 0x16dda8 points the block's +0x11c at itself), `Cam_SetShakeParams(view,
  p3, p2 × view +0xcc)`, the local's destructor with flags 2.
- **`CamRegion_CheckTrigger` 0x171e28** (region, now, last, kind): 0 entering, 1 leaving, 2 inside
  (`CamRegion_Contains` 0x171610), else 0. **`Camera_CutForReset` 0x173a60**: `Camera_Cut` on the replay camera
  0x3368b0 while 0x337774 is set. **`Camera_StartCutFade` 0x174c30** (0x3365fc = 0, 0x3365f8 = 1),
  **`Camera_ForceCutFade` 0x174c48** (0x3365f4 = 10). **`Boarder_GetCamera` 0x11ca88**: `Game_GetCamera(+0x38)`, 0
  for -1.
- **The camera files**: `Camera_GetCommonCmlName` 0x178310 / `Camera_GetScriptsCmlName` 0x178320 (`"commonob"`,
  `"scripts"`). `Camera_GetCourseCmlName` 0x178330 looks up the course id (0x32de88) in a 12-way jump table; the
  strings match `tricky_data::intro::course_cml_name` (checked too). `Camera_LoadCmlFiles` 0x1783e8 copies the
  15-byte format `"data/camera/%s"` to the bottom of its frame (a copy it never uses), then loads the course's file
  (when it has one), common and scripts. Each goes through `sprintf(frame + 0x10, ...)` and `Cml_LoadIfExists`
  0x16e4c0 into 0x336688 / 0x336690 / 0x336698. The loader clears the slot, formats `"%s.cml"` into its own frame
  (sp − 0x120) and, when `FileSys_Exists`, keeps `File_LoadAlloc(buf, 0)`.
- **Checked** in `tests/camera_rest.rs`: 60,000 random cases (about 2,400 per function).
  - Every call-out is a stub on both sides. It answers from one hash of the seed, the callee and its place in the
    call log: pointers into the test's block, floats for `Math_Atan`, a third of the answers 0.
  - Compared: the calls with their arguments (floats as bits), the results, the 16 KB block, the cut fade's, replay
    and camera-file globals, and the frames written (`Cam_Shake`'s local, `Camera_LoadCmlFiles`' copy).
  - Mutation run: 52 mutants, 49 killed, 3 equivalent. `+0x14 = +8` copied as a word or written from the start
    float is the same bits. `0 <= y` against `0 < y` (x = 0), and `x < 0` against `x <= 0` (atan), differ only at 0,
    which an earlier branch already took.
  - A quarter of the cases fill the matrices with zeros, −0, a negative denormal and ±1, so that both zero
    branches and the −0 of the stored y are reached. The stack under the call is random in every case.

## App integration: director scripts on `ExactCam` (row E11l)

- **Proven**: `ExactCam` (`tricky-rs/game/src/camera_host.rs`) now runs the game's checked director script machine
  directly on its `0xec0`-byte `cBxCamera` object in `cBxCamera::vf1` `0x177078`'s order:
  1. `Camera_UpdateRiderTracks` `0x174010` (`Camera_TrackRider` `0x173270` across the 26 rider slots).
  2. Clock advance (`+0x10` by `1/60` = `0x3c888889`), clearing `+0x1c`, then `CamScript_Update` `0x175f50` and
     `CamScript_UpdatePath` `0x175cb0`.
     - Cuts go through `CamScript_CutTo` `0x174c98` (`Camera_GotoNamed` `0x174888` -> `CamCamera_EvalPosition`
       `0x16e900` -> `CamCamera_EvalLookAt` `0x1722e8` -> `Camera_SmoothOutput` `0x174238` -> `Camera_UpdateCutFade`
       `0x174b38`), passing `res.stage_yaw` from `Cam_StageAreaToWorld` `0x1777d0` (area 1 `Mdl_StageArea_Start`,
       area 2 `Mdl_StageArea_Finish`) into `CamCamera_EvalLookAt`'s `extra` yaw parameter.
     - Blends go through `CamScript_Blend` `0x175a08` into `CamScript_BlendLinear` `0x174d28` (preserving static
       endpoints in `BlendState`) and `CamScript_BlendOrbit` `0x175450` (on `CamBlock`'s 71-word view and 17-word
       lens blocks).
     - Paths go through `CamScript_StartPath` `0x175ba0` / `CamScript_UpdatePath` `0x175cb0` (`Cml::raw_path`,
       20 × 15-byte keyframe camera names + `count` at `+0x12c` + `speed` at `+0x130`).
     - Mode switches (kinds 5 and 6) apply `Camera_SetMode` `0x1776d0` directly on `obj[0x428 / 4]`.
  3. Unless a running script wrote the camera (`scripted != 0 && obj[0x1c / 4] != 0`), wipe-out blend (`+0x20`) and
     `Camera_ChaseIfIdle` `0x174c70` cut to the active mode preset (`camera_ctl::PRESETS`).
  4. `Game_UpdateCameras` `0x17f390` builds the 4×4 view matrix, basis, position, roll, FOV, and near plane for both
     director scripts and chase cameras.
- `tricky-rs/src/main.rs` no longer uses `tricky_data::intro::Director` (or `intro_view` / `shot_before`); pre-race
  fly-throughs, staging/gate shots, and finish scenes all run through `ExactCam::{start_script, start_scripts,
  stop_script, script_running, script_active, script_scene}` and render with `ExactCam`'s exact basis/FOV.
- **Stand-in left for E11m**: `CamScript_StartScene` `0x176850` (kind 14) records the scene name in
  `ExactCam::active_scene` (cleared when `CamScript_ResetActorAnims` `0x176f38` clears `obj[0x210 / 4]`) so
  `main.rs`'s app-side scene actor/clip player continues working until row `E11m`.
- **Verified**: `camera_host::tests` (5/5 passing with `TRICKY_DISC`, exercising `Cam_StageAreaToWorld`, Garibaldi's
  `RaceLoaded`, `STG_COM_1`, and `FL_WIN_1` scripts, and returning cleanly to chase cam) and `cargo check --bin
  tricky-rs`.

## Fix: `ExactCam` orbiting during flips (row E11d1)

- **Proven**: `Boarder_UpdatePose` `0x129628` moves `rider+0x4ad0` to the world pivot bone (`pose::frame_where(f0,
  pivot)`, the hips) after posing the skeleton, while `rider+0x4498` is the body skin root (hips). `camera_host.rs`
  previously passed pre-pivot `r.board_frame()[3]` (feet, orbiting a ~1.83 m diameter circle during flips) for
  `v4ad0` and `r.board_bone_frame()[3]` (spinning board) for `t4498`, causing the chase camera to orbit with the
  feet/board during flips.
- Fixed via `Rider::pivot_frame_pos()` (`rider+0x4ad0` = `snap.board_frame[3]` / `pose::frame_where`) and
  `Rider::body_root_pos()` (`rider+0x4498` = `snap.body_world_mats[0][3]`) in `rider.rs` and `camera_host.rs`.
- **Verified**: `camera_host::tests::exact_cam_does_not_orbit_during_frontflip_or_spin_flip` (6/6 passing) and
  `cargo check --bin tricky-rs`.

## The riders' camera scripts and the region triggers in the app (row E11n)

- **Proven: the riders' own camera scripts start nothing.** `Gate2BaseControl_Enter` 0x105d80 ("RaceStarted",
  0x360630) and `SitAndWaitControl_Update` 0x105bc0 ("RaceStarted2", 0x360620) both call `CamScript_Start` 0x175de0
  on the player's camera (gApp+0x730 + 0x80 · rider+0x38 + 0xa0) with 0 as the third argument (`move a2, zero` at
  0x105da0 and 0x105c14), and `CamScript_Start` returns at once when it is 0 (`beqz a2` at 0x175df4). The control
  tick's `cam_start` and the Gate2Base enter (`rider/control_tick.rs`) are therefore empty on purpose, not stand-ins.
- **The region scan** (`cBxCamera::vf1` 0x177078's, ported as `camera_ctl::scan_regions`) runs on `ExactCam` in
  `step_tick` after the rider tracks and before the clock and the script step: `camera_host::scan_regions` with the
  regions of each camera file (`Cml::raw_regions`, CML kind 4, bodies parsed by `camera_host::Region`), this frame's
  markers (slot +0x14) and last frame's (the +0x828 copy, `ExactCam::prev_markers`), `CamRegion_CheckTrigger`
  0x171e28 → `camera::region_is_inside` (0x171610) → `camera::region_check_condition` (0x171500). A region that
  fires starts its script through `ExactCam::start_script`.
- **Proven from the disc's files:** only the course files have regions (`commonob`, `scripts` and `trick` none):
  Garibaldi 42, Alaska 56, Aloha 37, Elysium 59, Merqury 56, Mesablanca 42, Pipedream 47, Snowdream 30, Tokyo 30,
  Untracked 64. All of them trigger on entering (+0x15c) on slot 0 (the focus rider), none sets +0x16c, +0x170 or
  +0x172. Nearly all are on only for the replay's camera (+0x168); on in play (+0x164) are just two: Tokyo's
  `TR_Finish1` (script `T_Fini1`, near the finish) and Untracked's `LarryCam01`. So in a race the scan almost never
  fires; the replay's regions wait for a replay in the app (row E11o).
- The holds (row E11p): +0x16c reads the rider's +0x418 sign (`Rider::sc.rider_418`); +0x170 holds with no laps left
  (+0x114, `Race::laps_left` given to `ExactCam::set_laps` each frame from `src/main.rs`); +0x172 holds while
  `Boarder_State4PastHalf` 0x11f488 is false (`camera_host::state4_past_half` → `control::x1ec_or_half`: the trick
  held at its marker, `TrickClips::hold_ticks` +0x1ec above 0, or an uber, `TrickClips::stage` +0x1e8 = 4, past half
  its layer-0 clip, `AnimCtl_GetLayerPhase` 0x15fe70). No file on the disc sets +0x170 or +0x172.
- Checked: `camera_host`'s unit test `region_scan_starts_scripts_on_its_triggers` (entering, leaving, inside, off,
  held). The scan's order and tests against the original are `camera_ctl::frame`'s (row E11h, function runner).

## App integration: director scenes driving the riders (row E11m)

- **Proven**: `ExactCam` (`tricky-rs/game/src/camera_host.rs`) now runs the game's checked scene machinery directly
  inside `cBxCamera::vf1` `0x177078` (`step_tick`), replacing the `E11l` stand-in (`ExactCam::active_scene`) and
  `tricky_data::intro::{SceneState, scene_clips, post_scene}`:
  1. `CamScript_StartScene` `0x176850` (op 14, `HostSceneEnv`): reads raw 8 × `0x30`-byte CML type-5 scene records
     (`Cml::raw_scene`), runs `Race_FindPlayerRiders` `0x176720` (with owner slot `0` for player 0 and `u32::MAX`
     for AI), assigns explicit & unassigned riders to the 8 actor slots (`cBxCamera + 0x220`, stride `0x40`),
     resolves each actor's `CamAnimation` clip-key list via `CamAnimation_InitScoped` `0x16d9d0` / `0x16d990`
     (`Cml::anim_keys` with `scenehost::SCOPE_NAMES`), transforms stage/finish positions via `CamScene_GetActorPosition`
     `0x172100` -> `Cam_StageAreaToWorld` `0x1777d0`, and emits `SceneCmd::PlaceRider` (`Boarder_PlaceAt` `0x11cae8`)
     and `SceneCmd::PlayClip` (`RaceScene_StartCastClip` `0x16da10` -> `RaceScene_PlayCastClip` `0x169be8`).
  2. `RaceScene_UpdateCastClips` `0x177020` / `RaceScene_UpdateCastClip` `0x16daa8`: runs in `step_tick` right after
     `CamScript_UpdatePath` `0x175cb0`, holding placed actors at their scene spot and advancing/wrapping clip lists
     when `AnimCtl_GetLayerPhase(0)` `0x15fe70` reaches `1.0`.
  3. `IsRiderAnimDone` `0x16db88` (op 31, `HostRiderEnv`): calls `camscript::is_rider_anim_done` on actor slot 0
     (`cBxCamera + 0x220`) reading `RiderAnim::layer_phase(0)`.
  4. `CamScript_ResetActorAnims` `0x176f38` (op 15, `start`, `stop`, and `start_scene`): clears active actor slots
     and emits `SceneCmd::ResetRiderAnim` (`AnimCtl_BlendOutAll` `0x15ee30`) for each rider.
- `tricky-rs/src/main.rs` drains `ExactCam::take_scene_cmds()` in `chase_camera()` to place/hold riders, resolve and
  play scene clips via `SceneHost::resolve_cast_clip` on `AnimHost` (`SCRIPTED` control), and restore riders on
  `ResetRiderAnim`.
- **Verified**: `camera_host::tests` (7/7 passing with `TRICKY_DISC`, verifying `STG_COM_1` 6-rider placement & clips,
  `FL_WIN_1` transition reset + win clips, and `stop_script` actor reset), `tricky-data` `intro` tests (2/2), and
  `cargo check --bin tricky-rs`.

## App integration: `Cam_Shake` (`ExactCam::set_shake`, row E9s)

- **Proven**: `Cam_Shake` `0x177758` opens the active camera block (`obj + 0x24`), multiplies `p2 * view+0xcc`, and
  calls `Cam_SetShakeParams` `0x16e8f0` (`view+0xb8 = p3`, `view+0xc4 = amp`), which `CamCamera_EvalPosition`
  `0x16e900` reads each tick to offset `out.pos` via `shake_table` (`0x335718`/`0x33571c`) while decrementing
  `view+0xb8` by `1/60`.
- Added `ExactCam::set_shake(p3, p2)` (`camera_host.rs`) writing directly to the live `CamBlock` in `ExactCam::blocks`,
  persisted `blk.pos.f_b8` back into `ExactCam::blocks` in `HostCutEnv::eval_pos`, and replaced `E9q`'s host-side
  shake `STANDIN` in `chase_camera()` (`src/main.rs`) with `chase.0.set_shake(dur, amp)`.
- **Verified**: `camera_host::tests::exact_cam_set_shake_perturbs_position_and_decays_to_zero` (8/8 passing) and
  `cargo check --bin tricky-rs`.

## App integration: replay cameras & camera tracks (`ExactCam` + `ReplayCamTracks`, row E11o)

- **Proven**: `Camera_SetReplayMode` `0x1785c0` (`replayui::set_replay_mode`) sets `CAM_REPLAY` (`0x337774`), resets
  camera control, clears `CHASE_RIDER` (`0x337770`), and when on focuses the rider and calls `Camera_SelectPreset(7)`
  (`0x1786d0`). `Camera_SelectPreset` copies the chosen preset's view + lens (`camera_ctl::PRESETS`, default
  `"replay start"`) into `"replay cam"` and cuts; `Camera_NextPreset` `0x178680` cycles `1..=8` skipping `3`;
  `Camera_GetChaseParams` `0x178968` / `Camera_SetChaseParams` `0x178a28` / `Camera_AdjustChase` `0x178be8` read/write
  `"replay cam"`'s heading, pitch (`±1`), distance (`200..=1200`), and height ratio (`>= 300/dist`, `0.5..=1.9`). In
  `cBxCamera::vf1` `0x177078` (`camera_ctl::frame`), `REPLAY_MODE != 0` skips the wipe-out blend ramp (`+0x20`) and
  evaluates `"replay cam"` for modes `1..=6` and `8` (`"chase far"` for `7` when idle).
- Wired all of these onto `ExactCam` (`camera_host.rs`: `set_replay_mode`, `select_preset`, `next_preset`, `preset`,
  `chase_params`, `set_chase_params`, `adjust_chase`, `replay_mode`, `chase_rider`, plus `step_tick` focus, wipeout
  gate, and `"replay cam"` selection).
- Added `ReplayCamTracks` (`camera_host.rs`) bridging `replaymgr::CamEnv` (`Replay_GenerateCameraTracks` `0x190d40`,
  `ReplayCamTrack_Generate` `0x194d18`, `ReplayCam_InsertCut` `0x190c40`, `Replay_UpdateCamTrack` `0x190c70`,
  `ReplayCamTrack_SeekFrame` `0x1952d8`, `ReplayCamTrack_Advance` `0x195340`, `Replay_ApplyCameraCut` `0x190c28`,
  `ReplayCam_NextCut` `0x190cb8`) directly to `ExactCam`, and added `ReplayCamRes` in `tricky-rs/src/main.rs`
  regenerating the 4 rider tracks once `COMMONOB.CML` is loaded.
- **Verified**: `camera_host::tests::exact_cam_replay_mode_presets_chase_params_and_tracks` (9/9 passing with
  `TRICKY_DISC`), `cargo check --bin tricky-rs`, `function_index.py names`, and `check_no_game_files.py`.
