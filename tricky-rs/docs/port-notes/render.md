# Render system port notes (`SLUS_203.26`)

## Boarder effects, tex-flip, model/mesh-anim, particles & sphere-tree cache (row G7s, `rendertail.rs`, checked: `tests/render_misc_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **Boarder effects & skin memory (`0x123060`, `0x135200`, `0x135268`, `0x136148`, `0x136ea0`, `0x136f88`)**:
  - `RiderSkin_InitMem` initializes the two embedded `MdfMemBank`s at `+0` and `+0x10`.
  - `BoarderRender_ResetEffects` resets all 6 embedded effects (`BoardPuff` `+0`, `BoardTrail` `+0x1c20`,
    `SurfaceSpray` `+0x4b60`, `BoardTrack` `+0x8020`, `BrakeSpray` `+0x99b0`, `SpeedDust` `+0xb600`);
    `BoarderRender_SpawnLandingPuffs` tail-calls `Fx_SpawnLandingPuffs(this+0x99b0, ...)`;
    `BoarderRender_DestructEffects` tears down `SpeedDust` (`+0xb600`) and `BoardPuff` (`+0`) with flags `2`.
  - `BoarderRender_RecordStreaks` samples hand-streak points every 3rd race frame (`race+0x18 % 3 == 0`) when
    `rider+0x130 > 0` or `rider+0x134 > 0` (choosing color from `0x3bc230` / `0x3bc240` / `0x3bc250` using
    thresholds `0x3eaa_d18b` and `0x3f2a_7e78`) into a 7-entry ring at `+0x20`, and every frame samples the
    boarder matrix into a 7-entry ring at `+0x200` while `rider+0x428 == 0x10`.
- **TexFlip & model/mesh-anim (`0x142d40`, `0x142da8`, `0x1499e8`, `0x19aa18`, `0x19aab0`)**:
  - `TexFlip_ApplyFrame` copies `u16` frame handles from `inst->+0xf0[i+1]->+0x44[frame+1]` to
    `this + i*0x48 + 0x34`; `TexFlip_Draw` frustum-culls instance bounds via `gfx` `+0x284` and submits via
    `+0x2ac` with `this+0x10`.
  - `Model_IsBoxCulled` returns `(gfx->vf_284(min, max) != 1) as u32` (1 = visible, 0 = culled).
  - `MeshAnim_AllocFrames` counts animated model parts (`part+0x10 != 0`), allocates `count * 0xd0 + 0x10` bytes
    on `gScriptPool` (`0x345e48`, flags `0x5000_0000`, `"MeshAnimFrames"` `0x38c338`, `0xdeadc0ed` fill),
    initializes each `cMeshAnimFrame` (`cAnimFrame` vtable `0x391b10` -> `AnimFrame_Clear` -> `cMeshAnimFrame`
    vtable `0x391af8` -> `AnimFrame_SetIdentity`), and calls `AnimFrame_SetKey` with `*(f32*)(this+0x24)`.
- **Particles (`0x1d5338`, `0x1d54e0`, `0x1d5570`, `0x1d8b00`, `0x1d98f8`)**:
  - `ParticleSys_SetSpawnPoint` copies `+0xa0` and zeros `+0xb0`/`+0xc0`; `ParticleSys_SetForce` scales by
    `*(this+0xc) / (scale * *(this+0x3c))` into `+0xd0`; `ParticleSys_SetVelocityCone` builds an orthonormal
    spread basis (`+0x70`, `+0x80`, `+0x90 = 0`) around `vel / *(this+0x3c)` using `[1,0,0,0]` when `vel.x == 0`
    else `[0,1,0,0]`, and shifts `+0x60` by `-1.5 * (v70 + v80 + v90)`.
- **Mesh scaling, owned buffers, masked draw, sphere-tree cache & RLE (`0x203d40..0x23b520`)**:
  - `MeshChunk_ScalePositions` walks VIF/DMA qword packets (`qwc = low 16 bits`), skips strip headers, UV block
    (`(n/2)*16 + (0x40 if (n*8)&15 else 0x30)`), and normal block (`(n*6/16)*16 + (0x40 if (n*6)&15 else 0x30)`),
    scales `total_verts` 12-byte xyz floats by `scale`, and skips the trailing packet + `num_morphs` morph packets.
  - `MaskedList_Draw` renders the bounding sphere in red `[1,0,0,1]` and each bit-masked sub-sphere in yellow
    `[1,1,0,0]` via `gfx` vtable `+0x26c`.
  - `SphereTreeCache_Init` / `SphereTreeBufCache_FreeAll` manage the two global octree buffer pools at
    `0x3439a0..0x3439c0` (sizes `sum_{k=0..depth} 8^k`, `0xdeadc0ed` fill).
  - `Rle_Encode` packs literal runs (`-lit`, max `0x7f`) and repeat runs (`run - 1`, max `0x7f`) terminated by `0`,
    preserving the original end-of-buffer decrement when `v1 == end && run >= 2`.
- Checked bit-for-bit across all 26 functions in `tests/render_misc_tail.rs` (reducing `render` `not started`
  from 174 to 148).

## `cPS2GraphicsMan`, `cGraphicsMan`, `cPS2LightMan` & `cPS2GridMesh` virtuals & matrix stack (row G7t, `rendertail.rs`, checked: `tests/render_gfxman_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **Lifecycle (`0x1dbab0`, `0x1ea0c0`, `0x1ea130`, `0x1ea290`)**: `cPS2GraphicsMan::cPS2GraphicsMan` sets
  `+0x10 = 0x393610` and installs `tPS2DrawState` vtable `0x390ad0` on the 4 embedded state slots at
  `+0x3fc + i*0x1c + 0x18`; `~cPS2GraphicsMan` tail-calls `~cGraphicsMan` (`+0x10 = 0x393a20`, `Mem_Delete` if
  `flags & 1`); `~cPS2LightMan` tail-calls `cLightMan::~cLightMan` (`0x1ce110`).
- **Viewport stack, display modes & clear color (`0x1e8928..0x1e9108`, `0x1e9628`, `0x1e9ff0..0x1ea020`)**:
  `vf16_1e8cd8` pushes a `0x34`-byte stack entry at `+0x14 + idx*0x34` (`idx = +0xe4`); `vf23_1e8970` truncates
  its 4 floats `+4..+0x14` via `cvt.w.s`; `vf7..vf11` query the `0x94`-byte display-mode table at `+0x654`
  (index `+0x650`, count `+0x64c`); `vf12_1e8e20` packs `(u32)(rgb * 255.0)` into `+0x1724`; `vf19_1ea020`
  converts four `i32`s to `$f12..$f15` and dispatches virtual `+0x9c`.
- **Matrix stack & fog (`0x1e9128`, `0x1e9880..0x1e9ea8`)**: `vf26`/`vf27` push/pop `0x40`-byte matrices on
  `+0x3f4` (`+0x3f0` depth); `vf29`/`vf31`/`vf32`/`vf33` load, post-multiply, load identity (`0x346440`), and
  translate the top matrix while clearing dirty flag `+0x17d0`. `PS2Render_CalcFog` updates model matrices
  (`0x1e85b0`), computes `clamp((M_5b0 * pt).w * *(+0x63c), 0.0, *(+0x630))`, and returns its truncated `u16`.
- **Trivial virtual stubs (`0x1ea1d8..0x1ea310`)**: 14 no-op, 5 return-0, and 2 return-1 stubs on `cPS2LightMan`
  and `cGraphicsMan`.
- Checked bit-for-bit across all 52 functions in `tests/render_gfxman_tail.rs` (reducing `render` `not started`
  from 148 to 96).

## State pool, mesh cache, display modes, texture wrappers, projection & grid mesh (row G7u, `rendertail.rs`, checked: `tests/render_meshcache_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **State pool & shutdown (`0x1c4158`, `0x1c41a0`, `0x1dc168`, `0x1dd4f0`)**: `PS2Draw_FreeTables` frees `+4`
  and `+0xc`; `Gfx_InitStatePool` clears bucket heads (`0x1c4270`), calls `PS2DrawState_Init(this, this+0xfa28)`,
  and writes sentinel `-1`s at `+0xfa44/+0xfa48/+0xfa5c/+0xfa60`. `vf2_1dc168` tears down INTC 2 / DMAC 1/0,
  render thread `+0x708`, semaphores `+0x700/+0x704`, `TexMan`, `PS2Draw`, and stops VIF1 IRQ (`0x33d7b0`).
  `vf15_1dd4f0` flushes buckets, signals the render thread, flips the `0x198f80`-byte DMA double buffer, resets
  the state pool, updates LODs, and flushes expired mesh cache nodes.
- **Mesh cache (`0x1dea88..0x1dec38`, `0x1dee58`)**: 64 embedded `0x14`-byte nodes (`+0x1870..+0x1d70`) managed
  across 3 doubly-linked lists (heads `+0x1d70`, counts `+0x1d7c`; `node+0xc == 3` means unlinked).
  `PS2Render_FlushMeshCache` deletes list-2 meshes whose `timestamp + 2 <= *(this+0x6c4)` (or all when forced).
- **Display modes & VRAM (`0x1dc210..0x1dc3b0`, `0x1dd450`, `0x1e05d0`, `0x1e0680`)**: `vf6_1dc210` searches
  the `0x94`-byte mode table (`bpp` 24/32 -> psm 1/0, `zbpp` 24 -> zpsm `0x31`); `Render_CalcTexVramSize`
  computes `((color_pages*2) + z_pages) << 5` via jump table `0x393280`; `Gfx_DispatchDisplayMode` validates
  `(psm, zpsm)` pairs via jump table `0x393370`.
- **Texture wrappers, projection & grid mesh (`0x1e1088..0x1e1710`, `0x1e1ec8`, `0x1e1f28`, `0x1e6670..0x1e81f8`)**:
  `vf41_1e10b8` unpacks `.ssh` header type 2/3/5 + CLUT offset `(w0 >> 8) + 0x10`; `vf42_1e1188` permutes its 9
  arguments for `TexMan_RegisterTexture`; `PS2Render_ProjectToScreen` performs `scale * (clip / clip.w) + bias`;
  `GridMesh_PackUV` / `GridMesh_PackNormal` quantize floats by `4096.0` and `32767.0` (`0x46ff_fe00`).
- Checked bit-for-bit across all 32 functions in `tests/render_meshcache_tail.rs` (reducing `render` `not started`
  from 96 to 64).

## VIF1 IRQ, vblank/buffer state, texture block swizzlers & `cPS2VideoPlayer` (row G7v, `rendertail.rs`, checked: `tests/render_irq_video_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **VIF1 IRQ helpers (`0x1c08a8..0x1c09c8`)**: `Gfx_InstallVif1Handler` / `RemoveVif1Handler` manage INTC 5
  with handler `Gfx_Vif1Interrupt` (`0x1c0c70`); `StartVif1Irq` / `StopVif1Irq` reset ids `+0/+4/+8` to `-1` and
  zero the 3 counter pairs at `+0xc..+0x24` (`Gfx_ResetVif1IrqCounts`).
- **Vblank, DMA & double-buffer state (`0x1e3fe0`, `0x1e4060`, `0x1e40a0`, `0x1e40f0`, `0x1e4120`)**:
  `Gfx_OnVblankStart` increments `+0x6f4` and advances state `+0x6d8` `4 -> 5` (signaling `+0x700` via
  `iSignalSema`) once `+0x6f4 >= +0x6f0`; `Gfx_OnVif1DmaDone` advances `1 -> 2` (signaling `+0x700`) or `3 -> 4`;
  `Gfx_BeginBuffer` transitions slot `+0x6dc[*(+0x690)]` `0 -> 1` and returns `1` for `{0, 1}`, `0` otherwise;
  `Gfx_FlushIfIdle` force-flushes the mesh cache when `+0x6d8 == 0`.
- **Texture block swizzlers (`0x1fb4e0`, `0x1fb600`)**: `Tex_SwizzleBlock4` (4-bpp nibble packing via 256-entry
  table `0x340b10`) and `Tex_SwizzleBlock8` (8-bpp byte scatter via 128-entry table `0x340f10`) swizzle 256-byte
  PS2 GS blocks in 4×16×4 loops.
- **`cPS2VideoPlayer` (`0x2ba098`, `0x2ba190`, `0x2ba9f8..0x2bab00`)**: `Init` / dtor save and restore the
  previous 512×448 24-bit display mode, allocate/free a `0x5400`-byte 128-byte-aligned buffer, and clear the
  screen color via `gfx` `+0x6c`; `vf2_2ba9f8` drains up to 10 playback events checking pad 0/1 keys `0xd` and
  `0x64` to set skip flag `+8`, latching buttons on the 10th.
- Checked bit-for-bit across all 18 functions in `tests/render_irq_video_tail.rs` (reducing `render` `not started`
  from 64 to 46).

## Grid-mesh creation, VRAM stats, RefPack texture upload, `StripPacket`, viewport pop & rotate (row G7w, `rendertail.rs`, checked: `tests/render_strippacket_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **Grid-mesh allocation (`0x1decf0`)**: allocates `0x58` bytes from `gScriptPool` (when `flags & 0x4000_0000`) or
  `EAMem_Alloc` (`"GridMesh"` `0x393258`), fills with `0` (`flags < 0`) or `0xdeadc0de`, initializes via
  `PS2GridMesh_Init`, optionally validates via virtual `+0x14` (deleting on failure), and links onto list 1.
- **VRAM formatting & RefPack upload (`0x1e04b8`, `0x1e11d0`, `0x1e1358`, `0x1e2948`, `0x1e4e20`)**:
  `Render_FormatVramStats` binds table `0x33f018` and formats `(w, h, bpp, KB)` via `sprintf` (`0x393268`);
  `vf43`/`vf44` detect `0x10 0xfb` RefPack headers, decode into a temporary `EAMem_Alloc` buffer, clear bit 7
  of byte 0, and call `TexMan_UploadPixels`; `vf85_1e2948` unpacks 4 quantized `i16` quad vertices;
  `Gfx_LoadImageToFrame` flushes cache and calls `Gfx_LoadImage` with framebuffer base `*(this+0x6d0) << 5`.
- **`StripPacket` (`0x1e7e08`, `0x1e7fc0`, `0x1e80a0`)**: builds PS2 DMA/VIF/GIF direct strip packets (`0x521`
  REGLIST `RGBAQ/ST/XYZ2`), padding odd vertex counts with a zero qword, patching the DMA tag (`0x1000_0000 |
  (qwc-1)`) and VIF DIRECT tag (`0x5000_0000 | (qwc-2)`), and submitting via `PS2Render_Submit`. Preserves the
  original `lw` sign-extension on negative `u * q` when packing ST into a 64-bit word.
- **Viewport pop, state block & Rodrigues rotation (`0x1e8c18`, `0x1e9508`, `0x1e9708`)**: `vf17` pops `+0xe4`
  and restores viewport (`+0x9c`) + ortho (`+0xb4`) or perspective (`+0xac`); `vf54` applies all 9 render-state
  fields; `vf34` builds an axis-angle rotation via `Math_SinCos` and post-multiplies `*(this+0x3f4)`.
- Checked bit-for-bit across all 12 functions in `tests/render_strippacket_tail.rs` (reducing `render`
  `not started` from 46 to 34).

## `cPS2GridMesh` init, batch split, DMA/VIF packet build, attribute pack & draw (row G7x, `rendertail.rs`, checked: `tests/render_gridmesh_tail.rs`)

Proven (`SLUS_203.26` disassembly + runner):

- **Batch splitting (`PS2GridMesh_SplitBatches` `0x1e7298`)**: partitions `strips` into VU1 batches fitting
  under `0xde` quadwords (batch 0 header costs 12 qw, subsequent batches cost 1 qw, each strip costs
  `strip_verts * 3 + 1` qw), storing `(qwc, strip_count, vert_count)` triples at `+4/+8/+c` (stride 12) and
  batch count at `+0x1c`. Sums DMA packet quadwords at `+0x30` (`1 + sum(q1+q2+q3+q4+1) + 2`) and returns
  `*(this+0x30) << 4`.
- **DMA/VIF packet builder (`PS2GridMesh_BuildPacket` `0x1e74e8`)**: zero-fills `pkt_buf`, writes the DMAcnt
  header (`(total_qwc - 3) | 0x1000_0000`), emits per-batch `STCYCL(1,1)` + VU1 header UNPACK (`0x6c02_8000 |
  base_vu`, GIFtag `0x302e_4000_0000_0000 | 0x8000 | vc`, `REGS = 0x412`), strip-length pairs (`(strip_verts &
  0xff) * 3, 0`), UV (`0x7500_8000` with `STROW` `0x1000`), normal (`0x7900_8000` with `STROW` `0x8000`), and
  position (`0x7900_8000`) UNPACK blocks, `MSCAL` (`0x130 >> 3` for batch 0, `0x1e0 >> 3` otherwise), populates
  16-byte strip-pointer entries `(strip_verts, pos_ptr, uv_ptr, norm_ptr)` at `strip_tbl`, and terminates with
  `DMAret` (`0x6000_0001`) + `STCYCL(1,1)`.
- **Init (`PS2GridMesh_Init` `0x1e64d8`)**: sets `cPS2GridMesh` vtable (`0x3293f0`), splits batches for
  `rows - 1` strips of `cols * 2` vertices, allocates `2 * pkt_bytes + strips * 32` bytes via `MemPool_Alloc`
  (when `flags & 0x4000_0000`) or `EAMem_Alloc` (`"GridMeshBuf"` `0x3935b8`), fills with `0` (`flags < 0`) or
  `0xdeadc0ed`, builds both double-buffered packets/strip tables, and sets `+0x2c = 0`, `+0x28 = -1`.
- **Attribute packing virtuals (`vf2_1e66e8`, `vf3_1e6820`, `vf4_1e6950`, `vf5_1e6ad8`)**: select the back
  buffer (`+0x28 < 1 ? 4 : 0`), interleave rows `r` and `r+1` across `cols` vertices via `Vec3_PackShort`
  (`0x1e7da0`), `GridMesh_PackUV` (`0x1e7cf8`), and `GridMesh_PackNormal` (`0x1e7d38`), and set dirty `+0x2c = 1`
  (`vf5_1e6ad8` resets `+0x28 = 0` and runs a second pass on offset `+4` when `+0x28 < 0`).
- **Draw virtual (`cPS2GridMesh::vf7_1e6e28`)**: stamps `*(gfx+0x6c4)` on `node+0x10`, flips `+0x28` if dirty,
  recomputes cached matrices (`+0x1770`, `+0x490`, `+0x510`, `+0x5b0`) and selects matrix set / viewport when
  `gfx+0x17d0 == 0`, switches draw state to mode 5, calls `gfx` virtuals `+0x1e4` (shader 3) and `+0x1f4`
  (`tex_id, 0`), builds the `0xf0`-byte `DMAcnt` + `DMAcall` header packet with material + light data, and
  submits via `PS2Render_Submit`.
- Checked bit-for-bit across all 8 functions in `tests/render_gridmesh_tail.rs` (reducing `render` `not started`
  from 34 to 26).

## Display mode, dither matrix, GIF image upload, viewport clamp, 4/8-bpp page swizzlers & `cPS2VideoPlayer` playback (row G7y, `rendertail.rs`, checked: `tests/render_display_swizzle_video_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Display mode & dither (`Gfx_SetDisplayMode` `0x1e06e0`, `Gfx_SetDitherMatrix` `0x1e09e0`)**: validates
  `(psm, zpsm)` via `Gfx_DispatchDisplayMode`, stores dimensions to `this+0x698/+0x69c` and globals
  `0x3bba6c`/`0x3bba70`, maps standard widths `{256, 320, 384, 512, 640}` to GS `MAGH` `{9, 7, 6, 4, 3}`
  at `+0x6b8`, computes framebuffer/Z-buffer pages (`+0x6bc`/`+0x6c0`), VRAM pool base/size (`+0x1714`/`+0x1718`)
  and 24-bit extra-blocks (`+0x1720`), resets GS via `GS_CSR` (`0x1200_1000` bit 3) + `sceGsResetGraph`, flips
  display, and binds Z-buffer (`PS2Draw_SetZBuffer`). `Gfx_SetDitherMatrix` packs 16 3-bit `u64` entries into
  the 64-bit `DIMX` register at `+0x660` with every 4th padding bit cleared.
- **GIF host-to-local transfer (`Gfx_LoadImage` `0x1e4eb8`)**: maps GS PSM `{0, 1, 2/0xa, 0x13, 0x14}` to row
  bytes `{4w, 3w, 2w, w, w>>1}`, waits for `D2_CHCR` (`0x1000_a000`) bit 8 clear, writes chained `0x90`-byte
  `DMAcnt` + `BITBLTBUF/TRXPOS/TRXREG/TEXFLUSH/TRXDIR` + `IMAGE` GIFtag + `DMAref`/`DMArefe` packets in
  Scratchpad RAM (`0x7000_0000`) splitting rows to fit `0x7fff0` bytes per chunk (advancing `src` via EE
  `madd1`), and tail-calls `Dma_SendGifChain(0x7000_0000, 6)`.
- **Viewport clamp (`cPS2GraphicsMan::vf18_1e89c0`)**: when letterbox mode `*(this+0x17d4)` is in `0..3`,
  clamps `y >= *(+0x17d8) * screen_h` and `h <= *(+0x17dc) * screen_h` (using unsigned `u32 -> f32`), records
  the float rect at stack slot `+0xe4` (stride `0x34`), clamps integer `(x, y, w, h)` into `u16[4]` at
  `+0x610`, and tail-calls `PS2Draw_SelectViewport`.
- **Texture swizzlers (`Tex_SwizzlePage4` `0x1fb690`, `Tex_SwizzlePage8` `0x1fb920`, `Tex_Swizzle4`
  `0x1fbbb0`)**: invert block tables `0x341190`/`0x341290`, swizzle `w/32 × h/16` (4-bpp) or `w/16 × h/16`
  (8-bpp) blocks via `0x341110`/`0x341210` and `Tex_SwizzleBlock4/8`, and tile arbitrary power-of-two
  `1..=1024` 4-bpp textures into 128×128 pages (returning `-1` on non-power-of-two sizes), completing all
  `Tex_Swizzle*` functions.
- **`cPS2VideoPlayer` playback & step (`vf1_2ba560`, `vf3_2ba810`)**: `vf1` falls back to `"data/video/eabig.mpc"`
  (`0x3b8ca0`) when `FileSys_Exists` returns 0, allocates MPEG/RGB/stream/chunk/audio buffers (mapping
  `+0xbc` to the `0x3000_0000` uncached accelerated alias), prebuffers until `> 0x63fff` bytes or stream
  state != 1, opens/queues the audio stream, and pumps `vf2`/`Sys_RunPollTasks`/`vf3` until `+0x10 != 0`.
  `vf3` checks `Mpeg_IsEnd`, handles skip/audio-finished close via `VideoPlayer_Close`, or decodes via
  `sceMpegGetPicture`, draws via `VideoPlayer_DrawFrame`, polls `GS_CSR` bit 13 via `Sys_RunPollTasks`, and
  flips display, completing all `cPS2VideoPlayer` functions.
- Checked bit-for-bit across all 9 functions in `tests/render_display_swizzle_video_tail.rs` (reducing
  `render` `not started` from 26 to 17).

## `cPS2GraphicsMan` init, orthographic projection & `Gfx_ProgramDisplay` (row G7z, `rendertail.rs`, checked: `tests/render_gfxman_display_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Graphics manager init (`cPS2GraphicsMan::vf1_1dbad8` `0x1dbad8`)**: allocates 16-byte-aligned blended
  matrices (`0x4010`), 128-byte-aligned VIF buffer (`0x331f40`), lens VIF buffer (`0x8000`), texture manager
  (`0x80`), draw-state pool (`0xfa70`, writing `tPS2DrawState::vtable` `0x390ad0` at `+0xfa40`), and
  `cPS2BezierMan` (`0x5b0`); resets VIF0/VU0/VU1/VIF1/DMAC/GIF and issues a 1-qword scratchpad VIF1 kick;
  creates render semaphores (`+0x700`/`+0x704`) and thread (`Gfx_RenderThreadEntry` `0x1e4120`, priority 5,
  stack `+0x710`); installs VBLANK INTC2 (`0x1e3fa8`) and VIF1 DMAC1 (`0x1e4028`) handlers; loads the default
  4×4 Bayer dither matrix (`0x3931d8`), clears color/scale/fade, sets 512×448 24-bit mode via virtual `+0x30`,
  and calls `PS2Render_ResetMeshCache`.
- **Orthographic projection (`cPS2GraphicsMan::vf21_1dce08` `0x1dce08`)**: writes ortho mode (`1`) and bounds
  to the active viewport stack slot (`+0xe4`, stride `0x34`), builds the GS screen-space ortho matrix (`+0x1730`),
  clip bounds (`+0x17b0`/`+0x17c0`), NDC clip matrix (`+0x570`), guard-band matrix (`+0x4d0`, guard-band sizes
  `896.0356 - 2|cx|` and `1024.0325 - 2|cy|`, GS center `2047.5`), 24-bit (`0x31`) vs 16-bit Z scaling, clamps
  integer viewport rect (`+0x610`), and writes fog/depth constants (`+0x620..+0x63c`).
- **Display programming (`Gfx_ProgramDisplay` `0x1e4288`)**: increments frame counter `+0x6c4`, toggles
  draw/display pages (`+0x6d0`/`+0x6d4`), waits for VIF1/GIF/GS FIFO idle (and optional VSYNC on `GS_CSR`),
  programs GS `PMODE`/`SMODE2`/`DISPFB2`/`DISPLAY2`/`BGCOLOR`, builds the GIF packet at `0x3d1070` (optional
  2-sprite color-fade pass when `+0x668 != 0`, 16-entry A+D GS context reset, and either 14-entry letterbox
  clear or 6-entry full-screen clear based on `*(f32*)(+0x17dc) == 1.0`), flushes cache, and tail-calls
  `Dma_SendGif`.
- Checked bit-for-bit across all 3 functions in `tests/render_gfxman_display_tail.rs` (reducing `render`
  `not started` from 17 to 14).

## `cPS2GraphicsMan` font string draw, screen projection, 3D circle & frustum clip point (row G7z1, `rendertail.rs`, checked: `tests/render_gfxman_draw_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Font string draw (`cPS2GraphicsMan::vf72_1dd9f8` `0x1dd9f8`)**: calls `PS2Render_UpdateModelMatrices`,
  emits 32-byte `ST/XYZ2/ST/XYZ2` sprite entries per glyph resolved by `Font_FindGlyph` in either 2D-ortho
  mode (using `+0x1730/+0x1744/+0x1758/+0x1760..+0x1768`) or 3D-perspective mode (transforming glyph center by
  `+0x1770`, perspective-dividing, and offsetting by `(half_w * m00 * inv_w, half_h * m11 * inv_w)`), builds
  the `0x50`-byte `DMAcnt` + `VIF DIRECT` + `PRIM/RGBAQ` (`rgb * 242.25`, `a * 128.0`) + REGLIST `0x5252`
  header, advances `+0x680`, and submits via `PS2Render_Submit`.
- **Pixel projection (`cPS2GraphicsMan::vf78_1e1730` `0x1e1730`)**: refreshes cached matrices (`+0x1770`,
  `+0x490`, `+0x510`, `+0x5b0`) and selects matrix set / viewport when `+0x17d0 == 0`, projects via
  `PS2Render_ProjectToScreen`, subtracts `(2048 - width/2, 2048 - height/2)` with `i32` truncation, clamps Z
  to `0..=0x00ffffff`, and returns `out_vec4`.
- **Billboarded 3D circle (`cPS2GraphicsMan::vf76_1e3a98` `0x1e3a98`)**: transforms center by current modelview
  (`vf+0xf8`), culls when `z > 3000.0`, selects LOD stride `1/2/4` (`> 750` / `> 2000`) when `step <= 0`,
  lazily initializes the 16-entry unit circle at `0x3d0f70` (`gCircleInit` `0x33f0ac`), builds a closed
  line-strip vertex buffer on the stack (`0x30` stride, ARGB→RGBA scaled by `128.0`), and submits via virtual
  `+0x238`.
- **Frustum clip outcode (`cPS2GraphicsMan::vf77_1e8210` `0x1e8210`)**: refreshes cached matrices if dirty,
  transforms by `+0x1770`, computes `sx = x/w`, `sy = y/w`, tests against `(+0x17b0..+0x17c8)` into bits
  `1/2/4/8/0x10/0x20`, XORing with `0x2f` when `1/w < 0`.
- Checked bit-for-bit across all 4 functions in `tests/render_gfxman_draw_tail.rs` (reducing `render`
  `not started` from 14 to 10).

## `cPS2GraphicsMan` Euler camera matrix & clipped 3D line strip (row G7z2, `rendertail.rs`, checked: `tests/render_gfxman_lines_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Euler camera matrix (`cPS2GraphicsMan::vf28_1e99a8` `0x1e99a8`)**: copies `gIdentityMat4` (`0x346440`) into
  `*(this+0x3f4)`, swaps Y/Z basis axes (`+0x14=0, +0x18=1, +0x24=1, +0x28=0`), post-multiplies Rodrigues
  rotations about X (`-rx`), Z (`-ry`), and Y (`-rz`) via `Math_SinCos`, scales `pos` by `-1.0` via
  `Vec4_Scale` (flipping `w` back to `+w`), writes `cur * neg_pos` into row 3 (`+0x30`), and clears
  `*(this+0x17d0)`.
- **Clipped 3D line strip (`cPS2GraphicsMan::vf70_1e3260` `0x1e3260`)**: refreshes cached matrices if dirty,
  opens a `StripPacket` (`StripPacket_Init`), transforms each `0x30`-byte vertex by `+0x1770` with 6-bit
  frustum outcodes, emits unclipped segments via `StripPacket_Begin`/`AddVertex`, clips entering/exiting/
  crossing segments via `PS2Render_ClipLine` (`0x1e50d8`), and submits via `StripPacket_Destroy(2)`.
- Checked bit-for-bit across both functions in `tests/render_gfxman_lines_tail.rs` (reducing `render`
  `not started` from 10 to 8).

## 6-plane screen-space line clipper (row G7z3, `rendertail.rs`, checked: `tests/render_clipline_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **`PS2Render_ClipLine` (`0x1e50d8`, 5120B)**: clips a 2-vertex line segment (`verts[2]` stride `0x30`, `scr[2]`
  stride `0x10`, `codes[2]`) against all 6 frustum planes in exact order Near (`0x20`, `+0x17b8/+0x17bc`), Far
  (`0x10`, `+0x17c8/+0x17cc`), Top (`0x08`, `+0x17b4`), Bottom (`0x04`, `+0x17c4`), Left (`0x02`, `+0x17b0`),
  and Right (`0x01`, `+0x17c0`), returning 0 on trivial reject after Near/Far/Top/Bottom or 1 otherwise.
- Near/Far compute `t = (s0.w - w_clip) / (s0.w - s1.w)` and perspective-correct `t_attr = (t * s1.w) / w_clip`;
  Top/Bottom/Left/Right use linear `t`. Preserves the original unsigned-subtraction (`c1.wrapping_sub(c0)` as
  `u32 -> f32`) color-channel interpolation when `c1 < c0`.
- Checked bit-for-bit across all 6 planes and ~40 randomized/edge cases in `tests/render_clipline_tail.rs`
  (reducing `render` `not started` from 8 to 7).

## Final 7 `render` functions: FP register save/restore, VIF1/VBLANK/DMA handlers, render thread & cached `CullBox` (row G7z4, `rendertail.rs`, checked: `tests/render_final_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **FP register context & VIF1 IRQ (`Gfx_SaveFpRegs` `0x1c09d0`, `Gfx_RestoreFpRegs` `0x1c0b60`,
  `Gfx_Vif1Interrupt` `0x1c0c70`)**: `SaveFpRegs`/`RestoreFpRegs` save and reload all 32 FPRs `$f0..$f31` as
  sign-extended 64-bit slots (`mfc1`/`sd`, `ld`/`mtc1`). `Gfx_Vif1Interrupt` saves FP regs, writes `8` to
  `VIF1_FBRST` (`0x1000_3c10`) when `VIF1_STAT & 0x400 != 0`, increments `*(gVif1Irq + 0xc)`, restores FP
  regs, executes `sync`/`ei`, and returns 1.
- **Cached AABB frustum cull (`cPS2GraphicsMan::vf81_1e1e68` `0x1e1e68`)**: invokes VU0 micro program `0x320`
  (`cull::box_test`) on the cached clip matrix at `this+0x510` (sibling of `vf80_1e1e10`).
- **INTC/DMAC wrappers (`Gfx_VblankStartHandler` `0x1e3fa8`, `Gfx_Vif1DmaHandler` `0x1e4028`)**: assert
  `cause == 2` / `ch == 1` (trapping via `break` otherwise), invoke `Gfx_OnVblankStart` / `Gfx_OnVif1DmaDone`,
  execute `sync`/`ei`, and return 1. Added COP0 `ei`/`di` (`0x4200_0038`/`0x4200_0039`) as single-threaded
  no-ops in `tools/r5900/src/exec.rs`.
- **Render thread loop (`Gfx_RenderThread` `0x1e4140`)**: waits on semaphores `+0x700` and `+0x704`; on state
  `5` clears active buffer slot and state `0` and calls `Gfx_ProgramDisplay(this, 1, 0)`; on state `0` with
  slot `*(+0x6e8) == 2` advances `+0x6e4`, sets slot `3` and state `1`, flushes cache, and kicks VIF1 chain
  DMA (`D1_TADR = *(+0x6ec)`, `D1_CHCR = 0x185`); on state `2` writes a `0x7000_0000` DMAend tag at `*(+0x694)`,
  invokes optional callback `*(+0x1d88)(*(+0x1d8c))`, sets state `3`, flushes cache, and kicks `D1_TADR = *(+0x694)`
  / `D1_CHCR = 0x185`; signals semaphore `+0x704`.
- Checked bit-for-bit across all 7 functions in `tests/render_final_tail.rs`, bringing **`render` to 0
  `not started`** (every game system in `SLUS_203.26` is now at 0 `not started`; only `lib-snd: 264` remains).

## `render` X3l check batch 1 (`0x135258..0x1d5180`, 20 functions, `render_x3_check.rs`, checked: `tests/render_x3l_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Boarder render, mesh anim & text-box (`BoarderRender_EmitBrakeSpray` `0x135258`, `BoarderRender_UpdateLighting`
  `0x135eb8`, `cTexFlip::cTexFlip` `0x142ac8`, `MeshAnimNode_Start` `0x146f40`, `TextBox_Destruct` `0x14f390`,
  `MeshAnim_ApplyFrames` `0x199258`, `MeshAnimNode_GetFrameMatrix` `0x1998d0`)**: `UpdateLighting` samples world
  light (`0x25a160`), blends ambient toward `lighting+0x84..+0x8c` via `0x102f80(blend)`, scales ambient and 3
  directional lights by `lighting+0x90`, adds `extra+0x4b84`, and sums ambient + 3 lights into `+0x470`.
  `MeshAnimNode_Start` populates per-piece spin rates (`+0x340`), VU0-normalized random axes (`+0x1c0`), and
  randomized initial velocities (`+0x540`).
- **Section parser & `cPS2Device` (`Parse_FindSection` `0x179d98`, `Parse_SkipSpace` `0x17a148`,
  `Parse_IsSectionEnd` `0x17a1a8`, `Parse_SkipLine` `0x17a208`, `cPS2Device::{cPS2Device,vf9,vf1,vf2}`
  `0x17ac40..0x17b640`)**: `cPS2Device::cPS2Device` installs vtable `0x0038_5908`, sets `+0x14`/`+0x18` to
  `32768.0`, `+0x30`/`+0x84`/`+0x88` to `-1`, and `+0x48`/`+0x80` to `1`; `vf1` accepts buttons `< 14` except
  `7` and `8` when `+0x4c != 0`; `vf2` returns `u8[+0x68 + idx] / 255.0`.
- **PS2 draw state pools, matrix/viewport caches & particles (`Gfx_InitStatePools` `0x1c4088`,
  `PS2Draw_SelectMatrixSet` `0x1c4650`, `PS2Draw_SelectViewport` `0x1c4c38`, `cSnowFallMan::~cSnowFallMan`
  `0x1c9ae8`, `ParticleSys_RandomizeFactors` `0x1d5180`)**: `Gfx_InitStatePools` allocates `0x8000` + `0x40000`
  bytes (`0xdeadc0ed` fill), stamps `0x0039_0ad0` vtable into all 4,096 `0x40`-byte state slots at `+0x18`, and
  tail-calls `0x1c41a0`. `SelectMatrixSet` / `SelectViewport` deduplicate against `+0x20` (`0x180` stride) /
  `+0x3024` (`8` stride) and write active slot to `+0xfa5c` / `+0xfa60`, clearing `+0xfa54`.
- Checked bit-for-bit across all 20 functions in `tests/render_x3l_tail.rs` (`render` `ported` 37 -> **17**,
  total `ported` 509 -> **489**, total `checked` 5,721 -> **5,741**).

## `render` X3m final check batch (`0x1d8488..0x2b9fd8`, 17 functions, `render_x3m_check.rs`, checked: `tests/render_x3m_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Factories & particle init (`ParticleNode_InitMem` `0x1d8488`, `PS2LightMan_Create` `0x1db9f0`,
  `PS2GraphicsMan_Create` `0x1dba58`, `PS2VideoPlayer_Create` `0x2b9fd8`)**: `ParticleNode_InitMem` returns `a0`.
  `PS2LightMan_Create` allocates `0x90` bytes (`0x2ccf70`), fills `0xdeadc0de` (`0x2cc808`), calls `0x1ce0f0`,
  and installs vtable `0x0039_3958`. `PS2GraphicsMan_Create` allocates `0x1da0` bytes, fills `0xdeadc0de`, and
  calls `0x1ea0c0`. `PS2VideoPlayer_Create` reads `*0x003b_b978` flags, dispatches to `0x23d3b0` (bit 30 set) or
  `0x2ccf70` (`flags & 0x03ff_ffff`), fills `0` (bit 31 set) or `0xdeadc0de`, and constructs via `0x2ba098`.
- **VU1/VIF packet builders (`cPS2GraphicsMan::{vf99_1dee80,vf101_1df120,vf100_1df2d8}` `0x1dee80..0x1df2d8`)**:
  advance `this+0x680` writing DMA/VIF headers (`0x6000_0000 | (count*4+9)`, `0x6000_0008`,
  `0x1000_0002 | (count*4)`), VIF `FLUSH` (`0x8800 << 45`), `UNPACK` headers, matrix/lighting qwords from
  `this+0x17f0..0x1870` (`vf101` first scales `this+0x17f0..0x1830` by `1.0 / scale`), per-element 64-byte blocks,
  `MSCAL 0xe` (`0x1400_000e`) trailers, and update the `*(this+0x470)` packet cache tag (`8`) / dirty flag
  `this+0x474`.
- **Brightness/fade & model matrices (`Render_SetColorScale` `0x1e0db8`, `Gfx_GetBrightness` `0x1e0eb8`,
  `Render_SetFade` `0x1e0fb8`, `PS2Render_UpdateModelMatrices` `0x1e85b0`)**: color scale and fade clamp to
  `[0.0, 1.0]` and quantize via `0x2f79a8(x * 128.0)` into `this+0x66c..0x678`; `Gfx_GetBrightness` converts
  unsigned `u32` back via `* (1.0 / 128.0)`. `PS2Render_UpdateModelMatrices` early-outs on `this+0x17d0 != 0`,
  computes 3 VU0 4x4 products (`+0x1770 = +0x1730 * *+0x3f4`, `+0x490 = *+0x3f4`, `+0x510 = +0x4d0 * +0x490`,
  `+0x5b0 = +0x570 * +0x490`), and calls `0x1c4650(*(this+0x480), this+0x490)` and
  `0x1c4c38(*(this+0x480), this+0x610)`.
- **Texture swizzle, MPF, sphere-tree cache & GIF DMA (`Tex_Swizzle` `0x1fbe98`, `MpfFile_Open` `0x208468`,
  `MpfFile_AddPart` `0x208488`, `SphereTreeCache_Get` `0x238f50`, `Dma_SendGif` `0x2403a8`,
  `Dma_SendGifChain` `0x2408c8`)**: `Tex_Swizzle` validates power-of-2 dims in `1..=1024`, tiles into `128x64`
  blocks through two `0x2000`-byte scratch buffers calling `0x1fb920(a0, 0x80, 0x40, buf0, buf1)`.
  `SphereTreeCache_Get` selects small (`0x3439a0..ac`) vs large (`0x3439b0..bc`) ring caches against
  `*0x3439c0`, fast-paths `tags[slot] == id`, scans, or loads via `0x239b20`. `Dma_SendGif`/`Dma_SendGifChain`
  optionally wait on `D2_CHCR & 0x100`, clear `GIF_MODE` (`0x1000_3010`), remap SPR addresses `> 0x6fff_ffff` to
  `(addr & 0x3ff0) | 0x8000_0000`, write `D2_MADR`/`D2_QWC` or `D2_TADR`, and start `D2_CHCR` (`0x101`, `0x104`,
  or `0x144`).
- Checked bit-for-bit across all 17 functions in `tests/render_x3m_tail.rs`, bringing **`render` to 100% `checked`**
  (`render` `ported` 17 -> **0**; total `ported` 489 -> **472**, total `checked` 5,741 -> **5,758**).

## X3r animation runner check (proven, SLUS_203.26)

All 6 remaining `animation` functions (`AnimObjectNode_RefitBox` `0x198fc0`, `cAnimComboNode::Update` `0x19a218`, `AnimComboNode_ApplyFrames` `0x19a478`, `cAnimTexFlipNode::Update` `0x19a778`, `cAnimFrame::vf1_1cb300` `0x1cb300`, `AnimCurve_FindSegment` `0x1cb770`) are ported 1:1 in `tricky-rs/game/src/small_sys_x3r_check.rs` and checked bit-for-bit against `r5900::Runner` in `tests/small_sys_x3r_tail.rs` (`animation` 100% `checked`, 162/162). `cAnimFrame::vf1_1cb300` and `AnimCurve_FindSegment` are verified with zero stubs.
