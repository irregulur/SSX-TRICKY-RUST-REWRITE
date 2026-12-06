//! 1:1 port of the 19 `audio` system-lifecycle & race-audio functions
//! (`0x193c68`, `0x20da50..0x212270`) from `SLUS_203.26` (row X3h).

use crate::libsnd_dsp::SndMem;

pub const GLOBAL_APP_PTR: u32 = 0x0033_7c58;
pub const GLOBAL_COURSE_ID: u32 = 0x0032_de88;
pub const GLOBAL_GAME_MODE: u32 = 0x0032_de8c;
pub const GLOBAL_AUDIO_PTR: u32 = 0x0034_3050;
pub const GLOBAL_INTRO_FADE: u32 = 0x0034_306c;
pub const GLOBAL_AUDIO_SPEAKER_MODE: u32 = 0x0034_3088;
pub const GLOBAL_WORLD_TRIGGER_MGR: u32 = 0x0034_370c;
pub const CBXAUDIO_VTABLE: u32 = 0x0039_f200;

/// External calls made by the `audio` system-lifecycle & race-audio functions.
pub trait AudioSysEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
    fn call_f(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32], fargs: &[f32]) -> u32 {
        let mut all = args.to_vec();
        for &f in fargs {
            all.push(f.to_bits());
        }
        self.call(mem, target, &all)
    }
    fn call_ret_f(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> f32 {
        f32::from_bits(self.call(mem, target, args))
    }
    fn call_u64(&mut self, mem: &mut dyn SndMem, target: u32, a0: u32, a1: u64) -> u32 {
        self.call(mem, target, &[a0, a1 as u32, (a1 >> 32) as u32])
    }
}

fn push_entry_inline(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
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

fn vcall0(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, obj: u32, slot_off: u32) -> u32 {
    let vt = mem.r32(obj.wrapping_add(4));
    let delta = mem.r16(vt.wrapping_add(slot_off)) as i16 as i32 as u32;
    let func = mem.r32(vt.wrapping_add(slot_off).wrapping_add(4));
    env.call(mem, func, &[obj.wrapping_add(delta)])
}

fn vcall_u64(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSysEnv,
    obj: u32,
    slot_off: u32,
    a1: u64,
) -> u32 {
    let vt = mem.r32(obj.wrapping_add(4));
    let delta = mem.r16(vt.wrapping_add(slot_off)) as i16 as i32 as u32;
    let func = mem.r32(vt.wrapping_add(slot_off).wrapping_add(4));
    env.call_u64(mem, func, obj.wrapping_add(delta), a1)
}

/// `Replay_StartRiderSounds` 0x193c68
pub fn replay_start_rider_sounds(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, replay: u32) {
    if mem.r32(replay.wrapping_add(0x54)) != 0 {
        return;
    }
    if mem.r32(replay.wrapping_add(0x20)) == 9 {
        return;
    }
    mem.w32(replay.wrapping_add(0x20), 9);
    let audio = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0021_0a38, &[audio]);
}

/// `Audio_CreateSystem` 0x20da50
pub fn audio_create_system(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, lang: u32) {
    if mem.r32(GLOBAL_AUDIO_PTR) != 0 {
        return;
    }
    let p = env.call(mem, 0x002c_cf70, &[0x0039_ea38, 0x7de0, 0x40]);
    if p != 0 {
        env.call(mem, 0x002c_c808, &[p, 0, 0x7de0]);
    }
    let obj = env.call(mem, 0x0020_db18, &[p, 0x0e, 4, lang]);
    mem.w32(GLOBAL_AUDIO_PTR, obj);
}

/// `Audio_DeleteSystem` 0x20dad0
pub fn audio_delete_system(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv) {
    let audio = mem.r32(GLOBAL_AUDIO_PTR);
    if audio != 0 {
        let vt = mem.r32(audio.wrapping_add(4));
        let delta = mem.r16(vt.wrapping_add(8)) as i16 as i32 as u32;
        let func = mem.r32(vt.wrapping_add(0x0c));
        env.call(mem, func, &[audio.wrapping_add(delta), 3]);
    }
    mem.w32(GLOBAL_AUDIO_PTR, 0);
}

/// `cBXAudio::cBXAudio` 0x20db18
pub fn bx_audio_ctor(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSysEnv,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
) -> u32 {
    env.call(mem, 0x0021_e8a0, &[this, a1, a2, a3]);
    let one = 1.0f32.to_bits();
    mem.w32(this.wrapping_add(0x6e24), 0x50);
    mem.w32(this.wrapping_add(0x6e2c), 0);
    mem.w32(this.wrapping_add(0x6e30), 0);
    mem.w32(this.wrapping_add(0x3830), 0);
    mem.w32(this.wrapping_add(0x38a4), 0);
    mem.w32(this.wrapping_add(0x38c4), 0);
    mem.w32(this.wrapping_add(0x38d4), one);
    mem.w32(this.wrapping_add(0x38d8), 0);
    mem.w32(this.wrapping_add(4), CBXAUDIO_VTABLE);
    mem.w32(this.wrapping_add(0x3844), 1);
    mem.w32(this.wrapping_add(0x3840), 1);

    let sz = mem.r32(this.wrapping_add(0x6e24)) << 2;
    let p = env.call(mem, 0x002c_cf70, &[0x0039_e970, sz, 0]);
    if p != 0 {
        env.call(mem, 0x002c_c808, &[p, 0xdead_c0ed, sz]);
    }
    mem.w32(this.wrapping_add(0x6e28), p);
    mem.w32(this.wrapping_add(0x6e68), 0x0a);
    mem.w32(this.wrapping_add(0x7424), 0xffff_ffff);
    mem.w32(this.wrapping_add(0x743c), 4);
    mem.w32(this.wrapping_add(0x7440), one);

    for &off in &[
        0x6e34u32, 0x6e3c, 0x6e50, 0x6e64, 0x6e80, 0x6e98, 0x7420, 0x742c, 0x7430, 0x7434, 0x7438,
        0x7444, 0x7448, 0x744c, 0x7450, 0x7454,
    ] {
        mem.w32(this.wrapping_add(off), 0);
    }

    for &table_off in &[0x745cu32, 0x777c, 0x7a9c] {
        for i in 0..10u32 {
            let entry = this.wrapping_add(table_off).wrapping_add(i.wrapping_mul(0x50));
            mem.w32(entry, 0);
            mem.w32(entry.wrapping_add(0x44), 0);
            mem.w32(entry.wrapping_add(0x48), 0);
        }
    }

    for &off in &[0x7dbcu32, 0x7dc0, 0x7dc4, 0x7dcc, 0x7dd0, 0x7dd4] {
        mem.w32(this.wrapping_add(off), 0);
    }

    for i in 0..7u32 {
        mem.w32(this.wrapping_add(0x38a8).wrapping_add(i << 2), one);
    }

    env.call_f(mem, 0x0021_1db0, &[this, 0], &[f32::from_bits(0x3f68_ba2f)]);
    mem.w32(this.wrapping_add(0x3838), a3);
    mem.w32(this.wrapping_add(0x3834), 0);
    env.call(mem, 0x0021_bca8, &[this, 0]);
    let speaker = mem.r32(GLOBAL_AUDIO_SPEAKER_MODE);
    env.call(mem, 0x0021_ce78, &[this, speaker]);
    env.call_f(mem, 0x0021_1db0, &[this, 5], &[1.0]);
    env.call_f(mem, 0x0021_1db0, &[this, 6], &[1.0]);
    for i in 0..4u32 {
        mem.w32(this.wrapping_add(0x6e6c).wrapping_add(i << 2), 0);
    }
    this
}

/// `cBXAudio::vf14_20e430` 0x20e430
#[allow(clippy::too_many_arguments)]
pub fn bx_audio_vf14(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSysEnv,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
    t1: u32,
    t2: u32,
    f12: f32,
) -> i32 {
    let s2 = env.call(mem, 0x0022_9ed0, &[this, a1, t1, a2, a3]) as i32;
    if s2 < 0 {
        return s2;
    }
    push_entry_inline(mem, env, this);
    let param = if f12 <= 0.0f32 { 30.0f32 } else { f12 };
    env.call_f(mem, 0x0022_6dd8, &[this], &[param, -1.0f32]);

    let idx = mem.r32(this.wrapping_add(0x20));
    let arr64 = mem.r32(this.wrapping_add(0x64));
    mem.w32(arr64.wrapping_add(idx << 2), t2);
    if t0 != 0 {
        let idx = mem.r32(this.wrapping_add(0x20));
        mem.w32(this.wrapping_add(0x28).wrapping_add(idx << 2), t0);
        let box_idx = env.call(mem, 0x0020_fb68, &[this, t0]);
        let idx2 = mem.r32(this.wrapping_add(0x20));
        let arr68 = mem.r32(this.wrapping_add(0x68));
        mem.w32(arr68.wrapping_add(idx2 << 2), box_idx);
    }
    let s1 = env.call(mem, 0x0020_bd68, &[this, s2 as u32, 0x7f, 3]);
    if s1 != 0 {
        let slot = env.call(mem, 0x0022_a2b8, &[this, a1]);
        env.call(mem, 0x0020_abb8, &[s1, slot, a2, a3]);
    }
    let idx = mem.r32(this.wrapping_add(0x20));
    mem.w32(this.wrapping_add(0x20), idx.wrapping_sub(1));
    s2
}

/// `cBXAudio::vf15_20ea38` 0x20ea38
pub fn bx_audio_vf15(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSysEnv,
    this: u32,
    a1: u32,
) -> u32 {
    let rider = env.call(mem, 0x0020_ed20, &[this, a1]);
    let f2 = env.call_ret_f(mem, 0x0015_5410, &[rider.wrapping_add(0x5820)]);
    let f1 = f32::from_bits(mem.r32(rider.wrapping_add(0x57b8)));
    if !(f1 <= 2.0f32) {
        return 3;
    }
    if !(0.0f32 < f2) {
        return 3;
    }
    if f2 < 0.25f32 {
        0
    } else if f2 < 0.5f32 {
        1
    } else {
        2
    }
}

/// `Audio_GetListenerRider` 0x20ed20
pub fn audio_get_listener_rider(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSysEnv,
    this: u32,
    player_idx: i32,
) -> u32 {
    let is_replay = env.call(mem, 0x0021_bfd0, &[this, player_idx as u32]);
    if is_replay == 0 && player_idx != -1 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let game = mem.r32(app.wrapping_add(0x730));
        return mem.r32(
            game.wrapping_add((player_idx as u32) << 7)
                .wrapping_add(0xa4),
        );
    }

    let mut i = 0i32;
    loop {
        let app = mem.r32(GLOBAL_APP_PTR);
        let game = mem.r32(app.wrapping_add(0x730));
        let race = mem.r32(game.wrapping_add(0x1c));
        let count = mem.r32(race.wrapping_add(0x88)) as i32;
        if i >= count {
            break;
        }
        if is_replay != 0 {
            let rider = env.call(mem, 0x0018_14a8, &[game, i as u32]);
            let replay = mem.r32(game.wrapping_add(0x40));
            if env.call(mem, 0x0019_3ce0, &[replay, rider]) != 0 {
                let app2 = mem.r32(GLOBAL_APP_PTR);
                let game2 = mem.r32(app2.wrapping_add(0x730));
                return env.call(mem, 0x0018_14a8, &[game2, i as u32]);
            }
        } else if env.call(mem, 0x0017_f1f0, &[game, i as u32]) != 0 {
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let game2 = mem.r32(app2.wrapping_add(0x730));
            return env.call(mem, 0x0018_14a8, &[game2, i as u32]);
        }
        i += 1;
    }

    let app = mem.r32(GLOBAL_APP_PTR);
    let game = mem.r32(app.wrapping_add(0x730));
    env.call(mem, 0x0018_14a8, &[game, 0])
}

/// `Audio_InGameUpdate` 0x20ee58
pub fn audio_in_game_update(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioSysEnv,
    this: u32,
    active: u32,
    dt: f32,
) {
    env.call_f(mem, 0x0021_eb70, &[this, active], &[dt]);
    if active == 0 {
        return;
    }
    let duck_slot = mem.r32(this.wrapping_add(0x743c));
    if duck_slot != 4 {
        let playing = env.call(mem, 0x0022_a178, &[this, duck_slot]);
        let ducked = mem.r32(this.wrapping_add(0x7444));
        if playing != 0 {
            if ducked == 0 {
                let s = mem.r32(this.wrapping_add(0x743c));
                let ch = env.call(mem, 0x0020_d9f0, &[s]);
                let level = f32::from_bits(mem.r32(this.wrapping_add(0x7440)));
                env.call_f(mem, 0x0021_1fb8, &[this, ch], &[level, 1.0f32]);
                mem.w32(this.wrapping_add(0x7444), 1);
            }
        } else if ducked != 0 {
            let s = mem.r32(this.wrapping_add(0x743c));
            let ch = env.call(mem, 0x0020_d9f0, &[s]);
            env.call_f(mem, 0x0021_1fb8, &[this, ch], &[1.0f32, 1.0f32]);
            mem.w32(this.wrapping_add(0x7444), 0);
        }
    }

    env.call(mem, 0x0021_2018, &[this]);
    let app = mem.r32(GLOBAL_APP_PTR);
    if mem.r32(app.wrapping_add(0x730)) == 0 {
        return;
    }
    env.call(mem, 0x0021_b828, &[this]);
    env.call(mem, 0x0021_c6d0, &[this]);
    env.call(mem, 0x0021_d0c0, &[this]);

    match mem.r32(this.wrapping_add(0x6e34)) {
        2 => {
            let fade = f32::from_bits(mem.r32(GLOBAL_INTRO_FADE));
            env.call_f(mem, 0x0021_d610, &[this, 0], &[fade]);
            if (env.call(mem, 0x0022_9f60, &[this, 2]) as i32) < 4 {
                env.call(mem, 0x0020_f998, &[this, 3]);
            }
        }
        3 | 4 => {
            if (env.call(mem, 0x0022_9f60, &[this, 2]) as i32) < 2 {
                let rv = vcall0(mem, env, this, 0x20);
                let mut seg = (((rv & 0x7fff) << 3) / 0x7fff).wrapping_add(8);
                let course = mem.r32(GLOBAL_COURSE_ID);
                if course == 7 || course == 3 || course == 8 || course == 0x0b {
                    seg = mem.r32(this.wrapping_add(0x6e44));
                    let nxt = seg.wrapping_add(1);
                    mem.w32(
                        this.wrapping_add(0x6e44),
                        if (nxt as i32) < 0x10 { nxt } else { 8 },
                    );
                }
                env.call(mem, 0x0022_9f18, &[this, 2, 0, seg, 0]);
            }
        }
        6 => {
            let app = mem.r32(GLOBAL_APP_PTR);
            let game = mem.r32(app.wrapping_add(0x730));
            let race = mem.r32(game.wrapping_add(0x1c));
            let count = mem.r32(race.wrapping_add(0x88)) as i32;
            if count >= 2 {
                let rider = env.call(mem, 0x0020_ed20, &[this, 0xffff_ffff]);
                let place = mem.r32(rider.wrapping_add(0x110)) as i32;
                let mut v = 99i32.wrapping_sub(place.wrapping_sub(1).wrapping_mul(99) / (count - 1));
                if v >= 100 {
                    v = 99;
                }
                if v < 0 {
                    v = 0;
                }
                env.call(mem, 0x0022_53e8, &[this, v as u32]);
            } else if mem.r32(GLOBAL_COURSE_ID) != 0x0a {
                let rider = env.call(mem, 0x0020_ed20, &[this, 0xffff_ffff]);
                let t = f32::from_bits(mem.r32(rider.wrapping_add(0x1c))) * 1.5f32;
                let c = if t < 1.0f32 {
                    if t < 0.0f32 { 0.0f32 } else { t }
                } else {
                    1.0f32
                };
                let v = (c * 99.0f32) as i32;
                env.call(mem, 0x0022_53e8, &[this, v as u32]);
            }
            env.call(mem, 0x0021_5658, &[this]);
        }
        _ => {}
    }
}

/// `Audio_StartFrontendMusic` 0x20f430
pub fn audio_start_frontend_music(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    mem.w32(this.wrapping_add(0x7dcc), 0);
    mem.w32(this.wrapping_add(0x7dd0), 0);
    env.call_f(mem, 0x0021_d610, &[this, 4], &[1.0f32]);
    env.call(mem, 0x0021_5488, &[this]);
    let name = if mem.r32(this.wrapping_add(0x3838)) == 3 {
        0x0039_eab8
    } else {
        0x0039_eac8
    };
    let slot = env.call(mem, 0x0021_1f38, &[this, 1]);
    env.call(mem, 0x0022_4e68, &[this, name, 0x0c, slot]);
    env.call(mem, 0x0022_5380, &[this, 0]);
    env.call(mem, 0x0022_5240, &[this]);
    mem.w32(this.wrapping_add(0x6e68), 0x0a);
    env.call(mem, 0x0022_9d98, &[this]);
}

/// `Audio_StopMusicAndSpeech` 0x20f530
pub fn audio_stop_music_and_speech(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    env.call(mem, 0x0022_5240, &[this]);
    env.call(mem, 0x0020_9a98, &[this]);
    env.call(mem, 0x0022_8d10, &[this, 0]);
    mem.w32(this.wrapping_add(0x7dcc), 0);
    mem.w32(this.wrapping_add(0x7dd0), 1);
}

/// `Audio_Shutdown` 0x20f578
pub fn audio_shutdown(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    env.call(mem, 0x0022_88d8, &[this]);
    env.call(mem, 0x0022_5280, &[this]);
    env.call(mem, 0x0020_f998, &[this, 0]);
    env.call(mem, 0x0020_9a98, &[this]);
    env.call(mem, 0x0020_8c48, &[this]);
    env.call(mem, 0x0022_2db0, &[this]);
    vcall0(mem, env, this, 0x30);
    for i in 0..0x0eu32 {
        if i != 0x0d {
            env.call(mem, 0x0020_a508, &[this, i]);
        }
    }
    if mem.r32(this.wrapping_add(0x6e64)) != 0 {
        env.call(mem, 0x0023_56a0, &[this]);
    }
    env.call(mem, 0x0021_5488, &[this]);
}

/// `Audio_CancelRaceEvents` 0x210b50
pub fn audio_cancel_race_events(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    env.call(mem, 0x0020_f8c0, &[this]);
    for &id in &[
        0x0021_b440_ffff_0000u64,
        0x0021_b508_ffff_0000u64,
        0x0021_b628_ffff_0000u64,
        0x0021_b718_ffff_0000u64,
    ] {
        vcall_u64(mem, env, this, 0x38, id);
    }
    env.call_u64(mem, 0x0022_2df0, this, 0x0021_9258_ffff_0000u64);
    vcall_u64(mem, env, this, 0x38, 0x0021_8ad0_ffff_0000u64);
    mem.w32(this.wrapping_add(0x6e80), 0);
    mem.w32(this.wrapping_add(0x6e8c), 0);
    mem.w32(this.wrapping_add(0x6e88), 0);
    mem.w32(this.wrapping_add(0x6e90), 0);
}

/// `Audio_RaceInit` 0x2116d8
pub fn audio_race_init(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    mem.w32(this.wrapping_add(0x7dd0), 1);
    env.call_f(mem, 0x0021_d610, &[this, 4], &[1.0f32]);
    env.call(mem, 0x0021_5488, &[this]);

    let app = mem.r32(GLOBAL_APP_PTR);
    let game = mem.r32(app.wrapping_add(0x730));
    let replay = mem.r32(game.wrapping_add(0x40));
    if replay != 0 && mem.r32(replay.wrapping_add(0x4c)) != 0 {
        env.call(mem, 0x0020_f998, &[this, 6]);
    } else if mem.r32(GLOBAL_GAME_MODE) == 6 {
        let rv = vcall0(mem, env, this, 0x20);
        let n = ((rv & 0x7fff).wrapping_mul(0x15) / 0x7fff) as i32;
        for _ in 0..n {
            env.call(mem, 0x0022_5660, &[this]);
        }
        env.call(mem, 0x0021_5220, &[this]);
        let r = env.call(mem, 0x0023_d4a8, &[]);
        env.call(mem, 0x0022_53e8, &[this, r % 100]);
        env.call(mem, 0x0020_f998, &[this, 6]);
    } else {
        let rv = vcall0(mem, env, this, 0x20);
        let n = ((rv & 0x7fff).wrapping_mul(0x15) / 0x7fff) as i32;
        for _ in 0..n {
            env.call(mem, 0x0022_5660, &[this]);
        }
        env.call(mem, 0x0021_5220, &[this]);
        env.call(mem, 0x0022_5240, &[this]);
        env.call(mem, 0x0021_4e60, &[this, 0]);
        env.call(mem, 0x0020_f998, &[this, 2]);
    }

    mem.w32(this.wrapping_add(0x6e68), 0x0a);
    let mut i = 0i32;
    loop {
        let app = mem.r32(GLOBAL_APP_PTR);
        let game = mem.r32(app.wrapping_add(0x730));
        let race = mem.r32(game.wrapping_add(0x1c));
        let count = mem.r32(race.wrapping_add(0x88)) as i32;
        if i >= count {
            break;
        }
        let rider = env.call(mem, 0x0018_14a8, &[game, i as u32]);
        if mem.r32(rider.wrapping_add(0x41c)) == 1 {
            let stats = mem.r32(rider.wrapping_add(0x464));
            let lvl = mem.r32(stats.wrapping_add(0x74)) as i32;
            let cur = mem.r32(this.wrapping_add(0x6e68)) as i32;
            if lvl < cur {
                mem.w32(this.wrapping_add(0x6e68), 10i32.wrapping_sub(lvl) as u32);
            }
        }
        i += 1;
    }

    let cur = mem.r32(this.wrapping_add(0x6e68));
    mem.w32(this.wrapping_add(0x7dcc), 0);
    mem.w32(this.wrapping_add(0x6e68), cur.wrapping_sub(1));
    for k in 0..4u32 {
        mem.w32(this.wrapping_add(0x6e6c).wrapping_add(k << 2), 0);
    }
    mem.w32(this.wrapping_add(0x7ddc), 0);
    env.call(mem, 0x0022_9d98, &[this]);
}

/// `Audio_ShutdownRace` 0x211960
pub fn audio_shutdown_race(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    env.call(mem, 0x0020_f998, &[this, 0]);
    env.call(mem, 0x0021_51c8, &[this]);
    env.call(mem, 0x0022_5280, &[this]);
    env.call(mem, 0x0021_0b50, &[this]);
    env.call(mem, 0x0022_2db0, &[this]);
    vcall0(mem, env, this, 0x30);
    env.call(mem, 0x0022_9d40, &[this, 2]);
    env.call(mem, 0x0020_9a98, &[this]);
    if mem.r32(this.wrapping_add(0x8e8)) != 0 {
        env.call(mem, 0x002c_fbb0, &[2]);
        env.call(mem, 0x0020_9a98, &[this]);
    }
    if (mem.r32(this.wrapping_add(0x6e48)) as i32) >= 0 {
        loop {
            let h = mem.r32(this.wrapping_add(0x6e48));
            if env.call(mem, 0x0020_c200, &[this, h, 1]) == 0 {
                break;
            }
            env.call(mem, 0x002c_ed00, &[0]);
            env.call_f(mem, 0x0020_ee58, &[this, 1], &[f32::from_bits(0x3c88_8889)]);
        }
    }
    for i in 0..0x0eu32 {
        if i != 0x0d {
            env.call(mem, 0x0020_a508, &[this, i]);
        }
    }
    env.call(mem, 0x0020_a5f0, &[this, 6]);
    for i in 1..4u32 {
        env.call(mem, 0x0020_a628, &[this, i + 8]);
    }
    env.call(mem, 0x0020_a5f0, &[this, 8]);
    env.call(mem, 0x0020_a508, &[this, 0]);
    env.call(mem, 0x0020_8c48, &[this]);
    env.call(mem, 0x0022_88d8, &[this]);
    env.call(mem, 0x0021_5488, &[this]);
    env.call(mem, 0x0021_0b50, &[this]);

    for i in 0..10u32 {
        let base = this.wrapping_add(0x745c).wrapping_add(i.wrapping_mul(0x50));
        let p0 = mem.r32(base);
        env.call(mem, 0x0011_4f80, &[p0]);
        mem.w32(base, 0);
        let p1 = mem.r32(base.wrapping_add(0x320));
        env.call(mem, 0x0011_4f80, &[p1]);
        mem.w32(base.wrapping_add(0x320), 0);
        let p2 = mem.r32(base.wrapping_add(0x640));
        env.call(mem, 0x0011_4f80, &[p2]);
        mem.w32(base.wrapping_add(0x640), 0);
    }
    env.call(mem, 0x0023_0d78, &[this]);
    mem.w32(this.wrapping_add(0x7dd0), 0);
    mem.w32(this.wrapping_add(0x7dcc), 0);
}

/// `Audio_FreeCourseAudio` 0x211b18
pub fn audio_free_course_audio(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    env.call(mem, 0x0022_0bb8, &[this]);
    if mem.r32(this.wrapping_add(0x6e64)) != 0 {
        env.call(mem, 0x0023_56a0, &[this]);
    }
    env.call(mem, 0x0021_5488, &[this]);
}

/// `Audio_StopRaceAudio` 0x211b58
pub fn audio_stop_race_audio(mem: &mut dyn SndMem, env: &mut dyn AudioSysEnv, this: u32) {
    env.call_f(mem, 0x0021_d610, &[this, 4], &[1.0f32]);
    env.call(mem, 0x0020_f998, &[this, 5]);
    env.call(mem, 0x0021_0b50, &[this]);
    env.call_u64(mem, 0x0022_2df0, this, 0x0020_c680_ffff_0000u64);
    vcall0(mem, env, this, 0x30);
    env.call(mem, 0x0021_51c8, &[this]);

    let a = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0022_9fa0, &[a, 2]);
    let a = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0022_8d10, &[a, 0]);
    let a = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0022_8d10, &[a, 1]);
    let a = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0022_a228, &[a, 2, 0x7f]);
    let a = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0022_a228, &[a, 0, 0x7f]);
    let a = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0022_a228, &[a, 3, 0x7f]);

    env.call(mem, 0x0021_c4d0, &[this]);
    env.call(mem, 0x0021_d5c8, &[this]);
    let mgr = mem.r32(GLOBAL_WORLD_TRIGGER_MGR);
    env.call(mem, 0x0022_e360, &[mgr]);
    env.call(mem, 0x0021_5488, &[this]);

    if mem.r32(GLOBAL_GAME_MODE) != 6 {
        env.call(mem, 0x0022_5280, &[this]);
        let rv = vcall0(mem, env, this, 0x20);
        let n = ((rv & 0x7fff).wrapping_mul(0x15) / 0x7fff) as i32;
        for _ in 0..n {
            env.call(mem, 0x0022_5660, &[this]);
        }
        env.call(mem, 0x0021_5220, &[this]);
        env.call(mem, 0x0022_5240, &[this]);
    }

    let mode = mem.r32(GLOBAL_GAME_MODE) as i32;
    if (4..6).contains(&mode) {
        env.call(mem, 0x0020_f998, &[this, 2]);
        env.call(mem, 0x0021_4e60, &[this, 1]);
    }

    if (mem.r32(this.wrapping_add(0x6e3c)) as i32) > 0 {
        let h = mem.r32(this.wrapping_add(0x6e38));
        env.call_f(mem, 0x0020_c2a0, &[this, h, 1], &[0.0f32]);
    }
    mem.w32(this.wrapping_add(0x6e3c), 0);
    env.call(mem, 0x0021_5c28, &[this, 1]);
    let t = mem.r32(this.wrapping_add(0x80)).wrapping_add(0xbb8);
    env.call(mem, 0x0021_5998, &[this, 1, 0, t, 0]);
    let flags = mem.r32(this.wrapping_add(0x7dcc)) & 0xffff_ffee;
    mem.w32(this.wrapping_add(0x7dcc), flags);
    for k in 0..4u32 {
        mem.w32(this.wrapping_add(0x6e6c).wrapping_add(k << 2), 0);
    }
}

/// `SndMgr_GetVolume` 0x211f20
pub fn snd_mgr_get_volume(mem: &dyn SndMem, this: u32, idx: u32) -> f32 {
    f32::from_bits(mem.r32(this.wrapping_add(idx.wrapping_mul(0x0c)).wrapping_add(0x3848)))
}

/// `SndMgr_GetSlot` 0x211f38
pub fn snd_mgr_get_slot(this: u32, idx: u32) -> u32 {
    this.wrapping_add(idx.wrapping_mul(0x0c)).wrapping_add(0x3850)
}

/// `Audio_SetMusicFx` 0x212270
pub fn audio_set_music_fx(mem: &mut dyn SndMem, this: u32, val: u32) {
    mem.w32(this.wrapping_add(0x3844), val);
}
