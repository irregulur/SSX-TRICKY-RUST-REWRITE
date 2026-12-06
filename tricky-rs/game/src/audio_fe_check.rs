//! 1:1 port of the 20 `audio` front-end, menu, and loading-screen sound functions
//! (`0x212300..0x214dd0`) from `SLUS_203.26` (row X3i).

use crate::libsnd_dsp::SndMem;

pub const RO_LOAD_SCREEN_BANK: u32 = 0x0039_ed58; // 0x3a0000 - 0x12a8

/// External calls made by the `audio` front-end/menu/load-screen functions.
pub trait AudioFeEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
    fn call_f(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32], f12: f32) -> u32 {
        let mut all = args.to_vec();
        all.push(f12.to_bits());
        self.call(mem, target, &all)
    }
}

fn vcall_play_fe(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    bank: u32,
    prog: u32,
) -> u32 {
    let vt = mem.r32(this.wrapping_add(4));
    let delta = mem.r16(vt.wrapping_add(0x68)) as i16 as i32 as u32;
    let func = mem.r32(vt.wrapping_add(0x6c));
    env.call(mem, func, &[this.wrapping_add(delta), bank, prog])
}

fn stop_if_active_voice(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    handle_off: u32,
) {
    env.call(mem, 0x002d_0908, &[]);
    let h = mem.r32(this.wrapping_add(handle_off));
    let dead = env.call(mem, 0x002d_3338, &[h]);
    env.call(mem, 0x002d_0938, &[]);
    if dead == 0 {
        let h2 = mem.r32(this.wrapping_add(handle_off));
        env.call_f(mem, 0x0020_c2a0, &[this, h2, 1], 0.0f32);
    }
}

fn push_entry_inline(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    let idx = mem.r32(this.wrapping_add(0x20)).wrapping_add(1);
    mem.w32(this.wrapping_add(0x20), idx);
    let idx = mem.r32(this.wrapping_add(0x20));
    let arr24 = mem.r32(this.wrapping_add(0x24));
    let dst = arr24.wrapping_add(idx.wrapping_mul(0x18));
    for i in 0..0x18u32 {
        let b = mem.r8(this.wrapping_add(8).wrapping_add(i));
        mem.w8(dst.wrapping_add(i), b);
    }
    let idx = mem.r32(this.wrapping_add(0x20));
    mem.w32(this.wrapping_add(0x28).wrapping_add(idx << 2), 0);
    let arr38 = mem.r32(this.wrapping_add(0x38));
    mem.w32(arr38.wrapping_add(idx << 2), 0);
    let b0 = mem.r8(mem.r32(this.wrapping_add(0x24)).wrapping_add(idx.wrapping_mul(0x18))) as i8
        as i32 as u32;
    let arr3c = mem.r32(this.wrapping_add(0x3c));
    mem.w32(arr3c.wrapping_add(idx << 2), b0);
    let arr40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx << 2), 0);
    let p44 = this.wrapping_add(0x44).wrapping_add(idx << 3);
    env.call(mem, 0x002f_b468, &[p44, 0, 8]);

    let idx = mem.r32(this.wrapping_add(0x20));
    let arr68 = mem.r32(this.wrapping_add(0x68));
    mem.w32(arr68.wrapping_add(idx << 2), 0);
    let arr64 = mem.r32(this.wrapping_add(0x64));
    mem.w32(arr64.wrapping_add(idx << 2), 0);
    let arr6c = mem.r32(this.wrapping_add(0x6c));
    mem.w32(arr6c.wrapping_add(idx << 2), 0);
    let arr70 = mem.r32(this.wrapping_add(0x70));
    mem.w32(arr70.wrapping_add(idx << 2), 0);
    let arr74 = mem.r32(this.wrapping_add(0x74));
    let p74 = arr74.wrapping_add(idx << 4);
    mem.w32(p74, 0x64);
    mem.w32(p74.wrapping_add(4), 0);
    mem.w32(p74.wrapping_add(8), 0x5a);
    mem.w32(p74.wrapping_add(0x0c), 0x32);
    let arr78 = mem.r32(this.wrapping_add(0x78));
    mem.w32(arr78.wrapping_add(idx << 2), 0);
    let arr7c = mem.r32(this.wrapping_add(0x7c));
    mem.w32(arr7c.wrapping_add(idx << 2), 1);
}

fn queue_bank_prog_slot(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    bank: u32,
    prog: u32,
    slot_fn: Option<(u32, u32)>,
    arr24_b1: Option<u8>,
) -> u32 {
    push_entry_inline(mem, env, this);
    let idx = mem.r32(this.wrapping_add(0x20));
    let arr_a40 = mem.r32(this.wrapping_add(0xa40));
    mem.w32(arr_a40.wrapping_add(idx << 2), bank);
    let arr_a44 = mem.r32(this.wrapping_add(0xa44));
    mem.w32(arr_a44.wrapping_add(idx << 2), prog);
    if let Some((fn_addr, ch)) = slot_fn {
        let slot = env.call(mem, fn_addr, &[this, ch]);
        let idx2 = mem.r32(this.wrapping_add(0x20));
        let arr40 = mem.r32(this.wrapping_add(0x40));
        mem.w32(arr40.wrapping_add(idx2 << 2), slot);
    }
    if let Some(b1) = arr24_b1 {
        let idx2 = mem.r32(this.wrapping_add(0x20));
        let arr24 = mem.r32(this.wrapping_add(0x24));
        mem.w8(arr24.wrapping_add(idx2.wrapping_mul(0x18)).wrapping_add(1), b1);
    }
    env.call(mem, 0x0020_c948, &[this])
}

/// `Audio_PlayFESound32Gated` 0x212300
pub fn audio_play_fe_sound32_gated(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    if (mem.r32(this.wrapping_add(0x3714)) as i32) < 4 {
        return;
    }
    vcall_play_fe(mem, env, this, 0, 0x32);
}

/// `Audio_PlayFESound30` 0x212348
pub fn audio_play_fe_sound30(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 0x30);
}

/// `Audio_PlayFESound12` 0x2123c8
pub fn audio_play_fe_sound12(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 0x12);
}

/// `Audio_PlayFESound32` 0x2123f8
pub fn audio_play_fe_sound32(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 0x32);
}

/// `Audio_PlayFERiderChange` 0x212428
pub fn audio_play_fe_rider_change(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    stop_if_active_voice(mem, env, this, 0x7430);
    let h = queue_bank_prog_slot(mem, env, this, 0, 0x10, Some((0x0021_1f38, 4)), None);
    mem.w32(this.wrapping_add(0x7430), h);
}

/// `Audio_PlayFESound11` 0x212680
pub fn audio_play_fe_sound11(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    stop_if_active_voice(mem, env, this, 0x7434);
    let h = queue_bank_prog_slot(mem, env, this, 0, 0x11, Some((0x0021_1f38, 4)), None);
    mem.w32(this.wrapping_add(0x7434), h);
}

/// `Audio_PlayFEScreenSound20` 0x2128d8
pub fn audio_play_fe_screen_sound20(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    if mem.r32(this.wrapping_add(0x3714)) == 0 {
        return;
    }
    stop_if_active_voice(mem, env, this, 0x7438);
    vcall_play_fe(mem, env, this, 0, 0x20);
}

/// `Audio_PlayFEScreenChange` 0x212960
pub fn audio_play_fe_screen_change(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    if mem.r32(this.wrapping_add(0x3714)) == 0 && mem.r32(this.wrapping_add(0x7454)) == 0 {
        return;
    }
    stop_if_active_voice(mem, env, this, 0x7438);
    let h = vcall_play_fe(mem, env, this, 0, 0x21);
    mem.w32(this.wrapping_add(0x7438), h);
    mem.w32(this.wrapping_add(0x7454), 0);
}

/// `Audio_PlayFEVolumeTest` 0x2129f8
pub fn audio_play_fe_volume_test(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    channel: i32,
) {
    match channel {
        -1 | 0 => {
            audio_play_fe_volume_test(mem, env, this, 4);
        }
        2 => {
            queue_bank_prog_slot(mem, env, this, 0, 0x40, Some((0x0021_1f38, 2)), None);
        }
        3 => {
            queue_bank_prog_slot(mem, env, this, 0, 0x40, Some((0x0021_1f38, 3)), None);
        }
        4 => {
            env.call(mem, 0x0021_2680, &[this]);
        }
        _ => {}
    }
}

/// `Audio_PlayPauseVolumeTest` 0x212e98
pub fn audio_play_pause_volume_test(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    channel: i32,
) {
    match channel {
        -1 | 0 => {
            queue_bank_prog_slot(mem, env, this, 0, 0x70, None, None);
        }
        1..=4 => {
            queue_bank_prog_slot(
                mem,
                env,
                this,
                0,
                0x70,
                Some((0x0021_1f50, channel as u32)),
                None,
            );
        }
        _ => {}
    }
}

/// `Audio_PlayMenuTickSound` 0x213b38
pub fn audio_play_menu_tick_sound(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    let h = queue_bank_prog_slot(mem, env, this, 0, 0x7c, Some((0x0021_1f38, 4)), None);
    mem.w32(this.wrapping_add(0x6e48), h);
}

/// `Audio_PlayMenuMoveSound` 0x213d60
pub fn audio_play_menu_move_sound(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    let h = queue_bank_prog_slot(mem, env, this, 0, 0x70, Some((0x0021_1f38, 4)), None);
    mem.w32(this.wrapping_add(0x6e48), h);
}

/// `Audio_PlayMenuBackSound` 0x213f88
pub fn audio_play_menu_back_sound(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    let h = queue_bank_prog_slot(mem, env, this, 0, 0x70, Some((0x0021_1f38, 4)), Some(0x18));
    mem.w32(this.wrapping_add(0x6e48), h);
}

/// `Audio_PlayMenuErrorSound` 0x2141d0
pub fn audio_play_menu_error_sound(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    stop_if_active_voice(mem, env, this, 0x6e48);
    let h = queue_bank_prog_slot(mem, env, this, 0, 0x71, Some((0x0021_1f38, 4)), None);
    mem.w32(this.wrapping_add(0x6e48), h);
}

/// `Audio_LoadLoadingScreenBank` 0x214878
pub fn audio_load_loading_screen_bank(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    env.call(mem, 0x0020_a5d0, &[this, 0x0d, 0x0002_8000, 0, 0x10]);
    env.call(mem, 0x0020_a520, &[this, 0x0d, RO_LOAD_SCREEN_BANK, 0x10]);
}

/// `Audio_PollLoadScreenBank` 0x2148c8
pub fn audio_poll_load_screen_bank(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
) -> u32 {
    let banks = mem.r32(this.wrapping_add(0xa3c));
    let state = mem.r32(banks.wrapping_add(0x4e0));
    if state == 2 {
        return 0;
    }
    if state == 0 {
        env.call(mem, 0x0020_a5f0, &[this, 0x0d]);
    }
    1
}

/// `Audio_PlayLoadScreenLoop` 0x214910
pub fn audio_play_load_screen_loop(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    which: u32,
) {
    let prog = if which != 0 { 0 } else { 1 };
    let h = queue_bank_prog_slot(mem, env, this, 0x0d, prog, Some((0x0021_1f38, 1)), None);
    mem.w32(this.wrapping_add(0x744c), h);
}

/// `Audio_StopLoadScreenLoop` 0x214d10
pub fn audio_stop_load_screen_loop(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFeEnv,
    this: u32,
    long_fade: u32,
) {
    let h = mem.r32(this.wrapping_add(0x744c)) as i32;
    if h <= 0 {
        return;
    }
    let fade = if long_fade != 0 { 8.0f32 } else { 3.0f32 };
    env.call_f(mem, 0x0020_c2a0, &[this, h as u32, 1], fade);
    mem.w32(this.wrapping_add(0x744c), 0);
}

/// `Audio_UnloadLoadScreenBank` 0x214d78
pub fn audio_unload_load_screen_bank(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    let banks = mem.r32(this.wrapping_add(0xa3c));
    if mem.r32(banks.wrapping_add(0x4e0)) == 0 {
        return;
    }
    env.call(mem, 0x0020_9088, &[this, 0x0d]);
    env.call(mem, 0x0020_a508, &[this, 0x0d]);
    env.call(mem, 0x0020_a5f0, &[this, 0x0d]);
}

/// `Audio_PlayTextCursorSound` 0x214dd0
pub fn audio_play_text_cursor_sound(mem: &mut dyn SndMem, env: &mut dyn AudioFeEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0x0d, 0x10);
}
