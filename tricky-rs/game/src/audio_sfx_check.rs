//! 1:1 port of 24 `audio` race-control, gameplay SFX & helper functions
//! (`0x214e00..0x21c078`, plus `Sfx_LoadBoardConfig` `0x21a7c8` verified via
//! `tricky_data::snowsfx::compile_all`) from `SLUS_203.26` (row X3j).

use crate::libsnd_dsp::SndMem;

pub const GLOBAL_APP_PTR: u32 = 0x0033_7c58;
pub const GLOBAL_COURSE_ID: u32 = 0x0032_de88;
pub const GLOBAL_GAME_MODE: u32 = 0x0032_de8c;
pub const GLOBAL_BIGAIR_CUR: u32 = 0x0034_308c;
pub const GLOBAL_BIGAIR_PREV: u32 = 0x0034_3090;
pub const GLOBAL_WORLD_TRIGGER_MGR: u32 = 0x0034_370c;
pub const RO_FE_CAM_NAME: u32 = 0x0039_f0c8; // 0x3a0000 - 0xf38

pub const CB_METER_BOOST: u64 = 0x0021_9258_ffff_0000;
pub const CB_WIPEOUT_SLIDE: u64 = 0x0021_8ad0_ffff_0000;

/// External calls made by the `audio` race-control and gameplay SFX functions.
pub trait AudioSfxEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
    fn call_f(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32], f12: f32) -> u32 {
        let mut all = args.to_vec();
        all.push(f12.to_bits());
        self.call(mem, target, &all)
    }
    fn call_u64(&mut self, mem: &mut dyn SndMem, target: u32, a0: u32, a1: u64) -> u32 {
        self.call(mem, target, &[a0, a1 as u32, (a1 >> 32) as u32])
    }
    fn call_schedule(
        &mut self,
        mem: &mut dyn SndMem,
        target: u32,
        a0: u32,
        a1: u32,
        cb: u64,
        a3: u32,
        t0: u32,
        t1: u32,
        t2: u32,
        t3: u32,
    ) -> u32 {
        self.call(
            mem,
            target,
            &[a0, a1, cb as u32, (cb >> 32) as u32, a3, t0, t1, t2, t3],
        )
    }
}

fn vcall_play_fe(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    bank: u32,
    prog: u32,
) -> u32 {
    let vt = mem.r32(this.wrapping_add(4));
    let delta = mem.r16(vt.wrapping_add(0x68)) as i16 as i32 as u32;
    let func = mem.r32(vt.wrapping_add(0x6c));
    env.call(mem, func, &[this.wrapping_add(delta), bank, prog])
}

fn push_entry_inline(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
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

fn queue_bank0_slot4(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    prog: u32,
) -> u32 {
    push_entry_inline(mem, env, this);
    let idx = mem.r32(this.wrapping_add(0x20));
    let arr_a40 = mem.r32(this.wrapping_add(0xa40));
    mem.w32(arr_a40.wrapping_add(idx << 2), 0);
    let arr_a44 = mem.r32(this.wrapping_add(0xa44));
    mem.w32(arr_a44.wrapping_add(idx << 2), prog);
    let slot = env.call(mem, 0x0021_1f38, &[this, 4]);
    let idx2 = mem.r32(this.wrapping_add(0x20));
    let arr40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx2 << 2), slot);
    env.call(mem, 0x0020_c948, &[this])
}

/// `Audio_SetMusicMode4` 0x214e00
pub fn audio_set_music_mode4(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    env.call(mem, 0x0020_f998, &[this, 4]);
}

/// `Audio_StopIntroStream` 0x214e08
pub fn audio_stop_intro_stream(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    if mem.r32(this.wrapping_add(0x7448)) != 0 {
        env.call(mem, 0x0022_9fa0, &[this, 2]);
        env.call(mem, 0x0022_9f18, &[this, 2, 0x3e8, 0x10, 0]);
        mem.w32(this.wrapping_add(0x7448), 0);
    }
    env.call(mem, 0x0020_f998, &[this, 5]);
}

/// `Audio_StartRaceMusic` 0x215220
pub fn audio_start_race_music(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    let n = env.call(mem, 0x0022_5ce0, &[this]).wrapping_add(8);
    let slot = env.call(mem, 0x0021_1f38, &[this, 1]);
    env.call(mem, 0x0022_4e68, &[this, 0, n, slot]);
    env.call(mem, 0x0022_5380, &[this, 0]);
    env.call(mem, 0x0022_53e8, &[this, 0x50]);
}

/// `Audio_OnRaceGo` 0x215288
pub fn audio_on_race_go(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    mem.w32(this.wrapping_add(0x3830), 0);
    env.call_f(mem, 0x0021_d610, &[this, 4], 1.0f32);
    env.call(mem, 0x0020_f998, &[this, 6]);
    env.call(mem, 0x0021_0b50, &[this]);
    env.call(mem, 0x0021_51c8, &[this]);

    if mem.r32(GLOBAL_GAME_MODE) == 6 {
        let r = env.call(mem, 0x0023_d4a8, &[]);
        env.call(mem, 0x0022_53e8, &[this, r % 100]);
    } else {
        if env.call(mem, 0x0021_bfd0, &[this]) != 0 {
            env.call(mem, 0x0021_5220, &[this]);
        }
        env.call(mem, 0x0022_5260, &[this]);
    }

    let mgr = mem.r32(GLOBAL_WORLD_TRIGGER_MGR);
    env.call(mem, 0x0022_e360, &[mgr]);
    env.call(mem, 0x0021_0a38, &[this]);
    env.call(mem, 0x0023_34b0, &[this]);

    let app = mem.r32(GLOBAL_APP_PTR);
    let game = mem.r32(app.wrapping_add(0x730));
    let race = mem.r32(game.wrapping_add(0x1c));
    let v = mem.r32(race.wrapping_add(0x18));
    mem.w32(this.wrapping_add(0x7ddc), v);
}

/// `Audio_UpdateCrowdBoxes` 0x215370
pub fn audio_update_crowd_boxes(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    who: u32,
) {
    env.call(mem, 0x0022_10c8, &[this, who]);
    let rider = env.call(mem, 0x0020_ed20, &[this, who]);
    if mem.r32(rider.wrapping_add(0x424)) == 1 {
        let air = f32::from_bits(mem.r32(rider.wrapping_add(0x57f4)));
        if 2.0f32 < air {
            env.call(mem, 0x0022_10a8, &[this, who]);
        }
    }
}

/// `Audio_PauseAll` 0x2153f8
pub fn audio_pause_all(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    if mem.r32(this.wrapping_add(0x3830)) != 0 {
        return;
    }
    mem.w32(this.wrapping_add(0x6e48), 0xffff_ffff);
    mem.w32(this.wrapping_add(0x8c), 1);
    mem.w32(this.wrapping_add(0x3830), 1);
    env.call(mem, 0x0020_bfe8, &[this]);
    env.call(mem, 0x0022_5240, &[this]);
    env.call(mem, 0x0022_9e00, &[this]);
}

/// `Audio_PlayPauseSound` 0x215458
pub fn audio_play_pause_sound(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 0x7e);
}

/// `Audio_UnpauseAll` 0x215488
pub fn audio_unpause_all(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    if mem.r32(this.wrapping_add(0x3830)) == 0 {
        return;
    }
    mem.w32(this.wrapping_add(0x3830), 0);
    env.call(mem, 0x0022_9e68, &[this]);
    env.call(mem, 0x0022_5260, &[this]);
    env.call(mem, 0x0020_c040, &[this]);
    mem.w32(this.wrapping_add(0x8c), 0);
    env.call(mem, 0x0020_c3e8, &[this]);
}

/// `Audio_PlayCountdownBeep` 0x216930
pub fn audio_play_countdown_beep(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 0x4e);
}

/// `Sfx_MuteRiderLoops` 0x218318
pub fn sfx_mute_rider_loops(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    _this: u32,
    rider: u32,
) {
    env.call(mem, 0x0011_f440, &[rider, 1]);
}

/// `Sfx_PlayWipeoutSlide` 0x218700
pub fn sfx_play_wipeout_slide(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    wipeout: u32,
) {
    let rider = mem.r32(wipeout.wrapping_add(0x60));
    if (mem.r32(rider.wrapping_add(0x5ae8)) as i32) >= 0 {
        return;
    }
    if mem.r32(rider.wrapping_add(0x41c)) != 1 {
        let ok = env.call_f(mem, 0x0020_f9b0, &[this, rider.wrapping_add(0x140)], 40.0f32) as i32;
        if ok < 0 {
            return;
        }
    }
    let rider = mem.r32(wipeout.wrapping_add(0x60));
    let spd = f32::from_bits(mem.r32(rider.wrapping_add(0x798))) as i32;
    let raw_vol = env.call(mem, 0x0020_d928, &[7, spd as u32]) as i32;
    let vol = raw_vol.clamp(0, 0x7f);
    let rider2 = mem.r32(wipeout.wrapping_add(0x60));
    mem.w32(rider2.wrapping_add(0x5aec), vol as u32);

    push_entry_inline(mem, env, this);
    let idx = mem.r32(this.wrapping_add(0x20));
    let arr_a40 = mem.r32(this.wrapping_add(0xa40));
    mem.w32(arr_a40.wrapping_add(idx << 2), 0);
    let arr_a44 = mem.r32(this.wrapping_add(0xa44));
    mem.w32(arr_a44.wrapping_add(idx << 2), 0x33);
    let arr3c = mem.r32(this.wrapping_add(0x3c));
    mem.w32(arr3c.wrapping_add(idx << 2), vol as u32);
    let v = mem.r32(arr3c.wrapping_add(idx << 2)) as i32;
    let clamped: u8 = if v < 0x7f {
        if v < 0 { 0 } else { v as u8 }
    } else {
        0x7f
    };
    let arr24 = mem.r32(this.wrapping_add(0x24));
    mem.w8(arr24.wrapping_add(idx.wrapping_mul(0x18)), clamped);

    let slot = env.call(mem, 0x0021_1f38, &[this, 4]);
    let idx2 = mem.r32(this.wrapping_add(0x20));
    let rider3 = mem.r32(wipeout.wrapping_add(0x60));
    mem.w32(
        this.wrapping_add(0x28).wrapping_add(idx2 << 2),
        rider3.wrapping_add(0x140),
    );
    let arr40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx2 << 2), slot);

    let box_idx = env.call(mem, 0x0020_fc60, &[this, if wipeout != 0 { rider3 } else { 0 }]);
    let idx3 = mem.r32(this.wrapping_add(0x20));
    let arr68 = mem.r32(this.wrapping_add(0x68));
    mem.w32(arr68.wrapping_add(idx3 << 2), box_idx);
    let arr64 = mem.r32(this.wrapping_add(0x64));
    mem.w32(arr64.wrapping_add(idx3 << 2), wipeout);
    let p44 = this.wrapping_add(0x44).wrapping_add(idx3 << 3);
    mem.w32(p44, CB_WIPEOUT_SLIDE as u32);
    mem.w32(p44.wrapping_add(4), (CB_WIPEOUT_SLIDE >> 32) as u32);
    let arr7c = mem.r32(this.wrapping_add(0x7c));
    mem.w32(arr7c.wrapping_add(idx3 << 2), 0);

    let h = env.call(mem, 0x0020_c948, &[this]);
    let rider4 = mem.r32(wipeout.wrapping_add(0x60));
    mem.w32(rider4.wrapping_add(0x5ae8), h);
}

/// `Sfx_UnmuteRiderLoops` 0x218b68
pub fn sfx_unmute_rider_loops(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    _this: u32,
    rider: u32,
) {
    env.call(mem, 0x0011_f440, &[rider, 0]);
}

/// `Sfx_SpinTrickStart` 0x218b78
pub fn sfx_spin_trick_start(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    rider: u32,
) {
    if env.call(mem, 0x0021_e688, &[this]) == 0 {
        return;
    }
    if mem.r32(rider.wrapping_add(0x41c)) != 1 {
        return;
    }
    push_entry_inline(mem, env, this);
    let idx = mem.r32(this.wrapping_add(0x20));
    let arr_a40 = mem.r32(this.wrapping_add(0xa40));
    mem.w32(arr_a40.wrapping_add(idx << 2), 0);
    let arr_a44 = mem.r32(this.wrapping_add(0xa44));
    mem.w32(arr_a44.wrapping_add(idx << 2), 0x77);
    let slot = env.call(mem, 0x0021_1f38, &[this, 4]);
    let idx2 = mem.r32(this.wrapping_add(0x20));
    mem.w32(
        this.wrapping_add(0x28).wrapping_add(idx2 << 2),
        rider.wrapping_add(0x140),
    );
    let arr40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx2 << 2), slot);
    let box_idx = env.call(mem, 0x0020_fc60, &[this, rider]);
    let idx3 = mem.r32(this.wrapping_add(0x20));
    let arr68 = mem.r32(this.wrapping_add(0x68));
    mem.w32(arr68.wrapping_add(idx3 << 2), box_idx);
    env.call(mem, 0x0020_c948, &[this]);
}

/// `Sfx_OnGrabHeld` 0x218e20
pub fn sfx_on_grab_held() {}

/// `Sfx_SpinTrickStop` 0x218e28
pub fn sfx_spin_trick_stop(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    rider: u32,
) {
    let slot_off = this
        .wrapping_add(0x6e0c)
        .wrapping_add(mem.r32(rider.wrapping_add(0x460)) << 2);
    let h = mem.r32(slot_off);
    if h == 0xffff_ffff {
        return;
    }
    let voice = env.call(mem, 0x0020_c200, &[this, h, 1]);
    if voice != 0 {
        env.call_f(
            mem,
            0x0020_ba00,
            &[voice, 0xffff_ffff, 0],
            f32::from_bits(0x3dcc_cccd),
        );
    }
    let slot_off2 = this
        .wrapping_add(0x6e0c)
        .wrapping_add(mem.r32(rider.wrapping_add(0x460)) << 2);
    mem.w32(slot_off2, 0xffff_ffff);
}

/// `Sfx_OnMeterAdd` 0x2191c0
pub fn sfx_on_meter_add(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    rider: u32,
) {
    if env.call(mem, 0x0021_bfd0, &[this, rider]) != 0 {
        return;
    }
    if mem.r32(rider.wrapping_add(0x41c)) != 1 {
        return;
    }
    env.call_u64(mem, 0x0022_2df0, this, CB_METER_BOOST);
    if mem.r32(this.wrapping_add(0x6e3c)) == 0 {
        env.call_schedule(mem, 0x0022_2cc0, this, 0xbb8, CB_METER_BOOST, rider, 0, 0, 0, 0);
    }
}

/// `Sfx_UpdateBoostStop` 0x219760
pub fn sfx_update_boost_stop(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    rider: u32,
) {
    if env.call(mem, 0x0021_bfd0, &[this, rider]) != 0 {
        return;
    }
    if mem.r32(rider.wrapping_add(0x41c)) != 1 {
        return;
    }
    let n = (mem.r32(this.wrapping_add(0x6e3c)) as i32).wrapping_sub(1);
    mem.w32(this.wrapping_add(0x6e3c), n as u32);
    if n > 0 {
        return;
    }
    if n != 0 {
        mem.w32(this.wrapping_add(0x6e3c), 0);
        return;
    }
    let h = mem.r32(this.wrapping_add(0x6e38));
    env.call_f(mem, 0x0020_c2a0, &[this, h, 1], 0.0f32);
    mem.w32(this.wrapping_add(0x6e3c), 0);
}

/// `Sfx_OnBoost` 0x2197d8
pub fn sfx_on_boost(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32, rider: u32) {
    if mem.r32(rider.wrapping_add(0x41c)) != 1 {
        return;
    }
    env.call_u64(mem, 0x0022_2df0, this, CB_METER_BOOST);
    queue_bank0_slot4(mem, env, this, 0x6c);
    env.call(mem, 0x0023_3e78, &[this, rider]);
}

/// `Sfx_PickupMultiplier` 0x219d70
pub fn sfx_pickup_multiplier(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    this: u32,
    val: f32,
) {
    let mut prog = if 3.0f32 <= val { 0x75 } else { 0x74 };
    if 5.0f32 <= val {
        prog = 0x76;
    }
    queue_bank0_slot4(mem, env, this, prog);
}

/// `Sfx_PickupTime` 0x219fc0
pub fn sfx_pickup_time(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32, val: f32) {
    let mut prog = if 5.0f32 <= val { 0x72 } else { 0x71 };
    if 10.0f32 <= val {
        prog = 0x73;
    }
    queue_bank0_slot4(mem, env, this, prog);
}

/// `Audio_PlayScoreTick` 0x21a210
pub fn audio_play_score_tick(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    env.call(mem, 0x002d_0908, &[]);
    let h = mem.r32(this.wrapping_add(0x742c));
    let dead = env.call(mem, 0x002d_3338, &[h]);
    env.call(mem, 0x002d_0938, &[]);
    if dead == 0 {
        let h2 = mem.r32(this.wrapping_add(0x742c));
        env.call_f(mem, 0x0020_c2a0, &[this, h2, 1], 0.0f32);
    }
    let nh = queue_bank0_slot4(mem, env, this, 0x4d);
    mem.w32(this.wrapping_add(0x742c), nh);
}

/// `Audio_BigAirMusicDuck` 0x21b828
pub fn audio_big_air_music_duck(mem: &mut dyn SndMem, env: &mut dyn AudioSfxEnv, this: u32) {
    let rider = env.call(mem, 0x0020_ed20, &[this, 0xffff_ffff]);
    let mut air_time = 0.0f32;
    if mem.r32(rider.wrapping_add(0x424)) == 1 {
        air_time = f32::from_bits(mem.r32(rider.wrapping_add(0x57f4)));
    }
    if mem.r32(this.wrapping_add(0x3708)) == 0 {
        mem.w32(this.wrapping_add(0x389c), 0);
    } else {
        let slot6 = env.call(mem, 0x0021_1f38, &[this, 6]);
        mem.w32(this.wrapping_add(0x389c), mem.r32(slot6));
    }

    let prev = mem.r32(GLOBAL_BIGAIR_CUR);
    mem.w32(GLOBAL_BIGAIR_CUR, 0);
    mem.w32(GLOBAL_BIGAIR_PREV, prev);

    if env.call(mem, 0x0021_bfd0, &[this]) != 0 || !(1.5f32 < air_time) {
        env.call(mem, 0x0022_5428, &[this, 0x7f]);
        if mem.r32(GLOBAL_BIGAIR_PREV) == 1 {
            env.call(mem, 0x0020_f8c0, &[this]);
        }
        return;
    }

    let floor_i: i32 = if mem.r32(GLOBAL_COURSE_ID) == 7 { 0x32 } else { 0x10 };
    let floor_f = floor_i as f32;
    let f5 = f32::from_bits(mem.r32(rider.wrapping_add(0x57fc)));
    let f2_raw = f32::from_bits(mem.r32(rider.wrapping_add(0x5800)));
    mem.w32(GLOBAL_BIGAIR_CUR, 1);

    let duck_raw = (1.0f32 - (((1.0f32 - (floor_f / 127.0f32)) * air_time) * 0.5f32)) * 127.0f32;
    let f2 = (f2_raw * 0.5f32) + f5;
    let f21 = if duck_raw < 127.0f32 {
        if duck_raw < floor_f { floor_f } else { duck_raw }
    } else if 127.0f32 < floor_f {
        floor_f
    } else {
        127.0f32
    };

    if f5 < f2 {
        let ratio = f5 / f2;
        let tmp1 = 127.0f32 - (((127 - floor_i) as f32) * ratio);
        let a1_i8: i8 = if (tmp1 < 127.0f32 && tmp1 < floor_f) || (!(tmp1 < 127.0f32) && 127.0f32 < floor_f) {
            (floor_f as i32) as i8
        } else if tmp1 < 127.0f32 {
            (tmp1 as i32) as i8
        } else {
            0x7f
        };
        if mem.r32(this.wrapping_add(0x3708)) == 0 {
            let slot1 = env.call(mem, 0x0021_1f38, &[this, 1]);
            let s1v = f32::from_bits(mem.r32(slot1));
            let w = ((127 - ((a1_i8 as i32) - floor_i)) as f32 / 127.0f32) * s1v;
            mem.w32(this.wrapping_add(0x389c), w.to_bits());
        }
        let tmp2 = 127.0f32 - ((127.0f32 - f21) * ratio);
        let m_i8: i8 = if (tmp2 < 127.0f32 && tmp2 < f21) || (!(tmp2 < 127.0f32) && 127.0f32 < f21) {
            (f21 as i32) as i8
        } else if tmp2 < 127.0f32 {
            (tmp2 as i32) as i8
        } else {
            0x7f
        };
        let wind = ((127 - (m_i8 as i32)) as f32) / 127.0f32;
        mem.w32(this.wrapping_add(0x38a0), wind.to_bits());
        env.call(mem, 0x0022_5428, &[this, (m_i8 as i32) as u32]);
    } else {
        let m_i8 = (f21 as i32) as i8;
        let wind = (127.0f32 - f21) / 127.0f32;
        mem.w32(this.wrapping_add(0x38a0), wind.to_bits());
        env.call(mem, 0x0022_5428, &[this, (m_i8 as i32) as u32]);
        if mem.r32(this.wrapping_add(0x3708)) == 0 {
            let slot1 = env.call(mem, 0x0021_1f38, &[this, 1]);
            mem.w32(this.wrapping_add(0x389c), mem.r32(slot1));
        }
    }

    let slot4 = env.call(mem, 0x0021_1f38, &[this, 4]);
    let s4v = f32::from_bits(mem.r32(slot4));
    let w = f32::from_bits(mem.r32(this.wrapping_add(0x38a0))) * s4v;
    mem.w32(this.wrapping_add(0x38a0), w.to_bits());
    if mem.r32(GLOBAL_BIGAIR_PREV) == 0 {
        env.call(mem, 0x0020_f630, &[this]);
    }
}

/// `Audio_GetRiderPos` 0x21c010
pub fn audio_get_rider_pos(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSfxEnv,
    _this: u32,
    idx: u32,
) -> u32 {
    let app = mem.r32(GLOBAL_APP_PTR);
    let game = mem.r32(app.wrapping_add(0x730));
    if game != 0 {
        return game.wrapping_add(idx << 7).wrapping_add(0xb0);
    }
    let fe = mem.r32(app.wrapping_add(0x734)).wrapping_add(0x80);
    let hash = env.call(mem, 0x0024_0ed8, &[RO_FE_CAM_NAME]);
    let node = env.call(mem, 0x0026_fe50, &[fe, hash]);
    node.wrapping_add(0x80)
}

/// `Audio_RiderCount` 0x21c078
pub fn audio_rider_count(mem: &dyn SndMem) -> u32 {
    let app = mem.r32(GLOBAL_APP_PTR);
    let game = mem.r32(app.wrapping_add(0x730));
    if game == 0 {
        1
    } else {
        mem.r32(game.wrapping_add(0x298))
    }
}
