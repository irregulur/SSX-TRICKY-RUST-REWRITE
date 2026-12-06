//! 1:1 port of all 20 remaining `ported` `input` functions (`0x152770..0x17a830`)
//! from `SLUS_203.26` (row X3n), bringing `input` to 100% `checked`.

use crate::libsnd_dsp::SndMem;
use crate::render_x3_check::RenderX3Env;

pub const GLOBAL_CHAR_CHEAT_FLAGS: u32 = 0x0033_52b8;
pub const GLOBAL_BUTTON_NAME_TABLE: u32 = 0x0033_7a90;
pub const GLOBAL_BUTTON_NAME_TABLE_END: u32 = 0x0033_7a90 + 0x178;
pub const GLOBAL_TRICK_SLOT_TABLE: u32 = 0x0033_3098;
pub const GLOBAL_SHOW_STYLE_TABLE: u32 = 0x0033_2148;

pub const RO_PAD_MAP_FMT: u32 = 0x0038_53f0;
pub const RO_VIB_ALLOC_TAG: u32 = 0x0036_f158;
pub const RO_INPUT_DEV0_TAG: u32 = 0x0038_5790;
pub const RO_INPUT_DEV1_TAG: u32 = 0x0038_57a0;
pub const RO_INPUT_BUF_TAG: u32 = 0x0038_57b0;

fn call_vtable(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    vptr_off: u32,
    slot_off: u32,
    extra_args: &[u32],
) -> u32 {
    let vt = mem.r32(this.wrapping_add(vptr_off));
    let delta = mem.r16(vt.wrapping_add(slot_off)) as i16 as i32 as u32;
    let fn_ptr = mem.r32(vt.wrapping_add(slot_off.wrapping_add(4)));
    let mut args = Vec::with_capacity(1 + extra_args.len());
    args.push(this.wrapping_add(delta));
    args.extend_from_slice(extra_args);
    env.call(mem, fn_ptr, &args)
}

/// `Pad_SetupVibration` 0x152770
///
/// `map_obj` is the caller-provided stack buffer (`$sp + 0x40` in the original)
/// passed to `Pad_LoadButtonMap` (`0x179a88`), the map getters, and destructor `0x14f550`.
pub fn pad_setup_vibration(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    input: u32,
    map_obj: u32,
) {
    mem.w32(map_obj.wrapping_add(8), 0);
    mem.w32(map_obj.wrapping_add(0xc), 0);
    mem.w32(map_obj.wrapping_add(0x10), 0);
    mem.w32(this.wrapping_add(0x870), input);

    let owner = mem.r32(this);
    let cfg = mem.r32(owner.wrapping_add(0x464));
    let map_name = mem.r32(cfg.wrapping_add(0x6c));
    let loaded = env.call(mem, 0x0017_9a88, &[map_obj, map_name]);

    if loaded != 0 {
        let owner2 = mem.r32(this);
        let cfg2 = mem.r32(owner2.wrapping_add(0x464));
        let style = mem.r32(cfg2.wrapping_add(0x44));
        let stance = mem.r32(cfg2.wrapping_add(0x5c));
        let base = GLOBAL_TRICK_SLOT_TABLE
            .wrapping_add(style.wrapping_mul(0xf0))
            .wrapping_add(stance.wrapping_mul(0x2d0));

        // 15 non-zero entries from rodata 0x0036_f118 (null-terminated at index 15).
        for i in 0..15u32 {
            let m = env.call(mem, 0x0017_a128, &[map_obj, i]);
            let k = env.call(mem, 0x0017_a138, &[map_obj, i]);
            let slot = mem.r32(base.wrapping_add(i.wrapping_mul(0x10)));
            let inp = mem.r32(this.wrapping_add(0x870));
            env.call(mem, 0x0017_9818, &[inp, slot, m, k]);
        }

        for i in 0..14u32 {
            let m = env.call(mem, 0x0017_a018, &[map_obj, i]);
            let k = env.call(mem, 0x0017_a028, &[map_obj, i]);
            let inp = mem.r32(this.wrapping_add(0x870));
            env.call(mem, 0x0017_9818, &[inp, 0x1bu32.wrapping_add(i), m, k]);
        }

        for i in 0..16u32 {
            let m = env.call(mem, 0x0017_a108, &[map_obj, i]);
            let k = env.call(mem, 0x0017_a118, &[map_obj, i]);
            let inp = mem.r32(this.wrapping_add(0x870));
            env.call(mem, 0x0017_9838, &[inp, i, m, k]);
        }

        let owner3 = mem.r32(this);
        let cfg3 = mem.r32(owner3.wrapping_add(0x464));
        let char_idx = mem.r32(cfg3.wrapping_add(0x38));
        let stance3 = mem.r32(cfg3.wrapping_add(0x5c));
        let show_style = mem.r32(
            GLOBAL_SHOW_STYLE_TABLE
                .wrapping_add(char_idx.wrapping_mul(0xf0))
                .wrapping_add(8),
        );
        let base2 = GLOBAL_TRICK_SLOT_TABLE
            .wrapping_add(show_style.wrapping_mul(0xf0))
            .wrapping_add(stance3.wrapping_mul(0x2d0));

        for i in 0..15u32 {
            let m = env.call(mem, 0x0017_a128, &[map_obj, i]);
            let slot = mem.r32(base2.wrapping_add(i.wrapping_mul(0x10)));
            let inp = mem.r32(this.wrapping_add(0x870));
            env.call(mem, 0x0017_9850, &[inp, slot, m]);
        }

        for i in 0..14u32 {
            let m = env.call(mem, 0x0017_a018, &[map_obj, i]);
            let inp = mem.r32(this.wrapping_add(0x870));
            env.call(mem, 0x0017_9850, &[inp, 0x1bu32.wrapping_add(i), m]);
        }
    }

    let p = env.call(mem, 0x002c_cf70, &[RO_VIB_ALLOC_TAG, 8, 0]);
    if p != 0 {
        env.call(mem, 0x002c_c808, &[p, 0xdead_c0de, 8]);
    }
    let inp = mem.r32(this.wrapping_add(0x870));
    let dev = mem.r32(inp);
    let vib = env.call(mem, 0x0015_0a70, &[p, dev]);
    mem.w32(this.wrapping_add(0x874), vib);
    env.call(mem, 0x0014_f550, &[map_obj, 2]);
}

/// `Career_ToggleCharacterCheat` 0x16a998
pub fn career_toggle_character_cheat(mem: &mut dyn SndMem, _a0: u32, idx: u32) {
    let target = GLOBAL_CHAR_CHEAT_FLAGS.wrapping_add(idx.wrapping_mul(4));
    let v = mem.r32(target) ^ 1;
    mem.w32(target, v);
    if idx != 0 {
        mem.w32(GLOBAL_CHAR_CHEAT_FLAGS, 0);
    }
}

/// `Input_InitDefaults` 0x179238
pub fn input_init_defaults(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    dev: u32,
) {
    mem.w32(this, dev);
    let prev = mem.r32(dev.wrapping_add(0xc));
    let cur = mem.r32(dev.wrapping_add(0x10));
    mem.w32(dev.wrapping_add(0x2c), 0);
    mem.w32(dev.wrapping_add(0xc), prev | cur);

    for slot in 0..=0x19u32 {
        env.call(mem, 0x0017_9818, &[this, slot, 0xffff_ffff, 0]);
    }
    const BTN_BINDS: [(u32, u32); 14] = [
        (0x1b, 0x800),
        (0x1c, 0xffff_ffff),
        (0x1d, 0x40),
        (0x1e, 0x20),
        (0x1f, 0x800),
        (0x20, 0x10),
        (0x21, 0xffff_ffff),
        (0x22, 0xffff_ffff),
        (0x23, 0xffff_ffff),
        (0x24, 0xffff_ffff),
        (0x25, 0x100),
        (0x26, 0xffff_ffff),
        (0x27, 0xffff_ffff),
        (0x28, 0x40),
    ];
    for &(slot, mask) in &BTN_BINDS {
        env.call(mem, 0x0017_9818, &[this, slot, mask, 0]);
    }

    const AXIS_BINDS: [(u32, u32, u32); 16] = [
        (0x0, 0x0002_0020, 1),
        (0x1, 0x0001_0010, 0),
        (0x2, 0x0000_1001, 1),
        (0x3, 0x0000_8008, 1),
        (0x4, 0x0000_1001, 0),
        (0x5, 0x0000_0040, 0),
        (0x6, 0x0000_0200, 0),
        (0x7, 0x0000_0000, 0),
        (0x8, 0x0000_0000, 0),
        (0x9, 0x0000_0000, 0),
        (0xa, 0x0000_1001, 0),
        (0xb, 0x0000_8008, 0),
        (0xc, 0x0000_0000, 0),
        (0xd, 0x0000_1001, 1),
        (0xe, 0x0000_8008, 1),
        (0xf, 0x0000_8008, 0),
    ];
    for &(slot, mask, inv) in &AXIS_BINDS {
        env.call(mem, 0x0017_9838, &[this, slot, mask, inv]);
    }
}

/// `Input_ComboHeld` 0x179758
pub fn input_combo_held(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    slot: u32,
) -> u32 {
    call_vtable(mem, env, this, 0x270, 0x08, &[slot])
}

/// `Input_AnyHeld` 0x179780
pub fn input_any_held(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    slot: u32,
) -> u32 {
    call_vtable(mem, env, this, 0x270, 0x10, &[slot])
}

/// `Input_ComboPressed` 0x1797a8
pub fn input_combo_pressed(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    slot: u32,
) -> u32 {
    call_vtable(mem, env, this, 0x270, 0x18, &[slot])
}

/// `Input_AnyPressed` 0x1797d0
pub fn input_any_pressed(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    slot: u32,
) -> u32 {
    call_vtable(mem, env, this, 0x270, 0x20, &[slot])
}

/// `Pad_GetAxis` 0x1797f8
pub fn pad_get_axis(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    axis: u32,
) -> u32 {
    env.call(mem, 0x0017_9940, &[this, axis])
}

/// `Input_BindButton` 0x179818
pub fn input_bind_button(mem: &mut dyn SndMem, this: u32, slot: u32, mask: u32, excl: u32) {
    let off = slot.wrapping_mul(4);
    mem.w32(this.wrapping_add(off).wrapping_add(4), mask);
    mem.w32(this.wrapping_add(off).wrapping_add(0xa8), excl | mask);
}

/// `Input_BindAxis` 0x179838
pub fn input_bind_axis(mem: &mut dyn SndMem, this: u32, slot: u32, mask: u32, inv: u32) {
    let off = slot.wrapping_mul(8);
    mem.w32(this.wrapping_add(off).wrapping_add(0x150), inv);
    mem.w32(this.wrapping_add(off).wrapping_add(0x14c), mask);
}

/// `Input_SetShownButton` 0x179850
pub fn input_set_shown_button(mem: &mut dyn SndMem, this: u32, slot: u32, mask: u32) {
    let off = slot.wrapping_mul(4);
    mem.w32(this.wrapping_add(off).wrapping_add(0x1cc), mask);
}

/// `cInput::vf0_179860` 0x179860
pub fn cinput_vf0(mem: &dyn SndMem, this: u32, slot: u32) -> u32 {
    let dev = mem.r32(this);
    let off = slot.wrapping_mul(4);
    let excl = mem.r32(this.wrapping_add(off).wrapping_add(0xa8));
    let mask = mem.r32(this.wrapping_add(off).wrapping_add(4));
    let held = mem.r32(dev.wrapping_add(0x10));
    u32::from((held & excl) == mask)
}

/// `cInput::vf1_179890` 0x179890
pub fn cinput_vf1(mem: &dyn SndMem, this: u32, slot: u32) -> u32 {
    let off = slot.wrapping_mul(4);
    let mask = mem.r32(this.wrapping_add(off).wrapping_add(4));
    if mask == 0xffff_ffff {
        return 0;
    }
    let dev = mem.r32(this);
    let held = mem.r32(dev.wrapping_add(0x10));
    u32::from((held & mask) != 0)
}

/// `cInput::vf2_1798c8` 0x1798c8
pub fn cinput_vf2(mem: &dyn SndMem, this: u32, slot: u32) -> u32 {
    let dev = mem.r32(this);
    let off = slot.wrapping_mul(4);
    let excl = mem.r32(this.wrapping_add(off).wrapping_add(0xa8));
    let mask = mem.r32(this.wrapping_add(off).wrapping_add(4));
    let prev = mem.r32(dev.wrapping_add(0xc));
    let held = mem.r32(dev.wrapping_add(0x10));
    let pressed = held & !prev;
    u32::from((pressed & excl) == mask)
}

/// `cInput::vf3_179900` 0x179900
pub fn cinput_vf3(mem: &dyn SndMem, this: u32, slot: u32) -> u32 {
    let off = slot.wrapping_mul(4);
    let mask = mem.r32(this.wrapping_add(off).wrapping_add(4));
    if mask == 0xffff_ffff {
        return 0;
    }
    let dev = mem.r32(this);
    let prev = mem.r32(dev.wrapping_add(0xc));
    let held = mem.r32(dev.wrapping_add(0x10));
    let pressed = held & !prev;
    u32::from((pressed & mask) != 0)
}

/// `Pad_LoadButtonMap` 0x179a88
///
/// `path_buf` is the caller-provided stack buffer (`$sp`, 0x50 bytes) formatted via `sprintf`.
pub fn pad_load_button_map(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    name: u32,
    path_buf: u32,
) -> u32 {
    env.call(mem, 0x002f_ca28, &[path_buf, RO_PAD_MAP_FMT, name]);
    if env.call(mem, 0x002c_7e38, &[path_buf]) == 0 {
        return 0;
    }
    let data = env.call(mem, 0x002c_8018, &[path_buf, 0]);
    if data == 0 {
        return 0;
    }
    let size = env.call(mem, 0x002c_d9b0, &[data]);
    mem.w32(this, data);
    mem.w32(this.wrapping_add(4), size);
    env.call(mem, 0x0017_9b18, &[this]);
    env.call(mem, 0x0014_a040, &[data]);
    1
}

/// `Pad_ParseButtonNames` 0x179e60
pub fn pad_parse_button_names(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    _this: u32,
    mut s: u32,
) -> u32 {
    let mut mask = 0u32;
    if mem.r8(s) == 0 {
        return 0;
    }
    loop {
        let mut p = GLOBAL_BUTTON_NAME_TABLE;
        let mut matched = false;
        while p < GLOBAL_BUTTON_NAME_TABLE_END {
            let entry_str = mem.r32(p);
            let nlen = env.call(mem, 0x002f_d260, &[entry_str]);
            let slen = env.call(mem, 0x002f_d260, &[s]);
            let min_len = if (nlen as i32) < (slen as i32) { nlen } else { slen };
            let next_ptr = s.wrapping_add(min_len);
            if env.call(mem, 0x002f_d478, &[s, entry_str, nlen]) == 0 {
                let ch = mem.r8(next_ptr);
                if ch == 0 || ch == b' ' || ch == b'|' || ch == b'\t' {
                    mask |= mem.r32(p.wrapping_add(4));
                    s = s.wrapping_add(nlen);
                    matched = true;
                    break;
                }
            }
            p = p.wrapping_add(8);
        }
        if !matched {
            return mask;
        }
        loop {
            let ch = mem.r8(s);
            if ch == 0 {
                return mask;
            }
            if ch == b' ' || ch == b'|' || ch == b'\t' {
                s = s.wrapping_add(1);
            } else {
                break;
            }
        }
    }
}

/// `Input_Init` 0x17a420
pub fn input_init(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    mem.w32(this.wrapping_add(0x14), 0);

    let p0 = env.call(mem, 0x002c_cf70, &[RO_INPUT_DEV0_TAG, 0x1c0, 0x40]);
    if p0 != 0 {
        env.call(mem, 0x002c_c808, &[p0, 0xdead_c0de, 0x1c0]);
    }
    let dev0 = env.call(mem, 0x0017_ac40, &[p0, 0, 0, 1, 1]);
    mem.w32(this.wrapping_add(0x18), dev0);
    let n1 = mem.r32(this.wrapping_add(0x14)).wrapping_add(1);
    mem.w32(this.wrapping_add(0x14), n1);

    let p1 = env.call(mem, 0x002c_cf70, &[RO_INPUT_DEV1_TAG, 0x1c0, 0x40]);
    if p1 != 0 {
        env.call(mem, 0x002c_c808, &[p1, 0xdead_c0de, 0x1c0]);
    }
    let dev1 = env.call(mem, 0x0017_ac40, &[p1, 1, 0, 1, 1]);
    mem.w32(this.wrapping_add(0x18).wrapping_add(n1.wrapping_mul(4)), dev1);
    let n2 = mem.r32(this.wrapping_add(0x14)).wrapping_add(1);
    mem.w32(this.wrapping_add(0x14), n2);
    mem.w32(this.wrapping_add(8), 8);
    mem.w32(this.wrapping_add(4), 0);

    let mut i = 0i32;
    while i < (mem.r32(this.wrapping_add(0x14)) as i32) {
        let dev = mem.r32(this.wrapping_add(0x18).wrapping_add((i as u32).wrapping_mul(4)));
        let sz = call_vtable(mem, env, dev, 0x38, 0x48, &[]);
        let sum = mem.r32(this.wrapping_add(4)).wrapping_add(sz);
        mem.w32(this.wrapping_add(4), sum);
        i += 1;
    }

    let total_bytes = mem
        .r32(this.wrapping_add(4))
        .wrapping_mul(mem.r32(this.wrapping_add(8)));
    let buf = env.call(mem, 0x002c_cf70, &[RO_INPUT_BUF_TAG, total_bytes, 0]);
    if buf != 0 {
        env.call(mem, 0x002c_c808, &[buf, 0xdead_c0ed, total_bytes]);
    }
    mem.w32(this, buf);
    mem.w32(this.wrapping_add(0x10), 0);
    mem.w32(this.wrapping_add(0xc), 0);
}

/// `Input_FreeDevices` 0x17a5c0
pub fn input_free_devices(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let mut i = 0i32;
    while i < (mem.r32(this.wrapping_add(0x14)) as i32) {
        let dev = mem.r32(this.wrapping_add(0x18).wrapping_add((i as u32).wrapping_mul(4)));
        if dev != 0 {
            call_vtable(mem, env, dev, 0x38, 0x08, &[3]);
        }
        i += 1;
    }
    mem.w32(this.wrapping_add(0x14), 0);
    let buf = mem.r32(this);
    if buf != 0 {
        env.call(mem, 0x0014_a040, &[buf]);
    }
    mem.w32(this, 0);
}

/// `Input_GetDevice` 0x17a830
pub fn input_get_device(mem: &dyn SndMem, this: u32, idx: u32) -> u32 {
    mem.r32(this.wrapping_add(idx.wrapping_mul(4)).wrapping_add(0x18))
}
