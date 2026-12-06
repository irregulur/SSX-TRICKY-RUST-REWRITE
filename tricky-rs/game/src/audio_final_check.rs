//! 1:1 port of the final 25 `ported` `audio` functions (`0x21c4d0..0x235b70`)
//! from `SLUS_203.26` (row X3k, bringing `audio` to 100% `checked`).

use crate::libsnd_dsp::SndMem;

pub const GLOBAL_CLIP_RANGE: u32 = 0x0034_3998;
pub const RO_JUKEBOX_PATH: u32 = 0x0039_f1a8; // 0x3a0000 - 0xe58
pub const RO_EMPTY_STR: u32 = 0x0039_e960; // 0x3a0000 - 0x16a0
pub const RO_CHAR_SCRIPT_TAG1: u32 = 0x003a_2eb0;
pub const RO_CHAR_SCRIPT_TAG2: u32 = 0x003a_25c0;
pub const CB_TRICKY_METER: u64 = 0x0020_c680_ffff_0000;

/// External calls made by the final 25 `audio` functions.
pub trait AudioFinalEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
    fn call_f(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32], fargs: &[f32]) -> u32 {
        let mut all = args.to_vec();
        for &f in fargs {
            all.push(f.to_bits());
        }
        self.call(mem, target, &all)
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
    env: &mut dyn AudioFinalEnv,
    this: u32,
    bank: u32,
    prog: u32,
) -> u32 {
    let vt = mem.r32(this.wrapping_add(4));
    let delta = mem.r16(vt.wrapping_add(0x68)) as i16 as i32 as u32;
    let func = mem.r32(vt.wrapping_add(0x6c));
    env.call(mem, func, &[this.wrapping_add(delta), bank, prog])
}

fn push_entry_inline(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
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

/// `Music_EndTricky` 0x21c4d0
pub fn music_end_tricky(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    let n = mem.r32(this.wrapping_add(0x6e50)) as i32;
    if n <= 0 {
        return;
    }
    env.call(mem, 0x0022_5318, &[this, (n as u32) << 1]);
    mem.w32(this.wrapping_add(0x6e54), 0);
    mem.w32(this.wrapping_add(0x6e50), 0);
    mem.w32(this.wrapping_add(0x3704), 0);
}

/// `Audio_PlayFEHeld20And00` 0x21c808
pub fn audio_play_fe_held20_and_00(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 0x20);
    let h = vcall_play_fe(mem, env, this, 0, 0);
    mem.w32(this.wrapping_add(0x7450), h);
}

/// `Audio_PlayFEHeld01` 0x21c868
pub fn audio_play_fe_held01(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    let h = vcall_play_fe(mem, env, this, 0, 1);
    mem.w32(this.wrapping_add(0x7450), h);
}

/// `Audio_PlayFEHeld02` 0x21c8a8
pub fn audio_play_fe_held02(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    let h = vcall_play_fe(mem, env, this, 0, 2);
    mem.w32(this.wrapping_add(0x7450), h);
}

/// `Audio_PlayFEHeld32` 0x21c8e8
pub fn audio_play_fe_held32(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    let h = vcall_play_fe(mem, env, this, 0, 0x32);
    mem.w32(this.wrapping_add(0x7450), h);
}

/// `Audio_PlayFESound01` 0x21c930
pub fn audio_play_fe_sound01(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    vcall_play_fe(mem, env, this, 0, 1);
}

/// `Audio_PlayFESound11ThenScreen` 0x21c960
pub fn audio_play_fe_sound11_then_screen(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
) {
    env.call(mem, 0x0021_2680, &[this]);
    if mem.r32(this.wrapping_add(0x3714)) == 0 {
        mem.w32(this.wrapping_add(0x7454), 1);
        env.call(mem, 0x0021_2960, &[this]);
    }
}

/// `Audio_StopFEHeld` 0x21c9a8
pub fn audio_stop_fe_held(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    if mem.r32(this.wrapping_add(0x7450)) == 0 {
        return;
    }
    env.call(mem, 0x002d_0908, &[]);
    let h = mem.r32(this.wrapping_add(0x7450));
    let dead = env.call(mem, 0x002d_3338, &[h]);
    env.call(mem, 0x002d_0938, &[]);
    if dead == 0 {
        let h2 = mem.r32(this.wrapping_add(0x7450));
        env.call_f(mem, 0x0020_c2a0, &[this, h2, 1], &[0.5f32]);
    }
    mem.w32(this.wrapping_add(0x7450), 0);
    mem.w32(this.wrapping_add(0x7454), 1);
}

/// `Jukebox_Open` 0x21cf38
pub fn jukebox_open(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    env.call_f(mem, 0x0022_5468, &[this, 0], &[0.5f32]);
    let slot5 = env.call(mem, 0x0021_1f38, &[this, 5]);
    env.call(mem, 0x0022_9ae8, &[this, 2, slot5, 0x10, 0x0003_7000]);
    env.call(mem, 0x0022_9d18, &[this, 2, RO_JUKEBOX_PATH]);
}

/// `Jukebox_PlayTrack` 0x21cfa0
pub fn jukebox_play_track(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
    idx: i32,
) {
    let count = mem.r32(this.wrapping_add(0x6e98)) as i32;
    if idx >= count {
        return;
    }
    let name = this
        .wrapping_add(((idx as u32) << 6).wrapping_add(0x6e9c));
    if env.call(mem, 0x002f_d008, &[name, RO_EMPTY_STR]) == 0 {
        return;
    }
    env.call(mem, 0x0022_9ed0, &[this, 2, 0x7d0, name, 0]);
}

/// `Music_StopStreamAndFade` 0x21d078
pub fn music_stop_stream_and_fade(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    env.call(mem, 0x0022_9d40, &[this, 2]);
    env.call_f(mem, 0x0022_5468, &[this, 0x7f], &[0.5f32]);
}

/// `Sfx_OnMeterFilled` 0x21dce0
pub fn sfx_on_meter_filled(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
    rider: u32,
) {
    if env.call(mem, 0x0021_bfd0, &[this, rider]) != 0 {
        return;
    }
    if (mem.r32(rider.wrapping_add(0x418)) as i32) >= 0 {
        return;
    }
    let listener = env.call(mem, 0x0020_ed20, &[this, 0xffff_ffff]);
    if listener != rider {
        return;
    }
    env.call(mem, 0x0021_c6d0, &[this]);
    let ubers = mem.r32(listener.wrapping_add(0x58a8));
    mem.w32(this.wrapping_add(0x6e80), listener);
    mem.w32(this.wrapping_add(0x6e94), ubers);
    let slot4 = env.call(mem, 0x0021_1f38, &[this, 4]);
    env.call_schedule(
        mem,
        0x0022_2cc0,
        this,
        0x1f4,
        CB_TRICKY_METER,
        slot4,
        0,
        0x6b,
        0x7f,
        0,
    );
    if mem.r32(this.wrapping_add(0x3844)) != 0 {
        if (mem.r32(this.wrapping_add(0x6e94)) as i32) < 6 {
            mem.w32(this.wrapping_add(0x6e8c), 1);
            mem.w32(this.wrapping_add(0x6e88), 1);
        }
        mem.w32(this.wrapping_add(0x6e90), 1);
    }
}

/// `Audio_ResumeAfterSpeech` 0x21e4f0
pub fn audio_resume_after_speech(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    env.call(mem, 0x0022_8d10, &[this, 0]);
    env.call(mem, 0x0021_53f8, &[this]);
}

/// `Audio_GetMusicFx` 0x21e688
pub fn audio_get_music_fx(mem: &dyn SndMem, this: u32) -> u32 {
    mem.r32(this.wrapping_add(0x3844))
}

/// `cBXAudio::vf3_21e6c0` 0x21e6c0
pub fn bx_audio_vf3(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv) -> u32 {
    env.call(mem, 0x0023_d4a8, &[])
}

/// `BankInstance_Update` 0x21e8f0
pub fn bank_instance_update(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    inst: u32,
    owner: u32,
    dt: f32,
) {
    if env.call(mem, 0x0020_aa20, &[inst]) != 0 {
        return;
    }
    if !(0.0f32 < dt) {
        return;
    }
    let idx = mem.r16(inst.wrapping_add(0x9e)) as i16;
    if idx != 0 {
        let delta0 = mem.r16(inst.wrapping_add(0x9c)) as i16 as i32;
        let (func, adj) = if idx > 0 {
            let vptr_off = mem.r16(inst.wrapping_add(0xa0)) as i16 as i32 as u32;
            let vtbl = mem.r32(owner.wrapping_add(vptr_off));
            let slot = vtbl.wrapping_add(((idx as i32) << 3) as u32).wrapping_sub(8);
            let lo = mem.r32(slot);
            let hi = mem.r32(slot.wrapping_add(4));
            let d = (lo & 0xffff) as i16 as i32;
            (hi, delta0.wrapping_add(d))
        } else {
            (mem.r32(inst.wrapping_add(0xa0)), delta0)
        };
        env.call_f(mem, func, &[owner.wrapping_add(adj as u32), inst], &[dt]);
    }
    env.call_f(mem, 0x0020_b700, &[inst, owner], &[dt]);
}

/// `cController::vf7_21e9d0` 0x21e9d0
pub fn controller_vf7(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32, dt: f32) {
    let eff_dt = if mem.r32(this.wrapping_add(0x8dc)) != 0 {
        0.0f32
    } else {
        dt
    };
    let mut off = 0u32;
    for _ in 0..64u32 {
        let arr = mem.r32(this.wrapping_add(0x8e0));
        env.call_f(mem, 0x0021_e8f0, &[arr.wrapping_add(off), this], &[eff_dt]);
        off = off.wrapping_add(0xb0);
    }
}

/// `Audio_UpdateSystems` 0x21eb70
pub fn audio_update_systems(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
    dt: f32,
) {
    env.call(mem, 0x0020_9408, &[this]);
    env.call(mem, 0x0022_0968, &[this]);
    let vt = mem.r32(this.wrapping_add(4));
    let delta = mem.r16(vt.wrapping_add(0x40)) as i16 as i32 as u32;
    let func = mem.r32(vt.wrapping_add(0x44));
    env.call_f(mem, func, &[this.wrapping_add(delta)], &[dt]);
    env.call(mem, 0x0022_56a0, &[this]);
    env.call(mem, 0x0022_8998, &[this]);
    env.call(mem, 0x0022_9d98, &[this]);
}

/// `Speech_OnScriptCue47` 0x2340b8
pub fn speech_on_script_cue47(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
    rider: u32,
    scratch: u32,
) {
    if env.call(mem, 0x0021_bfd0, &[this, rider]) != 0 {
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
    mem.w32(arr_a44.wrapping_add(idx << 2), 0x73);
    let slot = env.call(mem, 0x0021_1f38, &[this, 4]);
    let idx2 = mem.r32(this.wrapping_add(0x20));
    let arr40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx2 << 2), slot);
    env.call(mem, 0x0020_c948, &[this]);
    mem.w32(scratch, 2);
    env.call(mem, 0x0022_ee88, &[scratch]);
}

/// `Speech_OnScriptCue48` 0x234308
pub fn speech_on_script_cue48(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
    rider: u32,
    scratch: u32,
) {
    if env.call(mem, 0x0021_bfd0, &[this, rider]) != 0 {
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
    mem.w32(arr_a44.wrapping_add(idx << 2), 0x72);
    let slot = env.call(mem, 0x0021_1f38, &[this, 4]);
    let idx2 = mem.r32(this.wrapping_add(0x20));
    let arr40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx2 << 2), slot);
    env.call(mem, 0x0020_c948, &[this]);
    mem.w32(scratch, 1);
    env.call(mem, 0x0022_eed8, &[scratch]);
}

/// `Speech_InitCharScriptSamples` 0x2355c8
pub fn speech_init_char_script_samples(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
) {
    if mem.r32(this.wrapping_add(0x6e64)) != 0 {
        return;
    }
    mem.w32(this.wrapping_add(0x6e64), 1);
    let q = env.call(mem, 0x002c_cf70, &[RO_CHAR_SCRIPT_TAG1, 0x10, 0x10]);
    if q != 0 {
        env.call(mem, 0x002c_c808, &[q, 0xdead_c0de, 0x10]);
    }
    mem.w32(q.wrapping_add(8), 0);
    mem.w32(q.wrapping_add(0x0c), 0);
    mem.w32(q, 0x14);
    let buf = env.call(mem, 0x002c_cf70, &[RO_CHAR_SCRIPT_TAG2, 0x50, 0]);
    if buf != 0 {
        env.call(mem, 0x002c_c808, &[buf, 0xdead_c0ed, 0x50]);
    }
    mem.w32(q.wrapping_add(4), buf);
    mem.w32(this.wrapping_add(0x7dd4), q);
    env.call(mem, 0x0022_8d10, &[this, 1]);
}

/// `Speech_FreeCharScriptSamples` 0x2356a0
pub fn speech_free_char_script_samples(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
) {
    if mem.r32(this.wrapping_add(0x6e64)) == 0 {
        return;
    }
    env.call(mem, 0x0022_8d10, &[this, 1]);
    let q = mem.r32(this.wrapping_add(0x7dd4));
    mem.w32(this.wrapping_add(0x6e64), 0);
    if q != 0 {
        env.call(mem, 0x0020_9b40, &[q, 3]);
    }
    mem.w32(this.wrapping_add(0x7dd4), 0);
}

/// `Sfx_OnClipPlay` 0x235778
pub fn sfx_on_clip_play() {}

/// `Sfx_PlayClipSound` 0x235780
pub fn sfx_play_clip_sound(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioFinalEnv,
    this: u32,
    rider: u32,
    clip_id: i32,
) {
    if mem.r32(this.wrapping_add(0x7dd0)) == 0 {
        return;
    }
    if clip_id < 0x3e8 {
        if clip_id < 0x80 {
            push_entry_inline(mem, env, this);
            let idx = mem.r32(this.wrapping_add(0x20));
            let arr_a40 = mem.r32(this.wrapping_add(0xa40));
            mem.w32(arr_a40.wrapping_add(idx << 2), 7);
            let arr_a44 = mem.r32(this.wrapping_add(0xa44));
            mem.w32(arr_a44.wrapping_add(idx << 2), clip_id as u32);
            let box_idx = env.call(mem, 0x0020_fc60, &[this, rider]);
            let idx2 = mem.r32(this.wrapping_add(0x20));
            let arr68 = mem.r32(this.wrapping_add(0x68));
            mem.w32(arr68.wrapping_add(idx2 << 2), box_idx);
            let slot3 = env.call(mem, 0x0021_1f38, &[this, 3]);
            let idx3 = mem.r32(this.wrapping_add(0x20));
            let arr40 = mem.r32(this.wrapping_add(0x40));
            mem.w32(arr40.wrapping_add(idx3 << 2), slot3);
            let range = f32::from_bits(mem.r32(GLOBAL_CLIP_RANGE));
            env.call_f(mem, 0x0022_6dd8, &[this], &[range, -1.0f32]);
            let idx4 = mem.r32(this.wrapping_add(0x20));
            mem.w32(
                this.wrapping_add(0x28).wrapping_add(idx4 << 2),
                rider.wrapping_add(0x140),
            );
            let h = env.call(mem, 0x0020_c948, &[this]);
            mem.w32(this.wrapping_add(0x6e08), h);
        } else if clip_id < 0x100 {
            let sub = (clip_id - 0x80) as u32;
            if sub == 0x50 {
                env.call(mem, 0x0021_d9b0, &[this, rider, sub]);
            } else if sub == 0x51 {
                env.call(mem, 0x0021_d680, &[this, rider, sub]);
            }
        }
        return;
    }

    if mem.r32(this.wrapping_add(0x6e64)) == 0 {
        env.call(mem, 0x0023_5ba8, &[this, rider, clip_id as u32, 0]);
        return;
    }

    let q = mem.r32(this.wrapping_add(0x7dd4));
    let tail = mem.r32(q.wrapping_add(0x0c));
    if mem.r32(q.wrapping_add(8)) == tail {
        return;
    }
    let arr = mem.r32(q.wrapping_add(4));
    let cap = mem.r32(q) as i32;
    let mut val = mem.r32(arr.wrapping_add(tail << 2)) as i32;
    let nxt = (tail as i32).wrapping_add(1);
    mem.w32(q.wrapping_add(0x0c), if nxt < cap { nxt as u32 } else { 0 });

    while val != -2 {
        if val >= 0 {
            let voice = env.call(mem, 0x0020_c200, &[this, val as u32, 3]);
            mem.w32(voice.wrapping_add(0x68), rider.wrapping_add(0x140));
            let ch = env.call(mem, 0x0022_8e10, &[this, 1]);
            env.call(mem, 0x0022_a1e0, &[this, ch, val as u32]);
        }
        let q2 = mem.r32(this.wrapping_add(0x7dd4));
        let head2 = mem.r32(q2.wrapping_add(8));
        let tail2 = mem.r32(q2.wrapping_add(0x0c));
        if head2 == tail2 {
            val = -1;
        } else {
            let arr2 = mem.r32(q2.wrapping_add(4));
            let cap2 = mem.r32(q2) as i32;
            val = mem.r32(arr2.wrapping_add(tail2 << 2)) as i32;
            let nxt2 = (tail2 as i32).wrapping_add(1);
            mem.w32(
                q2.wrapping_add(0x0c),
                if nxt2 < cap2 { nxt2 as u32 } else { 0 },
            );
        }
    }
}

/// `SpeechSys_StopCharScript` 0x235b70
pub fn speech_sys_stop_char_script(mem: &mut dyn SndMem, env: &mut dyn AudioFinalEnv, this: u32) {
    let h = mem.r32(this.wrapping_add(0x6e08));
    env.call_f(mem, 0x0020_c2a0, &[this, h, 1], &[0.0f32]);
    env.call(mem, 0x0022_8d10, &[this, 1]);
}
