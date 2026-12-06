//! 1:1 port of the first 20 of 37 `ported` `render` functions (`0x135258..0x1d5180`)
//! from `SLUS_203.26` (row X3l).

use crate::libsnd_dsp::SndMem;

pub const GLOBAL_WORLD_PTR: u32 = 0x0034_6488;
pub const GLOBAL_APP_PTR: u32 = 0x0033_7c58;
pub const CTEXFLIP_VTABLE: u32 = 0x0036_d038; // 0x370000 - 0x2fc8
pub const CPS2DEVICE_VTABLE: u32 = 0x0038_5908;
pub const RO_OPEN_BRACE: u32 = 0x0038_5480;
pub const RO_END_MARKER: u32 = 0x0038_5748;
pub const RO_GFX_POOL1_TAG: u32 = 0x0039_0a40;
pub const RO_GFX_POOL2_TAG: u32 = 0x0039_0a58;
pub const GFX_DRAWSTATE_VTABLE: u32 = 0x0039_0ad0;

/// External calls made by the `render` X3l functions.
pub trait RenderX3Env {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
    fn call_f(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32], f12: f32) -> u32 {
        let mut all = args.to_vec();
        all.push(f12.to_bits());
        self.call(mem, target, &all)
    }
}

fn rand_01(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env) -> f32 {
    let r = env.call(mem, 0x0023_d4a8, &[]);
    f32::from_bits((r & 0x007f_ffff) | 0x3f80_0000) - 1.0f32
}

/// `BoarderRender_EmitBrakeSpray` 0x135258
pub fn boarder_render_emit_brake_spray(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    rider: u32,
    a1: u32,
    a2: u32,
) {
    env.call(mem, 0x0012_e008, &[rider.wrapping_add(0x99b0), a1, a2]);
}

/// `BoarderRender_UpdateLighting` 0x135eb8
pub fn boarder_render_update_lighting(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    scratch: u32,
) {
    let rider = mem.r32(this);
    for i in 0..4u32 {
        let w = mem.r32(rider.wrapping_add(0x4ad0).wrapping_add(i << 2));
        mem.w32(scratch.wrapping_add(i << 2), w);
        mem.w32(scratch.wrapping_add(0x10).wrapping_add(i << 2), w);
    }
    env.call(
        mem,
        0x0025_a160,
        &[
            GLOBAL_WORLD_PTR,
            scratch,
            this.wrapping_add(0x400),
            this.wrapping_add(0x410),
            this.wrapping_add(0x440),
        ],
    );

    let app = mem.r32(GLOBAL_APP_PTR);
    let game = mem.r32(app.wrapping_add(0x730));
    let lighting = mem.r32(game.wrapping_add(0x2c));

    let a_r = f32::from_bits(mem.r32(this.wrapping_add(0x404)));
    let a_g = f32::from_bits(mem.r32(this.wrapping_add(0x408)));
    let a_b = f32::from_bits(mem.r32(this.wrapping_add(0x40c)));
    let l_r = f32::from_bits(mem.r32(lighting.wrapping_add(0x84)));
    let l_g = f32::from_bits(mem.r32(lighting.wrapping_add(0x88)));
    let l_b = f32::from_bits(mem.r32(lighting.wrapping_add(0x8c)));
    let blend = f32::from_bits(mem.r32(lighting.wrapping_add(0x80)));

    mem.w32(scratch.wrapping_add(0x40), (l_r - a_r).to_bits());
    mem.w32(scratch.wrapping_add(0x44), (l_g - a_g).to_bits());
    mem.w32(scratch.wrapping_add(0x48), (l_b - a_b).to_bits());
    env.call_f(
        mem,
        0x0010_2f80,
        &[scratch.wrapping_add(0x30), scratch.wrapping_add(0x40)],
        blend,
    );

    let scale = f32::from_bits(mem.r32(lighting.wrapping_add(0x90)));
    let d_r = (a_r + f32::from_bits(mem.r32(scratch.wrapping_add(0x30)))) * scale;
    let d_g = (a_g + f32::from_bits(mem.r32(scratch.wrapping_add(0x34)))) * scale;
    let d_b = (a_b + f32::from_bits(mem.r32(scratch.wrapping_add(0x38)))) * scale;
    mem.w32(this.wrapping_add(0x404), d_r.to_bits());
    mem.w32(this.wrapping_add(0x408), d_g.to_bits());
    mem.w32(this.wrapping_add(0x40c), d_b.to_bits());

    for k in 0..3u32 {
        let base = this.wrapping_add(0x410).wrapping_add(k << 4);
        for c in 1..4u32 {
            let v = f32::from_bits(mem.r32(base.wrapping_add(c << 2))) * scale;
            mem.w32(base.wrapping_add(c << 2), v.to_bits());
        }
    }

    let extra_owner = mem.r32(this.wrapping_add(0x3e0));
    let extra = extra_owner.wrapping_add(0x4b84);
    for c in 0..4u32 {
        let v = f32::from_bits(mem.r32(this.wrapping_add(0x400).wrapping_add(c << 2)))
            + f32::from_bits(mem.r32(extra.wrapping_add(c << 2)));
        mem.w32(this.wrapping_add(0x400).wrapping_add(c << 2), v.to_bits());
    }

    for c in 0..4u32 {
        let a = f32::from_bits(mem.r32(this.wrapping_add(0x400).wrapping_add(c << 2)));
        let l0 = f32::from_bits(mem.r32(this.wrapping_add(0x410).wrapping_add(c << 2)));
        let l1 = f32::from_bits(mem.r32(this.wrapping_add(0x420).wrapping_add(c << 2)));
        let l2 = f32::from_bits(mem.r32(this.wrapping_add(0x430).wrapping_add(c << 2)));
        let sum = (l0 + l1) + l2;
        mem.w32(
            this.wrapping_add(0x470).wrapping_add(c << 2),
            (a + sum).to_bits(),
        );
    }
}

/// `cTexFlip::cTexFlip` 0x142ac8
pub fn tex_flip_ctor(mem: &mut dyn SndMem, this: u32) -> u32 {
    mem.w32(this, 0);
    mem.w32(this.wrapping_add(0x274), CTEXFLIP_VTABLE);
    mem.w32(this.wrapping_add(4), 0);
    mem.w32(this.wrapping_add(8), 0);
    mem.w32(this.wrapping_add(0x0c), 0);
    this
}

/// `MeshAnimNode_Start` 0x146f40
pub fn mesh_anim_node_start(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let dt = f32::from_bits(0x3c88_8889);
    let obj = mem.r32(this.wrapping_add(0x28));
    let info = mem.r32(obj.wrapping_add(0xc0));
    mem.w32(this.wrapping_add(0x6cc), 1);

    let count = mem.r32(info.wrapping_add(4)) as i32;
    let mut i = 0i32;
    while i < count {
        let r0 = rand_01(mem, env);
        let rate = ((r0 * 8.0f32) + 2.0f32) * dt;
        mem.w32(
            this.wrapping_add(0x340).wrapping_add((i as u32) << 2),
            rate.to_bits(),
        );
        let rx = (rand_01(mem, env) + rand_01_prev_zero()) * 2.0f32 - 1.0f32;
        let ry = rand_01(mem, env) * 2.0f32 - 1.0f32;
        let rz = rand_01(mem, env) * 2.0f32 - 1.0f32;
        let len_sq = rx * rx + ry * ry + rz * rz;
        let inv = 1.0f32 / len_sq.sqrt();
        let dst = this.wrapping_add(0x1c0).wrapping_add((i as u32) << 4);
        mem.w32(dst, (rx * inv).to_bits());
        mem.w32(dst.wrapping_add(4), (ry * inv).to_bits());
        mem.w32(dst.wrapping_add(8), (rz * inv).to_bits());
        mem.w32(dst.wrapping_add(0x0c), 0);
        i += 1;
    }

    let count2 = mem.r32(info.wrapping_add(4)) as i32;
    let mut j = 0i32;
    while j < count2 {
        let mut vx = (f32::from_bits(mem.r32(this.wrapping_add(0x3a0))) * rand_01(mem, env)) * dt;
        if (env.call(mem, 0x0023_d4a8, &[]) & 1) != 0 {
            vx = -vx;
        }
        let mut vy = (f32::from_bits(mem.r32(this.wrapping_add(0x3a4))) * rand_01(mem, env)) * dt;
        if (env.call(mem, 0x0023_d4a8, &[]) & 1) != 0 {
            vy = -vy;
        }
        let vz = (f32::from_bits(mem.r32(this.wrapping_add(0x3a8))) * rand_01(mem, env)) * dt;

        let bx = f32::from_bits(mem.r32(this.wrapping_add(0x3b0))) * dt;
        let by = f32::from_bits(mem.r32(this.wrapping_add(0x3b4))) * dt;
        let bz = f32::from_bits(mem.r32(this.wrapping_add(0x3b8))) * dt;
        let bw = f32::from_bits(mem.r32(this.wrapping_add(0x3bc))) * dt;

        let dst = this.wrapping_add(0x540).wrapping_add((j as u32) << 4);
        mem.w32(dst, (bx + vx).to_bits());
        mem.w32(dst.wrapping_add(4), (by + vy).to_bits());
        mem.w32(dst.wrapping_add(8), (bz + vz).to_bits());
        mem.w32(dst.wrapping_add(0x0c), (bw + 0.0f32).to_bits());
        j += 1;
    }
}

#[inline(always)]
fn rand_01_prev_zero() -> f32 {
    0.0f32
}

/// `TextBox_Destruct` 0x14f390
pub fn text_box_destruct(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32, flags: u32) {
    if (flags & 1) != 0 {
        env.call(mem, 0x0011_4f80, &[this]);
    }
}

/// `Parse_SkipSpace` 0x17a148
pub fn parse_skip_space(mem: &mut dyn SndMem, cursor: u32) -> u32 {
    let mut rem = mem.r32(cursor.wrapping_add(4)) as i32;
    if rem <= 0 {
        return 0;
    }
    let mut ptr = mem.r32(cursor);
    loop {
        let ch = mem.r8(ptr) as i8;
        if ch == 0 || ch >= 0x21 {
            break;
        }
        rem -= 1;
        ptr = ptr.wrapping_add(1);
        mem.w32(cursor.wrapping_add(4), rem as u32);
        mem.w32(cursor, ptr);
        if rem <= 0 {
            break;
        }
    }
    u32::from(rem > 0)
}

/// `Parse_SkipLine` 0x17a208
pub fn parse_skip_line(mem: &mut dyn SndMem, cursor: u32) -> u32 {
    let mut rem = mem.r32(cursor.wrapping_add(4)) as i32;
    if rem <= 0 {
        return 0;
    }
    let mut ptr = mem.r32(cursor);
    let mut ch = mem.r8(ptr) as i8;
    if ch == 0 {
        return u32::from(rem > 0);
    }
    while ch != 0x0a {
        rem -= 1;
        ptr = ptr.wrapping_add(1);
        mem.w32(cursor.wrapping_add(4), rem as u32);
        mem.w32(cursor, ptr);
        ch = mem.r8(ptr) as i8;
        if ch == 0 {
            return u32::from(rem > 0);
        }
        if rem <= 0 {
            break;
        }
    }
    if mem.r8(ptr) != 0 {
        rem -= 1;
        ptr = ptr.wrapping_add(1);
        mem.w32(cursor, ptr);
        mem.w32(cursor.wrapping_add(4), rem as u32);
    }
    u32::from(rem > 0)
}

/// `Parse_FindSection` 0x179d98
pub fn parse_find_section(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    cursor: u32,
    name: u32,
) -> u32 {
    loop {
        if parse_skip_space(mem, cursor) == 0 {
            return 0;
        }
        let len = env.call(mem, 0x002f_d260, &[name]);
        let ptr = mem.r32(cursor);
        if env.call(mem, 0x002f_d478, &[ptr, name, len]) == 0 {
            if parse_skip_line(mem, cursor) == 0 {
                return 0;
            }
            if parse_skip_space(mem, cursor) == 0 {
                return 0;
            }
            let ptr2 = mem.r32(cursor);
            if env.call(mem, 0x002f_d478, &[ptr2, RO_OPEN_BRACE, 1]) == 0 {
                return if parse_skip_line(mem, cursor) != 0 { 1 } else { 0 };
            }
        }
        if parse_skip_line(mem, cursor) == 0 {
            return 0;
        }
    }
}

/// `Parse_IsSectionEnd` 0x17a1a8
pub fn parse_is_section_end(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    cursor: u32,
) -> u32 {
    if (mem.r32(cursor.wrapping_add(4)) as i32) <= 0 {
        return 0;
    }
    if parse_skip_space(mem, cursor) == 0 {
        return 1;
    }
    let ptr = mem.r32(cursor);
    if env.call(mem, 0x002f_d478, &[ptr, RO_END_MARKER, 2]) != 0 {
        return 0;
    }
    parse_skip_line(mem, cursor);
    1
}

/// `cPS2Device::cPS2Device` 0x17ac40
#[allow(clippy::too_many_arguments)]
pub fn ps2_device_ctor(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
) -> u32 {
    env.call(mem, 0x0017_aa08, &[this]);
    let f32k = 32768.0f32.to_bits();
    mem.w32(this.wrapping_add(0x38), CPS2DEVICE_VTABLE);
    mem.w32(this.wrapping_add(0x3c), a1);
    mem.w32(this.wrapping_add(0x40), a2);
    mem.w32(this.wrapping_add(0x58), a3);
    mem.w32(this.wrapping_add(0x5c), t0);
    mem.w32(this.wrapping_add(0x80), 1);
    mem.w32(this.wrapping_add(0x18), f32k);
    mem.w32(this.wrapping_add(0x30), 0xffff_ffff);
    mem.w32(this.wrapping_add(4), 0);
    mem.w32(this.wrapping_add(0x44), 0);
    mem.w32(this.wrapping_add(0x48), 1);
    mem.w32(this.wrapping_add(0x4c), 0);
    mem.w32(this.wrapping_add(0x50), 0);
    mem.w32(this.wrapping_add(0x54), 0);
    mem.w32(this.wrapping_add(0x60), 0);
    mem.w32(this.wrapping_add(0x64), 0);
    mem.w32(this.wrapping_add(0x84), 0xffff_ffff);
    mem.w32(this.wrapping_add(0x88), 0xffff_ffff);
    mem.w32(this.wrapping_add(0x10), 0);
    mem.w32(this.wrapping_add(0x0c), 0);
    mem.w32(this.wrapping_add(0x14), f32k);
    mem.w32(this.wrapping_add(0x2c), 0);
    mem.w32(this.wrapping_add(0x34), 0);
    this
}

/// `cPS2Device::vf9_17b270` 0x17b270
pub fn ps2_device_vf9(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) -> u32 {
    env.call(mem, 0x0017_ad68, &[this])
}

/// `cPS2Device::vf1_17b610` 0x17b610
pub fn ps2_device_vf1(mem: &dyn SndMem, this: u32, btn: u32) -> u32 {
    if mem.r32(this.wrapping_add(0x4c)) == 0 {
        return 0;
    }
    if btn >= 0x0e || btn == 7 || btn == 8 {
        return 0;
    }
    1
}

/// `cPS2Device::vf2_17b640` 0x17b640
pub fn ps2_device_vf2(mem: &dyn SndMem, this: u32, idx: u32) -> f32 {
    let b = mem.r8(this.wrapping_add(idx).wrapping_add(0x68));
    (b as f32) / 255.0f32
}

/// `MeshAnim_ApplyFrames` 0x199258
pub fn mesh_anim_apply_frames(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let mut arr = mem.r32(this.wrapping_add(0x60));
    if arr == 0 {
        return;
    }
    let count = mem.r32(this.wrapping_add(0x5c)) as i32;
    if count <= 0 {
        return;
    }
    let mut i = 0i32;
    let mut off = 0u32;
    loop {
        let node = arr.wrapping_add(off);
        let t = f32::from_bits(mem.r32(this.wrapping_add(0x24)));
        let vt = mem.r32(node.wrapping_add(0x8c));
        let delta = mem.r16(vt.wrapping_add(0x10)) as i16 as i32 as u32;
        let func = mem.r32(vt.wrapping_add(0x14));
        env.call_f(mem, func, &[node.wrapping_add(delta)], t);
        i += 1;
        off = off.wrapping_add(0xd0);
        if i >= (mem.r32(this.wrapping_add(0x5c)) as i32) {
            break;
        }
        arr = mem.r32(this.wrapping_add(0x60));
    }
}

/// `MeshAnimNode_GetFrameMatrix` 0x1998d0
pub fn mesh_anim_node_get_frame_matrix(mem: &dyn SndMem, this: u32, idx: u32) -> u32 {
    let arr = mem.r32(this.wrapping_add(0x60));
    if arr == 0 {
        return 0;
    }
    arr.wrapping_add(idx.wrapping_mul(0xd0)).wrapping_add(0x90)
}

/// `Gfx_InitStatePools` 0x1c4088
pub fn gfx_init_state_pools(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    mem.w32(this, 0);
    let p1 = env.call(mem, 0x002c_cf70, &[RO_GFX_POOL1_TAG, 0x8000, 0]);
    if p1 != 0 {
        env.call(mem, 0x002c_c808, &[p1, 0xdead_c0ed, 0x8000]);
    }
    mem.w32(this.wrapping_add(4), p1);
    mem.w32(this.wrapping_add(8), 0);
    let p2 = env.call(mem, 0x002c_cf70, &[RO_GFX_POOL2_TAG, 0x0004_0000, 0]);
    if p2 != 0 {
        env.call(mem, 0x002c_c808, &[p2, 0xdead_c0ed, 0x0004_0000]);
    }
    for i in 0..0x1000u32 {
        mem.w32(
            p2.wrapping_add(i << 6).wrapping_add(0x18),
            GFX_DRAWSTATE_VTABLE,
        );
    }
    mem.w32(this.wrapping_add(0x0c), p2);
    env.call(mem, 0x001c_41a0, &[this]);
}

fn f32_block_eq(mem: &dyn SndMem, a: u32, b: u32, count: u32) -> bool {
    for i in 0..count {
        let fa = f32::from_bits(mem.r32(a.wrapping_add(i << 2)));
        let fb = f32::from_bits(mem.r32(b.wrapping_add(i << 2)));
        if fa != fb {
            return false;
        }
    }
    true
}

/// `PS2Draw_SelectMatrixSet` 0x1c4650
pub fn ps2_draw_select_matrix_set(mem: &mut dyn SndMem, this: u32, mat: u32) {
    let cur_slot = this.wrapping_add(0x8000).wrapping_add(0x7a5c);
    mem.w32(cur_slot, 0xffff_ffff);
    let count = mem.r32(this.wrapping_add(0x10)) as i32;
    for i in 0..count {
        let base = this.wrapping_add((i as u32).wrapping_mul(0x180));
        if f32_block_eq(mem, base.wrapping_add(0x190), mat.wrapping_add(0x170), 4)
            && f32_block_eq(mem, base.wrapping_add(0x180), mat.wrapping_add(0x160), 4)
            && f32_block_eq(mem, base.wrapping_add(0x100), mat.wrapping_add(0xe0), 16)
            && f32_block_eq(mem, base.wrapping_add(0x140), mat.wrapping_add(0x120), 16)
        {
            mem.w32(cur_slot, i as u32);
            break;
        }
    }
    if (mem.r32(cur_slot) as i32) < 0 {
        let idx = mem.r32(this.wrapping_add(0x10));
        let dst = this.wrapping_add(idx.wrapping_mul(0x180)).wrapping_add(0x20);
        for w in 0..(0x180u32 / 4) {
            let v = mem.r32(mat.wrapping_add(w << 2));
            mem.w32(dst.wrapping_add(w << 2), v);
        }
        mem.w32(cur_slot, idx);
        mem.w32(this.wrapping_add(0x10), idx.wrapping_add(1));
    }
    mem.w32(this.wrapping_add(0x8000).wrapping_add(0x7a54), 0);
}

/// `PS2Draw_SelectViewport` 0x1c4c38
pub fn ps2_draw_select_viewport(mem: &mut dyn SndMem, this: u32, vp: u32) {
    let cur_slot = this.wrapping_add(0x8000).wrapping_add(0x7a60);
    mem.w32(cur_slot, 0xffff_ffff);
    let count = mem.r32(this.wrapping_add(0x3020)) as i32;
    let v0 = mem.r16(vp);
    let v1 = mem.r16(vp.wrapping_add(2));
    let v2 = mem.r16(vp.wrapping_add(4));
    let v3 = mem.r16(vp.wrapping_add(6));
    for i in 0..count {
        let entry = this.wrapping_add(0x3024).wrapping_add((i as u32) << 3);
        if mem.r16(entry) == v0
            && mem.r16(entry.wrapping_add(2)) == v1
            && mem.r16(entry.wrapping_add(4)) == v2
            && mem.r16(entry.wrapping_add(6)) == v3
        {
            mem.w32(cur_slot, i as u32);
            break;
        }
    }
    if (mem.r32(cur_slot) as i32) < 0 {
        let idx = mem.r32(this.wrapping_add(0x3020));
        let entry = this.wrapping_add(0x3024).wrapping_add(idx << 3);
        mem.w32(cur_slot, idx);
        mem.w16(entry, v0);
        mem.w16(entry.wrapping_add(2), v1);
        mem.w16(entry.wrapping_add(4), v2);
        mem.w16(entry.wrapping_add(6), v3);
        mem.w32(this.wrapping_add(0x3020), idx.wrapping_add(1));
    }
    mem.w32(this.wrapping_add(0x8000).wrapping_add(0x7a54), 0);
}

/// `cSnowFallMan::~cSnowFallMan` 0x1c9ae8
pub fn snow_fall_man_dtor(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    flags: u32,
) {
    env.call(mem, 0x0017_cfe0, &[this, flags]);
}

/// `ParticleSys_RandomizeFactors` 0x1d5180
pub fn particle_sys_randomize_factors(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    for &off in &[0x28u32, 0x2c, 0x30, 0x34, 0x38, 0x40, 0x44, 0x48, 0x4c] {
        let f = rand_01(mem, env) + 1.0f32;
        mem.w32(this.wrapping_add(off), f.to_bits());
    }
}
