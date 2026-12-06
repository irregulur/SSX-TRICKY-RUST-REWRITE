# Math library: how the original works

Part of the port notes (index: [README.md](README.md)); units and wording as described there.

## Sine, cosine, arcsine, arctangent (E14; ported exactly in `tricky-rs/game/src/math.rs`, checked bit for bit)

- `Math_Sin` 0x250d60, `Math_Cos` 0x250e98: quadrant q = trunc(x·0.63661975 ± 0.5) (sign of x), r = x − q·1.5707964;
  sine polynomial (((r²·2.7557319e-6 − 0.0001984127)r² + 0.008333334)r² − 0.16666667)·r²·r + r, cosine polynomial
  (((r²·2.4801588e-5 − 0.0013888889)r² + 0.041666668)r² − 0.5)r² + 1; odd q swaps them; sin negated when q & 2,
  cos when (q + 1) & 2.
- `Math_SinCos` 0x250c10: one sine polynomial ((… − 0.16666667)r² + 1)·r and cos = √(1 − s²), placed by q & 3.
- `Math_Asin` 0x250fd0: |x| ≤ 0.70710677: x + x·P(x²); beyond, ±(π/2 − √t·(1 + P(t))), t = 1 − x². P(t) =
  t(A1 + t(A2 + t(A3 + t·A4))), A = 0x3e2bba25, 0x3d8a908b, 0x3d55033a, 0x3d6137ab ($gp − 0x7ff0..).
- `Math_Atan` 0x2510f8: the same P on t = x²/(x² + 1) inside ±1 (√t(1 + P(t)), sign of x), and on t = 1/(x² + 1)
  outside (±(π/2 − √t(1 + P(t)))).
- `Math_AngleDiff` 0x1741d0: d = a − b, n = floor(d·0.15915494 + 0.5) (truncate, then − 1 if above), d − n·6.2831855.
- `Math_Hermite` 0x1704b0: cubic Hermite in the order ((2t³ − 3t²)p0 + p0) + (−2t³ + 3t²)p1 + ((t³ − 2t²) + t)m0 +
  (t³ − t²)m1.

## The header's constant vectors (row X2a, proven)

Forty static initializers (`StaticInit_*`, 124 bytes each, from `StaticInit_PrewindControl` 0x105b10 to
`StaticInit_Spline` 0x251b20) do one thing: write a header's three constant vectors, x y z only, 0x10 apart, at the
including file's own copy: (1, 0.966, 0), (1, 0.474, 0), (1, 0.0757, 0.002) (bits 0x3f76e979, 0x3ef2fec5,
0x3d9b3d08, 0x3b03126f). `tricky_game::statics` keeps the forty places (`HEADER_INITS`) and writes them
(`init_header_vectors`); `tests/statics.rs` runs each original on random memory around its place. The 284-byte ones
(`StaticInit_PostAI`, `_Boarder`, `_Lesson`, `_HUD`, row X2b) write six more words-groups first, in one of two
layouts (`WIDE_A` for PostAI and HUD, `WIDE_B` for Boarder and Lesson; 0x60 bytes, then the vectors at +0x60:
`init_wide`), checked by the same test.

## The copied small helpers (row X2c, proven)

`tricky_game::copies`, checked in the runner (`tests/copies.rs`, 12,000 cases, 10 of 12 mutants caught, the two
left equivalent: a self-copy, a zero written over a zero). The 28 `Vec4_ScaleCopy*` are byte-for-byte
`Vec4_Scale` 0x102f50 (`vmulx`); `Vec3_Assign`/`Mem_Copy4`/`Float_Assign` are `memcpy` of 12/4/4 bytes unless
source and destination are the same (then `v0` is left as it was); `Rand_Init` copies 24 bytes from 0x3a4a00;
`Vec3_PackShort` writes x, y, z × 32767 (0x46fffe00, `cvt.w.s`) as halfwords at `base + 6i`;
`PtrArray_FreeAll` frees and clears each set pointer, re-reading the (signed) count every pass, then zeroes it.

## Remaining `common` helpers (row E1l, proven, checked in `tests/common_replay_tail.rs`)

- `Quat_RotateByVecToVec` 0x250728 (`tricky_game::orient::rotate_by_vec_to_vec`, 5,000 cases): identical to
  `Quat_RotateVecToVec` 0x2508b8 except the final quaternion product is right-multiplied (`q · delta`) instead of
  left-multiplied (`delta · q`).
- `Vu0_CopyOutData` 0x257708 (`tricky_game::terrain::vu0_copy_out_data`, 500 cases; `tools/r5900` maps VU0 data
  memory `0x11004000..0x11005000`): copies 10 × `0xa0` = `0x640` bytes (100 quadwords, the 10 × 10 patch grid)
  from VU0 data memory `0x11004200` into `$a1`.
- `Vu0_GetVi1` 0x257780 (`tricky_game::terrain::vu0_get_vi1`, 2,005 cases): `cfc2 $v0, vi1` (returns VU0 integer
  register `vi1`, zero-extended to `u32`).

## `common` X3q final check batch (`0x102f50..0x2576a8`, 15 functions, `common_x3q_check.rs`, checked: `tests/common_x3q_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **Vectors, matrices & colour (`Vec4_Scale` `0x102f50`/`0x170440`, `Vec4_Set` `0x10c120`/`0x14f5f0`, `Vec3_Div`
  `0x137108`, `Vec3_Dot` `0x137140`, `Mat4_TransformVec4` `0x178078`, `Color_SetRGB` `0x182040`,
  `Mat4_ToPosQuat` `0x2504f0`)**: `Vec4_Scale` multiplies all 4 lanes via VU0 `vmulx.xyzw`; `Vec3_Div` multiplies
  by `1.0 / denom`; `Color_SetRGB` writes `[1.0, r, g, b]`; `Mat4_ToPosQuat` copies row 3 (`+0x30..+0x3c`) to
  `dst+0..+0xc` and extracts `[w, x, y, z]` into `dst+0x10..+0x1c` via trace `> 0` or max-diagonal branch.
- **Formatting, containers, hashing & VU0 dispatch (`WStr_Format` `0x17ce38`, `WStr_FormatAscii` `0x17ce70`,
  `RingQueue_Destroy` `0x209b40`, `List_PickRandom` `0x21ed98`, `Name_ElfHash` `0x240e80`, `Vu0_RunPatchProgram`
  `0x2576a8`)**: `WStr_FormatAscii` widens each ASCII byte via sign-extension (`i8 as i16 as u16`) before calling
  `0x2c48e8`. `Name_ElfHash` uses `h = (h << 4) + (ch as i8 as i32 as u32)` with top-nibble fold `top >> 23`
  (note: shift 23, not 24). `Vu0_RunPatchProgram` loads `vf1..=vf16` from `a1 + 0x00..0xf0`, sets `CMSAR0 = 0`,
  and executes `vcallmsr vi27`.
- Checked bit-for-bit across all 15 functions in `tests/common_x3q_tail.rs`, bringing **`common` to 100% `checked`**
  (`135` checked, `0` ported, `0` not started; total `ported` 417 -> **402**, total `checked` 5,813 -> **5,828**).
