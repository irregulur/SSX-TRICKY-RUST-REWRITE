# Input (`SLUS_203.26`)

## `input` X3n final check batch (`0x152770..0x17a830`, 20 functions, `input_x3n_check.rs`, checked: `tests/input_x3n_tail.rs`)

Proven (`SLUS_203.26` R5900 disassembly + runner):

- **`Pad_SetupVibration` (`0x152770`)**: copies 15 non-zero trick-button mask entries + null terminator from rodata
  `0x0036_f118` (`0x40` bytes) onto the stack, zeroes `map_obj+8/+0xc/+0x10`, stores `input` at `this+0x870`, and
  calls `Pad_LoadButtonMap` (`0x179a88`) with `*(*(*this + 0x464) + 0x6c)`. When loaded, binds 15 trick slots from
  `0x0033_3098 + style*0xf0 + stance*0x2d0` (`0x17a128`/`0x17a138` -> `0x179818`), 14 fixed button slots `0x1b..0x28`
  (`0x17a018`/`0x17a028` -> `0x179818`), 16 axis slots `0..15` (`0x17a108`/`0x17a118` -> `0x179838`), 15 shown-button
  slots via `0x0033_2148[char_idx*0xf0 + 8]` -> `0x0033_3098` (`0x17a128` -> `0x179850`), and 14 fixed shown-button
  slots `0x1b..0x28` (`0x17a018` -> `0x179850`). Always allocates 8 bytes (`0x2ccf70(0x0036_f158, 8, 0)`), fills
  `0xdeadc0de`, constructs the vibration object via `0x150a70(p, *input)` into `this+0x874`, and destroys `map_obj`
  with `0x14f550(map_obj, 2)`.
- **`Career_ToggleCharacterCheat` (`0x16a998`)**: toggles `*(0x0033_52b8 + idx*4) ^= 1`; its clearing loop runs
  `a2 = 0; addiu a2, 1; blez a2`, so it only executes for `a2 == 0` (clears `0x0033_52b8` when `idx != 0`).
- **Default bindings, button/axis maps & virtual queries (`Input_InitDefaults` `0x179238`,
  `Input_{ComboHeld,AnyHeld,ComboPressed,AnyPressed}` `0x179758..0x1797d0`, `Pad_GetAxis` `0x1797f8`,
  `Input_{BindButton,BindAxis,SetShownButton}` `0x179818..0x179850`, `cInput::{vf0..vf3}` `0x179860..0x179900`)**:
  `Input_InitDefaults` stores `dev` at `this+0`, zeroes `dev+0x2c`, ORs `dev+0x10` into `dev+0xc`, binds 40 button
  slots (`0..=0x19` + `0x1b..=0x28`, skipping `0x1a`) and 16 axis slots (`0..15`). `Input_BindButton` stores `mask`
  at `+4 + slot*4` and `excl | mask` at `+0xa8 + slot*4`. `cInput::vf0..vf3` test `(held & excl) == mask`,
  `mask != 0xffff_ffff && (held & mask) != 0`, and the same against `pressed = held & !prev` (`dev+0xc`, `dev+0x10`).
- **Button map loader, name parser & device manager (`Pad_LoadButtonMap` `0x179a88`, `Pad_ParseButtonNames`
  `0x179e60`, `Input_Init` `0x17a420`, `Input_FreeDevices` `0x17a5c0`, `Input_GetDevice` `0x17a830`)**:
  `Pad_ParseButtonNames` scans the 47-entry `(name_ptr, bitmask)` table at `0x0033_7a90..0x0033_7c08` using
  `0x2fd260` (`strlen`) and `0x2fd478` (`strncasecmp`), accepting `\0`, `' '`, `'|'`, or `'\t'` as token delimiters.
  `Input_Init` allocates and constructs 2 `cPS2Device` instances (`0x1c0` bytes, `0x40` align, `0x17ac40`), sums
  their `vt+0x48` sizes, and allocates `sum * 8` bytes (`0xdeadc0ed` fill) into `this+0`. `Input_FreeDevices` invokes
  each device's `vt+0x08` destructor with flag `3` and frees `this+0` via `0x14a040`.
- Checked bit-for-bit across all 20 functions in `tests/input_x3n_tail.rs`, bringing **`input` to 100% `checked`**
  (`53` checked, `0` ported, `0` not started; total `ported` 472 -> **452**, total `checked` 5,758 -> **5,778**).
