# Board and particle effects: how the original works

Part of the port notes (index: [README.md](README.md)); units and wording as described there.

## Board effects (`Boarder_UpdateEffects` 0x1350c0)

- Surface spray (`Fx_SurfaceSpray` 0x1311b0), ground: rate = 0.006·s·(1 + 149·steer²)·surfRate per second (s cm/s);
  velocity = v + side·steer·1.1·s, lateral spread 300 cm/s (beyond 450: spread |lat| − 150, lat → mid(lat, ±450)),
  forward halved with full spread; box ±15 cm × ±90 cm; gravity 100 cm/s²; no drag. Air: 70/s ×0.94667 a tick down
  to 10/s, × min(s/277.8, 1); rails 30/s.
- Surface rows (rate, size cm, life s): snow 0.075/3.0/0.136–0.243, off-track 0.159/4.3/0.30–0.45, powder
  0.505/7.85/0.36–0.58, ice 0.2/1.2/0.10–0.27, show-off ramp 1.854/2.56; rock/metal surfaces give sparks instead.
- Brake fan (`Fx_BrakeFan_Update`): |brake| > 0.7: 12 rays ±30–55° off forward at c·(1 − u⁴)·(0.8–1.2),
  c = clamp(0.54·s, 72, 608), up 0.4; ×0.982 a tick; life 1 s; next after 0.25·(1 − 0.000986·c) + U·0.08 s.
- Landing: clamp(0.0009·|vn|, 2, 8) puffs; a 25-point splash ring when |vn| > 549 cm/s. Carve dust, powder puffs,
  brake puffs and a 100-point board track (new point every 110 cm, fading by count) as well.

### The board track in the app (row G7f3b; `src/tracks.rs`)

Each rider's track is now the game's own code. `Fx_BoardTrack` 0x132648 (`boardtrack::board_track`, checked in
G7f) runs every frame on the rider's state:
- the surface, motion and hit kind;
- the board's four corners (`pose::board_corners` on `Rider::board_bone_frame`, row G7f3a);
- the velocity (+0x150), the normal (+0x2a0) and the ground point (+0x2d0);
- the brake (+0x1fc) and the steer (+0x214).

`Fx_BoardTrack_Draw` 0x1331a8 (`board_track_draw`) draws the strips into two meshes, chosen by the blend state
the draw sets:
- state 4, the shade scale −0x40: weights only where the shading is negative, so the side away from the light is
  darkened (black at the weight / 128);
- state 8, the scale 0x80: the lit side, added on.

The meshes sit at the player, because the draw takes the origin quad × 10 from every point. That makes the
vertices relative to the player, as the old mesh's were.

STANDINs:
- the ground point is the rider's place;
- in motions 5 and 6 the two skeleton vectors are the board's middle corners (row G5);
- the light set is a fixed sun with ambient 0.25 and one light of weight 0.5 from up and to one side (the rider's
  lights, row G7b);
- the strip is untextured (the track texture's u and v unused), so the lit pass is added at a fifth.

Seen on gari (autoplay, 34 s in): the player's and the leader's tracks, about 1,200 vertices a pass. The dark
pass's weights reach 0.4 and the lit pass's 0.96, and the strip reads as a groove behind the board. The old
hand-written trail (a point every 110 cm, 5.1°, 10 cm of width, our fade) is gone. `TRICKY_TRACKDBG` prints the
player's strip state and both passes' counts every frame.

### Board effects in the app (row E1b2g3; `src/spray.rs`)

`tricky-rs/src/spray.rs` now runs the game's ported board effects in place of the old LCG flake pool, drawing
every random number from `Rand_Fx` 0x23d4a8 (`tricky_game::rand::rand_fx`):
- `Boarder_UpdateEffects` 0x1350c0 (`effects::plan(1, 0)`): `Fx_BoardPuff_Update` 0x12eca8 (`puff::puff_update`),
  `Fx_BoardTrail_Update` 0x12fef0 (`boardtrail::update`), `Fx_SurfaceSpray` 0x1311b0 (`surfacespray::update`),
  `Fx_BrakeSpray_Update` 0x12e6e8 (`brakefx::brake_update`, running `Fx_BrakeFan_Update` 0x12d108), and
  `Fx_SpeedDust_Update` 0x12f4c0 (`puff::dust_update`); `Fx_BoardTrack` 0x132648 stays in `src/tracks.rs`
  (it makes no `Rand_Fx` draws).
- Landing puffs and impact sprays: `Fx_SpawnLandingPuffs` 0x12e0e8 (`brakefx::spawn_landing_puffs`, runner-checked
  in `tests/brakefx.rs`) calling `Fx_LandingSplash` 0x12ccc8 (`splash::landing_splash`, runner-checked in
  `tests/splash.rs`) and `Fx_Spray_SpawnParticle` 0x12e330 on clean landings (`Rider::land_puffs_vn`), plus
  `Fx_BrakeSpray_Emit` 0x12e008 (`brakespray::emit` -> `splash::emit_at_point` 0x12c7e0) on `Rider::crash_spray`.
- Spin-boost glow trails (`cBoarderRender::vf7` 0x1356f8 on `rider+0x13c`, `Rider::spin_timer > 0`): two
  `cParticleMan` trail groups (`ParticleGroup_Add` 0x1d9060, `ParticleGroup_UpdateTrail` 0x1d9208,
  `ParticleGroup_Remove` 0x1d9138) using the exact `0xe0`-byte config from `0x135758..0x135900` (texture `str3`).
  Their tips (row E1b2g9, proven from 0x135904..0x135b8c and 0x135c8c..0x135e4c): the skeleton's matrices
  `*(rider+0x4494)+4`, the first trail (+0x3f0) at hand bone 12 (+0x330) from arm bone 11 (+0x2f0), the second (+0x3f4)
  at 8 (+0x230) from 7 (+0x1f0): the hand moved 3.0836 (0x40445956) on along the arm. As they are added the
  direction is by the FPU (`Vec3_Dot` 0x137140, its root, `Vec3_Div` 0x137108; the difference itself for length 0),
  w 1; each tick by VU0 (four lanes, `vrsqrt`, `Vec4_Scale` 0x102f50). `riderdraw::trail_tip`, on the pose's
  `body_world_mats` in `src/spray.rs`. Before, the tips were 110 cm ahead of the board and 35 cm to its sides (a
  guess), so the trails did not leave the hands.
- Drawing: `BoarderRender_DrawEffects` 0x135170 (`boardfx::draw_effects` -> `puff_draw`, `trail_draw`,
  `fxdraw::surface_spray_draw`, `spray_draw` -> `fxdraw::spray_draw_particles`, `fxdraw::speed_dust_draw`) and
  `cParticleMan::vf2` 0x1d9900 (`particleman::draw` -> `draw_slot`). `Fx_SurfaceSpray_Draw` submits its 20-quadword
  blocks through `particledraw::draw_program6` 0x1e2a60 into VU1 program 6 (`particlevu::run6`), whose kicked GS
  sprites are unprojected back into world space (as `src/snow.rs` does for program 7); `+0x240` sprites and
  `+0x220` strips bucket by `(texture, GS ALPHA mode)` (`0x48` additive for modes 5/8, `0x46` multiply for 4,
  `0x44` alpha blend for 3).

STANDINs left in `src/spray.rs`:
- fixed snow light colour (`LIGHT_COLOUR`) matching `src/tracks.rs`'s fixed sun (for `*(rider+0x5ae0) + 0x470`, G7b);
- ground point as `rider.pos` on snow (as `src/tracks.rs`);
- the spin-boost trails' tips in front of the board bone frame, only for a rider with no skeleton (no animation).
- a soft dot for the particle sprites without the player's disc. With TRICKY_DISC the sheet is the game's (row
  E1b2g8, below).

**The particle sheet from the disc (row E1b2g8, proven):** `EffectsLoader_LoadTextures` 0x1caef8 loads
`data/textures/particle.ssh` (0x391860) and finds its 38 shapes by the 12-byte name rows at 0x33edf0
(`Shape_FindByName` 0x2c2528; a name not found leaves 0 in its slot; `mip1` is named twice, both slots get the
first). `particles::sheet` (`src/particles.rs`) does the same once for the level emitters, the board effects
(`src/spray.rs`) and the snowfall (`src/snow.rs`, slot 19 `str2`), each texture as the GS draws a texel modulated
by the vertex colour (`ssh::Image::rgba_modulated`, the vertex colours being given as colour / 0x80). The PNG export
it replaces was `rgba_full_range` (colours ×255/128), so the sprites drawn from it were up to twice as bright as
the game's.

## Particle emitters (`Emitter_InitFromRecord`, `PBurst_*`, VU1 microcode at 0x31c288)

- type2Sub0: U0 N particles born evenly over U2 s (U2 < 0: continuous, recycled every T = U5 + U7/2, pre-warmed);
  U1 trail copies (copy j drawn at age − j·U8, alpha × (1 − j/U1)); U3 drag k (1/s); size U4 ± U6/2; life
  U5 ± U7/2; origin U9..11 + u·(U12..14) + u·(U15..17) and velocity U18..20 + u·(U21..23, U24..26, U27..29)
  through the instance matrix (u ∈ [−½, ½)); acceleration U30..32 world; pos(t) = P + W t + (V − W)/k ·
  f(min(k t, 2.7)), W = accel/k, f(x) = 0.73x − 0.113x²; colour (×128) c0 → c1 over T plus random c2, c3
  (keys at U33.., U37.., U41.., U45.., alpha first); U49 texture in particle.ssh (part, snfl, clod, spry, halo,
  ...), U50 blend (0 additive, 1 alpha, 4 darken). Collision-slot emitters burst on contact; sub-type 2 bursts at
  the rider's hit point (cap 1 per AI, 3 per human).
- The emitter's setters (proven, read in Ghidra; called by `ParticleSys_Create` 0x1d8490 and `Fx_SurfaceSpray`
  0x1311b0; emitter = system+0x10, +0x3c its time scale): `ParticleSys_SetSizeRange` 0x1d52e8 (min, max → +0x10
  max − min, +0x18 min − (max − min)), `ParticleSys_SetLifeRange` 0x1d5300 (the same, × +0x3c, at +0x14 / +0x1c),
  `ParticleSys_SetSpawnPoint` 0x1d5338 / `_SetSpawnLine` 0x1d5380 / `_SetSpawnQuad` 0x1d5418 (origin +0xa0 and its two
  spread axes +0xb0, +0xc0), `ParticleSys_SetVelocityBasis` 0x1d5790 / `_SetVelocityCone` 0x1d5570 (velocity +0x60 and
  three spread axes +0x70, +0x80, +0x90, each ÷ +0x3c, +0x60 less 1.5 × their sum), `ParticleSys_SetForce` 0x1d54e0 /
  `_ClearForce` 0x1d5548 (+0xd0), `ParticleSys_SetColors` 0x1d58e0 (+0xe0 start colour less 1.5 × (c2 + c3), +0x110
  (c1 − c0) ÷ (life × +0x3c), +0xf0 / +0x100 the random c2, c3). `ParticleGroup_UpdateTrail` 0x1d9208 (from
  `cBoarderRender::vf7` 0x1356f8): moves a group slot's particles and spawns new ones along the segment from the last
  point, five `Rand_Fx` draws each.
- Level emitters (`E1b2g4`, `tricky-rs/game/src/emitter.rs` checked word for word in `tests/emitter.rs`, hosted in
  `tricky-rs/src/particles.rs`): proven in `SLUS_203.26` that all five callers of `ParticleSys_Create` 0x1d8490 are
  `cEmitterNode::cEmitterNode` 0x147cf8 / 0x147d78 (wake/world emitters), `cParticleNode::cParticleNode` 0x147f88 /
  0x148028 (controller emitters, calling `ParticleNode_SetLifetime` 0x1d8ac8 when continuous), and
  `CollideEmitterNode_CreateParticles` 0x148748 (collision burst emitters). `ParticleSys_Create` 0x1d8490 builds a
  0x170-byte system (`+0` lifetime, `+4` texture index, `+8` blend kind `0..10`, `+0x10..+0x150` emitter block,
  `+0x150..+0x170` AABB), drawing its 9 `Rand_Fx` factors via `ParticleSys_RandomizeFactors` 0x1d5180 (0x1d85c4),
  setting time to `max_life` when continuous (`dur < 0`) or `0` when one-shot, and computing the analytical AABB via
  `ParticleSys_CalcBounds` 0x1d5b60 (7 spawn corners — omitting the `(1,1)` force corner, matching the original —
  plus VU1 program 6 trajectories at `t_max` and the six positive axis extrema `(W_c / (V_ext − W_c) + 0.73) *
  4.424779` clamped to `2.7`). `ParticleNode_Update` 0x1d8b20 runs `ParticleSys_StepEmitter` 0x1d5a30 (`Rand_VuNext`
  0x1d5a08 on wrap) for continuous systems and `ParticleSys_AdvanceTime` 0x1d59f0 counting lifetime down by 1/60 to 0
  for one-shot bursts. `src/particles.rs` drops its `hash()` / `u()` stand-in and draws every system through
  `particledraw::particle_sys_draw` 0x1d8bc8 (`cull::box_test` -> `draw_program6` 0x1e2a60 -> `particlevu::run6`).
- `cParticleMan` (`tricky-rs/game/src/particleman.rs`, E1b2g3a, checked word for word in `tests/particleman.rs`):
  12 trail slots (`0xf0` bytes each from `+0x10`; `+0xc` active count) sharing a pool of 250 (`0xfa`) particles of
  `0x80` bytes (`+0xb50` base, `+0xb54` free count, `+0xb58` free head, `+0xb5c` used count; 32,000 bytes allocated
  by `ParticleMan_Init` 0x1d8e30 and filled with `0xdeadc0ed`). `ParticleGroup_Add` 0x1d9060 claims the first free
  slot and copies `0xe0` bytes of config (`slot+0x10`); `ParticleGroup_Get` 0x1d9108 returns `slot+0x10` when
  `slot < 13` (original bound `0xd`) and in use; `ParticleGroup_Remove` 0x1d9138 returns live particles to the pool
  via `PoolList_Push` 0x1d9018 and clears the slot. `ParticleGroup_UpdateTrail` 0x1d9208 (called by
  `cBoarderRender::vf7` 0x1356f8): shifts `+0xb0 → +0xc0`, stores `pos` with `w = 1`, sets emitter velocity `+0xd0`
  to `vel + 0.14930607 * ((pos - prev_pos) - vel)` (`w = 1`, `Vec4_Scale` 0x102f50); walks the slot's doubly-linked
  list, retiring `life == 0` nodes (`PoolList_Push`) and stepping living ones (`colour += colour_step`, `prev_pos = pos`,
  `size += size_step`, `vel *= drag (+0x80)`, `pos += vel + gravity (+0x90)` with `w = 1`, `life -= 1`); draws once
  from `Rand_Fx` (`u ∈ [-1, 1)`) for `rate + rate_var * u + accum`, truncates to `n` and stores fractional remainder
  in `accum (+0x18)`; spawns `n` particles, taking 5 `Rand_Fx` draws each (life, start/end size, start/end colour)
  **before** calling `PoolList_Pop` 0x1d8fd8 (returning 1 immediately if the pool is empty), computing `1 / life`
  (`div.s`) for colour/size step and prepending to the slot head. `cParticleMan::vf2` 0x1d9900 sets blend 3 /
  depth-bias 0.08 and calls `ParticleMan_DrawSlot` 0x1d9700 per active slot (emitter glow sprite on texture 0x1c,
  size `18.871937`, uv `0..0.5`, alpha `glow_alpha * 1.6129689 + 0.37703115`, rgb `0.9979741, 0.998004, 0.9905221`,
  then each particle on `slot+0xa0`, uv `0..1`). `cParticleMan::~cParticleMan` 0x1d8f50 frees `+0xb50` if non-null.
- Surface table words used by the effects (proven, E13; values in `tricky-rs/game/src/surface.rs`): ground spray
  (`Fx_SurfaceSpray` 0x1311b0, ground motion, not surfaces 9, 13, 18, 19, which spark) takes [13] rate, [14] size
  × 0.8–1.2, [15] [16] lives, [17] sprite index (gApp+0x30), [18] pull of the light colour (rider+0x5ae0 +0x470)
  toward its grey, [19] brightness added, [20] alpha × 128, [21] draw mode. Board trail (`Fx_BoardTrail_Update`
  0x12fef0, ground only, |e| > 0.3 with e = steer·(1 − |rider+0x1fc|), sign by stance): width [22]·(|e| − 0.2), tilt
  ±[23] along the normal, bend [24]·speed·e eased 1/30 a tick. Splashes (`Fx_LandingSplash` 0x12ccc8,
  `Fx_Splash_EmitAtPoint` 0x12c7e0): none if [22] < 0.02, ring size [22]·0.8.
- **Board snow track texture (row X1d, proven):** `Fx_BoardTrack_Draw` `0x1331a8` reads `*(gApp[0x30] + 0x5c)`,
  which is slot `0x5c / 4 = 23` of `EffectsLoader_LoadTextures` `0x1caef8` (`TEX_NAMES[23]` = `"tral"` in
  `data/textures/particle.ssh`). `src/tracks.rs` now binds `"tral"` (with repeat U/V sampling) on both the
  shaded (blend 4) and lit (blend 8) track meshes using `boardtrack::Vertex`'s `(u, v)` coordinates and full
  vertex brightness (`1.0`) on the lit pass, falling back to untextured strips only when `TRICKY_DISC` is absent.
