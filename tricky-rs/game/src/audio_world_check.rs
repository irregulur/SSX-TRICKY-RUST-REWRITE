//! 1:1 port of the 19 `audio` `WorldEmitter`, `WorldTriggerMgr`, `AudioTGroups`,
//! `CrowdBox`, `SndQueue`, and `cSndPlayOpts` functions (`0x220f98..0x22e400`)
//! from `SLUS_203.26` (row X3g).

use crate::libsnd_dsp::SndMem;

pub const GLOBAL_AUDIO_PTR: u32 = 0x0034_3050;
pub const GLOBAL_WORLD_TRIGGER_MGR: u32 = 0x0034_370c;
pub const GLOBAL_TGROUPS_BOUNDS_PTR: u32 = 0x0034_6488;
pub const CSNDPLAYOPTS_VTABLE: u32 = 0x003a_02f8;

/// External calls made by the `audio` world/crowd/queue/play-opts functions.
pub trait AudioWorldEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
}

/// `WorldEmitter_StopById` 0x220f98
pub fn world_emitter_stop_by_id(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    handle: i32,
    fade: f32,
    scratch: u32,
) {
    if handle < 0 {
        return;
    }
    let boxes = mem.r32(this.wrapping_add(0x372c));
    if boxes == 0 {
        return;
    }
    env.call(
        mem,
        0x0022_0f80,
        &[this, handle as u32, scratch, scratch.wrapping_add(4)],
    );
    let box_idx = mem.r32(scratch);
    let slot = mem.r32(scratch.wrapping_add(4));
    let boxes2 = mem.r32(this.wrapping_add(0x372c));
    let box_ptr = boxes2.wrapping_add(box_idx.wrapping_mul(0x190));
    env.call(mem, 0x0022_01f8, &[box_ptr, slot, fade.to_bits()]);
}

/// `Audio_SetVoiceVolume` 0x221000
pub fn audio_set_voice_volume(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    handle: i32,
    vol: u32,
    scratch: u32,
) {
    if handle < 0 {
        return;
    }
    let boxes = mem.r32(this.wrapping_add(0x372c));
    if boxes == 0 {
        return;
    }
    env.call(
        mem,
        0x0022_0f80,
        &[this, handle as u32, scratch, scratch.wrapping_add(4)],
    );
    let box_idx = mem.r32(scratch);
    let slot = mem.r32(scratch.wrapping_add(4));
    let boxes2 = mem.r32(this.wrapping_add(0x372c));
    let box_ptr = boxes2.wrapping_add(box_idx.wrapping_mul(0x190));
    env.call(mem, 0x0021_fc68, &[box_ptr, slot, vol]);
}

/// `Audio_PlayCrowdCheer` 0x221068
pub fn audio_play_crowd_cheer(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    level: u32,
    who: u32,
) {
    let boxes = mem.r32(this.wrapping_add(0x372c));
    if boxes == 0 {
        return;
    }
    let box_ptr = boxes.wrapping_add(who.wrapping_mul(0x190));
    env.call(mem, 0x0022_03a8, &[box_ptr, level]);
}

/// `Audio_ArmCrowdBox` 0x2210a8
pub fn audio_arm_crowd_box(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    who: u32,
) {
    let boxes = mem.r32(this.wrapping_add(0x372c));
    if boxes == 0 {
        return;
    }
    let box_ptr = boxes.wrapping_add(who.wrapping_mul(0x190));
    env.call(mem, 0x0022_06c8, &[box_ptr]);
}

/// `Audio_StopCrowdBox` 0x2210c8
pub fn audio_stop_crowd_box(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    who: u32,
) {
    let boxes = mem.r32(this.wrapping_add(0x372c));
    if boxes == 0 {
        return;
    }
    let box_ptr = boxes.wrapping_add(who.wrapping_mul(0x190));
    env.call(mem, 0x0022_06e0, &[box_ptr]);
}

fn push_entry_inline(mem: &mut dyn SndMem, env: &mut dyn AudioWorldEnv, this: u32) {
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

/// `SndSys_PushEntry` 0x2210e8
pub fn snd_sys_push_entry(mem: &mut dyn SndMem, env: &mut dyn AudioWorldEnv, this: u32) {
    push_entry_inline(mem, env, this);
}

/// `SndQueue_StartLastVoice` 0x2212a0
pub fn snd_queue_start_last_voice(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    a1: u32,
) -> i32 {
    let boxes = mem.r32(this.wrapping_add(0x372c));
    if boxes == 0 {
        return -1;
    }
    let idx = mem.r32(this.wrapping_add(0x20));
    let arr68 = mem.r32(this.wrapping_add(0x68));
    let box_idx = mem.r32(arr68.wrapping_add(idx << 2));
    let box_ptr = boxes.wrapping_add(box_idx.wrapping_mul(0x190));
    let mut res = env.call(mem, 0x0021_fc98, &[box_ptr, this, a1]) as i32;
    if res >= 0 {
        let idx2 = mem.r32(this.wrapping_add(0x20));
        let arr68_2 = mem.r32(this.wrapping_add(0x68));
        let box_idx2 = mem.r32(arr68_2.wrapping_add(idx2 << 2));
        res = (((res as u32) << 8) | box_idx2) as i32;
    }
    let idx3 = mem.r32(this.wrapping_add(0x20));
    mem.w32(this.wrapping_add(0x20), idx3.wrapping_sub(1));
    res
}

/// `cSndPlayOpts::cSndPlayOpts` 0x226848
pub fn snd_play_opts_ctor(mem: &mut dyn SndMem, env: &mut dyn AudioWorldEnv, this: u32) -> u32 {
    const ALLOCS: [(u32, u32, u32); 11] = [
        (0x003a_0268, 0x60, 0x24),
        (0x003a_0278, 0x10, 0x38),
        (0x003a_0288, 0x10, 0x3c),
        (0x003a_0298, 0x10, 0x40),
        (0x003a_02a8, 0x10, 0x64),
        (0x003a_02b0, 0x10, 0x68),
        (0x003a_02c0, 0x10, 0x6c),
        (0x003a_02c8, 0x10, 0x70),
        (0x003a_02d0, 0x40, 0x74),
        (0x003a_02d8, 0x10, 0x78),
        (0x003a_02e8, 0x10, 0x7c),
    ];

    env.call(mem, 0x0022_7960, &[this]);
    mem.w32(this.wrapping_add(4), CSNDPLAYOPTS_VTABLE);
    mem.w32(this.wrapping_add(0x20), 0xffff_ffff);
    for &(tag, size, field_off) in &ALLOCS {
        let p = env.call(mem, 0x002c_cf70, &[tag, size, 0]);
        if p != 0 {
            env.call(mem, 0x002c_c808, &[p, 0xdead_c0ed, size]);
        }
        mem.w32(this.wrapping_add(field_off), p);
    }

    push_entry_inline(mem, env, this);
    env.call(mem, 0x0022_7708, &[this]);

    let idx = mem.r32(this.wrapping_add(0x20));
    let arr24 = mem.r32(this.wrapping_add(0x24));
    let src = arr24.wrapping_add(idx.wrapping_mul(0x18));
    for i in 0..0x18u32 {
        let b = mem.r8(src.wrapping_add(i));
        mem.w8(this.wrapping_add(8).wrapping_add(i), b);
    }
    let idx2 = mem.r32(this.wrapping_add(0x20));
    mem.w32(this.wrapping_add(0x20), idx2.wrapping_sub(1));
    this
}

/// `AudioTGroups_AddToGrid` 0x22b008
pub fn audio_tgroups_add_to_grid(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    grid: u32,
    group: u32,
    scratch: u32,
) {
    if group == 0 {
        return;
    }
    if mem.r32(group) == 0 {
        return;
    }
    let p4 = mem.r32(group.wrapping_add(4));
    if mem.r32(p4.wrapping_add(4)) == 0 {
        return;
    }
    env.call(
        mem,
        0x0022_aaa0,
        &[grid, group, scratch, scratch.wrapping_add(0x10)],
    );

    let ox = f32::from_bits(mem.r32(grid.wrapping_add(0x1c)));
    let oy = f32::from_bits(mem.r32(grid.wrapping_add(0x20)));
    let cell = f32::from_bits(mem.r32(grid.wrapping_add(0x24)));
    let min_x = f32::from_bits(mem.r32(scratch));
    let min_y = f32::from_bits(mem.r32(scratch.wrapping_add(4)));
    let max_x = f32::from_bits(mem.r32(scratch.wrapping_add(0x10)));
    let max_y = f32::from_bits(mem.r32(scratch.wrapping_add(0x14)));

    let mut ix0 = ((((min_x - ox) + cell) / cell) as i32).wrapping_sub(1);
    let mut iy0 = ((((min_y - oy) + cell) / cell) as i32).wrapping_sub(1);
    let mut ix1 = ((((max_x - ox) + cell) / cell) as i32).wrapping_sub(1);
    let mut iy1 = ((((max_y - oy) + cell) / cell) as i32).wrapping_sub(1);

    if ix0 < 0 {
        ix0 = 0;
    }
    if iy0 < 0 {
        iy0 = 0;
    }
    if ix1 < 0 {
        ix1 = 0;
    }
    if iy1 < 0 {
        iy1 = 0;
    }

    let bounds = mem.r32(GLOBAL_TGROUPS_BOUNDS_PTR);
    let max_ix = (mem.r32(bounds.wrapping_add(0x2c)) as i32).wrapping_sub(1);
    let max_iy = (mem.r32(bounds.wrapping_add(0x30)) as i32).wrapping_sub(1);

    if ix0 > max_ix {
        ix0 = max_ix;
    }
    if ix1 > max_ix {
        ix1 = max_ix;
    }
    if iy0 > max_iy {
        iy0 = max_iy;
    }
    if iy1 > max_iy {
        iy1 = max_iy;
    }

    let mut ix = ix0;
    while ix <= ix1 {
        let mut iy = iy0;
        while iy <= iy1 {
            let width = mem.r32(grid.wrapping_add(0x10));
            let cells = mem.r32(grid.wrapping_add(0x18));
            let pool = mem.r32(grid.wrapping_add(0x2c));
            let count = mem.r32(grid.wrapping_add(0x30));
            mem.w32(grid.wrapping_add(0x30), count.wrapping_add(1));

            let node = pool.wrapping_add(count << 3);
            let cell_idx = width.wrapping_mul(iy as u32).wrapping_add(ix as u32);
            let cell_addr = cells.wrapping_add(cell_idx.wrapping_mul(0x14));
            let head = mem.r32(cell_addr.wrapping_add(0x10));
            mem.w32(node, group);
            mem.w32(node.wrapping_add(4), head);
            mem.w32(cell_addr.wrapping_add(0x10), node);
            iy = iy.wrapping_add(1);
        }
        ix = ix.wrapping_add(1);
    }
}

/// `WorldTriggerMgr_Create` 0x22be18
pub fn world_trigger_mgr_create(mem: &mut dyn SndMem, env: &mut dyn AudioWorldEnv) {
    if mem.r32(GLOBAL_WORLD_TRIGGER_MGR) != 0 {
        return;
    }
    let p = env.call(mem, 0x002c_cf70, &[0x003a_0a10, 0x4448, 0]);
    if p != 0 {
        env.call(mem, 0x002c_c808, &[p, 0xdead_c0de, 0x4448]);
    }
    let obj = env.call(mem, 0x0022_d098, &[p]);
    mem.w32(GLOBAL_WORLD_TRIGGER_MGR, obj);
}

/// `WorldTriggerMgr_ToBankProgram` 0x22c610
pub fn world_trigger_mgr_to_bank_program(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    _this: u32,
    sound_id: u32,
    out_bank: u32,
    out_prog: u32,
    rider: u32,
) -> u32 {
    let mgr = mem.r32(GLOBAL_WORLD_TRIGGER_MGR);
    env.call(mem, 0x0022_d8a8, &[mgr, sound_id, out_bank, out_prog, rider])
}

/// `WorldEmitter_IsSpecialKey` 0x22c638
pub fn world_emitter_is_special_key(_this: u32, key: u32) -> u32 {
    u32::from(key.wrapping_sub(0x61) < 3)
}

/// `Sfx_PlayInstanceHit` 0x22d508
#[allow(clippy::too_many_arguments)]
pub fn sfx_play_instance_hit(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    inst: u32,
    sound_id: u32,
    rider: u32,
    vol: i32,
    scratch: u32,
) -> i32 {
    if inst != 0 {
        let prev = mem.r32(this.wrapping_add(0x4430));
        if inst == prev {
            mem.w32(this.wrapping_add(0x4430), inst);
        } else {
            let r = env.call(mem, 0x0022_e1b8, &[this, inst]);
            if r != 0 {
                env.call(mem, 0x0022_e2d0, &[this, inst]);
            }
            mem.w32(this.wrapping_add(0x4430), inst);
        }
    }

    let ok = env.call(
        mem,
        0x0022_d8a8,
        &[this, sound_id, scratch, scratch.wrapping_add(4), 1],
    );
    if ok == 0 {
        return -1;
    }

    let bank = mem.r32(scratch);
    let prog = mem.r32(scratch.wrapping_add(4));
    let audio = mem.r32(GLOBAL_AUDIO_PTR);
    push_entry_inline(mem, env, audio);

    let idx = mem.r32(audio.wrapping_add(0x20));
    let arr_a40 = mem.r32(audio.wrapping_add(0xa40));
    mem.w32(arr_a40.wrapping_add(idx << 2), bank);
    let arr_a44 = mem.r32(audio.wrapping_add(0xa44));
    mem.w32(arr_a44.wrapping_add(idx << 2), prog);

    let audio2 = mem.r32(GLOBAL_AUDIO_PTR);
    let idx2 = mem.r32(audio2.wrapping_add(0x20));
    let arr3c = mem.r32(audio2.wrapping_add(0x3c));
    mem.w32(arr3c.wrapping_add(idx2 << 2), vol as u32);
    let v = mem.r32(arr3c.wrapping_add(idx2 << 2)) as i32;
    let clamped: u8 = if v < 0x7f {
        if v < 0 { 0 } else { v as u8 }
    } else {
        0x7f
    };
    let arr24 = mem.r32(audio2.wrapping_add(0x24));
    mem.w8(arr24.wrapping_add(idx2.wrapping_mul(0x18)), clamped);

    let audio3_arg = mem.r32(GLOBAL_AUDIO_PTR);
    let slot = env.call(mem, 0x0021_1f38, &[audio3_arg, 4]);
    let audio3 = mem.r32(GLOBAL_AUDIO_PTR);
    let idx3 = mem.r32(audio3.wrapping_add(0x20));
    let arr40 = mem.r32(audio3.wrapping_add(0x40));
    mem.w32(arr40.wrapping_add(idx3 << 2), slot);

    if rider != 0 {
        mem.w32(
            audio3.wrapping_add(0x28).wrapping_add(idx3 << 2),
            rider.wrapping_add(0x140),
        );
        let box_idx = env.call(mem, 0x0020_fc60, &[audio3, rider]);
        let audio4 = mem.r32(GLOBAL_AUDIO_PTR);
        let idx4 = mem.r32(audio4.wrapping_add(0x20));
        let arr68 = mem.r32(audio4.wrapping_add(0x68));
        mem.w32(arr68.wrapping_add(idx4 << 2), box_idx);
        let arr38 = mem.r32(audio4.wrapping_add(0x38));
        mem.w32(arr38.wrapping_add(idx4 << 2), 1);
    }

    let audio5 = mem.r32(GLOBAL_AUDIO_PTR);
    env.call(mem, 0x0020_c948, &[audio5]) as i32
}

/// `WorldTriggerMgr_OtherKeyPlaying` 0x22dc38
pub fn world_trigger_mgr_other_key_playing(mem: &dyn SndMem, this: u32, key: u32) -> u32 {
    let mut ptr = mem.r32(this);
    for _ in 0..0x28u32 {
        if mem.r32(ptr) == 1 && mem.r32(ptr.wrapping_add(0x40)) != 0xffff_ffff {
            if mem.r32(ptr.wrapping_add(0x0c)) != key {
                return 1;
            }
        }
        ptr = ptr.wrapping_add(0x50);
    }
    0
}

/// `WorldTriggerMgr_HasSameSound` 0x22dc88
pub fn world_trigger_mgr_has_same_sound(
    mem: &dyn SndMem,
    this: u32,
    bank: u32,
    prog: u32,
    skip_rec: u32,
) -> u32 {
    let mut ptr = mem.r32(this);
    for _ in 0..0x28u32 {
        if mem.r32(ptr) == 1
            && ptr != skip_rec
            && mem.r32(ptr.wrapping_add(4)) == bank
            && mem.r32(ptr.wrapping_add(8)) == prog
        {
            return 1;
        }
        ptr = ptr.wrapping_add(0x50);
    }
    0
}

/// `WorldEmitter_IsHitOnlyKey` 0x22e240
pub fn world_emitter_is_hit_only_key(_this: u32, key: u32) -> u32 {
    u32::from(key == 0x1c || key == 0x10 || key == 0x39)
}

/// `WorldEmitter_WasPlayed` 0x22e270
pub fn world_emitter_was_played(mem: &mut dyn SndMem, this: u32, key: u32) -> u32 {
    if key == mem.r32(this.wrapping_add(0x4434)) {
        return mem.r32(this.wrapping_add(0x4438));
    }
    let count = mem.r32(this.wrapping_add(0x442c)) as i32;
    mem.w32(this.wrapping_add(0x4434), key);
    let mut i = count.wrapping_sub(1);
    while i >= 0 {
        let entry = mem.r32(this.wrapping_add(0x410c).wrapping_add((i as u32) << 2));
        if entry == key {
            mem.w32(this.wrapping_add(0x4438), 1);
            return 1;
        }
        i = i.wrapping_sub(1);
    }
    mem.w32(this.wrapping_add(0x4438), 0);
    0
}

/// `World_ResetAudio` 0x22e338
pub fn world_reset_audio(mem: &mut dyn SndMem, env: &mut dyn AudioWorldEnv, this: u32) {
    env.call(mem, 0x0022_d408, &[this]);
    env.call(mem, 0x0022_e360, &[this]);
}

/// `WorldTriggerMgr_SetActive` 0x22e400
pub fn world_trigger_mgr_set_active(
    mem: &mut dyn SndMem,
    env: &mut dyn AudioWorldEnv,
    this: u32,
    active: u32,
    stop_now: u32,
) {
    if active != 0 && stop_now != 0 {
        let audio = mem.r32(GLOBAL_AUDIO_PTR);
        env.call(mem, 0x0021_e498, &[audio, active, stop_now]);
    } else {
        mem.w32(this.wrapping_add(0x443c), active);
    }
}
