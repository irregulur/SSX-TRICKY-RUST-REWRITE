//! Remaining `render` system functions on engine memory (`pf::Mem`), ported 1:1 from `SLUS_203.26` and
//! verified bit-for-bit in `r5900::Runner`:
//! - Row G7s (`tests/render_misc_tail.rs`): boarder-effects, tex-flip, model/mesh-anim, particle helpers,
//!   mesh position scaling, owned buffers, masked sphere-list draw, and sphere-tree cache / RLE encoder.

use crate::copies;
use crate::eamem;
use crate::pf::Mem;
use crate::ps2f::F;

type V4 = [F; 4];

// Global addresses in SLUS_203.26.
pub const G_APP: u32 = 0x0033_7c58;
pub const G_SPH_CACHE_A_PTRS: u32 = 0x0034_39a0;
pub const G_SPH_CACHE_A_IDS: u32 = 0x0034_39a4;
pub const G_SPH_CACHE_A_CAP: u32 = 0x0034_39a8;
pub const G_SPH_CACHE_A_CUR: u32 = 0x0034_39ac;
pub const G_SPH_CACHE_B_PTRS: u32 = 0x0034_39b0;
pub const G_SPH_CACHE_B_IDS: u32 = 0x0034_39b4;
pub const G_SPH_CACHE_B_CAP: u32 = 0x0034_39b8;
pub const G_SPH_CACHE_B_CUR: u32 = 0x0034_39bc;
pub const G_SPH_CACHE_DEPTH_B: u32 = 0x0034_39c0;
pub const G_SCRIPT_POOL: u32 = 0x0034_5e48;
pub const STR_MESH_ANIM_FRAMES: u32 = 0x0038_c338;
pub const STR_SPHERE_TREE_CACHE: u32 = 0x003a_3ff0;
pub const G_STREAK_COLOR_LOW: u32 = 0x003b_c230;
pub const G_STREAK_COLOR_MID: u32 = 0x003b_c240;
pub const G_STREAK_COLOR_HIGH: u32 = 0x003b_c250;

// Vtables in SLUS_203.26.
pub const VT_TEX_FLIP: u32 = 0x0036_d038;
pub const VT_MESH_ANIM_FRAME: u32 = 0x0039_1af8;
pub const VT_ANIM_FRAME: u32 = 0x0039_1b10;
pub const VT_SKEL_SEQUENCE: u32 = 0x0039_e470;
pub const VT_SPHERE_TREE_BUF_CACHE: u32 = 0x003a_40f8;

// Callee addresses in SLUS_203.26.
pub const VEC4_SCALE: u32 = 0x0010_2f50;
pub const MEM_DELETE: u32 = 0x0011_4f80;
pub const FX_BRAKE_SPRAY_RESET: u32 = 0x0012_dfd0;
pub const FX_SPAWN_LANDING_PUFFS: u32 = 0x0012_e0e8;
pub const FX_BOARD_PUFF_DESTRUCT: u32 = 0x0012_ec78;
pub const FX_BOARD_PUFF_RESET: u32 = 0x0012_ec98;
pub const FX_SPEED_DUST_DESTRUCT: u32 = 0x0012_f490;
pub const FX_SPEED_DUST_RESET: u32 = 0x0012_f4b0;
pub const FX_BOARD_TRAIL_RESET: u32 = 0x0012_fed8;
pub const FX_SURFACE_SPRAY_RESET: u32 = 0x0013_1160;
pub const FX_BOARD_TRACK_RESET: u32 = 0x0013_2518;
pub const BOARDER_RENDER_RESET_EFFECTS: u32 = 0x0013_5200;
pub const BOARDER_RENDER_GET_HAND_STREAKS: u32 = 0x0013_6c48;
pub const BOARDER_RENDER_COPY_MATRIX: u32 = 0x0013_6e38;
pub const MEM_FREE: u32 = 0x0014_a040;
pub const ANIM_FRAME_SET_KEY: u32 = 0x001c_b0d8;
pub const ANIM_FRAME_CLEAR: u32 = 0x001c_b150;
pub const ANIM_FRAME_SET_IDENTITY: u32 = 0x001c_b960;
pub const SKEL_SEQ_VF1: u32 = 0x0020_3cf8;
pub const MDF_MEM_BANK_INIT: u32 = 0x0020_3e98;
pub const MEMPOOL_ALLOC: u32 = 0x0023_d3b0;
pub const EAMEM_ALLOC: u32 = 0x002c_cf70;

const ONE_F32_BITS: u32 = 0x3f80_0000;

/// Calls out from render engine-memory functions. Any `$f12` argument is passed as its `u32` IEEE bits after the
/// GPR arguments.
pub trait RenderEnv {
    fn call(&mut self, m: &mut Mem, target: u32, args: &[u32]) -> u32;
}

fn call_gfx_vf(m: &mut Mem, env: &mut dyn RenderEnv, gfx: u32, off: u32, extra: &[u32]) -> u32 {
    let vt = m.r32(gfx + 0x10);
    let adj = m.r16(vt + off) as i16 as i32 as u32;
    let f = m.r32(vt + off + 4);
    let mut args = Vec::with_capacity(1 + extra.len());
    args.push(gfx.wrapping_add(adj));
    args.extend_from_slice(extra);
    env.call(m, f, &args)
}

fn fill_bbox_pair(m: &mut Mem, inst: u32, min_dst: u32, max_dst: u32) {
    for k in 0..3u32 {
        m.w32(min_dst + k * 4, m.r32(inst + 0xcc + k * 4));
    }
    m.w32(min_dst + 0xc, ONE_F32_BITS);
    for k in 0..3u32 {
        m.w32(max_dst + k * 4, m.r32(inst + 0xd8 + k * 4));
    }
    m.w32(max_dst + 0xc, ONE_F32_BITS);
}

fn read_v4(m: &Mem, at: u32) -> V4 {
    [
        F(f32::from_bits(m.r32(at))),
        F(f32::from_bits(m.r32(at + 4))),
        F(f32::from_bits(m.r32(at + 8))),
        F(f32::from_bits(m.r32(at + 12))),
    ]
}

fn write_v4(m: &mut Mem, at: u32, v: V4) {
    for (k, c) in v.iter().enumerate() {
        m.w32(at + (k as u32) * 4, c.0.to_bits());
    }
}

fn cross_v4(a: V4, b: V4) -> V4 {
    [
        a[1] * b[2] - b[1] * a[2],
        a[2] * b[0] - b[2] * a[0],
        a[0] * b[1] - b[0] * a[1],
        F(0.0),
    ]
}

fn dot4_v4(a: V4, b: V4) -> F {
    let p = [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]];
    ((p[0] + p[1]) + p[2]) + p[3]
}

// ---- Row G7s: boarder effects, tex-flip, model/mesh-anim, particles, mesh scaling, sphtree cache ----

/// `RiderSkin_InitMem` 0x123060(this, a1, a2): initialize the two embedded `MdfMemBank`s at `this+0` and
/// `this+0x10` via `MdfMemBank_Init`.
pub fn rider_skin_init_mem(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, a1: u32, a2: u32) {
    env.call(m, MDF_MEM_BANK_INIT, &[this, a1]);
    env.call(m, MDF_MEM_BANK_INIT, &[this.wrapping_add(0x10), a2]);
}

/// `BoarderRender_ResetEffects` 0x135200(this): reset all six embedded boarder effect systems (`+0`, `+0x1c20`,
/// `+0x4b60`, `+0x8020`, `+0x99b0`, `+0xb600`).
pub fn boarder_render_reset_effects(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    env.call(m, FX_BOARD_PUFF_RESET, &[this]);
    env.call(m, FX_BOARD_TRAIL_RESET, &[this.wrapping_add(0x1c20)]);
    env.call(m, FX_SURFACE_SPRAY_RESET, &[this.wrapping_add(0x4b60)]);
    env.call(m, FX_BOARD_TRACK_RESET, &[this.wrapping_add(0x8020)]);
    env.call(m, FX_BRAKE_SPRAY_RESET, &[this.wrapping_add(0x99b0)]);
    env.call(m, FX_SPEED_DUST_RESET, &[this.wrapping_add(0xb600)]);
}

/// `BoarderRender_SpawnLandingPuffs` 0x135268(this, a1, a2, a3): tail-call `Fx_SpawnLandingPuffs(this+0x99b0, ...)`.
pub fn boarder_render_spawn_landing_puffs(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
) {
    env.call(m, FX_SPAWN_LANDING_PUFFS, &[this.wrapping_add(0x99b0), a1, a2, a3]);
}

/// `BoarderRender_RecordStreaks` 0x136148(this): every 3rd race frame, sample hand streak points when boost/tricky
/// timers (`rider+0x130` / `+0x134`) are positive (selecting streak color from `0x3bc230`/`0x3bc240`/`0x3bc250`) or
/// decay count; then on every frame sample boarder matrix into `+0x200` ring when `rider+0x428 == 0x10` or decay.
pub fn boarder_render_record_streaks(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let app = m.r32(G_APP);
    let race = m.r32(m.r32(app + 0x730) + 0x1c);
    let frame = m.r32(race + 0x18) as i32;
    let mut rider = m.r32(this);
    if frame % 3 == 0 {
        let f1 = f32::from_bits(m.r32(rider + 0x130));
        let f0 = f32::from_bits(m.r32(rider + 0x134));
        if 0.0 < f1 || 0.0 < f0 {
            let src = if 0.0 < f0 {
                G_STREAK_COLOR_HIGH
            } else if f32::from_bits(0x3f2a_7e78) < f1 {
                G_STREAK_COLOR_HIGH
            } else if f32::from_bits(0x3eaa_d18b) < f1 {
                G_STREAK_COLOR_MID
            } else {
                G_STREAK_COLOR_LOW
            };
            m.w32(this + 0x1e8, 0);
            m.w32(this + 0x1ec, m.r32(src));
            m.w32(this + 0x1f0, m.r32(src + 4));
            m.w32(this + 0x1f4, m.r32(src + 8));
            let ring = this.wrapping_add(0x20);
            let idx = m.r32(ring + 0x1c0);
            env.call(m, BOARDER_RENDER_GET_HAND_STREAKS, &[this, ring.wrapping_add(idx.wrapping_shl(6))]);
            let next_idx = (m.r32(ring + 0x1c0) as i32).wrapping_add(1) % 7;
            let cnt = m.r32(ring + 0x1c4) as i32;
            m.w32(ring + 0x1c0, next_idx as u32);
            if cnt < 7 {
                m.w32(ring + 0x1c4, cnt.wrapping_add(1) as u32);
            }
            rider = m.r32(this);
        } else {
            let ring = this.wrapping_add(0x20);
            let cnt = m.r32(ring + 0x1c4) as i32;
            if cnt > 0 {
                m.w32(ring + 0x1c4, cnt.wrapping_sub(1) as u32);
            }
        }
    }
    let ring2 = this.wrapping_add(0x200);
    if m.r32(rider + 0x428) == 0x10 {
        let idx = m.r32(ring2 + 0x1c0);
        env.call(m, BOARDER_RENDER_COPY_MATRIX, &[this, ring2.wrapping_add(idx.wrapping_shl(6))]);
        let next_idx = (m.r32(ring2 + 0x1c0) as i32).wrapping_add(1) % 7;
        let cnt = m.r32(ring2 + 0x1c4) as i32;
        m.w32(ring2 + 0x1c0, next_idx as u32);
        if cnt < 7 {
            m.w32(ring2 + 0x1c4, cnt.wrapping_add(1) as u32);
        }
    } else {
        let cnt = m.r32(ring2 + 0x1c4) as i32;
        if cnt > 0 {
            m.w32(ring2 + 0x1c4, cnt.wrapping_sub(1) as u32);
        }
    }
}

/// `BoarderRender_Reset` 0x136ea0(this): reset effects at `*(this+0x3e0)` and clear both streak ring cursors/counts.
pub fn boarder_render_reset(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let fx = m.r32(this + 0x3e0);
    boarder_render_reset_effects(m, env, fx);
    m.w32(this + 0x1e0, 0);
    m.w32(this + 0x1e4, 0);
    m.w32(this + 0x3c0, 0);
    m.w32(this + 0x3c4, 0);
}

/// `BoarderRender_DestructEffects` 0x136f88(this, flags): destruct `SpeedDust` (`+0xb600`, flags 2), `BoardPuff`
/// (`+0`, flags 2), and `Mem_Delete(this)` when `flags & 1 != 0`.
pub fn boarder_render_destruct_effects(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    env.call(m, FX_SPEED_DUST_DESTRUCT, &[this.wrapping_add(0xb600), 2]);
    env.call(m, FX_BOARD_PUFF_DESTRUCT, &[this, 2]);
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `TexFlip_ApplyFrame` 0x142d40(this): for each material `0..*(this+8)`, copy frame `*(this+4)` texture handle
/// from `inst->+0xf0[i+1]->+0x44[frame+1]` (u16) into `this + i*0x48 + 0x34`.
pub fn tex_flip_apply_frame(m: &mut Mem, this: u32) {
    let count = m.r32(this + 8) as i32;
    if count <= 0 {
        return;
    }
    let inst = m.r32(this);
    for i in 0..(count as u32) {
        let tbl = m.r32(inst + 0xf0);
        let mat = m.r32(tbl + 4 + i * 4);
        let anim = m.r32(mat + 0x44);
        if anim != 0 {
            let frame = m.r32(this + 4);
            let h = m.r16(anim + frame.wrapping_shl(2) + 4);
            m.w16(this + i.wrapping_mul(0x48) + 0x34, h);
        }
    }
}

/// `TexFlip_Draw` 0x142da8(this, sp): frustum-cull instance bounds via `gfx` vtable `+0x284`; if visible, apply
/// current flip frame (`0x142d40`) and submit via `gfx` vtable `+0x2ac` with `this+0x10`.
pub fn tex_flip_draw(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, sp: u32) {
    let gfx = m.r32(m.r32(G_APP) + 0x724);
    let inst = m.r32(this);
    fill_bbox_pair(m, inst, sp, sp.wrapping_add(0x10));
    if call_gfx_vf(m, env, gfx, 0x280, &[sp, sp.wrapping_add(0x10)]) == 1 {
        return;
    }
    tex_flip_apply_frame(m, this);
    let inst2 = m.r32(this);
    call_gfx_vf(
        m,
        env,
        gfx,
        0x2a8,
        &[
            m.r32(inst2 + 0xc0),
            this.wrapping_add(0x10),
            inst2,
            inst2.wrapping_add(0x40),
            0,
            0,
        ],
    );
}

/// `cTexFlip::~cTexFlip` 0x1499e8(this, flags): restore vtable `0x36d038` at `this+0x274` and `Mem_Delete(this)`
/// when `flags & 1 != 0`.
pub fn tex_flip_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    m.w32(this + 0x274, VT_TEX_FLIP);
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `Model_IsBoxCulled` 0x19aa18(this, sp): frustum-cull `*(this+0x58)` bounds via `gfx` vtable `+0x284`, returning
/// `1` if visible (`ret != 1`) or `0` if culled (`ret == 1`).
pub fn model_is_box_culled(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, sp: u32) -> u32 {
    let gfx = m.r32(m.r32(G_APP) + 0x724);
    let inst = m.r32(this + 0x58);
    fill_bbox_pair(m, inst, sp, sp.wrapping_add(0x10));
    let ret = call_gfx_vf(m, env, gfx, 0x280, &[sp, sp.wrapping_add(0x10)]);
    (ret != 1) as u32
}

/// `MeshAnim_AllocFrames` 0x19aab0(this): count animated parts on `(*(this+0x58))->+0xc0`, allocate an array of
/// `0xd0`-byte `cMeshAnimFrame`s (with 0x10-byte count header and `0xdeadc0ed` fill), clear/identity-init each,
/// and bind each part's animation key with `AnimFrame_SetKey(..., *(f32*)(this+0x24))`.
pub fn mesh_anim_alloc_frames(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let inst = m.r32(this + 0x58);
    let model = m.r32(inst + 0xc0);
    m.w32(this + 0x5c, 0);
    let mut n_parts = m.r32(model + 4) as i32;
    let mut count = 0i32;
    if n_parts > 0 {
        let mut p = m.r32(model + 8);
        let mut i = 0i32;
        while i < n_parts {
            if m.r32(p + 0x10) != 0 {
                count = count.wrapping_add(1);
                m.w32(this + 0x5c, count as u32);
                n_parts = m.r32(model + 4) as i32;
            }
            i += 1;
            p = p.wrapping_add(0x18);
        }
    }
    if count != 0 {
        let size = (count as u32).wrapping_mul(0xd0).wrapping_add(0x10);
        let buf = env.call(
            m,
            MEMPOOL_ALLOC,
            &[G_SCRIPT_POOL, size, 0x5000_0000, STR_MESH_ANIM_FRAMES, 0, 0],
        );
        if buf != 0 {
            eamem::set(m, buf, 0xdead_c0ed, size);
        }
        m.w32(buf, count as u32);
        let base = buf.wrapping_add(0x10);
        for k in 0..(count as u32) {
            let elem = base.wrapping_add(k.wrapping_mul(0xd0));
            m.w32(elem + 0x8c, VT_ANIM_FRAME);
            env.call(m, ANIM_FRAME_CLEAR, &[elem]);
            m.w32(elem + 0x8c, VT_MESH_ANIM_FRAME);
            env.call(m, ANIM_FRAME_SET_IDENTITY, &[elem]);
        }
        m.w32(this + 0x60, base);
        n_parts = m.r32(model + 4) as i32;
    } else {
        m.w32(this + 0x60, 0);
    }
    if n_parts > 0 {
        let mut p = m.r32(model + 8);
        let mut i = 0i32;
        let mut off = 0u32;
        while i < n_parts {
            let key = m.r32(p + 0x10);
            if key != 0 {
                let frame_ptr = m.r32(this + 0x60).wrapping_add(off);
                let rate_bits = m.r32(this + 0x24);
                env.call(m, ANIM_FRAME_SET_KEY, &[frame_ptr, key, rate_bits]);
                off = off.wrapping_add(0xd0);
                n_parts = m.r32(model + 4) as i32;
            }
            i += 1;
            p = p.wrapping_add(0x18);
        }
    }
}

/// `ParticleSys_SetSpawnPoint` 0x1d5338(this, pt): copy 16-byte vector `pt` to `this+0xa0` and zero `+0xb0` and `+0xc0`.
pub fn particle_sys_set_spawn_point(m: &mut Mem, this: u32, pt: u32) {
    for k in 0..4u32 {
        m.w32(this + 0xa0 + k * 4, m.r32(pt + k * 4));
        m.w32(this + 0xb0 + k * 4, 0);
        m.w32(this + 0xc0 + k * 4, 0);
    }
}

/// `ParticleSys_SetForce` 0x1d54e0(this, force_ptr, scale_f12): scale `force_ptr` by `*(f32*)(this+0xc)` then
/// multiply by `1.0 / (scale_f12 * *(f32*)(this+0x3c))` and store at `this+0xd0`.
pub fn particle_sys_set_force(m: &mut Mem, this: u32, force_ptr: u32, scale_f12: f32) {
    let s0 = F(f32::from_bits(m.r32(this + 0xc)));
    let f = read_v4(m, force_ptr);
    let scaled = [f[0] * s0, f[1] * s0, f[2] * s0, f[3] * s0];
    let denom = F(scale_f12) * F(f32::from_bits(m.r32(this + 0x3c)));
    let q = F(1.0) / denom;
    write_v4(m, this + 0xd0, [scaled[0] * q, scaled[1] * q, scaled[2] * q, scaled[3] * q]);
}

/// `ParticleSys_SetVelocityCone` 0x1d5570(this, vel_ptr, spread_f12): compute per-frame mean velocity (`+0x60`)
/// and orthogonal spread basis (`+0x70`, `+0x80`, `+0x90 = 0`) shifted by `-1.5 * (v70 + v80 + v90)`.
pub fn particle_sys_set_velocity_cone(m: &mut Mem, this: u32, vel_ptr: u32, spread_f12: f32) {
    let q0 = F(1.0) / F(f32::from_bits(m.r32(this + 0x3c)));
    let vel = read_v4(m, vel_ptr);
    let v60 = [vel[0] * q0, vel[1] * q0, vel[2] * q0, vel[3] * q0];
    write_v4(m, this + 0x60, v60);
    let len = dot4_v4(v60, v60).sqrt();
    let ax = if vel[0].0 == 0.0 {
        [F(1.0), F(0.0), F(0.0), F(0.0)]
    } else {
        [F(0.0), F(1.0), F(0.0), F(0.0)]
    };
    let c0 = cross_v4(vel, ax);
    let rsq = F(1.0) / dot4_v4(c0, c0).sqrt();
    let u0 = [c0[0] * rsq, c0[1] * rsq, c0[2] * rsq, c0[3] * rsq];
    let spread = F(spread_f12);
    let t1 = [u0[0] * spread, u0[1] * spread, u0[2] * spread, u0[3] * spread];
    let v70 = [t1[0] * len, t1[1] * len, t1[2] * len, t1[3] * len];
    write_v4(m, this + 0x70, v70);

    let c1 = cross_v4(v60, u0);
    let v80 = [c1[0] * spread, c1[1] * spread, c1[2] * spread, c1[3] * spread];
    let v90 = [F(0.0); 4];
    write_v4(m, this + 0x80, v80);
    write_v4(m, this + 0x90, v90);

    let sum0 = [v70[0] + v80[0], v70[1] + v80[1], v70[2] + v80[2], v70[3] + v80[3]];
    let sum1 = [sum0[0] + v90[0], sum0[1] + v90[1], sum0[2] + v90[2], sum0[3] + v90[3]];
    let k15 = F(1.5);
    let shift = [sum1[0] * k15, sum1[1] * k15, sum1[2] * k15, sum1[3] * k15];
    let v60_out = [v60[0] - shift[0], v60[1] - shift[1], v60[2] - shift[2], v60[3] - shift[3]];
    write_v4(m, this + 0x60, v60_out);
}

/// `ParticleNode_FreeMem` 0x1d8b00(this, flags): `Mem_Delete(this)` when `flags & 1 != 0`.
pub fn particle_node_free_mem(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `cParticleMan::vf1_1d98f8` 0x1d98f8: no-op.
pub fn particle_man_vf1() {}

/// `SkelSeq_DtorMember34` 0x203d40(this): set vtable `0x39e470` at `this+0x34`, call `cSkelSequence::vf1_203cf8`,
/// and return `this`.
pub fn skel_seq_dtor_member34(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    m.w32(this + 0x34, VT_SKEL_SEQUENCE);
    env.call(m, SKEL_SEQ_VF1, &[this]);
    this
}

/// `MeshChunk_ScalePositions` 0x2049b0(chunk, num_morphs, scale_f12): walk DMA/VIF strip/UV/normal/position
/// packets, scale every vertex `(x, y, z)` by `scale_f12`, skip `num_morphs` morph packets, and return end ptr.
pub fn mesh_chunk_scale_positions(m: &mut Mem, chunk: u32, num_morphs: i32, scale_f12: f32) -> u32 {
    let mut p = chunk;
    let qwc0 = m.r32(p) & 0xffff;
    p = p.wrapping_add(0x10);
    let n_strips = m.r32(p + 0x20) as i32;
    let mut total_verts = 0i32;
    for i in 0..n_strips {
        total_verts = total_verts.wrapping_add(m.r32(p + 0x30 + (i as u32).wrapping_shl(4)) as i32);
    }
    p = p.wrapping_add(qwc0.wrapping_shl(4));

    let qwc1 = m.r32(p) & 0xffff;
    p = p.wrapping_add(0x10);
    let half = ((total_verts as u32).wrapping_add((total_verts as u32) >> 31) as i32) >> 1;
    let uv_off = if (total_verts.wrapping_shl(3) & 0xf) != 0 {
        half.wrapping_shl(4).wrapping_add(0x40)
    } else {
        half.wrapping_shl(4).wrapping_add(0x30)
    };
    let p_norm = p.wrapping_add(uv_off as u32);
    let nb = total_verts.wrapping_mul(6);
    let q_norm = if nb >= 0 { nb >> 4 } else { nb.wrapping_add(0xf) >> 4 };
    let norm_off = if (nb & 0xf) != 0 {
        q_norm.wrapping_shl(4).wrapping_add(0x40)
    } else {
        q_norm.wrapping_shl(4).wrapping_add(0x30)
    };
    let mut pos = p_norm.wrapping_add(norm_off as u32).wrapping_add(0x30);
    let scale = F(scale_f12);
    for _ in 0..total_verts {
        for k in 0..3u32 {
            let v = F(f32::from_bits(m.r32(pos + k * 4))) * scale;
            m.w32(pos + k * 4, v.0.to_bits());
        }
        pos = pos.wrapping_add(0xc);
    }
    p = p.wrapping_add(qwc1.wrapping_shl(4));

    let qwc2 = m.r32(p) & 0xffff;
    p = p.wrapping_add(0x10).wrapping_add(qwc2.wrapping_shl(4));

    for _ in 0..num_morphs {
        let qwcm = m.r32(p) & 0xffff;
        p = p.wrapping_add(0x10).wrapping_add(qwcm.wrapping_shl(4));
    }
    p
}

/// `Model_ScalePositions` 0x204f28(model, _unused, num_morphs, scale_f12): when `*(model) & 0x100 != 0`, scale
/// every chunk across every LOD group via `MeshChunk_ScalePositions`.
pub fn model_scale_positions(m: &mut Mem, model: u32, num_morphs: i32, scale_f12: f32) {
    if (m.r32(model) & 0x100) == 0 {
        return;
    }
    let mut n_groups = m.r32(model + 0xc) as i32;
    let mut g = 0i32;
    while g < n_groups {
        let grp_off = (g as u32).wrapping_shl(3);
        let mut n_chunks = m.r32(m.r32(model + 0x10).wrapping_add(grp_off).wrapping_add(4)) as i32;
        if n_chunks > 0 {
            let mut c = 0i32;
            while c < n_chunks {
                let arr = m.r32(m.r32(model + 0x10).wrapping_add(grp_off));
                let chunk = m.r32(arr.wrapping_add((c as u32).wrapping_mul(0xc)));
                mesh_chunk_scale_positions(m, chunk, num_morphs, scale_f12);
                c += 1;
                n_chunks = m.r32(m.r32(model + 0x10).wrapping_add(grp_off).wrapping_add(4)) as i32;
            }
            n_groups = m.r32(model + 0xc) as i32;
        }
        g += 1;
    }
}

/// `OwnedBuf_Delete1` 0x21e788 and `OwnedBuf_Delete2` 0x235e70(this, flags): free `*(this+4)` via `Mem_Free`
/// if non-null, then `Mem_Delete(this)` when `flags & 1 != 0`.
pub fn owned_buf_delete(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    let p = m.r32(this + 4);
    if p != 0 {
        env.call(m, MEM_FREE, &[p]);
    }
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `MaskedList_Draw` 0x238980(this, sp): draw bounding sphere at `this+0x10` (radius `this+0x20`, red `[1,0,0,1]`)
/// and each active sphere in mask `this+0x24` (`0..*(this+0x28)`, yellow `[1,1,0,0]`) via `gfx` vtable `+0x26c`.
pub fn masked_list_draw(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, sp: u32) {
    let gfx = m.r32(m.r32(G_APP) + 0x724);
    m.w32(sp, ONE_F32_BITS);
    m.w32(sp + 4, 0);
    m.w32(sp + 8, 0);
    m.w32(sp + 12, ONE_F32_BITS);
    call_gfx_vf(
        m,
        env,
        gfx,
        0x268,
        &[this.wrapping_add(0x10), sp, 0xffff_ffff, m.r32(this + 0x20)],
    );
    let mut count = m.r32(this + 0x28) as i32;
    let mut i = 0i32;
    while i < count {
        if (((m.r32(this + 0x24) as i32) >> (i & 31)) & 1) != 0 {
            m.w32(sp, ONE_F32_BITS);
            m.w32(sp + 4, ONE_F32_BITS);
            m.w32(sp + 8, 0);
            m.w32(sp + 12, 0);
            let off = (i as u32).wrapping_mul(0x20);
            call_gfx_vf(
                m,
                env,
                gfx,
                0x268,
                &[
                    this.wrapping_add(0x30).wrapping_add(off),
                    sp,
                    0xffff_ffff,
                    m.r32(this.wrapping_add(0x40).wrapping_add(off)),
                ],
            );
            count = m.r32(this + 0x28) as i32;
        }
        i += 1;
    }
}

/// `SphereTreeCache_Init` 0x238af0(_this, n_a, depth_a, n_b, depth_b): allocate global sphere-tree octree buffer
/// pools A (`0x3439a0..ac`) and B (`0x3439b0..c0`) with `0xdeadc0ed` fill and `-1` slot tags.
pub fn sphere_tree_cache_init(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    _this: u32,
    n_a: i32,
    depth_a: i32,
    n_b: i32,
    depth_b: i32,
) {
    m.w32(G_SPH_CACHE_DEPTH_B, depth_b as u32);
    let mut sz_a = 0u32;
    if depth_a >= 0 {
        let mut p = 1u32;
        for _ in 0..=depth_a {
            sz_a = sz_a.wrapping_add(p);
            p = p.wrapping_shl(3);
        }
    }
    let mut sz_b = 0u32;
    let db = m.r32(G_SPH_CACHE_DEPTH_B) as i32;
    if db >= 0 {
        let mut p = 1u32;
        for _ in 0..=db {
            sz_b = sz_b.wrapping_add(p);
            p = p.wrapping_shl(3);
        }
    }
    m.w32(G_SPH_CACHE_A_PTRS, 0);
    m.w32(G_SPH_CACHE_A_IDS, 0);
    m.w32(G_SPH_CACHE_B_PTRS, 0);
    m.w32(G_SPH_CACHE_B_IDS, 0);

    let alloc_filled = |m: &mut Mem, env: &mut dyn RenderEnv, bytes: u32| -> u32 {
        let p = env.call(m, EAMEM_ALLOC, &[STR_SPHERE_TREE_CACHE, bytes, 0]);
        if p != 0 {
            eamem::set(m, p, 0xdead_c0ed, bytes);
        }
        p
    };

    if n_a != 0 {
        let bytes = (n_a as u32).wrapping_shl(2);
        let p0 = alloc_filled(m, env, bytes);
        m.w32(G_SPH_CACHE_A_PTRS, p0);
        let p1 = alloc_filled(m, env, bytes);
        m.w32(G_SPH_CACHE_A_IDS, p1);
    }
    if n_b != 0 {
        let bytes = (n_b as u32).wrapping_shl(2);
        let p0 = alloc_filled(m, env, bytes);
        m.w32(G_SPH_CACHE_B_PTRS, p0);
        let p1 = alloc_filled(m, env, bytes);
        m.w32(G_SPH_CACHE_B_IDS, p1);
    }
    for i in 0..n_a {
        let off = (i as u32).wrapping_shl(2);
        let dst = m.r32(G_SPH_CACHE_A_PTRS).wrapping_add(off);
        let p = alloc_filled(m, env, sz_a);
        m.w32(dst, p);
        m.w32(m.r32(G_SPH_CACHE_A_IDS).wrapping_add(off), 0xffff_ffff);
    }
    for i in 0..n_b {
        let off = (i as u32).wrapping_shl(2);
        let dst = m.r32(G_SPH_CACHE_B_PTRS).wrapping_add(off);
        let p = alloc_filled(m, env, sz_b);
        m.w32(dst, p);
        m.w32(m.r32(G_SPH_CACHE_B_IDS).wrapping_add(off), 0xffff_ffff);
    }
    m.w32(G_SPH_CACHE_A_CAP, n_a as u32);
    m.w32(G_SPH_CACHE_B_CAP, n_b as u32);
    m.w32(G_SPH_CACHE_A_CUR, 0);
    m.w32(G_SPH_CACHE_B_CUR, 0);
}

/// `SphereTreeBufCache_FreeAll` 0x238dd0(): free every allocated buffer and array in global pools A and B.
pub fn sphere_tree_buf_cache_free_all(m: &mut Mem, env: &mut dyn RenderEnv) {
    if m.r32(G_SPH_CACHE_A_PTRS) != 0 {
        let mut cap = m.r32(G_SPH_CACHE_A_CAP) as i32;
        let mut i = 0i32;
        while i < cap {
            let p = m.r32(m.r32(G_SPH_CACHE_A_PTRS).wrapping_add((i as u32).wrapping_shl(2)));
            if p != 0 {
                env.call(m, MEM_FREE, &[p]);
            }
            cap = m.r32(G_SPH_CACHE_A_CAP) as i32;
            i += 1;
        }
        let arr = m.r32(G_SPH_CACHE_A_PTRS);
        if arr != 0 {
            env.call(m, MEM_FREE, &[arr]);
        }
        m.w32(G_SPH_CACHE_A_PTRS, 0);
    }
    let ids_a = m.r32(G_SPH_CACHE_A_IDS);
    if ids_a != 0 {
        env.call(m, MEM_FREE, &[ids_a]);
        m.w32(G_SPH_CACHE_A_IDS, 0);
    }
    if m.r32(G_SPH_CACHE_B_PTRS) != 0 {
        let mut cap = m.r32(G_SPH_CACHE_B_CAP) as i32;
        let mut i = 0i32;
        while i < cap {
            let p = m.r32(m.r32(G_SPH_CACHE_B_PTRS).wrapping_add((i as u32).wrapping_shl(2)));
            if p != 0 {
                env.call(m, MEM_FREE, &[p]);
            }
            cap = m.r32(G_SPH_CACHE_B_CAP) as i32;
            i += 1;
        }
        let arr = m.r32(G_SPH_CACHE_B_PTRS);
        if arr != 0 {
            env.call(m, MEM_FREE, &[arr]);
        }
        m.w32(G_SPH_CACHE_B_PTRS, 0);
    }
    let ids_b = m.r32(G_SPH_CACHE_B_IDS);
    if ids_b != 0 {
        env.call(m, MEM_FREE, &[ids_b]);
        m.w32(G_SPH_CACHE_B_IDS, 0);
    }
}

/// `Rle_Encode` 0x239960(dst, src, len, min_run): pack `src[0..len]` into signed-count RLE packets (matching
/// `SphTree_RleDecode` 0x239b20) with a terminating `0` byte, returning total bytes written.
pub fn rle_encode(m: &mut Mem, dst: u32, src: u32, len: u32, min_run_arg: i32) -> u32 {
    let min_run = if min_run_arg > 1 { min_run_arg } else { 2 };
    let end = src.wrapping_add(len);
    let mut s2 = src;
    let mut out = dst;
    if s2 >= end {
        eamem::set(m, out, 0, 1);
        return 1;
    }
    while s2 < end {
        let mut a2 = s2;
        let mut run = 0i32;
        let mut lit = 0i32;
        while a2 < end {
            let b0 = m.r8(a2);
            run = 1;
            let mut v1 = a2.wrapping_add(1);
            if m.r8(v1) == b0 && v1 < end {
                loop {
                    v1 = v1.wrapping_add(1);
                    let next_b = m.r8(v1);
                    run += 1;
                    if next_b != b0 || v1 >= end || run >= 0x7f {
                        break;
                    }
                }
            }
            if v1 == end && run >= 2 {
                run -= 1;
                v1 = end.wrapping_sub(1);
            }
            if run < min_run {
                lit += run;
                a2 = v1;
                run = 0;
            }
            if run != 0 || lit >= 0x7f {
                break;
            }
        }
        if lit >= 0x80 {
            lit = 0x7f;
        }
        if lit != 0 {
            eamem::set(m, out, lit.wrapping_neg() as u32, 1);
            out = out.wrapping_add(1);
            for _ in 0..lit {
                let b = m.r8(s2);
                m.w8(out, b);
                s2 = s2.wrapping_add(1);
                out = out.wrapping_add(1);
            }
        }
        if run != 0 {
            let r1 = run - 1;
            eamem::set(m, out, r1 as u32, 1);
            out = out.wrapping_add(1);
            m.w8(out, m.r8(s2));
            s2 = s2.wrapping_add(1).wrapping_add(r1 as u32);
            out = out.wrapping_add(1);
        }
    }
    eamem::set(m, out, 0, 1);
    out.wrapping_add(1).wrapping_sub(dst)
}

/// `SphereTreeBufCache::~SphereTreeBufCache` 0x23b520(this, flags): restore vtable `0x3a40f8` at `this+0` and
/// `Mem_Delete(this)` when `flags & 1 != 0`.
pub fn sphere_tree_buf_cache_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    m.w32(this, VT_SPHERE_TREE_BUF_CACHE);
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

// ---- Row G7t: cPS2GraphicsMan / cGraphicsMan / cPS2LightMan / cPS2GridMesh virtuals & matrix stack ----

pub const G_IDENTITY_MAT4: u32 = 0x0034_6440;

pub const VT_PS2_DRAW_STATE: u32 = 0x0039_0ad0;
pub const VT_PS2_GRAPHICS_MAN: u32 = 0x0039_3610;
pub const VT_GRAPHICS_MAN: u32 = 0x0039_3a20;

pub const LIGHT_MAN_DTOR: u32 = 0x001c_e110;
pub const GFX_BEGIN_BUFFER: u32 = 0x001e_40a0;
pub const GFX_FLUSH_IF_IDLE: u32 = 0x001e_40f0;
pub const GFX_PROGRAM_DISPLAY: u32 = 0x001e_4288;
pub const PS2_RENDER_UPDATE_MODEL_MATRICES: u32 = 0x001e_85b0;
pub const PS2_RENDER_FLUSH_STATE: u32 = 0x001e_88c8;

fn transform_v4(mat: &[V4; 4], v: V4) -> V4 {
    [0, 1, 2, 3].map(|i| ((mat[0][i] * v[0] + mat[1][i] * v[1]) + mat[2][i] * v[2]) + mat[3][i] * v[3])
}

fn read_m4(m: &Mem, at: u32) -> [V4; 4] {
    [
        read_v4(m, at),
        read_v4(m, at + 0x10),
        read_v4(m, at + 0x20),
        read_v4(m, at + 0x30),
    ]
}

fn write_m4(m: &mut Mem, at: u32, mat: [V4; 4]) {
    for (r, row) in mat.iter().enumerate() {
        write_v4(m, at + (r as u32) * 0x10, *row);
    }
}

/// `cGraphicsMan::~cGraphicsMan` 0x1dbab0 and `cPS2GraphicsMan::~cPS2GraphicsMan` 0x1ea130(this, flags):
/// restore `cGraphicsMan` vtable `0x393a20` at `this+0x10`, and `Mem_Delete(this)` when `flags & 1 != 0`.
pub fn graphics_man_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    m.w32(this + 0x10, VT_GRAPHICS_MAN);
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `cPS2GraphicsMan::vf36_1e8928` 0x1e8928(this, src): copy 20 bytes from `src` to `this+0x17d4`.
pub fn ps2_gfx_set_x17d4(m: &mut Mem, this: u32, src: u32) {
    for k in 0..5u32 {
        m.w32(this + 0x17d4 + k * 4, m.r32(src + k * 4));
    }
}

/// `cPS2GraphicsMan::vf23_1e8970` 0x1e8970(out, this): read active `0x34`-byte stack entry at
/// `this + 0x14 + *(this+0xe4)*0x34`, convert its four floats at `+4..+0x14` via `cvt.w.s` into `out[0..4]`.
pub fn ps2_gfx_get_viewport_i32(m: &mut Mem, out: u32, this: u32) -> u32 {
    let idx = m.r32(this + 0xe4);
    let entry = this.wrapping_add(0x14).wrapping_add(idx.wrapping_mul(0x34));
    for k in 0..4u32 {
        let f = f32::from_bits(m.r32(entry + 4 + k * 4));
        m.w32(out + k * 4, (f as i32) as u32);
    }
    out
}

/// `cPS2GraphicsMan::vf16_1e8cd8` 0x1e8cd8(this): push a copy of the top `0x34`-byte stack entry
/// (`this+0x14 + idx*0x34` -> `+0x48`) and increment `*(this+0xe4)`.
pub fn ps2_gfx_push_viewport(m: &mut Mem, this: u32) {
    let idx = m.r32(this + 0xe4);
    let base = this.wrapping_add(idx.wrapping_mul(0x34));
    for k in 0..13u32 {
        let v = m.r32(base + 0x14 + k * 4);
        m.w32(base + 0x48 + k * 4, v);
    }
    m.w32(this + 0xe4, idx.wrapping_add(1));
}

/// `cPS2GraphicsMan::vf11_1e8d60` 0x1e8d60(this): return `*(table + idx*0x94 + 0x84)` (`idx = +0x650`, `table = +0x654`).
pub fn ps2_gfx_get_mode_x84(m: &Mem, this: u32) -> u32 {
    let idx = m.r32(this + 0x650);
    let tbl = m.r32(this + 0x654);
    m.r32(tbl.wrapping_add(idx.wrapping_mul(0x94)).wrapping_add(0x84))
}

/// `cPS2GraphicsMan::vf10_1e8d80` 0x1e8d80(this): return `*(table + idx*0x94 + 0x80)`.
pub fn ps2_gfx_get_mode_x80(m: &Mem, this: u32) -> u32 {
    let idx = m.r32(this + 0x650);
    let tbl = m.r32(this + 0x654);
    m.r32(tbl.wrapping_add(idx.wrapping_mul(0x94)).wrapping_add(0x80))
}

/// `cPS2GraphicsMan::vf7_1e8da0` 0x1e8da0(this): return `*(this+0x650)`.
pub fn ps2_gfx_get_mode_index(m: &Mem, this: u32) -> u32 {
    m.r32(this + 0x650)
}

/// `cPS2GraphicsMan::vf8_1e8da8` 0x1e8da8(this, index): return `*(this+0x654) + index * 0x94`.
pub fn ps2_gfx_get_mode_entry(m: &Mem, this: u32, index: u32) -> u32 {
    m.r32(this + 0x654).wrapping_add(index.wrapping_mul(0x94))
}

/// `cPS2GraphicsMan::vf9_1e8dc0` 0x1e8dc0(this): return `*(this+0x64c)`.
pub fn ps2_gfx_get_mode_count(m: &Mem, this: u32) -> u32 {
    m.r32(this + 0x64c)
}

/// `cPS2GridMesh::vf1_1e8dc8` 0x1e8dc8(this): return `*(this+0x50)`.
pub fn ps2_grid_mesh_vf1(m: &Mem, this: u32) -> u32 {
    m.r32(this + 0x50)
}

/// `cPS2GraphicsMan::vf12_1e8e20` 0x1e8e20(this, rgb_ptr): pack `(u32)(r*255) | ((u32)(g*255) << 8) |
/// ((u32)(b*255) << 16)` into `*(this+0x1724)`.
pub fn ps2_gfx_set_clear_color(m: &mut Mem, this: u32, rgb_ptr: u32) {
    let k = F(255.0);
    let r = (F(f32::from_bits(m.r32(rgb_ptr))) * k).0 as u32;
    let g = (F(f32::from_bits(m.r32(rgb_ptr + 4))) * k).0 as u32;
    let b = (F(f32::from_bits(m.r32(rgb_ptr + 8))) * k).0 as u32;
    m.w32(this + 0x1724, r | (g << 8) | (b << 16));
}

/// `Gfx_FlipDisplay` 0x1e8ea0(a0, a1): tail-call `Gfx_ProgramDisplay(a0, a1, 1)`.
pub fn gfx_flip_display(m: &mut Mem, env: &mut dyn RenderEnv, a0: u32, a1: u32) -> u32 {
    env.call(m, GFX_PROGRAM_DISPLAY, &[a0, a1, 1])
}

/// `cPS2GraphicsMan::vf88_1e9038` 0x1e9038(this): dispatch `(*(this+0x484))->vf_0x84(this)`.
pub fn ps2_gfx_vf88(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    let obj = m.r32(this + 0x484);
    let vt = m.r32(obj);
    let adj = m.r16(vt + 0x80) as i16 as i32 as u32;
    let f = m.r32(vt + 0x84);
    env.call(m, f, &[obj.wrapping_add(adj), this])
}

/// `cPS2GraphicsMan::vf14_1e90e8` 0x1e90e8(this): call `Gfx_FlushIfIdle(this)`.
pub fn ps2_gfx_vf14(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    env.call(m, GFX_FLUSH_IF_IDLE, &[this])
}

/// `cPS2GraphicsMan::vf13_1e9108` 0x1e9108(this): call `Gfx_BeginBuffer(this)`.
pub fn ps2_gfx_vf13(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    env.call(m, GFX_BEGIN_BUFFER, &[this])
}

/// `PS2Render_CalcFog` 0x1e9128(this, pt): update model matrices (`0x1e85b0`), transform `pt` by matrix at
/// `this+0x5b0`, multiply `.w` by `*(this+0x63c)`, clamp to `[0.0, *(this+0x630)]`, and return `u16` truncated int.
pub fn ps2_render_calc_fog(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, pt: u32) -> u32 {
    env.call(m, PS2_RENDER_UPDATE_MODEL_MATRICES, &[this]);
    let vf5 = read_v4(m, this + 0x630);
    let v = read_v4(m, pt);
    let mat = read_m4(m, this + 0x5b0);
    let mut w = transform_v4(&mat, v)[3] * vf5[3];
    if w.0 < 0.0 {
        w = F(0.0);
    }
    if vf5[0].0 < w.0 {
        w = vf5[0];
    }
    ((w.0 as i32) as u16) as u32
}

/// `cPS2GraphicsMan::vf53_1e9628` 0x1e9628(this): call virtual `+0xc` on `*(this+0x470)` (vtable at `+0x18`),
/// set `this+0x474 = 1`, `this+0x478 = 1`, and tail-call `PS2Render_FlushState(this)`.
pub fn ps2_gfx_vf53(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    let st = m.r32(this + 0x470);
    let vt = m.r32(st + 0x18);
    let adj = m.r16(vt + 8) as i16 as i32 as u32;
    let f = m.r32(vt + 0xc);
    env.call(m, f, &[st.wrapping_add(adj)]);
    m.w32(this + 0x478, 1);
    m.w32(this + 0x474, 1);
    env.call(m, PS2_RENDER_FLUSH_STATE, &[this])
}

/// `cPS2GraphicsMan::vf33_1e9880` 0x1e9880(this, vec): translate current matrix `*(this+0x3f4)` (`row3 = M * vec`)
/// and clear dirty cache flag `*(this+0x17d0)`.
pub fn ps2_gfx_mat_translate(m: &mut Mem, this: u32, vec: u32) {
    let mat_ptr = m.r32(this + 0x3f4);
    let mat = read_m4(m, mat_ptr);
    let v = read_v4(m, vec);
    let r3 = transform_v4(&mat, v);
    write_v4(m, mat_ptr + 0x30, r3);
    m.w32(this + 0x17d0, 0);
}

/// `cPS2GraphicsMan::vf32_1e98b8` 0x1e98b8(this): load `G_IDENTITY_MAT4` (`0x346440`) into `*(this+0x3f4)` and
/// clear `*(this+0x17d0)`.
pub fn ps2_gfx_mat_load_identity(m: &mut Mem, this: u32) {
    let mat_ptr = m.r32(this + 0x3f4);
    for k in 0..16u32 {
        m.w32(mat_ptr + k * 4, m.r32(G_IDENTITY_MAT4 + k * 4));
    }
    m.w32(this + 0x17d0, 0);
}

/// `cPS2GraphicsMan::vf31_1e98f0` 0x1e98f0(this, rhs): post-multiply `*(this+0x3f4)` by `rhs` in place and clear
/// `*(this+0x17d0)`.
pub fn ps2_gfx_mat_mul(m: &mut Mem, this: u32, rhs_ptr: u32) {
    let mat_ptr = m.r32(this + 0x3f4);
    let lhs = read_m4(m, mat_ptr);
    let rhs = read_m4(m, rhs_ptr);
    let out = [
        transform_v4(&lhs, rhs[0]),
        transform_v4(&lhs, rhs[1]),
        transform_v4(&lhs, rhs[2]),
        transform_v4(&lhs, rhs[3]),
    ];
    write_m4(m, mat_ptr, out);
    m.w32(this + 0x17d0, 0);
}

/// `cPS2GraphicsMan::vf29_1e9978` 0x1e9978(this, src): copy 64-byte matrix `src` into `*(this+0x3f4)` and clear
/// `*(this+0x17d0)`.
pub fn ps2_gfx_mat_load(m: &mut Mem, this: u32, src: u32) {
    let mat_ptr = m.r32(this + 0x3f4);
    for k in 0..16u32 {
        m.w32(mat_ptr + k * 4, m.r32(src + k * 4));
    }
    m.w32(this + 0x17d0, 0);
}

/// `cPS2GraphicsMan::vf27_1e9e88` 0x1e9e88(this): pop matrix stack (`+0x3f4 -= 0x40`, `+0x3f0 -= 1`) and clear
/// `*(this+0x17d0)`.
pub fn ps2_gfx_mat_pop(m: &mut Mem, this: u32) {
    let p = m.r32(this + 0x3f4).wrapping_sub(0x40);
    let d = m.r32(this + 0x3f0).wrapping_sub(1);
    m.w32(this + 0x17d0, 0);
    m.w32(this + 0x3f4, p);
    m.w32(this + 0x3f0, d);
}

/// `cPS2GraphicsMan::vf26_1e9ea8` 0x1e9ea8(this): duplicate top matrix (`+0x3f4` -> `+0x3f4+0x40`) and increment
/// `+0x3f4` by `0x40` and `+0x3f0` by `1`.
pub fn ps2_gfx_mat_push(m: &mut Mem, this: u32) {
    let p = m.r32(this + 0x3f4);
    for k in 0..16u32 {
        let v = m.r32(p + k * 4);
        m.w32(p + 0x40 + k * 4, v);
    }
    let p2 = m.r32(this + 0x3f4).wrapping_add(0x40);
    let d = m.r32(this + 0x3f0).wrapping_add(1);
    m.w32(this + 0x3f4, p2);
    m.w32(this + 0x3f0, d);
}

/// `cPS2GraphicsMan::vf96_1e9ff0` 0x1e9ff0(this): return `*(this+0x6c4)`.
pub fn ps2_gfx_vf96(m: &Mem, this: u32) -> u32 {
    m.r32(this + 0x6c4)
}

/// `cPS2GraphicsMan::vf65_1e9ff8` 0x1e9ff8(this): return `*(u8*)(*(this+0x470) + 0xe)`.
pub fn ps2_gfx_vf65(m: &Mem, this: u32) -> u32 {
    m.r8(m.r32(this + 0x470) + 0xe) as u32
}

/// `cPS2GraphicsMan::vf64_1ea008` 0x1ea008(this): return `*(u8*)(*(this+0x470) + 0x15)`.
pub fn ps2_gfx_vf64(m: &Mem, this: u32) -> u32 {
    m.r8(m.r32(this + 0x470) + 0x15) as u32
}

/// `cPS2GraphicsMan::vf37_1ea018` 0x1ea018(this): return `this + 0x17d4`.
pub fn ps2_gfx_vf37(this: u32) -> u32 {
    this.wrapping_add(0x17d4)
}

/// `cPS2GraphicsMan::vf19_1ea020` 0x1ea020(this, rect_i32_ptr): convert four `i32`s to `f32` and dispatch
/// virtual `+0x9c` (`delta +0x98`) with `$f12..$f15`.
pub fn ps2_gfx_vf19(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, rect_ptr: u32) -> u32 {
    let f12 = (m.r32(rect_ptr) as i32 as f32).to_bits();
    let f13 = (m.r32(rect_ptr + 4) as i32 as f32).to_bits();
    let f14 = (m.r32(rect_ptr + 8) as i32 as f32).to_bits();
    let f15 = (m.r32(rect_ptr + 12) as i32 as f32).to_bits();
    call_gfx_vf(m, env, this, 0x98, &[f12, f13, f14, f15])
}

/// `cPS2GraphicsMan::cPS2GraphicsMan` 0x1ea0c0(this): set vtable `0x393610` at `+0x10` and `tPS2DrawState` vtable
/// `0x390ad0` on the 4 embedded draw states at `+0x3fc + i*0x1c + 0x18`.
pub fn ps2_graphics_man_ctor(m: &mut Mem, this: u32) -> u32 {
    m.w32(this + 0x10, VT_PS2_GRAPHICS_MAN);
    for i in 0..4u32 {
        m.w32(this + 0x3fc + i * 0x1c + 0x18, VT_PS2_DRAW_STATE);
    }
    this
}

/// `cPS2LightMan::~cPS2LightMan` 0x1ea290(this, flags): tail-call `cLightMan::~cLightMan(this, flags)`.
pub fn ps2_light_man_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    env.call(m, LIGHT_MAN_DTOR, &[this, flags]);
}

/// No-op virtual stubs (`cPS2LightMan::vf14_1ea1d8`, `vf13_1ea1e0`, `vf12_1ea1e8`, `vf11_1ea1f0`, `vf10_1ea1f8`,
/// `vf9_1ea200`, `vf7_1ea208`, `vf5_1ea218`, `vf4_1ea220`, `vf3_1ea228`, `vf2_1ea230`,
/// `cGraphicsMan::vf95_1ea2e0`, `vf92_1ea2e8`, `vf86_1ea2f0`).
pub fn gfx_noop() {}

/// Return-0 virtual stubs (`cPS2LightMan::vf6_1ea210`, `vf1_1ea238`, `cGraphicsMan::vf96_1ea2d8`,
/// `vf83_1ea2f8`, `vf82_1ea300`).
pub fn gfx_ret0() -> u32 {
    0
}

/// Return-1 virtual stubs (`cGraphicsMan::vf14_1ea308`, `vf13_1ea310`).
pub fn gfx_ret1() -> u32 {
    1
}

// ---- Row G7u: state pool, mesh cache, display modes, texture wrappers, projection, grid mesh ----

pub const G_VIF1_IRQ_STATE: u32 = 0x0033_d7b0;

pub const VT_PS2_GRID_MESH: u32 = 0x0039_35c8;
pub const VT_GRID_MESH: u32 = 0x0039_39d8;

pub const GFX_STOP_VIF1_IRQ: u32 = 0x001c_0958;
pub const GFX_UPDATE_VIF1_IRQ: u32 = 0x001c_09c8;
pub const TEXMAN_SHUTDOWN: u32 = 0x001c_0e78;
pub const TEXMAN_REGISTER_TEXTURE: u32 = 0x001c_0ef8;
pub const TEXMAN_UPLOAD_TEXTURES: u32 = 0x001c_1f50;
pub const TEXMAN_UPDATE_LOD: u32 = 0x001c_3348;
pub const TEXMAN_INIT_LOAD_NODES: u32 = 0x001c_3480;
pub const TEXMAN_FREE_ALL: u32 = 0x001c_3560;
pub const PS2_DRAW_STATE_INIT: u32 = 0x001c_4220;
pub const PS2_DRAW_CLEAR_BUCKETS: u32 = 0x001c_4270;
pub const PS2_DRAW_FLUSH_BUCKETS: u32 = 0x001c_4fe0;
pub const GFX_SET_DISPLAY_MODE: u32 = 0x001e_06e0;
pub const REMOVE_INTC_HANDLER: u32 = 0x0030_64e0;
pub const REMOVE_DMAC_HANDLER: u32 = 0x0030_6510;
pub const DELETE_THREAD: u32 = 0x0030_65f0;
pub const TERMINATE_THREAD: u32 = 0x0030_6630;
pub const DELETE_SEMA: u32 = 0x0030_67f0;
pub const SIGNAL_SEMA: u32 = 0x0030_6800;
pub const WAIT_SEMA: u32 = 0x0030_6820;
pub const DISABLE_INTC: u32 = 0x0030_7208;
pub const DISABLE_DMAC: u32 = 0x0030_72d8;

/// `PS2Draw_FreeTables` 0x1c4158(this): free `*(this+4)` and `*(this+0xc)` via `Mem_Free` when non-null.
pub fn ps2_draw_free_tables(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let p1 = m.r32(this + 4);
    if p1 != 0 {
        env.call(m, MEM_FREE, &[p1]);
    }
    let p2 = m.r32(this + 0xc);
    if p2 != 0 {
        env.call(m, MEM_FREE, &[p2]);
    }
}

/// `Gfx_InitStatePool` 0x1c41a0(this): reset bucket heads, call `PS2Draw_ClearBuckets` and `PS2DrawState_Init`,
/// and initialize pool cursors/sentinels (`+0xfa44..+0xfa64`).
pub fn gfx_init_state_pool(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    m.w32(this, 0);
    m.w32(this + 8, 0);
    env.call(m, PS2_DRAW_CLEAR_BUCKETS, &[this]);
    m.w32(this + 0x3a24, 0);
    let hi = this.wrapping_add(0x8000);
    m.w32(hi + 0x7a44, 0xffff_ffff);
    m.w32(hi + 0x7a48, 0xffff_ffff);
    m.w32(hi + 0x7a4c, 0);
    m.w32(hi + 0x7a54, 0);
    m.w32(hi + 0x7a58, 0);
    env.call(m, PS2_DRAW_STATE_INIT, &[this, this.wrapping_add(0xfa28)]);
    m.w32(this + 0x10, 0);
    m.w32(hi + 0x7a5c, 0xffff_ffff);
    m.w32(this + 0x3020, 0);
    m.w32(hi + 0x7a60, 0xffff_ffff);
}

/// `cPS2GraphicsMan::vf2_1dc168` 0x1dc168(this): full PS2 graphics manager shutdown (free matrix stack, remove
/// INTC/DMAC handlers, terminate/delete render thread & semaphores, shut down `TexMan` & `PS2Draw`, stop VIF1 IRQ).
pub fn ps2_gfx_shutdown(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let ms = m.r32(this + 0x3f8);
    if ms != 0 {
        env.call(m, MEM_FREE, &[ms]);
    }
    env.call(m, DISABLE_INTC, &[2]);
    env.call(m, REMOVE_INTC_HANDLER, &[2, m.r32(this + 0x6f8)]);
    env.call(m, DISABLE_DMAC, &[1]);
    env.call(m, REMOVE_DMAC_HANDLER, &[0, m.r32(this + 0x6fc)]);
    env.call(m, TERMINATE_THREAD, &[m.r32(this + 0x708)]);
    env.call(m, DELETE_THREAD, &[m.r32(this + 0x708)]);
    env.call(m, DELETE_SEMA, &[m.r32(this + 0x700)]);
    env.call(m, DELETE_SEMA, &[m.r32(this + 0x704)]);
    let tm = m.r32(this + 0x47c);
    env.call(m, TEXMAN_SHUTDOWN, &[tm]);
    env.call(m, MEM_DELETE, &[m.r32(this + 0x47c)]);
    let draw = m.r32(this + 0x480);
    ps2_draw_free_tables(m, env, draw);
    env.call(m, MEM_DELETE, &[m.r32(this + 0x480)]);
    env.call(m, GFX_STOP_VIF1_IRQ, &[G_VIF1_IRQ_STATE]);
}

/// `cPS2GraphicsMan::vf6_1dc210` 0x1dc210(this, w, h, bpp, zbpp): find matching display mode index in the
/// `0x94`-byte table at `*(this+0x654)` (`bpp`: 24 -> psm 1, 32 -> psm 0; `zbpp`: 24 -> zpsm 0x31), or `-1`.
pub fn ps2_gfx_find_mode(m: &Mem, this: u32, w: u32, h: u32, bpp: u32, zbpp: u32) -> i32 {
    let count = m.r32(this + 0x64c) as i32;
    if count <= 0 {
        return -1;
    }
    let tbl = m.r32(this + 0x654);
    for i in 0..count {
        let e = tbl.wrapping_add((i as u32).wrapping_mul(0x94));
        if m.r32(e + 0x80) != w || m.r32(e + 0x84) != h {
            continue;
        }
        let bpp_ok = match bpp {
            24 => m.r32(e + 0x88) == 1,
            32 => m.r32(e + 0x88) == 0,
            _ => false,
        };
        let zbpp_ok = zbpp == 24 && m.r32(e + 0x8c) == 0x31;
        if bpp_ok && zbpp_ok {
            return i;
        }
    }
    -1
}

/// `cPS2GraphicsMan::vf5_1dc2c8` 0x1dc2c8(this, w, h, bpp, zbpp): look up mode via virtual `+0x3c`, and if found
/// (`>= 0`) activate it via virtual `+0x2c`; else return 0.
pub fn ps2_gfx_select_mode(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    w: u32,
    h: u32,
    bpp: u32,
    zbpp: u32,
) -> u32 {
    let idx = call_gfx_vf(m, env, this, 0x38, &[w, h, bpp, zbpp]) as i32;
    if idx < 0 {
        return 0;
    }
    call_gfx_vf(m, env, this, 0x28, &[idx as u32])
}

/// `cPS2GraphicsMan::vf4_1dc328` 0x1dc328(this, idx): if `*(this+0x650) != idx`, call `Gfx_SetDisplayMode` with
/// mode table entry `idx`, update `*(this+0x650)`, and notify virtual `+0x144`; always return `1`.
pub fn ps2_gfx_set_mode_index(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, idx: u32) -> u32 {
    if m.r32(this + 0x650) != idx {
        let e = m.r32(this + 0x654).wrapping_add(idx.wrapping_mul(0x94));
        env.call(
            m,
            GFX_SET_DISPLAY_MODE,
            &[
                this,
                m.r32(e + 0x80),
                m.r32(e + 0x84),
                m.r32(e + 0x88),
                m.r32(e + 0x8c),
                0,
                u32::from(m.r32(e + 0x90) != 0),
                0,
            ],
        );
        m.w32(this + 0x650, idx);
        call_gfx_vf(m, env, this, 0x140, &[]);
    }
    1
}

/// `cPS2GraphicsMan::vf25_1dc3b0` 0x1dc3b0(this, out1, out2, out3): copy `+0x1c`, `+0x14`, `+0x18` from the active
/// `0x34`-byte viewport stack entry (`this + 0x14 + *(this+0xe4)*0x34`).
pub fn ps2_gfx_get_viewport_params(m: &mut Mem, this: u32, out1: u32, out2: u32, out3: u32) {
    let entry = this
        .wrapping_add(0x14)
        .wrapping_add(m.r32(this + 0xe4).wrapping_mul(0x34));
    m.w32(out1, m.r32(entry + 0x1c));
    m.w32(out2, m.r32(entry + 0x14));
    m.w32(out3, m.r32(entry + 0x18));
}

/// `cPS2GraphicsMan::vf35_1dd450` 0x1dd450(this, mode): store `mode` at `+0x17d4` and set preset brightness/scale
/// floats at `+0x17d8..+0x17e4` for modes 0, 1, and 2.
pub fn ps2_gfx_set_blend_preset(m: &mut Mem, this: u32, mode: u32) {
    m.w32(this + 0x17d4, mode);
    match mode {
        0 => {
            m.w32(this + 0x17d8, 0);
            m.w32(this + 0x17dc, ONE_F32_BITS);
            m.w32(this + 0x17e0, ONE_F32_BITS);
            m.w32(this + 0x17e4, ONE_F32_BITS);
        }
        1 => {
            m.w32(this + 0x17d8, 0x3e00_0000);
            m.w32(this + 0x17dc, 0x3f40_0000);
            m.w32(this + 0x17e0, 0x3f40_0000);
            m.w32(this + 0x17e4, 0x3f40_0000);
        }
        2 => {
            m.w32(this + 0x17d8, 0);
            m.w32(this + 0x17dc, ONE_F32_BITS);
            m.w32(this + 0x17e0, 0x3f40_0000);
            m.w32(this + 0x17e4, ONE_F32_BITS);
        }
        _ => {}
    }
}

/// `cPS2GraphicsMan::vf15_1dd4f0` 0x1dd4f0(this): flush draw buckets, hand DMA buffer to render thread via
/// semaphores, flip double-buffer (`+0x690`, stride `0x198f80`), reset state pool, update texture LODs, and flush
/// mesh cache.
pub fn ps2_gfx_end_frame(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let s1 = m.r32(this + 0x680);
    env.call(m, PS2_DRAW_FLUSH_BUCKETS, &[m.r32(this + 0x480), this.wrapping_add(0x680)]);
    env.call(m, WAIT_SEMA, &[m.r32(this + 0x704)]);
    let buf_idx = m.r32(this + 0x690);
    m.w32(this + 0x6e8, buf_idx);
    m.w32(this + 0x6ec, s1);
    let slot = m.r32(this + 0x6e8);
    m.w32(this + 0x6dc + slot.wrapping_shl(2), 2);
    env.call(m, SIGNAL_SEMA, &[m.r32(this + 0x704)]);
    env.call(m, SIGNAL_SEMA, &[m.r32(this + 0x700)]);
    let next_idx = u32::from(m.r32(this + 0x690) == 0);
    m.w32(this + 0x690, next_idx);
    let ptr = m.r32(this + 0x68c).wrapping_add(next_idx.wrapping_mul(0x0019_8f80));
    m.w32(this + 0x680, ptr);
    m.w32(this + 0x684, ptr);
    call_gfx_vf(m, env, this, 0x1b0, &[]);
    gfx_init_state_pool(m, env, m.r32(this + 0x480));
    env.call(m, TEXMAN_UPDATE_LOD, &[m.r32(this + 0x47c)]);
    env.call(m, GFX_UPDATE_VIF1_IRQ, &[G_VIF1_IRQ_STATE]);
    ps2_render_flush_mesh_cache(m, env, this, 0);
}

/// `PS2Render_UnlinkMesh` 0x1debd0(this, node): unlink `node` from its doubly-linked mesh cache list (`+0x1d70[list]`),
/// set `node+0xc = 3` (unlinked), and decrement `+0x1d7c[list]`.
pub fn ps2_render_unlink_mesh(m: &mut Mem, this: u32, node: u32) {
    let prev = m.r32(node + 4);
    let next = m.r32(node);
    let list = m.r32(node + 0xc);
    if prev == 0 {
        m.w32(this + 0x1d70 + list.wrapping_shl(2), next);
    } else {
        m.w32(prev, next);
    }
    if next != 0 {
        m.w32(next + 4, prev);
    }
    m.w32(node + 0xc, 3);
    let cnt_addr = this + 0x1d7c + list.wrapping_shl(2);
    m.w32(cnt_addr, m.r32(cnt_addr).wrapping_sub(1));
}

/// `PS2Render_LinkMesh` 0x1deb40(this, node, list_idx): unlink `node` if currently linked (`+0xc != 3`), prepend
/// it to list `list_idx` (`+0x1d70[list_idx]`), and increment `+0x1d7c[list_idx]`.
pub fn ps2_render_link_mesh(m: &mut Mem, this: u32, node: u32, list_idx: u32) {
    if m.r32(node + 0xc) != 3 {
        ps2_render_unlink_mesh(m, this, node);
    }
    m.w32(node + 4, 0);
    m.w32(node + 0xc, list_idx);
    let head_addr = this + 0x1d70 + list_idx.wrapping_shl(2);
    let old = m.r32(head_addr);
    m.w32(node, old);
    if old != 0 {
        m.w32(old + 4, node);
    }
    m.w32(head_addr, node);
    let cnt_addr = this + 0x1d7c + list_idx.wrapping_shl(2);
    m.w32(cnt_addr, m.r32(cnt_addr).wrapping_add(1));
}

/// `PS2Render_ResetMeshCache` 0x1dea88(this): clear the 3 cache lists (`+0x1d70..+0x1d88`) and link all 64
/// embedded `0x14`-byte cache nodes (`+0x1870..+0x1d70`) onto free list 0.
pub fn ps2_render_reset_mesh_cache(m: &mut Mem, this: u32) {
    for k in 0..6u32 {
        m.w32(this + 0x1d70 + k * 4, 0);
    }
    let mut node = this.wrapping_add(0x1870);
    let end = this.wrapping_add(0x1d80);
    while node.wrapping_add(0x10) < end {
        m.w32(node + 0xc, 3);
        m.w32(node + 8, 0);
        m.w32(node + 0x10, 0);
        ps2_render_link_mesh(m, this, node, 0);
        node = node.wrapping_add(0x14);
    }
}

/// `PS2Render_FlushMeshCache` 0x1dec38(this, force): walk pending-free list 2 (`+0x1d78`), deleting any mesh
/// whose timestamp `+0x10 + 2 <= *(this+0x6c4)` (or all when `force != 0`) via deleting dtor `+8/+0xc(3)` and
/// returning the cache node to list 0.
pub fn ps2_render_flush_mesh_cache(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, force: u32) {
    if m.r32(this + 0x1d84) == 0 {
        return;
    }
    let mut cur = m.r32(this + 0x1d78);
    while cur != 0 {
        let next = m.r32(cur);
        let expired = force != 0 || m.r32(this + 0x6c4) >= m.r32(cur + 0x10).wrapping_add(2);
        if expired {
            let mesh = m.r32(cur + 8);
            if mesh != 0 {
                let vt = m.r32(mesh);
                let adj = m.r16(vt + 8) as i16 as i32 as u32;
                let f = m.r32(vt + 0xc);
                env.call(m, f, &[mesh.wrapping_add(adj), 3]);
            }
            m.w32(cur + 8, 0);
            m.w32(cur + 0x10, 0);
            ps2_render_link_mesh(m, this, cur, 0);
        }
        cur = next;
    }
}

/// `cPS2GraphicsMan::vf69_1dee58` 0x1dee58(this, mesh): link `*(mesh+0x54)` onto pending-free list 2 and return 1.
pub fn ps2_gfx_release_mesh(m: &mut Mem, this: u32, mesh: u32) -> u32 {
    let node = m.r32(mesh + 0x54);
    ps2_render_link_mesh(m, this, node, 2);
    1
}

/// `Render_CalcTexVramSize` 0x1e05d0(_this, w, h, psm, zpsm): compute GS framebuffer+zbuffer VRAM size in blocks
/// (`((color_pages * 2) + z_pages) << 5`).
pub fn render_calc_tex_vram_size(w: i32, h: i32, psm: u32, zpsm: i32) -> u32 {
    let bw = w.wrapping_add(0x3f) >> 6;
    let color_pages = match psm {
        0 | 1 | 48 | 49 => bw.wrapping_mul(h.wrapping_add(0x1f) >> 5),
        2 | 10 | 50 | 58 => bw.wrapping_mul(h.wrapping_add(0x3f) >> 6),
        _ => 0,
    };
    let z_pages = match zpsm {
        0x30 | 0x31 => bw.wrapping_mul(h.wrapping_add(0x1f) >> 5),
        0x32 | 0x3a => bw.wrapping_mul(h.wrapping_add(0x3f) >> 6),
        _ => 0,
    };
    ((color_pages.wrapping_shl(1)).wrapping_add(z_pages) as u32).wrapping_shl(5)
}

/// `Gfx_DispatchDisplayMode` 0x1e0680(_this, psm, zpsm): return 1 if `(psm, zpsm)` is a valid PS2 GS color/depth
/// format pair, else 0.
pub fn gfx_dispatch_display_mode(psm: u32, zpsm: u32) -> u32 {
    match psm {
        0 | 1 | 10 | 48 | 49 | 58 => u32::from(zpsm == 0x30 || zpsm == 0x31 || zpsm == 0x3a),
        2 | 50 => u32::from(zpsm == 0x32),
        _ => 0,
    }
}

/// `cPS2GraphicsMan::vf38_1e1088` 0x1e1088(this): tail-call `TexMan_InitLoadNodes(*(this+0x47c))`.
pub fn ps2_gfx_vf38(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    env.call(m, TEXMAN_INIT_LOAD_NODES, &[m.r32(this + 0x47c)])
}

/// `cPS2GraphicsMan::vf39_1e1090` 0x1e1090(this): tail-call `TexMan_UploadTextures(*(this+0x47c), +0x1714..+0x1720)`.
pub fn ps2_gfx_vf39(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    env.call(
        m,
        TEXMAN_UPLOAD_TEXTURES,
        &[
            m.r32(this + 0x47c),
            m.r32(this + 0x1714),
            m.r32(this + 0x1718),
            m.r32(this + 0x171c),
            m.r32(this + 0x1720),
        ],
    )
}

/// `cPS2GraphicsMan::vf40_1e10b0` 0x1e10b0(this): tail-call `TexMan_FreeAll(*(this+0x47c))`.
pub fn ps2_gfx_vf40(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    env.call(m, TEXMAN_FREE_ALL, &[m.r32(this + 0x47c)])
}

/// `cPS2GraphicsMan::vf41_1e10b8` 0x1e10b8(this, shp, a2, flags): unpack EA `.ssh` shape header (`+0` type 2/3/5,
/// `+4/+6` w/h, `+0xc >> 28` mips, CLUT offset `(w0 >> 8) + 0x10`) and forward to virtual `+0x15c`.
pub fn ps2_gfx_register_shape(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    shp: u32,
    a2: u32,
    flags: u32,
) -> u32 {
    let b = m.r8(shp);
    let mut t2 = 0u32;
    let mut t3 = 0u32;
    let mut t4 = 0u32;
    if b == 3 {
        t2 = 2;
    } else if b == 2 {
        let w0 = m.r32(shp) as i32;
        let clut_base = if (w0 as u32 & 0xffff_ff00) != 0 {
            shp.wrapping_add((w0 >> 8) as u32)
        } else {
            0
        };
        t2 = 4;
        t3 = 1;
        t4 = clut_base.wrapping_add(0x10);
    }
    let w = m.r16(shp + 4) as i16 as i32 as u32;
    let h = m.r16(shp + 6) as i16 as i32 as u32;
    let mips = m.r32(shp + 0xc) >> 28;
    call_gfx_vf(
        m,
        env,
        this,
        0x158,
        &[shp.wrapping_add(0x10), a2, w, h, mips, t2, t3, t4, flags],
    )
}

/// `cPS2GraphicsMan::vf42_1e1188` 0x1e1188(this, a1..s1): reorder arguments and call `TexMan_RegisterTexture`.
#[allow(clippy::too_many_arguments)]
pub fn ps2_gfx_register_texture(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
    t1: u32,
    t2: u32,
    t3: u32,
    s0: u32,
    s1: u32,
) -> u32 {
    env.call(
        m,
        TEXMAN_REGISTER_TEXTURE,
        &[m.r32(this + 0x47c), a1, a3, t0, t1, t2, a2, s0, t3, s1],
    )
}

/// `cPS2GraphicsMan::vf49_1e16f0` 0x1e16f0(this, idx): return `*(tex_entries[idx] + 0x10)` (stride `0x5c`).
pub fn ps2_gfx_get_tex_x10(m: &Mem, this: u32, idx: u32) -> u32 {
    let entries = m.r32(m.r32(this + 0x47c) + 0x10);
    m.r32(entries.wrapping_add(idx.wrapping_mul(0x5c)).wrapping_add(0x10))
}

/// `cPS2GraphicsMan::vf50_1e1710` 0x1e1710(this, idx): return `*(tex_entries[idx] + 0x18)` (stride `0x5c`).
pub fn ps2_gfx_get_tex_x18(m: &Mem, this: u32, idx: u32) -> u32 {
    let entries = m.r32(m.r32(this + 0x47c) + 0x10);
    m.r32(entries.wrapping_add(idx.wrapping_mul(0x5c)).wrapping_add(0x18))
}

/// `PS2Render_ProjectToScreen` 0x1e1ec8(out, this, pt): transform `pt` by `this+0x5b0`, perspective-divide by
/// `.w`, scale by `this+0x5f0` and bias by `this+0x600`, store at `out`, and return `out`.
pub fn ps2_render_project_to_screen(m: &mut Mem, out: u32, this: u32, pt: u32) -> u32 {
    let mat = read_m4(m, this + 0x5b0);
    let v = read_v4(m, pt);
    let scale = read_v4(m, this + 0x5f0);
    let bias = read_v4(m, this + 0x600);
    let clip = transform_v4(&mat, v);
    let q = F(1.0) / clip[3];
    let ndc = [clip[0] * q, clip[1] * q, clip[2] * q, clip[3] * q];
    let scr = [
        scale[0] * ndc[0] + bias[0],
        scale[1] * ndc[1] + bias[1],
        scale[2] * ndc[2] + bias[2],
        scale[3] * ndc[3] + bias[3],
    ];
    write_v4(m, out, scr);
    out
}

/// `PS2Render_ClipTransform` 0x1e1f28(out, this, pt): transform `pt` by `this+0x5b0`, store at `out`, return `out`.
pub fn ps2_render_clip_transform(m: &mut Mem, out: u32, this: u32, pt: u32) -> u32 {
    let mat = read_m4(m, this + 0x5b0);
    let v = read_v4(m, pt);
    write_v4(m, out, transform_v4(&mat, v));
    out
}

/// `cGridMesh::~cGridMesh` 0x1e6670(this, flags): restore vtable `0x3939d8` and `Mem_Delete(this)` if `flags & 1`.
pub fn grid_mesh_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    m.w32(this, VT_GRID_MESH);
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `cPS2GridMesh::~cPS2GridMesh` 0x1e6698(this, flags): restore vtable `0x3935c8`, `Mem_Free(*(this+0x24))` if
/// non-null, and tail-call `cGridMesh::~cGridMesh`.
pub fn ps2_grid_mesh_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    m.w32(this, VT_PS2_GRID_MESH);
    let p = m.r32(this + 0x24);
    if p != 0 {
        env.call(m, MEM_FREE, &[p]);
    }
    grid_mesh_dtor(m, env, this, flags);
}

/// `cPS2GridMesh::vf6_1e6df8` 0x1e6df8(this, a1, a2): dispatch virtual `+0x44` (`delta +0x40`) with
/// `(this_adj, a1, *(i16*)(*(a2+4)))`.
pub fn ps2_grid_mesh_vf6(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, a1: u32, a2: u32) -> u32 {
    let v = m.r16(m.r32(a2 + 4)) as i16 as i32 as u32;
    let vt = m.r32(this);
    let adj = m.r16(vt + 0x40) as i16 as i32 as u32;
    let f = m.r32(vt + 0x44);
    env.call(m, f, &[this.wrapping_add(adj), a1, v])
}

/// `cPS2GraphicsMan::vf98_1e7ab0` 0x1e7ab0(this, a1, a2): store `a1` at `+0x1d88` and `a2` at `+0x1d8c`.
pub fn ps2_gfx_vf98(m: &mut Mem, this: u32, a1: u32, a2: u32) {
    m.w32(this + 0x1d8c, a2);
    m.w32(this + 0x1d88, a1);
}

/// `GridMesh_PackUV` 0x1e7cf8(_this, dst, idx, uv_ptr): quantize `(u, v) * 4096.0` as two `i16`s at `dst + idx*4`.
pub fn grid_mesh_pack_uv(m: &mut Mem, dst: u32, idx: u32, uv_ptr: u32) {
    let k = F(4096.0);
    let u = (F(f32::from_bits(m.r32(uv_ptr))) * k).0 as i32 as u16;
    let v = (F(f32::from_bits(m.r32(uv_ptr + 4))) * k).0 as i32 as u16;
    let at = dst.wrapping_add(idx.wrapping_shl(2));
    m.w16(at, u);
    m.w16(at + 2, v);
}

/// `GridMesh_PackNormal` 0x1e7d38(_this, dst, idx, n_ptr): quantize `(nx, ny, nz) * 32767.0` as three `i16`s at
/// `dst + idx*6`.
pub fn grid_mesh_pack_normal(m: &mut Mem, dst: u32, idx: u32, n_ptr: u32) {
    let k = F(f32::from_bits(0x46ff_fe00));
    let at = dst.wrapping_add(idx.wrapping_mul(6));
    for i in 0..3u32 {
        let q = (F(f32::from_bits(m.r32(n_ptr + i * 4))) * k).0 as i32 as u16;
        m.w16(at + i * 2, q);
    }
}

/// `StripPacket_Init` 0x1e81f8(this, a1): set `*(this) = a1`, `*(this+4) = 0`, `*(this+8) = 0`, and return `this`.
pub fn strip_packet_init(m: &mut Mem, this: u32, a1: u32) -> u32 {
    m.w32(this, a1);
    m.w32(this + 4, 0);
    m.w32(this + 8, 0);
    this
}

// ---- Row G7v: VIF1 IRQ, vblank/buffer state, texture block swizzlers & cPS2VideoPlayer ----

pub const G_SWIZZLE_TBL4: u32 = 0x0034_0b10;
pub const G_SWIZZLE_TBL8: u32 = 0x0034_0f10;
pub const STR_PS2_VIDEO_BUF: u32 = 0x003b_8c90;
pub const VT_PS2_VIDEO_PLAYER: u32 = 0x003b_8d00;

pub const PAD_LATCH_BUTTONS: u32 = 0x0017_a658;
pub const INPUT_RECORDER_PLAYBACK: u32 = 0x0017_a740;
pub const INPUT_GET_DEVICE: u32 = 0x0017_a830;
pub const GFX_VIF1_INTERRUPT: u32 = 0x001c_0c70;
pub const GFX_RENDER_THREAD: u32 = 0x001e_4140;
pub const VIDEO_PLAYER_DTOR: u32 = 0x002b_ab58;
pub const EAMEM_ALLOC_ALIGNED: u32 = 0x002c_cf50;
pub const EAMEM_FREE: u32 = 0x002c_cfc0;
pub const ADD_INTC_HANDLER: u32 = 0x0030_64c0;
pub const I_SIGNAL_SEMA: u32 = 0x0030_6810;
pub const ENABLE_INTC: u32 = 0x0030_7270;

/// `Gfx_InstallVif1Handler` 0x1c08a8(this): disable INTC 5, register `Gfx_Vif1Interrupt` (`0x1c0c70`), store
/// handler id at `*(this)`, and re-enable INTC 5.
pub fn gfx_install_vif1_handler(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    env.call(m, DISABLE_INTC, &[5]);
    let id = env.call(m, ADD_INTC_HANDLER, &[5, GFX_VIF1_INTERRUPT, 0]);
    m.w32(this, id);
    env.call(m, ENABLE_INTC, &[5]);
}

/// `Gfx_RemoveVif1Handler` 0x1c08f0(this): disable INTC 5 and remove handler `*(this)`.
pub fn gfx_remove_vif1_handler(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    env.call(m, DISABLE_INTC, &[5]);
    env.call(m, REMOVE_INTC_HANDLER, &[5, m.r32(this)]);
}

/// `Gfx_ResetVif1IrqCounts` 0x1c0990(this): zero the 3 pairs of counters at `this+0xc..+0x24`.
pub fn gfx_reset_vif1_irq_counts(m: &mut Mem, this: u32) {
    for i in 0..3u32 {
        m.w32(this + 0xc + i * 8, 0);
        m.w32(this + 0x10 + i * 8, 0);
    }
}

/// `Gfx_StartVif1Irq` 0x1c0920(this): reset ids `+0/+4/+8` to `-1`, install VIF1 handler, and reset IRQ counts.
pub fn gfx_start_vif1_irq(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    m.w32(this + 4, 0xffff_ffff);
    m.w32(this, 0xffff_ffff);
    m.w32(this + 8, 0xffff_ffff);
    gfx_install_vif1_handler(m, env, this);
    gfx_reset_vif1_irq_counts(m, this);
}

/// `Gfx_StopVif1Irq` 0x1c0958(this): remove VIF1 handler and reset ids `+0/+4/+8` to `-1`.
pub fn gfx_stop_vif1_irq(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    gfx_remove_vif1_handler(m, env, this);
    m.w32(this + 8, 0xffff_ffff);
    m.w32(this + 4, 0xffff_ffff);
    m.w32(this, 0xffff_ffff);
}

/// `Gfx_UpdateVif1Irq` 0x1c09c8: no-op.
pub fn gfx_update_vif1_irq() {}

/// `Gfx_OnVblankStart` 0x1e3fe0(this): increment vblank counter `+0x6f4`; if state `+0x6d8 == 4` and counter
/// reaches `+0x6f0`, transition to state 5, clear `+0x6f4`, and `iSignalSema(*(this+0x700))`.
pub fn gfx_on_vblank_start(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let cnt = (m.r32(this + 0x6f4) as i32).wrapping_add(1);
    let state = m.r32(this + 0x6d8);
    m.w32(this + 0x6f4, cnt as u32);
    if state == 4 && cnt >= (m.r32(this + 0x6f0) as i32) {
        m.w32(this + 0x6d8, 5);
        m.w32(this + 0x6f4, 0);
        env.call(m, I_SIGNAL_SEMA, &[m.r32(this + 0x700)]);
    }
}

/// `Gfx_OnVif1DmaDone` 0x1e4060(this): if state `+0x6d8 == 1`, set state 2 and `iSignalSema(*(this+0x700))`;
/// else if state == 3, set state 4.
pub fn gfx_on_vif1_dma_done(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let state = m.r32(this + 0x6d8);
    if state == 1 {
        m.w32(this + 0x6d8, 2);
        env.call(m, I_SIGNAL_SEMA, &[m.r32(this + 0x700)]);
    } else if state == 3 {
        m.w32(this + 0x6d8, 4);
    }
}

/// `Gfx_BeginBuffer` 0x1e40a0(this): check buffer slot `+0x6dc[*(+0x690)]`; if 0 mark 1 and return 1, if 1
/// return 1, else return 0.
pub fn gfx_begin_buffer(m: &mut Mem, this: u32) -> u32 {
    let slot = this
        .wrapping_add(0x6dc)
        .wrapping_add(m.r32(this + 0x690).wrapping_shl(2));
    let v = m.r32(slot);
    if v == 0 {
        m.w32(slot, 1);
        1
    } else if v == 1 {
        1
    } else {
        0
    }
}

/// `Gfx_FlushIfIdle` 0x1e40f0(this): when state `+0x6d8 == 0`, force-flush mesh cache (`0x1dec38`) and return 1;
/// else return 0.
pub fn gfx_flush_if_idle(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) -> u32 {
    if m.r32(this + 0x6d8) != 0 {
        return 0;
    }
    ps2_render_flush_mesh_cache(m, env, this, 1);
    1
}

/// `Gfx_RenderThreadEntry` 0x1e4120(this): call `Gfx_RenderThread(this)`.
pub fn gfx_render_thread_entry(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    env.call(m, GFX_RENDER_THREAD, &[this]);
}

/// `Tex_SwizzleBlock4` 0x1fb4e0(_this, src, dst): swizzle a 4-bpp 256-byte block using lookup table `0x340b10`
/// and return 0.
pub fn tex_swizzle_block4(m: &mut Mem, src: u32, dst: u32) -> u32 {
    let mut out_idx = 0u32;
    let mut row_src = src;
    for blk in 0..4u32 {
        let mut t3 = (blk & 1) << 7;
        for _ in 0..16u32 {
            let mut p0 = G_SWIZZLE_TBL4.wrapping_add(t3 << 2);
            let mut p1 = p0.wrapping_add(4);
            for _ in 0..4u32 {
                let idx0 = m.r32(p0);
                let idx1 = m.r32(p1);
                p0 = p0.wrapping_add(8);
                p1 = p1.wrapping_add(8);
                t3 = t3.wrapping_add(2);
                let s0 = (idx0 & 1) << 2;
                let s1 = (idx1 & 1) << 2;
                let nib0 = ((m.r8(row_src.wrapping_add(idx0 >> 1)) as u32) & (0xf << s0)) >> s0;
                let nib1 = ((m.r8(row_src.wrapping_add(idx1 >> 1)) as u32) & (0xf << s1)) >> s1;
                m.w8(dst.wrapping_add(out_idx), (nib0 | (nib1 << 4)) as u8);
                out_idx += 1;
            }
        }
        row_src = row_src.wrapping_add(0x40);
    }
    0
}

/// `Tex_SwizzleBlock8` 0x1fb600(_this, src, dst): swizzle an 8-bpp 256-byte block using lookup table `0x340f10`
/// and return 0.
pub fn tex_swizzle_block8(m: &mut Mem, src: u32, dst: u32) -> u32 {
    let mut out_idx = 0u32;
    let mut row_src = src;
    for blk in 0..4u32 {
        let mut t1 = (blk & 1) << 6;
        for _ in 0..16u32 {
            let mut p = G_SWIZZLE_TBL8.wrapping_add(t1 << 2);
            for _ in 0..4u32 {
                let off = m.r32(p);
                p = p.wrapping_add(4);
                t1 = t1.wrapping_add(1);
                let b = m.r8(row_src.wrapping_add(off));
                m.w8(dst.wrapping_add(out_idx), b);
                out_idx += 1;
            }
        }
        row_src = row_src.wrapping_add(0x40);
    }
    0
}

/// `PS2VideoPlayer_Init` 0x2ba098(this, sp): set vtable `0x3b8d00`, clear screen color via `gfx` `+0x6c`, save
/// previous display mode (`+0x44`), allocate `0x5400`-byte 128-aligned frame buffer, switch to 512×448 24-bit
/// mode (`+0x3c`/`+0x2c`), and set `gfx+0x6f0 = 1`.
pub fn ps2_video_player_init(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, sp: u32) -> u32 {
    let gfx = m.r32(m.r32(G_APP) + 0x724);
    m.w32(this, VT_PS2_VIDEO_PLAYER);
    m.w32(sp, 0);
    m.w32(sp + 4, 0);
    m.w32(sp + 8, 0);
    call_gfx_vf(m, env, gfx, 0x68, &[sp]);
    m.w32(gfx + 0x668, 0);
    let old_mode = call_gfx_vf(m, env, gfx, 0x40, &[]);
    m.w32(this + 4, old_mode);
    m.w32(this + 0x18, 0x200);
    m.w32(this + 0x1c, 0x1c0);
    let buf = env.call(m, EAMEM_ALLOC_ALIGNED, &[STR_PS2_VIDEO_BUF, 0x5400, 0x80, 0, 0]);
    m.w32(this + 0x20, buf);
    let mode = call_gfx_vf(m, env, gfx, 0x38, &[m.r32(this + 0x18), m.r32(this + 0x1c), 0x18, 0x18]);
    call_gfx_vf(m, env, gfx, 0x28, &[mode]);
    m.w32(gfx + 0x6f0, 1);
    this
}

/// `cPS2VideoPlayer::~cPS2VideoPlayer` 0x2ba190(this, flags, sp): restore vtable `0x3b8d00`, free `*(this+0x20)`,
/// clear screen color via `gfx` `+0x6c`, restore previous display mode `*(this+4)` via `+0x2c`, set
/// `gfx+0x668 = 1`, `gfx+0x6f0 = 1`, and call `cVideoPlayer::~cVideoPlayer`.
pub fn ps2_video_player_dtor(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32, sp: u32) {
    m.w32(this, VT_PS2_VIDEO_PLAYER);
    env.call(m, EAMEM_FREE, &[m.r32(this + 0x20)]);
    let gfx = m.r32(m.r32(G_APP) + 0x724);
    m.w32(sp, 0);
    m.w32(sp + 4, 0);
    m.w32(sp + 8, 0);
    call_gfx_vf(m, env, gfx, 0x68, &[sp]);
    m.w32(gfx + 0x668, 1);
    call_gfx_vf(m, env, gfx, 0x28, &[m.r32(this + 4)]);
    m.w32(gfx + 0x6f0, 1);
    env.call(m, VIDEO_PLAYER_DTOR, &[this, flags]);
}

/// `cPS2VideoPlayer::vf2_2ba9f8` 0x2ba9f8(this): poll up to 10 queued input events via `InputRecorder_Playback`;
/// when skippable (`+0xc != 0`), set `+8 = 1` if pad 0 or pad 1 pressed key `0xd` or `0x64`; latch buttons on 10th.
pub fn ps2_video_player_poll_input(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let mut count = 0i32;
    loop {
        let inp = m.r32(m.r32(G_APP) + 0x24);
        if env.call(m, INPUT_RECORDER_PLAYBACK, &[inp]) == 0 {
            break;
        }
        if m.r32(this + 0xc) != 0 {
            let mut skip = false;
            for &(pad, key) in &[(0u32, 0xd), (0, 0x64), (1, 0xd), (1, 0x64)] {
                let inp2 = m.r32(m.r32(G_APP) + 0x24);
                let dev = env.call(m, INPUT_GET_DEVICE, &[inp2, pad]);
                if m.r32(dev + 0x2c) == key {
                    skip = true;
                    break;
                }
            }
            if skip {
                m.w32(this + 8, 1);
            }
        }
        count += 1;
        if count >= 10 {
            let inp3 = m.r32(m.r32(G_APP) + 0x24);
            env.call(m, PAD_LATCH_BUTTONS, &[inp3]);
            break;
        }
    }
}

/// `cPS2VideoPlayer::vf4_2baaf8` 0x2baaf8(this): return `*(this+0x10)`.
pub fn ps2_video_player_vf4(m: &Mem, this: u32) -> u32 {
    m.r32(this + 0x10)
}

/// `cPS2VideoPlayer::vf5_2bab00` 0x2bab00(this): return `*(this+8)`.
pub fn ps2_video_player_vf5(m: &Mem, this: u32) -> u32 {
    m.r32(this + 8)
}

// ---- Row G7w: mesh creation, VRAM stats, RefPack texture upload, StripPacket, viewport pop, state apply, rotate ----

pub const G_DISPLAY_MODES: u32 = 0x0033_f018;
pub const STR_GRID_MESH: u32 = 0x0039_3258;
pub const STR_VRAM_FMT: u32 = 0x0039_3268;
pub const STR_REFPACK_TMP: u32 = 0x0039_3550;

pub const TEXMAN_UPLOAD_PIXELS: u32 = 0x001c_1d58;
pub const GFX_LOAD_IMAGE: u32 = 0x001e_4eb8;
pub const PS2_GRID_MESH_INIT: u32 = 0x001e_64d8;
pub const PS2_RENDER_SUBMIT: u32 = 0x001e_8838;
pub const MATH_SIN_COS: u32 = 0x0025_0c10;
pub const REFPACK_DECODE: u32 = 0x002c_31b0;
pub const MEM_MOVE: u32 = 0x002c_e228;
pub const SPRINTF: u32 = 0x002f_ca28;
pub const FLUSH_CACHE: u32 = 0x0030_6a60;

fn w64(m: &mut Mem, at: u32, v: u64) {
    m.w32(at, v as u32);
    m.w32(at.wrapping_add(4), (v >> 32) as u32);
}

/// `cPS2GraphicsMan::vf68_1decf0` 0x1decf0(this, a1, a2, flags): allocate a `0x58`-byte `cPS2GridMesh` if the
/// mesh cache has a free node, initialize via `PS2GridMesh_Init`, optionally validate via virtual `+0x14`
/// (deleting on failure), and link onto live list 1.
pub fn ps2_gfx_create_grid_mesh(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    a1: u32,
    a2: u32,
    flags: u32,
) -> u32 {
    if m.r32(this + 0x1d7c) == 0 {
        return 0;
    }
    let p = if (flags & 0x4000_0000) != 0 {
        env.call(m, MEMPOOL_ALLOC, &[G_SCRIPT_POOL, 0x58, flags, STR_GRID_MESH, 0, 0])
    } else {
        env.call(m, EAMEM_ALLOC, &[STR_GRID_MESH, 0x58, flags & 0x03ff_ffff])
    };
    if p != 0 {
        let fill = if (flags as i32) < 0 { 0 } else { 0xdead_c0de };
        eamem::set(m, p, fill, 0x58);
    }
    let mesh = env.call(m, PS2_GRID_MESH_INIT, &[p, a1, a2, this, flags]);
    if (flags & 0x2000_0000) != 0 {
        if mesh == 0 {
            return 0;
        }
        let vt = m.r32(mesh);
        let adj = m.r16(vt + 0x10) as i16 as i32 as u32;
        let f = m.r32(vt + 0x14);
        if env.call(m, f, &[mesh.wrapping_add(adj)]) == 0 {
            let vt2 = m.r32(mesh);
            let adj2 = m.r16(vt2 + 8) as i16 as i32 as u32;
            let f2 = m.r32(vt2 + 0xc);
            env.call(m, f2, &[mesh.wrapping_add(adj2), 3]);
            return 0;
        }
    }
    let node = m.r32(this + 0x1d70);
    m.w32(node + 8, mesh);
    m.w32(mesh + 0x54, node);
    m.w32(node + 0x10, 0);
    ps2_render_link_mesh(m, this, node, 1);
    mesh
}

/// `Render_FormatVramStats` 0x1e04b8(this): bind display-mode table `0x33f018` (`+0x64c = 1`, `+0x654 = 0x33f018`)
/// and format each entry's resolution, bpp, and VRAM size via `sprintf` (`0x2fca28`).
pub fn render_format_vram_stats(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    m.w32(this + 0x64c, 1);
    m.w32(this + 0x654, G_DISPLAY_MODES);
    let mut i = 0i32;
    loop {
        let entry = G_DISPLAY_MODES.wrapping_add((i as u32).wrapping_mul(0x94));
        let psm = m.r32(entry + 0x88);
        let bpp = if psm == 2 {
            16u32
        } else if psm == 1 {
            24
        } else {
            32
        };
        let w = m.r32(entry + 0x80) as i32;
        let h = m.r32(entry + 0x84) as i32;
        let zpsm = m.r32(entry + 0x8c) as i32;
        let blocks = render_calc_tex_vram_size(w, h, psm, zpsm);
        let kb_f = F(((blocks << 8) as i32) as f32) * F(f32::from_bits(0x3a80_0000));
        let kb_d = (kb_f.0 as f64).to_bits();
        env.call(
            m,
            SPRINTF,
            &[
                entry,
                STR_VRAM_FMT,
                m.r32(entry + 0x80),
                m.r32(entry + 0x84),
                bpp,
                kb_d as u32,
                (kb_d >> 32) as u32,
            ],
        );
        i += 1;
        if i >= (m.r32(this + 0x64c) as i32) {
            break;
        }
    }
}

fn upload_shape_maybe_refpack(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    idx: u32,
    shp: u32,
    clut: u32,
) {
    if m.r8(shp + 0x10) == 0x10 && m.r8(shp + 0x11) == 0xfb {
        let uncomp = ((m.r8(shp + 0x12) as u32) << 16)
            | ((m.r8(shp + 0x13) as u32) << 8)
            | (m.r8(shp + 0x14) as u32);
        let alloc_sz = uncomp.wrapping_add(0x10);
        let tmp = env.call(m, EAMEM_ALLOC, &[STR_REFPACK_TMP, alloc_sz, 0x10]);
        if tmp != 0 {
            eamem::set(m, tmp, 0, alloc_sz);
        }
        env.call(m, MEM_MOVE, &[tmp, shp, 0x10]);
        let dst = tmp.wrapping_add(0x10);
        env.call(m, REFPACK_DECODE, &[shp.wrapping_add(0x10), dst, 1]);
        let b0 = m.r8(tmp) & 0x7f;
        m.w8(tmp, b0);
        env.call(m, TEXMAN_UPLOAD_PIXELS, &[m.r32(this + 0x47c), dst, clut, idx]);
        env.call(m, EAMEM_FREE, &[tmp]);
    } else {
        env.call(
            m,
            TEXMAN_UPLOAD_PIXELS,
            &[m.r32(this + 0x47c), shp.wrapping_add(0x10), clut, idx],
        );
    }
}

/// `cPS2GraphicsMan::vf43_1e11d0` 0x1e11d0(this, idx, shp): derive CLUT pointer from `(w0 >> 8) + 0x10`, decompress
/// RefPack (`0x10 0xfb`) if compressed, and upload pixels via `TexMan_UploadPixels`.
pub fn ps2_gfx_upload_shape(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, idx: u32, shp: u32) {
    let w0 = m.r32(shp) as i32;
    let clut = if (w0 as u32 & 0xffff_ff00) != 0 {
        let t = shp.wrapping_add((w0 >> 8) as u32);
        if t != 0 {
            t.wrapping_add(0x10)
        } else {
            0
        }
    } else {
        0
    };
    upload_shape_maybe_refpack(m, env, this, idx, shp, clut);
}

/// `cPS2GraphicsMan::vf44_1e1358` 0x1e1358(this, idx, shp, clut): decompress RefPack (`0x10 0xfb`) if compressed
/// and upload pixels via `TexMan_UploadPixels` with explicit `clut`.
pub fn ps2_gfx_upload_shape_with_clut(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    idx: u32,
    shp: u32,
    clut: u32,
) {
    upload_shape_maybe_refpack(m, env, this, idx, shp, clut);
}

/// `cPS2GraphicsMan::vf85_1e2948` 0x1e2948(_this, obj, out_n, out_p, out_uv): unpack 4 vertices of quantized
/// `i16` normals (`+0x100`), positions (`+0xd0`) scaled by `0x3800_0100`, and UVs (`+0x90`) scaled by `0x3980_0000`.
pub fn ps2_gfx_unpack_quad_verts(m: &mut Mem, obj: u32, out_n: u32, out_p: u32, out_uv: u32) {
    let base = m.r32(m.r32(m.r32(obj + 0x28)) + 0xc);
    let k1 = F(f32::from_bits(0x3800_0100));
    let k2 = F(f32::from_bits(0x3980_0000));
    for i in 0..4u32 {
        for k in 0..3u32 {
            let vn = F((m.r16(base + 0x100 + i * 6 + k * 2) as i16) as f32) * k1;
            m.w32(out_n + i * 12 + k * 4, vn.0.to_bits());
            let vp = F((m.r16(base + 0xd0 + i * 6 + k * 2) as i16) as f32) * k1;
            m.w32(out_p + i * 12 + k * 4, vp.0.to_bits());
        }
        for k in 0..2u32 {
            let vu = F((m.r16(base + 0x90 + i * 4 + k * 2) as i16) as f32) * k2;
            m.w32(out_uv + i * 8 + k * 4, vu.0.to_bits());
        }
    }
}

/// `Gfx_LoadImageToFrame` 0x1e4e20(this, a1, a2, a3, t0, t1): `FlushCache(0)`, call `Gfx_LoadImage` with active
/// framebuffer base `*(this+0x6d0) << 5` and dimensions `+0x698`/`+0x6a0`, and return `1`.
#[allow(clippy::too_many_arguments)]
pub fn gfx_load_image_to_frame(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
    t1: u32,
) -> u32 {
    env.call(m, FLUSH_CACHE, &[0]);
    env.call(
        m,
        GFX_LOAD_IMAGE,
        &[
            this,
            t1,
            m.r32(this + 0x6d0) << 5,
            a3,
            t0,
            m.r32(this + 0x698),
            m.r32(this + 0x6a0),
            a1,
            a2,
        ],
    );
    1
}

fn strip_finish_current(m: &mut Mem, this: u32) {
    let cur_ptr_addr = m.r32(this);
    let n_verts = m.r32(this + 0xc);
    if (n_verts & 1) != 0 {
        let p = m.r32(cur_ptr_addr);
        w64(m, p, 0);
        m.w32(cur_ptr_addr, p.wrapping_add(8));
    }
    let hdr = m.r32(this + 8);
    w64(m, hdr, 0x1400_0000_0000_0001u64);
    w64(m, hdr + 8, 0);
    w64(m, hdr + 0x10, 0x4a);
    w64(m, hdr + 0x18, 0);
    w64(m, hdr + 0x20, 0x3400_0000_0000_8000u64 | (n_verts as u64));
    w64(m, hdr + 0x28, 0x521);
    m.w32(this + 8, hdr.wrapping_add(0x30));
}

fn strip_write_vertex(m: &mut Mem, dst: u32, vtx: u32, pos: u32) {
    let r = m.r32(vtx + 0x10) as u64;
    let g = m.r32(vtx + 0x14) as u64;
    let b = m.r32(vtx + 0x18) as u64;
    let a = m.r32(vtx + 0x1c) as u64;
    let q_bits = (m.r32(pos + 0xc) as u64) << 32;
    w64(m, dst, r | (g << 8) | (b << 16) | (a << 24) | q_bits);

    let q = F(f32::from_bits(m.r32(pos + 0xc)));
    let u = (F(f32::from_bits(m.r32(vtx))) * q).0.to_bits() as i32 as i64 as u64;
    let v = ((F(f32::from_bits(m.r32(vtx + 4))) * q).0.to_bits() as u64) << 32;
    w64(m, dst + 8, u | v);

    let x = (f32::from_bits(m.r32(pos)) as i32) as i64 as u64;
    let y = ((f32::from_bits(m.r32(pos + 4)) as i32) as i64 as u64) << 16;
    let z = (((F(f32::from_bits(m.r32(pos + 8))) * q).0 as i32) as u64) << 32;
    w64(m, dst + 0x10, x | y | z);
}

/// `StripPacket_Begin` 0x1e7e08(this, vtx, pos): reserve DMA/GIF header if first strip (or finalize prior strip),
/// open a new 0x30-byte strip header at current cursor, and emit the first vertex.
pub fn strip_packet_begin(m: &mut Mem, this: u32, vtx: u32, pos: u32) {
    let cur_ptr_addr = m.r32(this);
    if m.r32(this + 4) == 0 {
        let p = m.r32(cur_ptr_addr);
        m.w32(this + 4, p);
        m.w32(cur_ptr_addr, p.wrapping_add(0x20));
    } else if m.r32(this + 8) != 0 {
        strip_finish_current(m, this);
    }
    let cur = m.r32(cur_ptr_addr);
    m.w32(this + 0xc, 0);
    m.w32(this + 8, cur);
    strip_write_vertex(m, cur.wrapping_add(0x30), vtx, pos);
    m.w32(cur_ptr_addr, cur.wrapping_add(0x48));
    m.w32(this + 0xc, 1);
}

/// `StripPacket_AddVertex` 0x1e7fc0(this, vtx, pos): append a 24-byte GIF strip vertex and increment `*(this+0xc)`.
pub fn strip_packet_add_vertex(m: &mut Mem, this: u32, vtx: u32, pos: u32) {
    let cur_ptr_addr = m.r32(this);
    let cur = m.r32(cur_ptr_addr);
    strip_write_vertex(m, cur, vtx, pos);
    m.w32(cur_ptr_addr, cur.wrapping_add(0x18));
    m.w32(this + 0xc, m.r32(this + 0xc).wrapping_add(1));
}

/// `StripPacket_Destroy` 0x1e80a0(this, flags): close active strip, patch DMA/VIF direct tag at `*(this+4)`,
/// submit packet via `PS2Render_Submit`, and `Mem_Delete(this)` if `flags & 1 != 0`.
pub fn strip_packet_destroy(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, flags: u32) {
    if m.r32(this + 4) != 0 {
        if m.r32(this + 8) != 0 {
            strip_finish_current(m, this);
        }
        let pkt = m.r32(this + 4);
        let cur_ptr_addr = m.r32(this);
        let end = m.r32(cur_ptr_addr);
        m.w32(cur_ptr_addr, end.wrapping_add(0x10));
        let diff = end.wrapping_sub(pkt) as i32;
        let qwc = ((diff >> 3).wrapping_add(((diff as u32) >> 31) as i32)) >> 1;
        let tag0 = ((qwc.wrapping_sub(1) as i64) as u64) | 0x1000_0000u64;
        let tag1 = (((qwc.wrapping_sub(2) as u32) | 0x5000_0000u32) as u64) << 32;
        w64(m, pkt, tag0);
        w64(m, pkt + 8, 0);
        w64(m, pkt + 0x10, 0);
        w64(m, pkt + 0x18, tag1);
        let gfx = m.r32(m.r32(G_APP) + 0x724);
        env.call(m, PS2_RENDER_SUBMIT, &[gfx, m.r32(this + 4), end, 0]);
    }
    if (flags & 1) != 0 {
        env.call(m, MEM_DELETE, &[this]);
    }
}

/// `cPS2GraphicsMan::vf17_1e8c18` 0x1e8c18(this): pop viewport/projection stack (`+0xe4 -= 1`), restore viewport
/// via virtual `+0x9c`, and restore ortho (`+0xb4`, when `*(entry) != 0`) or perspective (`+0xac`) projection.
pub fn ps2_gfx_pop_viewport(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    let idx = m.r32(this + 0xe4).wrapping_sub(1);
    m.w32(this + 0xe4, idx);
    let e = this.wrapping_add(0x14).wrapping_add(idx.wrapping_mul(0x34));
    call_gfx_vf(
        m,
        env,
        this,
        0x98,
        &[m.r32(e + 4), m.r32(e + 8), m.r32(e + 0xc), m.r32(e + 0x10)],
    );
    if m.r32(e) != 0 {
        call_gfx_vf(
            m,
            env,
            this,
            0xb0,
            &[
                m.r32(e + 0x24),
                m.r32(e + 0x28),
                m.r32(e + 0x2c),
                m.r32(e + 0x30),
                m.r32(e + 0x14),
                m.r32(e + 0x18),
            ],
        );
    } else {
        call_gfx_vf(m, env, this, 0xa8, &[m.r32(e + 0x1c), m.r32(e + 0x14), m.r32(e + 0x18)]);
    }
}

/// `cPS2GraphicsMan::vf54_1e9508` 0x1e9508(this, state): apply all 9 render-state fields from `state+0..+0x30`
/// via virtuals `+0x1c4`, `+0x1cc`, `+0x1d4`, `+0x1e4`, `+0x1ec`, `+0x1f4` (×2), `+0x1fc` (×2).
pub fn ps2_gfx_apply_state_block(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, st: u32) {
    call_gfx_vf(m, env, this, 0x1c0, &[m.r32(st)]);
    call_gfx_vf(m, env, this, 0x1c8, &[m.r32(st + 4), m.r32(st + 8), m.r32(st + 0xc)]);
    call_gfx_vf(m, env, this, 0x1d0, &[m.r32(st + 0x10)]);
    call_gfx_vf(m, env, this, 0x1e0, &[m.r32(st + 0x14)]);
    call_gfx_vf(m, env, this, 0x1e8, &[m.r32(st + 0x18), m.r32(st + 0x1c)]);
    call_gfx_vf(m, env, this, 0x1f0, &[m.r32(st + 0x20), 0]);
    call_gfx_vf(m, env, this, 0x1f0, &[m.r32(st + 0x24), 1]);
    call_gfx_vf(m, env, this, 0x1f8, &[m.r32(st + 0x28), 0]);
    call_gfx_vf(m, env, this, 0x1f8, &[m.r32(st + 0x2c), 1]);
}

/// `cPS2GraphicsMan::vf34_1e9708` 0x1e9708(this, axis, angle_f12): build Rodrigues rotation matrix for `(axis,
/// angle_f12)` via `Math_SinCos`, post-multiply `*(this+0x3f4)` in place, and clear dirty flag `*(this+0x17d0)`.
pub fn ps2_gfx_mat_rotate_axis(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    axis: u32,
    angle_f12: f32,
    sp: u32,
) {
    let sin_ptr = sp.wrapping_add(0x40);
    let cos_ptr = sp.wrapping_add(0x44);
    env.call(m, MATH_SIN_COS, &[sin_ptr, cos_ptr, angle_f12.to_bits()]);
    let s = F(f32::from_bits(m.r32(sin_ptr)));
    let c = F(f32::from_bits(m.r32(cos_ptr)));
    let t = F(1.0) - c;
    let ax = F(f32::from_bits(m.r32(axis)));
    let ay = F(f32::from_bits(m.r32(axis + 4)));
    let az = F(f32::from_bits(m.r32(axis + 8)));
    let tx = t * ax;
    let ty = t * ay;
    let tz = t * az;
    let sx = s * ax;
    let sy = s * ay;
    let sz = s * az;
    let rot = [
        [tx * ax + c, ty * ax - sz, tz * ax + sy, F(0.0)],
        [tx * ay + sz, ty * ay + c, tz * ay - sx, F(0.0)],
        [tx * az - sy, ty * az + sx, tz * az + c, F(0.0)],
        [F(0.0), F(0.0), F(0.0), F(1.0)],
    ];
    let mat_ptr = m.r32(this + 0x3f4);
    let lhs = read_m4(m, mat_ptr);
    let out = [
        transform_v4(&lhs, rot[0]),
        transform_v4(&lhs, rot[1]),
        transform_v4(&lhs, rot[2]),
        transform_v4(&lhs, rot[3]),
    ];
    write_m4(m, mat_ptr, out);
    m.w32(this + 0x17d0, 0);
}

// ---- Row G7x: cPS2GridMesh init, batch split, DMA/VIF packet build, attribute pack & draw virtuals ----

pub const STR_GRID_MESH_BUF: u32 = 0x0039_35b8;

pub const PS2DRAW_SELECT_MATRIX_SET: u32 = 0x001c_4650;
pub const PS2DRAW_SELECT_VIEWPORT: u32 = 0x001c_4c38;

fn r64(m: &Mem, at: u32) -> u64 {
    (m.r32(at) as u64) | ((m.r32(at.wrapping_add(4)) as u64) << 32)
}

fn mul_m4(lhs: &[V4; 4], rhs: &[V4; 4]) -> [V4; 4] {
    [
        transform_v4(lhs, rhs[0]),
        transform_v4(lhs, rhs[1]),
        transform_v4(lhs, rhs[2]),
        transform_v4(lhs, rhs[3]),
    ]
}

/// `PS2GridMesh_SplitBatches` 0x1e7298(this, strips, strip_verts): partition `strips` into VU1 batches fitting
/// under 0xde quadwords (`+4/+8/+c` per batch, count at `+0x1c`), compute total DMA packet quadwords at `+0x30`,
/// and return byte size `*(this+0x30) << 4`.
pub fn ps2_grid_mesh_split_batches(m: &mut Mem, this: u32, strips: u32, strip_verts: u32) -> u32 {
    let strip_cost = strip_verts.wrapping_mul(3).wrapping_add(1);
    m.w32(this + 0x1c, 0);
    m.w32(this + 8, 0);
    m.w32(this + 0xc, 0);
    let mut rem = strips;
    loop {
        let b = m.r32(this + 0x1c);
        if b == 0 {
            m.w32(this + 4, 12);
        } else {
            m.w32(this + 4 + b.wrapping_mul(12), 1);
        }
        let b = m.r32(this + 0x1c);
        let off = b.wrapping_mul(12);
        let q = m.r32(this + 4 + off).wrapping_add(m.r32(this + 8 + off));
        m.w32(this + 4 + off, q);
        let b = m.r32(this + 0x1c);
        let off = b.wrapping_mul(12);
        let vc = m.r32(this + 0xc + off);
        let q = m.r32(this + 4 + off).wrapping_add(vc.wrapping_mul(3));
        m.w32(this + 4 + off, q);
        let b = m.r32(this + 0x1c);
        let off = b.wrapping_mul(12);
        let cand = m.r32(this + 4 + off).wrapping_add(strip_cost);
        if (cand as i32) < 0xde {
            m.w32(this + 4 + off, cand);
            rem = rem.wrapping_sub(1);
            let b = m.r32(this + 0x1c);
            let sc_addr = this + 8 + b.wrapping_mul(12);
            m.w32(sc_addr, m.r32(sc_addr).wrapping_add(1));
            let b = m.r32(this + 0x1c);
            let vc_addr = this + 0xc + b.wrapping_mul(12);
            m.w32(vc_addr, m.r32(vc_addr).wrapping_add(strip_verts));
            if rem == 0 {
                m.w32(this + 0x1c, m.r32(this + 0x1c).wrapping_add(1));
            }
        } else {
            let nb = b.wrapping_add(1);
            m.w32(this + 0x1c, nb);
            m.w32(this + 8 + nb.wrapping_mul(12), 0);
            let b2 = m.r32(this + 0x1c);
            m.w32(this + 0xc + b2.wrapping_mul(12), 0);
        }
        if (rem as i32) <= 0 {
            break;
        }
    }
    m.w32(this + 0x30, 1);
    let nb = m.r32(this + 0x1c) as i32;
    for i in 0..nb {
        let off = (i as u32).wrapping_mul(12);
        let sc = m.r32(this + 8 + off) as i32;
        let vc = m.r32(this + 0xc + off) as i32;
        let q1 = (sc / 8) + 4 + if ((sc << 1) & 0xf) != 0 { 1 } else { 0 };
        let q2 = (vc / 4) + 3 + if ((vc << 2) & 0xf) != 0 { 1 } else { 0 };
        let nb6 = vc.wrapping_mul(6);
        let q3 = (nb6 / 16) + 3 + if (nb6 & 0xf) != 0 { 1 } else { 0 };
        let pb6 = vc.wrapping_mul(6);
        let q4 = (pb6 / 16) + 1 + if (pb6 & 0xf) != 0 { 1 } else { 0 };
        let sum = (q1 + q2 + q3 + q4 + 1) as u32;
        m.w32(this + 0x30, m.r32(this + 0x30).wrapping_add(sum));
    }
    let total = m.r32(this + 0x30).wrapping_add(2);
    m.w32(this + 0x30, total);
    total << 4
}

/// `PS2GridMesh_BuildPacket` 0x1e74e8(this, _strips, strip_verts, strip_tbl, pkt_buf): zero-fill `pkt_buf`, emit
/// the DMAcnt/VIF1 UNPACK/MSCAL/DMAret packet for every batch, and populate the 16-byte strip-pointer table at
/// `strip_tbl`.
pub fn ps2_grid_mesh_build_packet(
    m: &mut Mem,
    this: u32,
    _strips: u32,
    strip_verts: u32,
    strip_tbl: u32,
    pkt_buf: u32,
) {
    let mscal0 = 0x130u32 >> 3;
    let mscal1 = 0x1e0u32 >> 3;
    eamem::set(m, pkt_buf, 0, m.r32(this + 0x30) << 4);
    let mut p = pkt_buf;
    let qwc_hdr = m.r32(this + 0x30).wrapping_sub(3) as i32 as i64 as u64;
    w64(m, p, qwc_hdr | 0x1000_0000);
    w64(m, p + 8, 0);
    p = p.wrapping_add(0x10);

    let nb = m.r32(this + 0x1c) as i32;
    let mut strip_idx = 0u32;
    for b in 0..nb {
        let base_vu = if b == 0 { 0xbu32 } else { 0u32 };
        let off = (b as u32).wrapping_mul(12);
        let sc = m.r32(this + 8 + off);
        let vc = m.r32(this + 0xc + off);

        // Batch header + GIFtag + strip-length unpack header.
        w64(m, p, 0x0100_0101u64 << 32);
        w64(m, p + 8, ((0x6c02_8000u32 | base_vu) as u64) << 32);
        let gif_lo = (vc as i32 as i64 as u64) | 0x8000u64 | 0x302e_4000_0000_0000u64;
        w64(m, p + 0x10, gif_lo);
        w64(m, p + 0x18, 0x412u64);
        w64(m, p + 0x20, sc as i32 as i64 as u64);
        w64(m, p + 0x28, vc as i32 as i64 as u64);
        w64(m, p + 0x30, 0x0100_0101u64 << 32);
        w64(
            m,
            p + 0x38,
            ((0x6600_8000u32 | (base_vu + 2) | (sc << 16)) as u64) << 32,
        );
        p = p.wrapping_add(0x40);

        // Strip length pairs: ((strip_verts & 0xff) * 3, 0).
        let sc_i = sc as i32;
        if sc_i > 0 {
            let len_byte = ((strip_verts & 0xff).wrapping_mul(3)) as u8;
            let mut cur = p;
            for _ in 0..sc_i {
                m.w8(cur, len_byte);
                m.w8(cur + 1, 0);
                cur = cur.wrapping_add(2);
            }
        }
        let sc_q = (sc_i / 8) + if ((sc_i << 1) & 0xf) != 0 { 1 } else { 0 };
        p = p.wrapping_add((sc_q as u32) << 4);

        // UV block.
        let vu_off = sc.wrapping_add(2);
        let uv_vu = base_vu.wrapping_add(vu_off);
        let norm_vu = base_vu.wrapping_add(1).wrapping_add(vu_off);
        let pos_vu = base_vu.wrapping_add(2).wrapping_add(vu_off);
        let vc_i = vc as i32;

        w64(m, p, 0x3000_0000_0500_0000u64);
        w64(m, p + 8, 0);
        w64(m, p + 0x10, 0x0000_1000_0000_1000u64);
        w64(m, p + 0x18, 0x5050_5050_2000_0000u64);
        w64(m, p + 0x20, 0x0100_0103u64 << 32);
        w64(m, p + 0x28, ((0x7500_8000u32 | uv_vu | (vc << 16)) as u64) << 32);
        let uv_base = p.wrapping_add(0x30);
        let uv_q = (vc_i / 4) + if ((vc_i << 2) & 0xf) != 0 { 1 } else { 0 };
        p = uv_base.wrapping_add((uv_q as u32) << 4);

        // Normal block.
        w64(m, p, 0x3000_0000_0500_0000u64);
        w64(m, p + 8, 0);
        w64(m, p + 0x10, 0x0000_8000_0000_0000u64);
        w64(m, p + 0x18, 0x4040_4040_2000_0000u64);
        w64(m, p + 0x20, 0x0100_0103u64 << 32);
        w64(m, p + 0x28, ((0x7900_8000u32 | norm_vu | (vc << 16)) as u64) << 32);
        let norm_base = p.wrapping_add(0x30);
        let nb6 = vc_i.wrapping_mul(6);
        let norm_q = (nb6 / 16) + if (nb6 & 0xf) != 0 { 1 } else { 0 };
        p = norm_base.wrapping_add((norm_q as u32) << 4);

        // Position block.
        w64(m, p, 0x0100_0103u64 << 32);
        w64(m, p + 8, ((0x7900_8000u32 | pos_vu | (vc << 16)) as u64) << 32);
        let pos_base = p.wrapping_add(0x10);
        let pb6 = vc_i.wrapping_mul(6);
        let pos_q = (pb6 / 16) + if (pb6 & 0xf) != 0 { 1 } else { 0 };
        p = pos_base.wrapping_add((pos_q as u32) << 4);

        // MSCAL qword.
        w64(m, p, 0);
        let mscal = if b == 0 { mscal0 } else { mscal1 };
        w64(m, p + 8, ((0x1400_0000u32 | mscal) as u64) << 32);
        p = p.wrapping_add(0x10);

        // Populate strip table entries for this batch.
        for s in 0..sc_i {
            let e = strip_tbl.wrapping_add(strip_idx << 4);
            let voff = (s as u32).wrapping_mul(strip_verts);
            m.w32(e, strip_verts);
            m.w32(e + 4, pos_base.wrapping_add(voff.wrapping_mul(6)));
            m.w32(e + 8, uv_base.wrapping_add(voff << 2));
            m.w32(e + 0xc, norm_base.wrapping_add(voff.wrapping_mul(6)));
            strip_idx = strip_idx.wrapping_add(1);
        }
    }

    // DMAret + STCYCL(1,1) trailer.
    w64(m, p, 0x6000_0001u64);
    w64(m, p + 8, 0);
    w64(m, p + 0x10, 0);
    w64(m, p + 0x18, 0x0100_0101u64 << 32);
}

/// `PS2GridMesh_Init` 0x1e64d8(this, cols, rows, gfx, flags): set `cPS2GridMesh` vtable, split batches, allocate
/// double-buffered DMA packet + strip-table memory, fill with `0` or `0xdeadc0ed`, build both packets, and return
/// `this`.
pub fn ps2_grid_mesh_init(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    cols: u32,
    rows: u32,
    gfx: u32,
    flags: u32,
) -> u32 {
    let strips = rows.wrapping_sub(1);
    let strip_verts = cols << 1;
    m.w32(this, VT_PS2_GRID_MESH);
    m.w32(this + 0x4c, gfx);
    m.w16(this + 0x20, cols as u16);
    m.w16(this + 0x22, rows as u16);
    m.w32(this + 0x44, strips);
    m.w32(this + 0x48, strip_verts);
    let pkt_bytes = ps2_grid_mesh_split_batches(m, this, strips, strip_verts);
    let alloc_sz = (pkt_bytes << 1).wrapping_add(m.r32(this + 0x44) << 5);
    let buf = if (flags & 0x4000_0000) != 0 {
        env.call(m, MEMPOOL_ALLOC, &[G_SCRIPT_POOL, alloc_sz, flags, STR_GRID_MESH_BUF, 0, 0])
    } else {
        env.call(m, EAMEM_ALLOC, &[STR_GRID_MESH_BUF, alloc_sz, flags & 0x03ff_ffff])
    };
    if buf == 0 {
        m.w32(this + 0x24, 0);
        m.w32(this + 0x50, 0);
        return this;
    }
    let fill = if (flags as i32) < 0 { 0 } else { 0xdead_c0ed };
    eamem::set(m, buf, fill, alloc_sz);
    m.w32(this + 0x24, buf);
    let buf1 = buf.wrapping_add(pkt_bytes);
    let strips_now = m.r32(this + 0x44);
    let tbl0 = buf1.wrapping_add(pkt_bytes);
    let tbl1 = tbl0.wrapping_add(strips_now << 4);
    m.w32(this + 0x34, buf);
    m.w32(this + 0x38, buf1);
    m.w32(this + 0x3c, tbl0);
    m.w32(this + 0x40, tbl1);
    m.w32(this + 0x50, 1);
    ps2_grid_mesh_build_packet(m, this, strips_now, m.r32(this + 0x48), tbl0, buf);
    ps2_grid_mesh_build_packet(
        m,
        this,
        m.r32(this + 0x44),
        m.r32(this + 0x48),
        m.r32(this + 0x40),
        m.r32(this + 0x38),
    );
    m.w32(this + 0x2c, 0);
    m.w32(this + 0x28, 0xffff_ffff);
    this
}

/// `cPS2GridMesh::vf2_1e66e8` 0x1e66e8(this, pos_array): pack grid vertex positions into the back-buffer DMA
/// packet via `Vec3_PackShort` (`0x1e7da0`) and mark dirty (`+0x2c = 1`).
pub fn ps2_grid_mesh_set_positions(m: &mut Mem, this: u32, pos_array: u32) {
    let strips = m.r32(this + 0x44) as i32;
    let back_off = if m.r32(this + 0x28) < 1 { 4u32 } else { 0u32 };
    if strips > 0 {
        let mut cols = m.r16(this + 0x20) as u32;
        for row in 0..strips {
            let tbl = m.r32(this + 0x3c + back_off);
            let entry = tbl.wrapping_add((row as u32) << 4);
            let mut i0 = (row as u32).wrapping_mul(cols);
            let mut i1 = i0.wrapping_add(cols);
            let mut v_idx = 0u32;
            if cols != 0 {
                let mut c = 0u32;
                loop {
                    copies::vec3_pack_short(m, m.r32(entry + 4), v_idx, pos_array.wrapping_add(i0.wrapping_mul(12)));
                    i0 = i0.wrapping_add(1);
                    copies::vec3_pack_short(
                        m,
                        m.r32(entry + 4),
                        v_idx.wrapping_add(1),
                        pos_array.wrapping_add(i1.wrapping_mul(12)),
                    );
                    v_idx = v_idx.wrapping_add(2);
                    i1 = i1.wrapping_add(1);
                    c += 1;
                    cols = m.r16(this + 0x20) as u32;
                    if (c as i32) >= (cols as i32) {
                        break;
                    }
                }
            }
        }
    }
    m.w32(this + 0x2c, 1);
}

/// `cPS2GridMesh::vf3_1e6820` 0x1e6820(this, uv_array): pack grid UVs into the back-buffer DMA packet via
/// `GridMesh_PackUV` (`0x1e7cf8`) and mark dirty (`+0x2c = 1`).
pub fn ps2_grid_mesh_set_uvs(m: &mut Mem, this: u32, uv_array: u32) {
    let strips = m.r32(this + 0x44) as i32;
    let back_off = if m.r32(this + 0x28) < 1 { 4u32 } else { 0u32 };
    if strips > 0 {
        let mut cols = m.r16(this + 0x20) as u32;
        for row in 0..strips {
            let tbl = m.r32(this + 0x3c + back_off);
            let entry = tbl.wrapping_add((row as u32) << 4);
            let mut i0 = (row as u32).wrapping_mul(cols);
            let mut i1 = i0.wrapping_add(cols);
            let mut v_idx = 0u32;
            if cols != 0 {
                let mut c = 0u32;
                loop {
                    grid_mesh_pack_uv(m, m.r32(entry + 8), v_idx, uv_array.wrapping_add(i0 << 3));
                    i0 = i0.wrapping_add(1);
                    grid_mesh_pack_uv(
                        m,
                        m.r32(entry + 8),
                        v_idx.wrapping_add(1),
                        uv_array.wrapping_add(i1 << 3),
                    );
                    v_idx = v_idx.wrapping_add(2);
                    i1 = i1.wrapping_add(1);
                    c += 1;
                    cols = m.r16(this + 0x20) as u32;
                    if (c as i32) >= (cols as i32) {
                        break;
                    }
                }
            }
        }
    }
    m.w32(this + 0x2c, 1);
}

/// `cPS2GridMesh::vf4_1e6950` 0x1e6950(this, pos_array, norm_array): pack grid normals and positions into the
/// back-buffer DMA packet and mark dirty (`+0x2c = 1`).
pub fn ps2_grid_mesh_set_pos_norm(m: &mut Mem, this: u32, pos_array: u32, norm_array: u32) {
    let strips = m.r32(this + 0x44) as i32;
    let back_off = if m.r32(this + 0x28) < 1 { 4u32 } else { 0u32 };
    if strips > 0 {
        let mut cols = m.r16(this + 0x20) as u32;
        for row in 0..strips {
            let tbl = m.r32(this + 0x3c + back_off);
            let entry = tbl.wrapping_add((row as u32) << 4);
            let mut i0 = (row as u32).wrapping_mul(cols);
            let mut i1 = i0.wrapping_add(cols);
            let mut v_idx = 0u32;
            if cols != 0 {
                let mut c = 0u32;
                loop {
                    let s0 = i0.wrapping_mul(12);
                    grid_mesh_pack_normal(m, m.r32(entry + 0xc), v_idx, norm_array.wrapping_add(s0));
                    copies::vec3_pack_short(m, m.r32(entry + 4), v_idx, pos_array.wrapping_add(s0));
                    i0 = i0.wrapping_add(1);
                    let s1 = i1.wrapping_mul(12);
                    grid_mesh_pack_normal(
                        m,
                        m.r32(entry + 0xc),
                        v_idx.wrapping_add(1),
                        norm_array.wrapping_add(s1),
                    );
                    copies::vec3_pack_short(
                        m,
                        m.r32(entry + 4),
                        v_idx.wrapping_add(1),
                        pos_array.wrapping_add(s1),
                    );
                    v_idx = v_idx.wrapping_add(2);
                    i1 = i1.wrapping_add(1);
                    c += 1;
                    cols = m.r16(this + 0x20) as u32;
                    if (c as i32) >= (cols as i32) {
                        break;
                    }
                }
            }
        }
    }
    m.w32(this + 0x2c, 1);
}

fn pack_all_grid_attrs(m: &mut Mem, this: u32, back_off: u32, pos_array: u32, norm_array: u32, uv_array: u32) {
    let strips = m.r32(this + 0x44) as i32;
    if strips <= 0 {
        return;
    }
    let mut cols = m.r16(this + 0x20) as u32;
    for row in 0..strips {
        let tbl = m.r32(this + 0x3c + back_off);
        let entry = tbl.wrapping_add((row as u32) << 4);
        let mut i0 = (row as u32).wrapping_mul(cols);
        let mut i1 = i0.wrapping_add(cols);
        let mut v_idx = 0u32;
        if cols != 0 {
            let mut c = 0u32;
            loop {
                let s0 = i0.wrapping_mul(12);
                grid_mesh_pack_uv(m, m.r32(entry + 8), v_idx, uv_array.wrapping_add(i0 << 3));
                grid_mesh_pack_normal(m, m.r32(entry + 0xc), v_idx, norm_array.wrapping_add(s0));
                copies::vec3_pack_short(m, m.r32(entry + 4), v_idx, pos_array.wrapping_add(s0));
                i0 = i0.wrapping_add(1);
                let s1 = i1.wrapping_mul(12);
                grid_mesh_pack_uv(m, m.r32(entry + 8), v_idx.wrapping_add(1), uv_array.wrapping_add(i1 << 3));
                grid_mesh_pack_normal(m, m.r32(entry + 0xc), v_idx.wrapping_add(1), norm_array.wrapping_add(s1));
                copies::vec3_pack_short(m, m.r32(entry + 4), v_idx.wrapping_add(1), pos_array.wrapping_add(s1));
                v_idx = v_idx.wrapping_add(2);
                i1 = i1.wrapping_add(1);
                c += 1;
                cols = m.r16(this + 0x20) as u32;
                if (c as i32) >= (cols as i32) {
                    break;
                }
            }
        }
    }
}

/// `cPS2GridMesh::vf5_1e6ad8` 0x1e6ad8(this, pos_array, norm_array, uv_array): pack UVs, normals, and positions
/// into the back buffer (initializing `+0x28 = 0` and running a second pass on offset `+4` when `+0x28 < 0`) and
/// mark dirty (`+0x2c = 1`).
pub fn ps2_grid_mesh_set_all(m: &mut Mem, this: u32, pos_array: u32, norm_array: u32, uv_array: u32) {
    let mut cur = m.r32(this + 0x28) as i32;
    let first_fill = if cur < 0 {
        m.w32(this + 0x28, 0);
        cur = 0;
        true
    } else {
        false
    };
    let back_off = if (cur as u32) < 1 { 4u32 } else { 0u32 };
    pack_all_grid_attrs(m, this, back_off, pos_array, norm_array, uv_array);
    if first_fill {
        pack_all_grid_attrs(m, this, 4, pos_array, norm_array, uv_array);
    }
    m.w32(this + 0x2c, 1);
}

/// `cPS2GridMesh::vf7_1e6e28` 0x1e6e28(this, mat_ptr, tex_id, light_ptr): stamp frame counter on mesh cache node,
/// flip double-buffer index if dirty, update cached graphics matrices if `gfx+0x17d0 == 0`, set draw state mode 5,
/// bind shader/texture via virtuals `+0x1e4`/`+0x1f4`, build the 0xf0-byte DMAcnt/DMAcall header packet, and
/// submit via `PS2Render_Submit`.
pub fn ps2_grid_mesh_draw(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    mat_ptr: u32,
    tex_id: u32,
    light_ptr: u32,
) {
    let mut gfx = m.r32(this + 0x4c);
    let node = m.r32(this + 0x54);
    m.w32(node + 0x10, m.r32(gfx + 0x6c4));
    if m.r32(this + 0x2c) != 0 {
        m.w32(this + 0x2c, 0);
        m.w32(this + 0x28, m.r32(this + 0x28).wrapping_add(1) & 1);
    }
    if m.r32(gfx + 0x17d0) == 0 {
        m.w32(gfx + 0x17d0, 1);
        let cur_m = read_m4(m, m.r32(gfx + 0x3f4));
        let m1770 = mul_m4(&read_m4(m, gfx + 0x1730), &cur_m);
        write_m4(m, gfx + 0x1770, m1770);
        let cur_m2 = read_m4(m, m.r32(gfx + 0x3f4));
        write_m4(m, gfx + 0x490, cur_m2);
        let m510 = mul_m4(&read_m4(m, gfx + 0x4d0), &cur_m2);
        write_m4(m, gfx + 0x510, m510);
        let m5b0 = mul_m4(&read_m4(m, gfx + 0x570), &cur_m2);
        write_m4(m, gfx + 0x5b0, m5b0);
        env.call(m, PS2DRAW_SELECT_MATRIX_SET, &[m.r32(gfx + 0x480)]);
        env.call(m, PS2DRAW_SELECT_VIEWPORT, &[m.r32(gfx + 0x480), gfx + 0x610]);
        gfx = m.r32(this + 0x4c);
    }
    let st = m.r32(gfx + 0x470);
    if m.r8(st + 0x10) != 5 || m.r32(st) != 0 {
        m.w8(st + 0x10, 5);
        m.w32(st, 0);
        m.w32(gfx + 0x474, 1);
    }
    call_gfx_vf(m, env, gfx, 0x1e0, &[3]);
    let gfx2 = m.r32(this + 0x4c);
    call_gfx_vf(m, env, gfx2, 0x1f0, &[tex_id, 0]);
    let gfx3 = m.r32(this + 0x4c);
    let p = m.r32(gfx3 + 0x680);
    w64(m, p, 0x1000_000cu64);
    w64(m, p + 8, 0);
    w64(m, p + 0x10, 0);
    w64(m, p + 0x18, 0xd817u64 << 47);
    for i in 0..8u32 {
        w64(m, p + 0x20 + i * 8, r64(m, mat_ptr + i * 8));
    }
    for i in 0..6u32 {
        w64(m, p + 0x60 + i * 8, r64(m, light_ptr + i * 8));
    }
    for i in 0..8u32 {
        w64(m, p + 0x90 + i * 8, r64(m, light_ptr + 0x40 + i * 8));
    }
    let buf_ptr = m.r32(this + 0x34 + (m.r32(this + 0x28) << 2));
    m.w32(gfx3 + 0x680, p.wrapping_add(0xf0));
    w64(m, p + 0xd0, ((buf_ptr as u64) << 32) | 0x5000_0000u64);
    w64(m, p + 0xd8, 0);
    env.call(m, PS2_RENDER_SUBMIT, &[gfx3, p, p.wrapping_add(0xe0), 0]);
}

// ---- Row G7y: Gfx display/dither/image-upload/viewport, Tex_Swizzle*, cPS2VideoPlayer::vf1/vf3 ----

pub const D2_CHCR: u32 = 0x1000_a000;
pub const GS_CSR: u32 = 0x1200_1000;
pub const SCRATCHPAD_BASE: u32 = 0x7000_0000;

pub const G_DISP_WIDTH: u32 = 0x003b_ba6c;
pub const G_DISP_HEIGHT: u32 = 0x003b_ba70;
pub const G_EAMEM_ALLOC_FLAGS: u32 = 0x003b_b978;

pub const G_SWIZZLE_PAGE4_SRC: u32 = 0x0034_1110;
pub const G_SWIZZLE_PAGE4_DST: u32 = 0x0034_1190;
pub const G_SWIZZLE_PAGE8_SRC: u32 = 0x0034_1210;
pub const G_SWIZZLE_PAGE8_DST: u32 = 0x0034_1290;

pub const STR_FALLBACK_MPC: u32 = 0x003b_8ca0;
pub const STR_MPEGBUFF: u32 = 0x003b_8cb8;
pub const STR_RGBBUFF: u32 = 0x003b_8cc8;
pub const STR_STREAMBUFF: u32 = 0x003b_8cd0;
pub const STR_CHUNKBUFF: u32 = 0x003b_8ce0;
pub const STR_AUDIOBUFF: u32 = 0x003b_8cf0;

pub const PS2DRAW_SET_ZBUFFER: u32 = 0x001c_4638;
pub const GFX_FLIP_DISPLAY: u32 = 0x001e_8ea0;
pub const DMA_SEND_GIF_CHAIN: u32 = 0x0024_08c8;
pub const VIDEO_STREAM_FLUSH_FRAMES: u32 = 0x002b_a240;
pub const VIDEO_PLAYER_DRAW_FRAME: u32 = 0x002b_a290;
pub const VIDEO_PLAYER_ON_MPEG_NO_DATA: u32 = 0x002b_a408;
pub const VIDEO_PLAYER_CLOSE: u32 = 0x002b_a998;
pub const STRM_CREATE: u32 = 0x002c_6e70;
pub const STRM_SET_PLAYLIST_ENTRY: u32 = 0x002c_7098;
pub const STRM_GET_CHUNK: u32 = 0x002c_7340;
pub const VIDEO_STREAM_QUEUE_FILE: u32 = 0x002c_73d0;
pub const STRM_GET_BUFFERED_BYTES: u32 = 0x002c_7c10;
pub const STRM_GET_STATE: u32 = 0x002c_7c40;
pub const FILESYS_EXISTS: u32 = 0x002c_7e38;
pub const SYS_RUN_POLL_TASKS: u32 = 0x002c_ed00;
pub const SND_LOCK: u32 = 0x002d_0908;
pub const SND_UNLOCK: u32 = 0x002d_0938;
pub const SND_STREAM_CALC_SIZE: u32 = 0x002d_2a88;
pub const SND_HANDLE_GET_STATE: u32 = 0x002d_2c10;
pub const SND_STREAM_QUEUE_HANDLE: u32 = 0x002d_2db0;
pub const SND_STREAM_OPEN_EX: u32 = 0x002d_2dd8;
pub const SND_PLAY_OPTS_INIT: u32 = 0x002d_4a60;
pub const SCE_GS_RESET_GRAPH: u32 = 0x002e_56e0;
pub const SCE_MPEG_INIT: u32 = 0x002e_9e70;
pub const SCE_MPEG_CREATE: u32 = 0x002e_9f10;
pub const SCE_MPEG_GET_PICTURE: u32 = 0x002e_a190;
pub const MPEG_IS_END: u32 = 0x002e_a2a8;
pub const SCE_MPEG_ADD_CALLBACK: u32 = 0x002e_a370;

fn call_obj_vf(m: &mut Mem, env: &mut dyn RenderEnv, obj: u32, off: u32, extra: &[u32]) -> u32 {
    let vt = m.r32(obj);
    let adj = m.r16(vt + off) as i16 as i32 as u32;
    let func = m.r32(vt + off + 4);
    let mut args = Vec::with_capacity(1 + extra.len());
    args.push(obj.wrapping_add(adj));
    args.extend_from_slice(extra);
    env.call(m, func, &args)
}

fn u32_to_ps2f(v: u32) -> F {
    if (v as i32) < 0 {
        let half = F(((v >> 1) | (v & 1)) as i32 as f32);
        half + half
    } else {
        F(v as i32 as f32)
    }
}

/// `Gfx_SetDisplayMode` 0x1e06e0(this, width, height, psm, zpsm, reset_mode, interlace, field_mode): validate
/// `(psm, zpsm)` via `Gfx_DispatchDisplayMode`, compute framebuffer/Z-buffer/VRAM-pool pages, reset GS via
/// `GS_CSR` + `sceGsResetGraph`, flip display, bind Z-buffer, and return 1 (or 0 on invalid mode).
#[allow(clippy::too_many_arguments)]
pub fn gfx_set_display_mode(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    width: u32,
    height: u32,
    psm: u32,
    zpsm: u32,
    reset_mode: i16,
    interlace: i16,
    field_mode: i16,
) -> u32 {
    if gfx_dispatch_display_mode(psm, zpsm) == 0 {
        return 0;
    }
    m.w32(this + 0x6a0, psm);
    m.w32(this + 0x6a4, zpsm);
    m.w32(this + 0x6c4, 0);
    m.w32(this + 0x698, width);
    m.w32(this + 0x69c, height);
    m.w32(G_DISP_HEIGHT, height);
    m.w32(G_DISP_WIDTH, width);
    m.w16(this + 0x6a8, interlace as u16);
    m.w16(this + 0x6aa, field_mode as u16);
    m.w16(this + 0x6ac, 2);
    m.w32(this + 0x6b4, 0);

    let magh = match width {
        0x100 => Some(9u32),
        0x140 => Some(7),
        0x180 => Some(6),
        0x200 => Some(4),
        0x280 => Some(3),
        _ => None,
    };
    if let Some(mh) = magh {
        m.w32(this + 0x6b8, mh);
    }

    let fbw = m.r32(this + 0x698).wrapping_add(0x3f) >> 6;
    m.w32(this + 0x6b0, fbw);

    let cur_psm = m.r32(this + 0x6a0);
    match cur_psm {
        0x0 | 0x1 | 0x30 | 0x31 => {
            m.w32(this + 0x658, 0);
            let h_pages = m.r32(this + 0x69c).wrapping_add(0x1f) >> 5;
            m.w32(this + 0x6bc, fbw.wrapping_mul(h_pages));
        }
        0x2 | 0xa | 0x32 | 0x3a => {
            m.w32(this + 0x658, 1);
            let h_pages = m.r32(this + 0x69c).wrapping_add(0x3f) >> 6;
            m.w32(this + 0x6bc, fbw.wrapping_mul(h_pages));
        }
        _ => {}
    }

    let cur_zpsm = m.r32(this + 0x6a4);
    match cur_zpsm {
        0x30 | 0x31 => {
            let h_pages = m.r32(this + 0x69c).wrapping_add(0x1f) >> 5;
            m.w32(this + 0x6c0, m.r32(this + 0x6b0).wrapping_mul(h_pages));
        }
        0x32 | 0x3a => {
            let h_pages = m.r32(this + 0x69c).wrapping_add(0x3f) >> 6;
            m.w32(this + 0x6c0, m.r32(this + 0x6b0).wrapping_mul(h_pages));
        }
        _ => {}
    }

    let fb_pages = m.r32(this + 0x6bc);
    let z_pages = m.r32(this + 0x6c0);
    let z_base = fb_pages << 1;
    let tex_base_blk = z_base.wrapping_add(z_pages) << 5;
    m.w32(this + 0x6c8, 0);
    m.w32(this + 0x6cc, fb_pages);
    m.w32(this + 0x1710, z_base);
    m.w32(this + 0x1714, tex_base_blk);
    m.w32(this + 0x1718, 0x4000u32.wrapping_sub(tex_base_blk));
    m.w32(this + 0x171c, 0);
    if cur_psm == 1 {
        let extra = if cur_zpsm == 0x31 {
            fb_pages.wrapping_mul(0x60)
        } else {
            fb_pages << 6
        };
        m.w32(this + 0x1720, extra);
    } else {
        m.w32(this + 0x1720, 0);
    }

    env.call(m, FLUSH_CACHE, &[0]);
    w64(m, GS_CSR, 8);
    while (r64(m, GS_CSR) & 8) == 0 {}
    let _ = r64(m, GS_CSR);
    let a1 = m.r16(this + 0x6a8) as i16 as i32 as u32;
    let a2 = m.r16(this + 0x6ac) as i16 as i32 as u32;
    let a3 = m.r16(this + 0x6aa) as i16 as i32 as u32;
    env.call(m, SCE_GS_RESET_GRAPH, &[reset_mode as i32 as u32, a1, a2, a3]);
    env.call(m, GFX_FLIP_DISPLAY, &[this, 0]);
    env.call(
        m,
        PS2DRAW_SET_ZBUFFER,
        &[m.r32(this + 0x480), m.r32(this + 0x6a4), m.r32(this + 0x1710)],
    );
    1
}

/// `Gfx_SetDitherMatrix` 0x1e09e0(this, mat_ptr): pack 16 3-bit dither entries (`u64[16]`) into the GS `DIMX`
/// 64-bit register at `this+0x660` (zeroing every 4th padding bit).
pub fn gfx_set_dither_matrix(m: &mut Mem, this: u32, mat_ptr: u32) {
    let mut dimx = 0u64;
    for i in 0..16u32 {
        dimx |= (r64(m, mat_ptr + i * 8) & 7) << (i * 4);
    }
    w64(m, this + 0x660, dimx);
}

/// `Gfx_LoadImage` 0x1e4eb8(_this, src, dst_bp, width, height, dst_bw, psm, dst_x, dst_y): build 0x90-byte
/// GIF host-to-local transfer DMA chains in scratchpad RAM (`0x70000000`) splitting rows to fit 0x7fff0 bytes
/// per chunk, wait for `D2_CHCR` idle, and tail-call `Dma_SendGifChain(0x70000000, 6)`.
#[allow(clippy::too_many_arguments)]
pub fn gfx_load_image(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    _this: u32,
    src: u32,
    dst_bp: u32,
    width: u32,
    height: u32,
    dst_bw: u32,
    psm: u32,
    dst_x: u32,
    dst_y: u32,
) -> u32 {
    let row_bytes: u32 = match psm {
        0x0 => width << 2,
        0x1 => width.wrapping_mul(3),
        0x2 | 0xa => width << 1,
        0x13 => width,
        0x14 => ((width as i32) >> 1) as u32,
        _ => 0,
    };
    while (m.r32(D2_CHCR) & 0x100) != 0 {}

    let bitbltbuf = ((dst_bp as u64) << 32)
        | (((((dst_bw as i32) >> 6) as i64) as u64) << 48)
        | ((psm as u64) << 56);
    let trxpos_x = (dst_x as u64) << 32;

    let mut cur_src = src;
    let mut cur_y = dst_y;
    let mut rem_h = height;
    let mut p = SCRATCHPAD_BASE;

    loop {
        let max_rows = 0x0007_fff0i32 / (row_bytes as i32);
        let trxpos = trxpos_x | ((cur_y as u64) << 48);
        w64(m, p, 0x1000_0007u64);
        w64(m, p + 8, 0);
        w64(m, p + 0x10, 0x1000_0000_0000_0005u64);
        w64(m, p + 0x18, 0xe);
        w64(m, p + 0x20, bitbltbuf);
        w64(m, p + 0x28, 0x50);
        w64(m, p + 0x30, trxpos);
        w64(m, p + 0x38, 0x51);
        w64(m, p + 0x48, 0x52);
        w64(m, p + 0x50, 0);
        w64(m, p + 0x58, 0x3f);
        w64(m, p + 0x60, 0);
        w64(m, p + 0x68, 0x53);
        w64(m, p + 0x78, 0);

        let chunk_rows = if (rem_h as i32) < max_rows {
            rem_h
        } else {
            max_rows as u32
        };
        let chunk_bytes = row_bytes.wrapping_mul(chunk_rows) as i32;
        w64(
            m,
            p + 0x40,
            (width as i32 as i64 as u64) | ((chunk_rows as u64) << 32),
        );
        rem_h = rem_h.wrapping_sub(chunk_rows);
        let qwc = (chunk_bytes >> 4) as i64 as u64;
        w64(m, p + 0x70, qwc | 0x8000u64 | 0x0800_0000_0000_0000u64);
        let dma_tag = if rem_h != 0 {
            qwc | ((cur_src as u64) << 32) | 0x3000_0000u64
        } else {
            qwc | ((cur_src as u64) << 32)
        };
        w64(m, p + 0x80, dma_tag);
        w64(m, p + 0x88, 0);

        cur_y = cur_y.wrapping_add(chunk_rows);
        cur_src = cur_src.wrapping_add(chunk_bytes as u32);
        p = p.wrapping_add(0x90);
        if rem_h == 0 {
            break;
        }
    }
    env.call(m, DMA_SEND_GIF_CHAIN, &[SCRATCHPAD_BASE, 6])
}

/// `cPS2GraphicsMan::vf18_1e89c0` 0x1e89c0(this, x, y, w, h): clamp `y`/`h` against letterbox bounds when
/// `*(this+0x17d4)` is in `0..3`, save viewport floats at the current stack entry (`+0xe4`), clamp integer
/// viewport rect into `u16[4]` at `+0x610`, and tail-call `PS2Draw_SelectViewport`.
pub fn ps2_gfx_set_viewport(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    x: F,
    mut y: F,
    w: F,
    mut h: F,
) -> u32 {
    let lb_mode = m.r32(this + 0x17d4) as i32;
    if (0..3).contains(&lb_mode) {
        let sh1 = call_gfx_vf(m, env, this, 0x60, &[]);
        let min_y = F(f32::from_bits(m.r32(this + 0x17d8))) * u32_to_ps2f(sh1);
        if crate::ps2f::load(y.0) < crate::ps2f::load(min_y.0) {
            y = min_y;
        }
        let sh2 = call_gfx_vf(m, env, this, 0x60, &[]);
        let max_h = F(f32::from_bits(m.r32(this + 0x17dc))) * u32_to_ps2f(sh2);
        if crate::ps2f::load(max_h.0) < crate::ps2f::load(h.0) {
            h = max_h;
        }
    }

    let entry = this.wrapping_add(m.r32(this + 0xe4).wrapping_mul(0x34));
    m.w32(entry + 0x18, x.0.to_bits());
    m.w32(entry + 0x1c, y.0.to_bits());
    m.w32(entry + 0x20, w.0.to_bits());
    m.w32(entry + 0x24, h.0.to_bits());

    let ix = crate::ps2f::load(x.0) as i32;
    let sw1 = call_gfx_vf(m, env, this, 0x58, &[]) as i32;
    let cx = if ix < 0 { 0 } else { ix.min(sw1.wrapping_sub(1)) };
    m.w16(this + 0x610, cx as u16);

    let iy = crate::ps2f::load(y.0) as i32;
    let sh1 = call_gfx_vf(m, env, this, 0x60, &[]) as i32;
    let cy = if iy < 0 { 0 } else { iy.min(sh1.wrapping_sub(1)) };
    m.w16(this + 0x612, cy as u16);

    let iw = crate::ps2f::load(w.0) as i32;
    let sw2 = call_gfx_vf(m, env, this, 0x58, &[]);
    let max_w = sw2.wrapping_sub(m.r16(this + 0x610) as u32) as i32;
    let cw = if iw < 0 { 0 } else { iw.min(max_w) };
    m.w16(this + 0x614, cw as u16);

    let ih = crate::ps2f::load(h.0) as i32;
    let sh2 = call_gfx_vf(m, env, this, 0x60, &[]);
    let max_h = sh2.wrapping_sub(m.r16(this + 0x612) as u32) as i32;
    let ch = if ih < 0 { 0 } else { ih.min(max_h) };
    m.w16(this + 0x616, ch as u16);

    env.call(m, PS2DRAW_SELECT_VIEWPORT, &[m.r32(this + 0x480), this + 0x610])
}

fn swizzle_block4_buf(m: &Mem, src: &[u8; 256], dst: &mut [u8; 256]) {
    let mut out_idx = 0usize;
    let mut row_src = 0usize;
    for blk in 0..4u32 {
        let mut t3 = (blk & 1) << 7;
        for _ in 0..16u32 {
            let mut p0 = G_SWIZZLE_TBL4.wrapping_add(t3 << 2);
            let mut p1 = p0.wrapping_add(4);
            for _ in 0..4u32 {
                let idx0 = m.r32(p0);
                let idx1 = m.r32(p1);
                p0 = p0.wrapping_add(8);
                p1 = p1.wrapping_add(8);
                t3 = t3.wrapping_add(2);
                let s0 = (idx0 & 1) << 2;
                let s1 = (idx1 & 1) << 2;
                let nib0 = ((src[row_src + (idx0 >> 1) as usize] as u32) & (0xf << s0)) >> s0;
                let nib1 = ((src[row_src + (idx1 >> 1) as usize] as u32) & (0xf << s1)) >> s1;
                dst[out_idx] = (nib0 | (nib1 << 4)) as u8;
                out_idx += 1;
            }
        }
        row_src += 0x40;
    }
}

fn swizzle_block8_buf(m: &Mem, src: &[u8; 256], dst: &mut [u8; 256]) {
    let mut out_idx = 0usize;
    let mut row_src = 0usize;
    for blk in 0..4u32 {
        let mut t1 = (blk & 1) << 6;
        for _ in 0..16u32 {
            let mut p = G_SWIZZLE_TBL8.wrapping_add(t1 << 2);
            for _ in 0..4u32 {
                let off = m.r32(p) as usize;
                p = p.wrapping_add(4);
                t1 = t1.wrapping_add(1);
                dst[out_idx] = src[row_src + off];
                out_idx += 1;
            }
        }
        row_src += 0x40;
    }
}

fn swizzle_page4_slice(m: &Mem, w: i32, h: i32, src: &[u8], dst: &mut [u8]) {
    let mut bx = [0u32; 32];
    let mut by = [0u32; 32];
    let mut idx = 0u32;
    for row in 0..4u32 {
        for col in 0..8u32 {
            let blk = m.r32(G_SWIZZLE_PAGE4_DST.wrapping_add(idx << 2)) as usize;
            idx += 1;
            bx[blk] = col;
            by[blk] = row;
        }
    }
    let bh = h / 16;
    let bw = w / 32;
    let mut sblk = [0u8; 256];
    let mut dblk = [0u8; 256];
    for y in 0..bh {
        for x in 0..bw {
            let b_idx = (y * bw + x) as u32;
            let blk = m.r32(G_SWIZZLE_PAGE4_SRC.wrapping_add(b_idx << 2)) as usize;
            let mut sp = ((y as usize) << 4) * 0x40 + ((x as usize) << 4);
            for r in 0..16usize {
                sblk[r * 16..(r + 1) * 16].copy_from_slice(&src[sp..sp + 16]);
                sp += 0x40;
            }
            swizzle_block4_buf(m, &sblk, &mut dblk);
            let mut dp = ((by[blk] as usize) << 3) * 0x100 + ((bx[blk] as usize) << 5);
            for r in 0..8usize {
                dst[dp..dp + 32].copy_from_slice(&dblk[r * 32..(r + 1) * 32]);
                dp += 0x100;
            }
        }
    }
}

/// `Tex_SwizzlePage4` 0x1fb690(_this, w, h, src, dst): swizzle a 4-bpp page (`w/32` × `h/16` blocks) using block
/// tables `0x341110`/`0x341190` and `Tex_SwizzleBlock4` (`0x1fb4e0`), returning 0.
pub fn tex_swizzle_page4(m: &mut Mem, w: i32, h: i32, src: u32, dst: u32) -> u32 {
    let mut bx = [0u32; 32];
    let mut by = [0u32; 32];
    let mut idx = 0u32;
    for row in 0..4u32 {
        for col in 0..8u32 {
            let blk = m.r32(G_SWIZZLE_PAGE4_DST.wrapping_add(idx << 2)) as usize;
            idx += 1;
            bx[blk] = col;
            by[blk] = row;
        }
    }
    let bh = h / 16;
    let bw = w / 32;
    let mut sblk = [0u8; 256];
    let mut dblk = [0u8; 256];
    for y in 0..bh {
        for x in 0..bw {
            let b_idx = (y * bw + x) as u32;
            let blk = m.r32(G_SWIZZLE_PAGE4_SRC.wrapping_add(b_idx << 2)) as usize;
            let mut sp = src
                .wrapping_add(((y as u32) << 4).wrapping_mul(0x40))
                .wrapping_add((x as u32) << 4);
            for r in 0..16usize {
                for k in 0..16usize {
                    sblk[r * 16 + k] = m.r8(sp.wrapping_add(k as u32));
                }
                sp = sp.wrapping_add(0x40);
            }
            swizzle_block4_buf(m, &sblk, &mut dblk);
            let mut dp = dst
                .wrapping_add((by[blk] << 3).wrapping_mul(0x100))
                .wrapping_add(bx[blk] << 5);
            for r in 0..8usize {
                for k in 0..32usize {
                    m.w8(dp.wrapping_add(k as u32), dblk[r * 32 + k]);
                }
                dp = dp.wrapping_add(0x100);
            }
        }
    }
    0
}

/// `Tex_SwizzlePage8` 0x1fb920(_this, w, h, src, dst): swizzle an 8-bpp page (`w/16` × `h/16` blocks) using block
/// tables `0x341210`/`0x341290` and `Tex_SwizzleBlock8` (`0x1fb600`), returning 0.
pub fn tex_swizzle_page8(m: &mut Mem, w: i32, h: i32, src: u32, dst: u32) -> u32 {
    let mut bx = [0u32; 32];
    let mut by = [0u32; 32];
    let mut idx = 0u32;
    for row in 0..4u32 {
        for col in 0..8u32 {
            let blk = m.r32(G_SWIZZLE_PAGE8_DST.wrapping_add(idx << 2)) as usize;
            idx += 1;
            bx[blk] = col;
            by[blk] = row;
        }
    }
    let bh = h / 16;
    let bw = w / 16;
    let mut sblk = [0u8; 256];
    let mut dblk = [0u8; 256];
    for y in 0..bh {
        for x in 0..bw {
            let b_idx = (y * bw + x) as u32;
            let blk = m.r32(G_SWIZZLE_PAGE8_SRC.wrapping_add(b_idx << 2)) as usize;
            let mut sp = src
                .wrapping_add(((y as u32) << 4).wrapping_mul(0x80))
                .wrapping_add((x as u32) << 4);
            for r in 0..16usize {
                for k in 0..16usize {
                    sblk[r * 16 + k] = m.r8(sp.wrapping_add(k as u32));
                }
                sp = sp.wrapping_add(0x80);
            }
            swizzle_block8_buf(m, &sblk, &mut dblk);
            let mut dp = dst
                .wrapping_add((by[blk] << 3).wrapping_mul(0x100))
                .wrapping_add(bx[blk] << 5);
            for r in 0..8usize {
                for k in 0..32usize {
                    m.w8(dp.wrapping_add(k as u32), dblk[r * 32 + k]);
                }
                dp = dp.wrapping_add(0x100);
            }
        }
    }
    0
}

/// `Tex_Swizzle4` 0x1fbbb0(_this, w, h, src, dst): validate power-of-two `w`/`h` in `1..=1024` (returning -1
/// otherwise) and swizzle 128×128 4-bpp pages via `Tex_SwizzlePage4` (`0x1fb690`), returning 0.
pub fn tex_swizzle4(m: &mut Mem, w: i32, h: i32, src: u32, dst: u32) -> i32 {
    let valid_pow2 = |v: i32| (0..11).any(|k| v == (0x400 >> k));
    if !valid_pow2(w) || !valid_pow2(h) {
        return -1;
    }
    let mut page_in = [0u8; 0x2000];
    let mut page_out = [0u8; 0x2000];

    let pages_y = ((h - 1) / 128) + 1;
    let pages_x = ((w - 1) / 128) + 1;
    let (out_rows, in_row_bytes) = if pages_x == 1 {
        (w / 4, w / 2)
    } else {
        (0x20, 0x40)
    };
    let (in_rows, out_row_bytes) = if pages_y == 1 {
        (h, h << 1)
    } else {
        (0x80, 0x100)
    };
    let src_stride = (in_row_bytes * pages_x) as u32;
    let dst_stride = (out_row_bytes * pages_x) as u32;

    for py in 0..pages_y {
        for px in 0..pages_x {
            let mut sp = src
                .wrapping_add((((in_row_bytes * py) << 7) * pages_x) as u32)
                .wrapping_add((in_row_bytes * px) as u32);
            for r in 0..in_rows as usize {
                for k in 0..in_row_bytes as usize {
                    page_in[r * 0x40 + k] = m.r8(sp.wrapping_add(k as u32));
                }
                sp = sp.wrapping_add(src_stride);
            }
            swizzle_page4_slice(m, 0x80, 0x80, &page_in, &mut page_out);
            let mut dp = dst
                .wrapping_add((((out_row_bytes * py) << 5) * pages_x) as u32)
                .wrapping_add((out_row_bytes * px) as u32);
            for r in 0..out_rows as usize {
                for k in 0..out_row_bytes as usize {
                    m.w8(dp.wrapping_add(k as u32), page_out[r * 0x100 + k]);
                }
                dp = dp.wrapping_add(dst_stride);
            }
        }
    }
    0
}

/// `cPS2VideoPlayer::vf1_2ba560` 0x2ba560(this, path_ptr, skip_allowed): open and play an `.MPC` movie (falling
/// back to `"data/video/eabig.mpc"` in `fallback_buf` when `FileSys_Exists` returns 0), allocate MPEG/RGB/stream/
/// chunk/audio buffers, prebuffer until `> 0x63fff` bytes or stream state != 1, queue audio, and pump virtuals
/// `+0x18`/`+0x20` until `*(this+0x10) != 0`.
pub fn ps2_video_player_play(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    path_ptr: u32,
    skip_allowed: u32,
    fallback_buf: u32,
) {
    m.w32(this + 8, 0);
    m.w32(this + 0x10, 0);
    m.w32(this + 0x14, 0);
    m.w32(this + 0xc, skip_allowed);

    let path = if env.call(m, FILESYS_EXISTS, &[path_ptr]) == 0 {
        for i in 0..21u32 {
            m.w8(fallback_buf.wrapping_add(i), m.r8(STR_FALLBACK_MPC.wrapping_add(i)));
        }
        fallback_buf
    } else {
        path_ptr
    };

    let mpeg_buf = env.call(m, EAMEM_ALLOC, &[STR_MPEGBUFF, 0x0016_8800, 0]);
    m.w32(this + 0x28, mpeg_buf);
    let rgb_buf = env.call(m, EAMEM_ALLOC, &[STR_RGBBUFF, 0x0014_0000, 0x40]);
    m.w32(this + 0x24, rgb_buf);
    let strm_buf = env.call(m, EAMEM_ALLOC, &[STR_STREAMBUFF, 0x0010_0000, 0]);
    m.w32(this + 0x2c, strm_buf);
    let chunk_buf = env.call(m, EAMEM_ALLOC, &[STR_CHUNKBUFF, 0x0003_2000, 0x40]);
    m.w32(this + 0xb8, chunk_buf);
    m.w32(this + 0xbc, (chunk_buf & 0x0fff_ffff) | 0x3000_0000);

    let strm = env.call(m, STRM_CREATE, &[2, 2, 2, m.r32(this + 0x2c), 0x0010_0000]);
    m.w32(this + 0x38, strm);
    let chunk = env.call(m, STRM_GET_CHUNK, &[strm, 2]);
    m.w32(this + 0x34, chunk);
    env.call(m, STRM_SET_PLAYLIST_ENTRY, &[m.r32(this + 0x38), 1, 0xffff, 0x4353, 2]);
    let file_id = env.call(m, VIDEO_STREAM_QUEUE_FILE, &[m.r32(this + 0x38), path, 0, 0]);
    m.w32(this + 0x3c, file_id);

    env.call(m, SCE_MPEG_INIT, &[]);
    env.call(m, SCE_MPEG_CREATE, &[this + 0x68, m.r32(this + 0x28), 0x0016_8800]);
    env.call(
        m,
        SCE_MPEG_ADD_CALLBACK,
        &[this + 0x68, 1, VIDEO_PLAYER_ON_MPEG_NO_DATA, this],
    );

    loop {
        let buffered = env.call(m, STRM_GET_BUFFERED_BYTES, &[m.r32(this + 0x38)]) as i32;
        if buffered > 0x0006_3fff {
            break;
        }
        if env.call(m, STRM_GET_STATE, &[m.r32(this + 0x38)]) != 1 {
            break;
        }
        env.call(m, SYS_RUN_POLL_TASKS, &[0]);
    }

    env.call(m, SND_PLAY_OPTS_INIT, &[this + 0x40]);
    let aud_sz = env.call(m, SND_STREAM_CALC_SIZE, &[1, 0x1e]);
    let aud_buf = env.call(m, EAMEM_ALLOC, &[STR_AUDIOBUFF, aud_sz, m.r32(G_EAMEM_ALLOC_FLAGS)]);
    m.w32(this + 0x30, aud_buf);
    let snd_strm = env.call(
        m,
        SND_STREAM_OPEN_EX,
        &[m.r32(this + 0x34), this + 0x40, 1, 0x1e, aud_buf, aud_sz],
    );
    m.w32(this + 0xb0, snd_strm);
    let snd_hdl = if env.call(m, STRM_GET_BUFFERED_BYTES, &[m.r32(this + 0x34)]) != 0 {
        env.call(m, SND_STREAM_QUEUE_HANDLE, &[m.r32(this + 0xb0), 0, m.r32(this + 0x3c)])
    } else {
        0xffff_ffff
    };
    m.w32(this + 0xb4, snd_hdl);

    while m.r32(this + 0x10) == 0 {
        call_obj_vf(m, env, this, 0x18, &[]);
        env.call(m, SYS_RUN_POLL_TASKS, &[0]);
        call_obj_vf(m, env, this, 0x20, &[0xffff_ffff]);
    }
}

/// `cPS2VideoPlayer::vf3_2ba810` 0x2ba810(this): advance one MPEG video frame (polling `Mpeg_IsEnd`, closing via
/// `VideoPlayer_Close` on skip or finished audio handle, else decoding via `sceMpegGetPicture`, drawing via
/// `VideoPlayer_DrawFrame`, waiting for `GS_CSR` bit 13 clear, and tail-calling `Gfx_FlipDisplay`).
pub fn ps2_video_player_step(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    if m.r32(this + 0x14) == 0 && env.call(m, MPEG_IS_END, &[this + 0x68]) != 0 {
        m.w32(this + 0x14, 1);
    }
    let skip = m.r32(this + 8);
    if skip != 0 || m.r32(this + 0x14) != 0 {
        if m.r32(this + 0x10) != 0 {
            return;
        }
        if skip != 0 {
            m.w32(this + 0x10, 1);
        } else if (m.r32(this + 0xb4) as i32) >= 0 {
            env.call(m, SND_LOCK, &[]);
            env.call(m, SND_HANDLE_GET_STATE, &[m.r32(this + 0xb4), this + 0x58]);
            env.call(m, SND_UNLOCK, &[]);
            if m.r32(this + 0x58) == 3 {
                m.w32(this + 0x10, 1);
            } else if (m.r32(this + 0xb4) as i32) < 0 {
                env.call(m, VIDEO_STREAM_FLUSH_FRAMES, &[this, m.r32(this + 0x34)]);
            }
        }
        if m.r32(this + 0x10) != 0 {
            env.call(m, VIDEO_PLAYER_CLOSE, &[this]);
        }
        return;
    }

    env.call(m, SCE_MPEG_GET_PICTURE, &[this + 0x68, m.r32(this + 0x24), 0x500]);
    if (m.r32(this + 0xb4) as i32) < 0 {
        env.call(m, VIDEO_STREAM_FLUSH_FRAMES, &[this, m.r32(this + 0x34)]);
    }
    env.call(
        m,
        VIDEO_PLAYER_DRAW_FRAME,
        &[this, this + 0x68, m.r32(this + 0x24)],
    );
    while (r64(m, GS_CSR) & 0x2000) != 0 {
        env.call(m, SYS_RUN_POLL_TASKS, &[0]);
    }
    let gfx = m.r32(m.r32(G_APP) + 0x724);
    env.call(m, GFX_FLIP_DISPLAY, &[gfx, 1]);
}

// ---- Row G7z: cPS2GraphicsMan::vf1_1dbad8 (Init), vf21_1dce08 (SetOrtho), Gfx_ProgramDisplay ----

pub const GIF_CTRL: u32 = 0x1000_3000;
pub const VIF1_STAT: u32 = 0x1000_3c00;
pub const VIF1_FBRST: u32 = 0x1000_3c10;
pub const VIF1_ERR: u32 = 0x1000_3c20;
pub const D1_CHCR: u32 = 0x1000_9000;
pub const D1_MADR: u32 = 0x1000_9010;
pub const D1_QWC: u32 = 0x1000_9020;
pub const D_STAT: u32 = 0x1000_e010;

pub const GS_PMODE: u32 = 0x1200_0000;
pub const GS_SMODE2: u32 = 0x1200_0020;
pub const GS_DISPFB2: u32 = 0x1200_0070;
pub const GS_DISPLAY2: u32 = 0x1200_0080;
pub const GS_BGCOLOR: u32 = 0x1200_00e0;

pub const G_VIF1_IRQ: u32 = 0x0033_d7b0;
pub const STR_BLENDEDMATS: u32 = 0x0039_3190;
pub const STR_VIFBUFF: u32 = 0x0039_31a0;
pub const STR_LENS_VIFBUFF: u32 = 0x0039_31a8;
pub const STR_TEX_MAN: u32 = 0x0039_31b8;
pub const STR_REND_MAN: u32 = 0x0039_31c0;
pub const STR_BEZ_MAN: u32 = 0x0039_31d0;
pub const G_DEFAULT_DITHER: u32 = 0x0039_31d8;
pub const G_GP_REG: u32 = 0x003c_38f0;
pub const G_DISPLAY_PKT: u32 = 0x003d_1070;

pub const GFX_START_VIF1_IRQ: u32 = 0x001c_0920;
pub const TEXMAN_INIT: u32 = 0x001c_0cd8;
pub const GFX_INIT_STATE_POOLS: u32 = 0x001c_4088;
pub const CPS2BEZIERMAN_CTOR: u32 = 0x001d_9be0;
pub const PS2RENDER_RESET_MESH_CACHE: u32 = 0x001d_ea88;
pub const RENDER_FORMAT_VRAM_STATS: u32 = 0x001e_04b8;
pub const RENDER_SET_COLOR_SCALE: u32 = 0x001e_0db8;
pub const RENDER_SET_FADE: u32 = 0x001e_0fb8;
pub const GFX_VBLANK_START_HANDLER: u32 = 0x001e_3fa8;
pub const GFX_VIF1_DMA_HANDLER: u32 = 0x001e_4028;
pub const GFX_RENDER_THREAD_ENTRY: u32 = 0x001e_4120;
pub const DMA_SEND_GIF: u32 = 0x0024_03a8;
pub const SCE_DEV_VIF1_RESET: u32 = 0x002e_55b0;
pub const SCE_DMA_RESET: u32 = 0x002e_5860;
pub const SCE_DEV_VU0_RESET: u32 = 0x002e_62c8;
pub const SCE_DEV_VU1_RESET: u32 = 0x002e_6778;
pub const SCE_DEV_VIF0_RESET: u32 = 0x002e_6c18;
pub const ADD_INTC_HANDLER2: u32 = 0x0030_64d0;
pub const ADD_DMAC_HANDLER2: u32 = 0x0030_6500;
pub const CREATE_THREAD: u32 = 0x0030_65e0;
pub const START_THREAD: u32 = 0x0030_6600;
pub const CREATE_SEMA: u32 = 0x0030_67e0;
pub const ENABLE_DMAC: u32 = 0x0030_7340;

fn call_draw_state_vf(m: &mut Mem, env: &mut dyn RenderEnv, obj: u32, off: u32) -> u32 {
    let vt = m.r32(obj + 0x18);
    let adj = m.r16(vt + off) as i16 as i32 as u32;
    let func = m.r32(vt + off + 4);
    env.call(m, func, &[obj.wrapping_add(adj)])
}

/// `cPS2GraphicsMan::vf1_1dbad8` 0x1dbad8(this): initialize `cPS2GraphicsMan` — allocate blended-matrix, VIF,
/// lens-VIF, texture-manager, draw-state-pool, and Bezier-manager buffers, reset VIF0/VU0/VU1/VIF1/DMAC/GIF,
/// create render semaphores/thread and install INTC/DMAC handlers, initialize default dither/color/fade/display
/// mode (512×448 24-bit), and reset the mesh cache. `sp_frame` is the 0x160-byte stack scratch area.
pub fn ps2_gfx_init(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, sp_frame: u32) {
    let bm = env.call(m, EAMEM_ALLOC, &[STR_BLENDEDMATS, 0x4010, 0]);
    if bm != 0 {
        eamem::set(m, bm, 0xdead_c0ed, 0x4010);
    }
    m.w32(this + 0x3f8, bm.wrapping_add(0xf) & !0xf);
    m.w32(this + 0x3f4, this.wrapping_add(0xf0));
    m.w32(this + 0x3f0, 0);
    m.w32(this + 0xe4, 0);
    m.w32(this + 0x34, 0);
    let st_ptr = this.wrapping_add(0x3fc);
    m.w32(this + 0x470, st_ptr);
    call_draw_state_vf(m, env, st_ptr, 8);
    m.w32(this + 0x474, 1);
    m.w32(this + 0x478, 1);
    m.w32(this + 0x46c, 0);
    m.w32(this + 0x650, 0xffff_ffff);

    env.call(m, SCE_DEV_VIF0_RESET, &[]);
    env.call(m, SCE_DEV_VU0_RESET, &[]);
    env.call(m, SCE_DEV_VU1_RESET, &[]);
    env.call(m, SCE_DEV_VIF1_RESET, &[]);
    env.call(m, SCE_DMA_RESET, &[1]);
    m.w32(this + 0x17d0, 0);

    let vif = env.call(m, EAMEM_ALLOC, &[STR_VIFBUFF, 0x0033_1f40, 0]);
    if vif != 0 {
        eamem::set(m, vif, 0xdead_c0ed, 0x0033_1f40);
    }
    let vif_aligned = vif.wrapping_add(0x7f) & !0x7f;
    m.w32(this + 0x688, vif);
    m.w32(this + 0x690, 0);
    m.w32(this + 0x680, vif_aligned);
    m.w32(this + 0x68c, vif_aligned);
    m.w32(this + 0x684, vif_aligned);

    let lens = env.call(m, EAMEM_ALLOC, &[STR_LENS_VIFBUFF, 0x8000, 0]);
    if lens != 0 {
        eamem::set(m, lens, 0xdead_c0ed, 0x8000);
    }
    m.w32(this + 0x694, lens);
    call_gfx_vf(m, env, this, 0x318, &[0, 0]);

    m.w32(D_STAT, 0xa006);
    m.w32(D1_CHCR, 0x81);
    m.w32(D2_CHCR, 0x81);
    m.w32(GIF_CTRL, 1);
    m.w32(VIF1_FBRST, 9);
    m.w32(VIF1_ERR, 0);

    w64(m, SCRATCHPAD_BASE, 0);
    w64(m, SCRATCHPAD_BASE + 8, 0);
    while (m.r32(D1_CHCR) & 0x100) != 0 {}
    m.w32(D1_MADR, 0x8000_0000);
    m.w32(D1_QWC, 1);
    // Hardware clears STR (bit 8) once the 1-qword VIF1 kick finishes.
    m.w32(D1_CHCR, 0x0001);
    while (m.r32(D1_CHCR) & 0x100) != 0 {}
    while (m.r32(D2_CHCR) & 0x100) != 0 {}
    while (m.r32(VIF1_STAT) & 0x1f00_0003) != 0 {}
    while (r64(m, GS_CSR) & 0xc000) != 0x4000 {}

    m.w32(this + 0x6d8, 0);
    m.w32(this + 0x6dc, 0);
    m.w32(this + 0x6e0, 0);
    m.w32(this + 0x6e4, 0xffff_ffff);
    m.w32(this + 0x6e8, 1);
    m.w32(this + 0x6f0, 1);
    m.w32(this + 0x6f4, 0);

    for i in 0..0x18u32 {
        m.w8(sp_frame.wrapping_add(i), 0);
    }
    m.w32(sp_frame + 4, 0x10);
    m.w32(sp_frame + 8, 0);
    let sema0 = env.call(m, CREATE_SEMA, &[sp_frame]);
    m.w32(this + 0x700, sema0);
    m.w32(sp_frame + 8, 1);
    m.w32(sp_frame + 4, 1);
    let sema1 = env.call(m, CREATE_SEMA, &[sp_frame]);
    m.w32(this + 0x704, sema1);

    let tp = sp_frame.wrapping_add(0x20);
    for i in 0..0x30u32 {
        m.w8(tp.wrapping_add(i), 0);
    }
    m.w32(tp, 0x10);
    m.w32(tp + 4, GFX_RENDER_THREAD_ENTRY);
    m.w32(tp + 8, this.wrapping_add(0x710));
    m.w32(tp + 0xc, 0x1000);
    m.w32(tp + 0x10, G_GP_REG);
    m.w32(tp + 0x14, 5);
    m.w32(tp + 0x18, 5);
    m.w32(tp + 0x1c, 0);
    m.w32(tp + 0x20, 0);
    let tid = env.call(m, CREATE_THREAD, &[tp]);
    m.w32(this + 0x708, tid);

    env.call(m, DISABLE_INTC, &[2]);
    let intc_id = env.call(m, ADD_INTC_HANDLER2, &[2, GFX_VBLANK_START_HANDLER, 0, this]);
    m.w32(this + 0x6f8, intc_id);
    env.call(m, ENABLE_INTC, &[2]);

    env.call(m, DISABLE_DMAC, &[1]);
    let dmac_id = env.call(m, ADD_DMAC_HANDLER2, &[1, GFX_VIF1_DMA_HANDLER, 0, this]);
    m.w32(this + 0x6fc, dmac_id);
    env.call(m, ENABLE_DMAC, &[1]);

    env.call(m, START_THREAD, &[m.r32(this + 0x708), this]);
    env.call(m, RENDER_FORMAT_VRAM_STATS, &[this]);

    let texman = env.call(m, EAMEM_ALLOC, &[STR_TEX_MAN, 0x80, 0]);
    if texman != 0 {
        eamem::set(m, texman, 0xdead_c0de, 0x80);
    }
    m.w32(this + 0x47c, texman);
    env.call(m, TEXMAN_INIT, &[texman]);

    let rendman = env.call(m, EAMEM_ALLOC, &[STR_REND_MAN, 0xfa70, 0]);
    if rendman != 0 {
        eamem::set(m, rendman, 0xdead_c0de, 0xfa70);
    }
    m.w32(this + 0x480, rendman);
    m.w32(rendman.wrapping_add(0xfa40), VT_PS2_DRAW_STATE);
    env.call(m, GFX_INIT_STATE_POOLS, &[rendman]);

    let bez_raw = env.call(m, EAMEM_ALLOC, &[STR_BEZ_MAN, 0x5b0, 0]);
    if bez_raw != 0 {
        eamem::set(m, bez_raw, 0xdead_c0de, 0x5b0);
    }
    let bez = env.call(m, CPS2BEZIERMAN_CTOR, &[bez_raw]);
    m.w32(this + 0x484, bez);
    call_obj_vf(m, env, bez, 0x10, &[]);

    env.call(m, GFX_START_VIF1_IRQ, &[G_VIF1_IRQ]);
    call_gfx_vf(m, env, this, 0x1b0, &[]);

    m.w32(this + 0x658, 1);
    let dither_dst = sp_frame.wrapping_add(0x50);
    for i in 0..16u32 {
        w64(m, dither_dst + i * 8, r64(m, G_DEFAULT_DITHER + i * 8));
    }
    gfx_set_dither_matrix(m, this, dither_dst);

    let rgb = sp_frame.wrapping_add(0xd0);
    m.w32(rgb, 0);
    m.w32(rgb + 4, 0);
    m.w32(rgb + 8, 0);
    call_gfx_vf(m, env, this, 0x68, &[rgb]);

    m.w32(this + 0x668, 1);
    let one_bits = 1.0f32.to_bits();
    m.w32(rgb, one_bits);
    m.w32(rgb + 4, one_bits);
    m.w32(rgb + 8, one_bits);
    m.w32(this + 0x67c, one_bits);
    env.call(m, RENDER_SET_COLOR_SCALE, &[this, rgb]);
    env.call(m, RENDER_SET_FADE, &[this, 0]);
    call_gfx_vf(m, env, this, 0x120, &[0]);

    m.w32(this + 0x640, 1);
    call_gfx_vf(m, env, this, 0x30, &[0x200, 0x1c0, 0x18, 0x18]);
    m.w32(this + 0x1d90, 0);
    env.call(m, PS2RENDER_RESET_MESH_CACHE, &[this]);
}

/// `cPS2GraphicsMan::vf21_1dce08` 0x1dce08(this, left, top, width, height, near, far): configure orthographic
/// projection on the current viewport stack entry (`+0xe4`), build the screen-space (`+0x1730`), clip-space
/// (`+0x570`), and guard-band (`+0x4d0`) matrices and clip/scale vectors, clamp integer viewport rect (`+0x610`),
/// and write fog/depth constants (`+0x620..+0x63c`).
#[allow(clippy::too_many_arguments)]
pub fn ps2_gfx_set_ortho(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    left: F,
    top: F,
    width: F,
    height: F,
    near: F,
    far: F,
) {
    let slot = m.r32(this + 0xe4);
    let zpsm = m.r32(this + 0x6a4);
    let entry = this.wrapping_add(slot.wrapping_mul(0x34));
    let e14 = entry.wrapping_add(0x14);
    m.w32(e14 + 0x18, far.0.to_bits());
    m.w32(e14 + 0x24, left.0.to_bits());
    m.w32(e14 + 0x28, top.0.to_bits());
    m.w32(e14 + 0x2c, width.0.to_bits());
    m.w32(e14 + 0x30, height.0.to_bits());
    m.w32(e14 + 0x14, near.0.to_bits());
    m.w32(e14, 1);

    let vx = F(f32::from_bits(m.r32(entry + 0x18)));
    let vy = F(f32::from_bits(m.r32(entry + 0x1c)));
    let vw = F(f32::from_bits(m.r32(entry + 0x20)));
    let vh = F(f32::from_bits(m.r32(entry + 0x24)));

    let zscale = if zpsm == 0x31 {
        F(f32::from_bits(0x4b7f_ffff))
    } else {
        F(f32::from_bits(0x477f_ff00))
    };

    let sw_x8 = call_gfx_vf(m, env, this, 0x58, &[]) << 3;
    let sw_x8_f = if (sw_x8 as i32) < 0 {
        let t = F((sw_x8 >> 1) as i32 as f32);
        t + t
    } else {
        F(sw_x8 as i32 as f32)
    };
    let off_x = F(32768.0) - sw_x8_f;

    let sh_x8 = call_gfx_vf(m, env, this, 0x60, &[]) << 3;
    let sh_x8_f = if (sh_x8 as i32) < 0 {
        let t = F((sh_x8 >> 1) as i32 as f32);
        t + t
    } else {
        F(sh_x8 as i32 as f32)
    };
    let off_y = F(32768.0) - sh_x8_f;

    let c16 = F(16.0);
    let one = F(1.0);
    let dz = far - near;
    let sx = (vw / width) * c16;
    let sy = (vh / height) * c16;
    let sz = (-zscale) / dz;
    let vx16 = vx * c16;
    let vy16 = vy * c16;
    let tx = (vx16 - sx * left) + off_x;
    let ty = (vy16 - sy * top) + off_y;
    let tz = (-far) * sz;

    m.w32(this + 0x1730, sx.0.to_bits());
    m.w32(this + 0x1734, 0);
    m.w32(this + 0x1738, 0);
    m.w32(this + 0x173c, 0);
    m.w32(this + 0x1740, 0);
    m.w32(this + 0x1744, sy.0.to_bits());
    m.w32(this + 0x1748, 0);
    m.w32(this + 0x174c, 0);
    m.w32(this + 0x1750, 0);
    m.w32(this + 0x1754, 0);
    m.w32(this + 0x1758, sz.0.to_bits());
    m.w32(this + 0x175c, 0);
    m.w32(this + 0x1760, tx.0.to_bits());
    m.w32(this + 0x1764, ty.0.to_bits());
    m.w32(this + 0x1768, tz.0.to_bits());
    m.w32(this + 0x176c, one.0.to_bits());

    m.w32(this + 0x17b0, (vx16 + off_x).0.to_bits());
    m.w32(this + 0x17b4, (vy16 + off_y).0.to_bits());
    m.w32(this + 0x17b8, (sz * near + tz).0.to_bits());
    m.w32(this + 0x17bc, one.0.to_bits());

    m.w32(this + 0x17c0, ((vx + vw) * c16 + off_x).0.to_bits());
    m.w32(this + 0x17c4, ((vy + vh) * c16 + off_y).0.to_bits());
    m.w32(this + 0x17c8, (sz * far + tz).0.to_bits());
    m.w32(this + 0x17cc, one.0.to_bits());
    m.w32(this + 0x17d0, 0);

    let (z_neg, z_pos) = if m.r32(this + 0x6a4) == 0x31 {
        (F(f32::from_bits(0xcaff_ff0c)), F(f32::from_bits(0x4aff_ff0c)))
    } else {
        (F(f32::from_bits(0xc6ff_ff00)), F(f32::from_bits(0x46ff_ff00)))
    };

    let inv_h2 = F(2.0) / height;
    let inv_w2 = F(2.0) / width;

    let sw2 = call_gfx_vf(m, env, this, 0x58, &[]);
    let half = F(0.5);
    let cx = (-(u32_to_ps2f(sw2) * half) + vw * half) + vx;
    let sh2 = call_gfx_vf(m, env, this, 0x60, &[]);
    let cy = (-(u32_to_ps2f(sh2) * half) + vh * half) + vy;

    let abs_cx2 = F(crate::ps2f::load(cx.0).abs());
    let gb_w = F(f32::from_bits(0x4460_0247)) - (abs_cx2 + abs_cx2);
    let abs_cy2 = F(crate::ps2f::load(cy.0).abs());
    let gb_h = F(f32::from_bits(0x4480_010a)) - (abs_cy2 + abs_cy2);
    let gs_c = F(f32::from_bits(0x44ff_f000));

    let gx = vw / gb_w;
    let gy = vh / gb_h;
    let z_a = F(2.0) / dz;
    let z_b = (-(far + near)) / dz;
    let neg_one = F(-1.0);

    m.w32(this + 0x570, inv_w2.0.to_bits());
    m.w32(this + 0x574, 0);
    m.w32(this + 0x578, 0);
    m.w32(this + 0x57c, 0);
    m.w32(this + 0x580, 0);
    m.w32(this + 0x584, inv_h2.0.to_bits());
    m.w32(this + 0x588, 0);
    m.w32(this + 0x58c, 0);
    m.w32(this + 0x590, 0);
    m.w32(this + 0x594, 0);
    m.w32(this + 0x598, z_a.0.to_bits());
    m.w32(this + 0x59c, 0);
    m.w32(this + 0x5a0, neg_one.0.to_bits());
    m.w32(this + 0x5a4, neg_one.0.to_bits());
    m.w32(this + 0x5a8, z_b.0.to_bits());
    m.w32(this + 0x5ac, one.0.to_bits());

    m.w32(this + 0x5f0, (vw * half).0.to_bits());
    m.w32(this + 0x5f4, (vh * half).0.to_bits());
    m.w32(this + 0x5f8, z_neg.0.to_bits());
    m.w32(this + 0x5fc, 0);
    let ox = cx + gs_c;
    let oy = cy + gs_c;
    m.w32(this + 0x600, ox.0.to_bits());
    m.w32(this + 0x604, oy.0.to_bits());
    m.w32(this + 0x608, z_pos.0.to_bits());
    m.w32(this + 0x60c, 0);

    m.w32(this + 0x4d0, (gx * inv_w2).0.to_bits());
    m.w32(this + 0x4d4, 0);
    m.w32(this + 0x4d8, 0);
    m.w32(this + 0x4dc, 0);
    m.w32(this + 0x4e0, 0);
    m.w32(this + 0x4e4, (gy * inv_h2).0.to_bits());
    m.w32(this + 0x4e8, 0);
    m.w32(this + 0x4ec, 0);
    m.w32(this + 0x4f0, 0);
    m.w32(this + 0x4f4, 0);
    m.w32(this + 0x4f8, z_a.0.to_bits());
    m.w32(this + 0x4fc, 0);
    m.w32(this + 0x500, (-gx).0.to_bits());
    m.w32(this + 0x504, (-gy).0.to_bits());
    m.w32(this + 0x508, z_b.0.to_bits());
    m.w32(this + 0x50c, one.0.to_bits());

    m.w32(this + 0x550, (gb_w * half).0.to_bits());
    m.w32(this + 0x554, (gb_h * half).0.to_bits());
    m.w32(this + 0x558, z_neg.0.to_bits());
    m.w32(this + 0x55c, 0);
    m.w32(this + 0x560, ox.0.to_bits());
    m.w32(this + 0x564, oy.0.to_bits());
    m.w32(this + 0x568, z_pos.0.to_bits());
    m.w32(this + 0x56c, 0);

    let ix = crate::ps2f::load(vx.0) as i32;
    let sw3 = call_gfx_vf(m, env, this, 0x58, &[]) as i32;
    let cx_i = if ix < 0 { 0 } else { ix.min(sw3.wrapping_sub(1)) };
    m.w16(this + 0x610, cx_i as u16);

    let iy = crate::ps2f::load(vy.0) as i32;
    let sh3 = call_gfx_vf(m, env, this, 0x60, &[]) as i32;
    let cy_i = if iy < 0 { 0 } else { iy.min(sh3.wrapping_sub(1)) };
    m.w16(this + 0x612, cy_i as u16);

    let iw = crate::ps2f::load(vw.0) as i32;
    let sw4 = call_gfx_vf(m, env, this, 0x58, &[]);
    let max_w = sw4.wrapping_sub(m.r16(this + 0x610) as u32) as i32;
    let cw_i = if iw < 0 { 0 } else { iw.min(max_w) };
    m.w16(this + 0x614, cw_i as u16);

    let ih = crate::ps2f::load(vh.0) as i32;
    let sh4 = call_gfx_vf(m, env, this, 0x60, &[]);
    let max_h = sh4.wrapping_sub(m.r16(this + 0x612) as u32) as i32;
    let ch_i = if ih < 0 { 0 } else { ih.min(max_h) };
    m.w16(this + 0x616, ch_i as u16);

    m.w32(this + 0x620, 0x471c_4000);
    m.w32(this + 0x630, 0x447f_c000);
    m.w32(this + 0x634, 0);
    m.w32(this + 0x638, 0);
    m.w32(this + 0x63c, 0x3cd1_82aa);
}

/// `Gfx_ProgramDisplay` 0x1e4288(this, pmode_val, do_vsync): flip draw/display framebuffer indices, wait for
/// VIF1/GIF/GS idle (and optional VSYNC), program GS `PMODE`/`SMODE2`/`DISPFB2`/`DISPLAY2`/`BGCOLOR`, assemble
/// the static GIF packet at `0x3d1070` (optional color-fade pass, GS context reset, full-screen or letterbox
/// clear), flush cache, and tail-call `Dma_SendGif`.
pub fn gfx_program_display(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, pmode_val: u32, do_vsync: u32) -> u32 {
    let fade_on = m.r32(this + 0x668);
    let frame = m.r32(this + 0x6c4).wrapping_add(1);
    m.w32(this + 0x6c4, frame);

    let (draw_fb, disp_fb) = if fade_on != 0 || (frame & 1) == 0 {
        (m.r32(this + 0x6cc), m.r32(this + 0x6c8))
    } else {
        (m.r32(this + 0x6c8), m.r32(this + 0x6cc))
    };
    m.w32(this + 0x6d0, draw_fb);
    m.w32(this + 0x6d4, disp_fb);

    let fbw = m.r32(this + 0x6b0);
    let interlace = m.r16(this + 0x6a8);
    let field_mode = m.r16(this + 0x6aa);
    let psm = m.r32(this + 0x6a0);
    let magh = m.r32(this + 0x6b8);
    let height = m.r32(this + 0x69c);
    let dx_off = m.r32(this + 0x6b4);
    let width = m.r32(this + 0x698);
    let zbase = m.r32(this + 0x1710);
    let zpsm = m.r32(this + 0x6a4);
    let dither_en = m.r32(this + 0x658);
    let clear_rgba = m.r32(this + 0x1724);
    let lb_frac = F(f32::from_bits(m.r32(this + 0x17dc)));

    while (m.r32(D1_CHCR) & 0x100) != 0 {}
    while (m.r32(D2_CHCR) & 0x100) != 0 {}
    while (m.r32(VIF1_STAT) & 0x1f00_0003) != 0 {}
    while (r64(m, GS_CSR) & 0xc000) != 0x4000 {}

    if do_vsync != 0 {
        w64(m, GS_CSR, 8);
        while (r64(m, GS_CSR) & 8) == 0 {}
        let _ = r64(m, GS_CSR);
    }

    w64(m, GS_PMODE, (pmode_val as u64) | 0xff20u64);
    let smode2 = (interlace as i16 as i64 as u64) | ((field_mode as i16 as i64 as u64) << 1);
    w64(m, GS_SMODE2, smode2);
    let dispfb2 = (disp_fb as u64) | ((fbw as u64) << 9) | ((psm as u64) << 15);
    w64(m, GS_DISPFB2, dispfb2);

    let h_mul = if interlace != 0 && (field_mode as i16) == 1 { 2u32 } else { 1u32 };
    let h_m1 = height.wrapping_sub(1);
    let dh = h_m1.wrapping_mul(h_mul);
    let display2 = ((magh as u64) << 23)
        | ((dh as u64) << 44)
        | ((dx_off as u64) << 27)
        | 0x0003_2281u64
        | (0xa000u64 << 28);
    w64(m, GS_DISPLAY2, display2);
    w64(m, GS_BGCOLOR, 0);

    let mut p = G_DISPLAY_PKT;
    if fade_on != 0 {
        let fade_alpha = m.r32(this + 0x678);
        let frame_reg = (disp_fb as u64) | ((fbw as u64) << 16) | ((psm as u64) << 24);
        let tex0 = ((draw_fb << 5) as u64)
            | ((fbw as u64) << 14)
            | ((psm as u64) << 20)
            | (0x9000u64 << 18)
            | 0x2800_0000u64;
        let scissor = ((width.wrapping_sub(1) as u64) << 16) | ((h_m1 as u64) << 48);
        let prim = (u64::from(fade_alpha != 0x80) << 6) | 0x11eu64;

        w64(m, p, 0x1000_0000_0000_0009u64);
        w64(m, p + 8, 0xe);
        w64(m, p + 0x10, frame_reg);
        w64(m, p + 0x18, 0x4c);
        w64(m, p + 0x20, 0x61);
        w64(m, p + 0x28, 0x14);
        w64(m, p + 0x30, tex0);
        w64(m, p + 0x38, 6);
        w64(m, p + 0x40, 0x0003_0002u64);
        w64(m, p + 0x48, 0x47);
        w64(m, p + 0x50, (0x80u64 << 32) | 0x44u64);
        w64(m, p + 0x58, 0x42);
        w64(m, p + 0x60, 5);
        w64(m, p + 0x68, 8);
        w64(m, p + 0x70, scissor);
        w64(m, p + 0x78, 0x40);
        w64(m, p + 0x80, scissor);
        w64(m, p + 0x88, 0x41);
        w64(m, p + 0x90, 0);
        w64(m, p + 0x98, 0x3f);
        w64(m, p + 0xa0, 0xa400_0000_0000_0001u64);
        w64(m, p + 0xa8, 0x0053_5353_5310u64);
        w64(m, p + 0xb0, prim);
        p = p.wrapping_add(0xb8);

        let scale = F(f32::from_bits(m.r32(this + 0x67c)));
        let r_c = (u32_to_ps2f(m.r32(this + 0x66c)) * scale).0 as i32 as i64 as u64;
        let b_c = (u32_to_ps2f(m.r32(this + 0x674)) * scale).0 as i32 as i64 as u64;
        let g_c = (u32_to_ps2f(m.r32(this + 0x670)) * scale).0 as i32 as i64 as u64;
        let q_bits = 1.0f32.to_bits() as i32 as i64 as u64;
        let rgbaq = r_c | (g_c << 8) | (b_c << 16) | ((fade_alpha as u64) << 24) | (q_bits << 32);
        w64(m, p, rgbaq);
        p = p.wrapping_add(8);

        let hw = width >> 1;
        let hh = height >> 1;
        let neg_hw = (0u32.wrapping_sub(hw)) << 4;
        let neg_hh = (0u32.wrapping_sub(hh)) << 4;
        let pos_hw = hw << 4;
        let pos_hh = hh << 4;
        let z_bit = 0x8000u64 << 32;

        w64(m, p, 0x0008_0000u64);
        p = p.wrapping_add(8);

        let x0 = neg_hw.wrapping_add(0x7ff8) as u64;
        let y0 = (neg_hh.wrapping_add(0x7ff8) as u64) << 16;
        w64(m, p, x0 | y0 | z_bit);
        p = p.wrapping_add(8);

        let u1 = (width << 4) as u64;
        let v1 = ((height << 4).wrapping_sub(8) as u64) << 16;
        let uv_br = u1 | v1;
        w64(m, p, uv_br);
        p = p.wrapping_add(8);

        let x1 = pos_hw.wrapping_add(0x7ff8) as u64;
        let y1_a = (pos_hh.wrapping_add(0x7fe8) as u64) << 16;
        w64(m, p, x1 | y1_a | z_bit);
        p = p.wrapping_add(8);

        w64(m, p, v1);
        p = p.wrapping_add(8);

        let x0_b = neg_hw.wrapping_add(0x8000) as u64;
        w64(m, p, x0_b | y1_a | z_bit);
        p = p.wrapping_add(8);

        w64(m, p, uv_br);
        p = p.wrapping_add(8);

        let x1_b = pos_hw.wrapping_add(0x8000) as u64;
        let y1_b = (pos_hh.wrapping_add(0x7ff8) as u64) << 16;
        w64(m, p, x1_b | y1_b | z_bit);
        p = p.wrapping_add(8);
    }

    let mut push = |m: &mut Mem, v: u64| {
        w64(m, p, v);
        p = p.wrapping_add(8);
    };

    // 16-entry GS context reset.
    let draw_frame = (draw_fb as u64) | ((fbw as u64) << 16) | ((psm as u64) << 24);
    let zbuf_reg = (zbase as u64) | ((zpsm.wrapping_sub(0x30) as u64) << 24);
    let hh = height >> 1;
    let hw = width >> 1;
    let off_y_px = 0x800u32.wrapping_sub(hh);
    let off_x_px = 0x800u32.wrapping_sub(hw);
    let off_y_16 = off_y_px << 4;
    let off_x_16 = off_x_px << 4;
    let xyoffset = (off_x_16 as u64) | ((off_y_16 as u64) << 32);

    push(m, 0x1000_0000_0000_8010u64);
    push(m, 0xe);
    push(m, draw_frame);
    push(m, 0x4c);
    push(m, draw_frame);
    push(m, 0x4d);
    push(m, zbuf_reg);
    push(m, 0x4e);
    push(m, zbuf_reg);
    push(m, 0x4f);
    push(m, xyoffset);
    push(m, 0x18);
    push(m, xyoffset);
    push(m, 0x19);
    push(m, 0);
    push(m, 0x4a);
    push(m, 0);
    push(m, 0x4b);
    push(m, (0x80u64 << 32) | 0x80u64);
    push(m, 0x3b);
    push(m, 1);
    push(m, 0x1a);
    push(m, 1);
    push(m, 0x46);
    push(m, dither_en as u64);
    push(m, 0x45);
    let dimx = r64(m, this + 0x660);
    push(m, dimx);
    push(m, 0x44);
    push(m, 0);
    push(m, 0x49);
    push(m, 0);
    push(m, 0x22);
    push(m, 0);
    push(m, 0x3f);

    if crate::ps2f::load(lb_frac.0) != 1.0f32 {
        let vis_h = (lb_frac * u32_to_ps2f(height)).0 as i32 as u32;
        let bar_h = height.wrapping_sub(vis_h) >> 1;
        let x0_16 = off_x_16 as i32 as i64 as u64;
        let x1_16 = (width.wrapping_add(off_x_px) << 4) as i32 as i64 as u64;
        let y0_16 = off_y_16 as i32 as i64 as u64;
        let y1_px = bar_h.wrapping_add(off_y_px);
        let y1_16 = (y1_px << 4) as i32 as i64 as u64;
        let y2_px = bar_h.wrapping_add(vis_h).wrapping_add(off_y_px);
        let y2_16 = (y2_px << 4) as i32 as i64 as u64;
        let y3_px = y1_px.wrapping_add(height.wrapping_sub(bar_h));
        let y3_16 = (y3_px << 4) as i32 as i64 as u64;
        let black_rgbaq = 0x3f80_0000_8000_0000u64;
        let clear_rgbaq = ((clear_rgba | 0x8000_0000) as u64) | (0xfe00u64 << 46);

        push(m, 0x1000_0000_0000_800eu64);
        push(m, 0xe);
        push(m, 0x0003_0000u64);
        push(m, 0x47);
        push(m, 6);
        push(m, 0);
        push(m, black_rgbaq);
        push(m, 1);
        push(m, x0_16 | (y0_16 << 16));
        push(m, 5);
        push(m, x1_16 | (y1_16 << 16));
        push(m, 5);
        push(m, 6);
        push(m, 0);
        push(m, clear_rgbaq);
        push(m, 1);
        push(m, x0_16 | (y1_16 << 16));
        push(m, 5);
        push(m, x1_16 | (y2_16 << 16));
        push(m, 5);
        push(m, 6);
        push(m, 0);
        push(m, black_rgbaq);
        push(m, 1);
        push(m, x0_16 | (y2_16 << 16));
        push(m, 5);
        push(m, x1_16 | (y3_16 << 16));
        push(m, 5);
        push(m, 0x0005_00adu64);
        push(m, 0x47);
    } else {
        let clear_rgbaq = ((clear_rgba | 0x8000_0000) as u64) | (0xfe00u64 << 46);
        let x0_16 = off_x_16 as i32 as i64 as u64;
        let y0_16 = off_y_16 as i32 as i64 as u64;
        let x1_16 = (width.wrapping_add(off_x_px) << 4) as i32 as i64 as u64;
        let y1_16 = (height.wrapping_add(off_y_px) << 4) as i32 as i64 as u64;

        push(m, 0x1000_0000_0000_8006u64);
        push(m, 0xe);
        push(m, 0x0003_0000u64);
        push(m, 0x47);
        push(m, 6);
        push(m, 0);
        push(m, clear_rgbaq);
        push(m, 1);
        push(m, x0_16 | (y0_16 << 16));
        push(m, 5);
        push(m, x1_16 | (y1_16 << 16));
        push(m, 5);
        push(m, 0x0005_00adu64);
        push(m, 0x47);
    }

    env.call(m, FLUSH_CACHE, &[0]);
    let qwc = p.wrapping_sub(G_DISPLAY_PKT) >> 4;
    env.call(m, DMA_SEND_GIF, &[G_DISPLAY_PKT, qwc, 6])
}

// ---- Row G7z1: cPS2GraphicsMan::vf72_1dd9f8, vf78_1e1730, vf76_1e3a98, vf77_1e8210 ----

pub const G_CIRCLE_INIT: u32 = 0x0033_f0ac;
pub const G_CIRCLE_TBL: u32 = 0x003d_0f70;
pub const FONT_FIND_GLYPH: u32 = 0x0019_cc10;
pub const PS2RENDER_UPDATE_MODEL_MATRICES: u32 = 0x001e_85b0;

fn update_cached_matrices(m: &mut Mem, env: &mut dyn RenderEnv, gfx: u32) {
    if m.r32(gfx + 0x17d0) == 0 {
        m.w32(gfx + 0x17d0, 1);
        let cur_m = read_m4(m, m.r32(gfx + 0x3f4));
        let m1770 = mul_m4(&read_m4(m, gfx + 0x1730), &cur_m);
        write_m4(m, gfx + 0x1770, m1770);
        let cur_m2 = read_m4(m, m.r32(gfx + 0x3f4));
        write_m4(m, gfx + 0x490, cur_m2);
        let m510 = mul_m4(&read_m4(m, gfx + 0x4d0), &cur_m2);
        write_m4(m, gfx + 0x510, m510);
        let m5b0 = mul_m4(&read_m4(m, gfx + 0x570), &cur_m2);
        write_m4(m, gfx + 0x5b0, m5b0);
        env.call(m, PS2DRAW_SELECT_MATRIX_SET, &[m.r32(gfx + 0x480)]);
        env.call(m, PS2DRAW_SELECT_VIEWPORT, &[m.r32(gfx + 0x480), gfx + 0x610]);
    }
}

/// `cPS2GraphicsMan::vf72_1dd9f8` 0x1dd9f8(this, font, text_ptr, color_ptr, x, y, sx, sy, u_scale, v_scale, z):
/// update model matrices, emit a 2D-ortho or 3D-perspective REGLIST sprite packet (`ST/XYZ2/ST/XYZ2`) for each
/// glyph found via `Font_FindGlyph`, prepend the `0x50`-byte DMAcnt/VIF DIRECT/PRIM/RGBAQ header, advance
/// `this+0x680`, and submit via `PS2Render_Submit`.
#[allow(clippy::too_many_arguments)]
pub fn ps2_gfx_draw_font_string(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    font: u32,
    text_ptr: u32,
    color_ptr: u32,
    mut x: F,
    y: F,
    sx: F,
    sy: F,
    u_scale: F,
    v_scale: F,
    z: F,
) {
    env.call(m, PS2RENDER_UPDATE_MODEL_MATRICES, &[this]);
    let slot = m.r32(this + 0xe4);
    let hdr = m.r32(this + 0x680);
    let ortho = m.r32(this + slot.wrapping_mul(0x34) + 0x14);
    let mut p = hdr.wrapping_add(0x50);
    let mut cur = text_ptr;
    let mut count = 0u32;

    if ortho != 0 {
        let z_scr = F(f32::from_bits(m.r32(this + 0x1758))) * z + F(f32::from_bits(m.r32(this + 0x1768)));
        while m.r8(cur) != 0 {
            let ch = m.r8(cur) as u32;
            let g = env.call(m, FONT_FIND_GLYPH, &[font, ch]);
            if g != 0 {
                count = count.wrapping_add(1);
                let m00 = F(f32::from_bits(m.r32(this + 0x1730)));
                let m11 = F(f32::from_bits(m.r32(this + 0x1744)));
                let m30 = F(f32::from_bits(m.r32(this + 0x1760)));
                let m31 = F(f32::from_bits(m.r32(this + 0x1764)));

                let gu = m.r16(g + 4) as u32;
                let gv = m.r16(g + 6) as u32;
                let gw = m.r8(g + 2) as u32;
                let gh = m.r8(g + 3) as u32;

                let u0 = F(gu as i32 as f32) * u_scale;
                let v0 = F(gv as i32 as f32) * v_scale;
                let u1 = F(gu.wrapping_add(gw) as i32 as f32) * u_scale;
                let v1 = F(gv.wrapping_add(gh) as i32 as f32) * v_scale;

                let st0 = (u0.0.to_bits() as i32 as i64 as u64) | ((v0.0.to_bits() as u64) << 32);
                let st1 = (u1.0.to_bits() as i32 as i64 as u64) | ((v1.0.to_bits() as u64) << 32);
                let z_i = (crate::ps2f::load(z_scr.0) as i32 as u64) << 32;

                let ox = F((m.r8(g + 9) as i8) as i32 as f32);
                let oy = F((m.r8(g + 0xa) as i8) as i32 as f32);
                let x0 = (x + ox * sx) * m00 + m30;
                let y0 = (y + oy * sy) * m11 + m31;
                let x1 = x0 + (F(gw as i32 as f32) * sx) * m00;
                let y1 = y0 + (F(gh as i32 as f32) * sy) * m11;

                let xyz0 = (crate::ps2f::load(x0.0) as i32 as i64 as u64)
                    | (((crate::ps2f::load(y0.0) as i32 as i64) as u64) << 16)
                    | z_i;
                let xyz1 = (crate::ps2f::load(x1.0) as i32 as i64 as u64)
                    | (((crate::ps2f::load(y1.0) as i32 as i64) as u64) << 16)
                    | z_i;

                w64(m, p, st0);
                w64(m, p + 8, xyz0);
                w64(m, p + 0x10, st1);
                w64(m, p + 0x18, xyz1);
                p = p.wrapping_add(0x20);

                let adv = F((m.r8(g + 8) as i8) as i32 as f32);
                x = x + adv * sx;
            }
            cur = cur.wrapping_add(1);
        }
    } else {
        while m.r8(cur) != 0 {
            let ch = m.r8(cur) as u32;
            let g = env.call(m, FONT_FIND_GLYPH, &[font, ch]);
            if g != 0 {
                count = count.wrapping_add(1);
                let m00 = F(f32::from_bits(m.r32(this + 0x1730)));
                let m11 = F(f32::from_bits(m.r32(this + 0x1744)));

                let gu = m.r16(g + 4) as u32;
                let gv = m.r16(g + 6) as u32;
                let gw = m.r8(g + 2) as u32;
                let gh = m.r8(g + 3) as u32;

                let u0 = F(gu as i32 as f32) * u_scale;
                let v0 = F(gv as i32 as f32) * v_scale;
                let u1 = F(gu.wrapping_add(gw) as i32 as f32) * u_scale;
                let v1 = F(gv.wrapping_add(gh) as i32 as f32) * v_scale;

                let hw = (F(gw as i32 as f32) * sx) * F(0.5);
                let hh = (F(gh as i32 as f32) * sy) * F(0.5);
                let ox = F((m.r8(g + 9) as i8) as i32 as f32);
                let oy = F((m.r8(g + 0xa) as i8) as i32 as f32);
                let cx = (x + ox * sx) + hw;
                let cy = (y + oy * sy) + hh;

                let mat = read_m4(m, this + 0x1770);
                let tr = transform_v4(&mat, [cx, cy, z, F(1.0)]);
                let inv_w = F(1.0) / tr[3];
                let pc = [tr[0] * inv_w, tr[1] * inv_w, tr[2], inv_w];
                let delta = [(m00 * hw) * inv_w, (m11 * hh) * inv_w, F(0.0), F(0.0)];

                let v_min = [pc[0] - delta[0], pc[1] - delta[1], pc[2] - delta[2], pc[3] - delta[3]];
                let v_max = [pc[0] + delta[0], pc[1] + delta[1], pc[2] + delta[2], pc[3] + delta[3]];

                let st0 = (u0.0.to_bits() as i32 as i64 as u64) | ((v0.0.to_bits() as u64) << 32);
                let st1 = (u1.0.to_bits() as i32 as i64 as u64) | ((v1.0.to_bits() as u64) << 32);
                let xyz0 = (crate::ps2f::load(v_min[0].0) as i32 as i64 as u64)
                    | (((crate::ps2f::load(v_min[1].0) as i32 as i64) as u64) << 16)
                    | (((crate::ps2f::load((v_min[2] * v_min[3]).0) as i32) as u64) << 32);
                let xyz1 = (crate::ps2f::load(v_max[0].0) as i32 as i64 as u64)
                    | (((crate::ps2f::load(v_max[1].0) as i32 as i64) as u64) << 16)
                    | (((crate::ps2f::load((v_max[2] * v_max[3]).0) as i32) as u64) << 32);

                w64(m, p, st0);
                w64(m, p + 8, xyz0);
                w64(m, p + 0x10, st1);
                w64(m, p + 0x18, xyz1);
                p = p.wrapping_add(0x20);

                let adv = F((m.r8(g + 8) as i8) as i32 as f32);
                x = x + adv * sx;
            }
            cur = cur.wrapping_add(1);
        }
    }

    let c242 = F(f32::from_bits(0x4372_4000));
    let c128 = F(128.0);
    let ca = (F(f32::from_bits(m.r32(color_ptr))) * c128).0 as i32 as i64 as u64;
    let cr = (F(f32::from_bits(m.r32(color_ptr + 4))) * c242).0 as i32 as i64 as u64;
    let cg = (F(f32::from_bits(m.r32(color_ptr + 8))) * c242).0 as i32 as i64 as u64;
    let cb = (F(f32::from_bits(m.r32(color_ptr + 0xc))) * c242).0 as i32 as i64 as u64;
    let q_bits = 1.0f32.to_bits() as u64;
    let rgbaq = cr | (cg << 8) | (cb << 16) | (ca << 24) | (q_bits << 32);

    let g2 = count << 1;
    let dma_tag = (g2.wrapping_add(4) | 0x1000_0000) as i32 as i64 as u64;
    let vif_direct = ((g2.wrapping_add(3) | 0x5000_0000) as u64) << 32;
    let sprite_gif = ((count | 0x8000) as i32 as i64 as u64) | (0x8800u64 << 47);

    w64(m, hdr, dma_tag);
    w64(m, hdr + 8, 0);
    w64(m, hdr + 0x10, 0);
    w64(m, hdr + 0x18, vif_direct);
    w64(m, hdr + 0x20, 0x2400_0000_0000_0001u64);
    w64(m, hdr + 0x28, 0x10);
    w64(m, hdr + 0x30, 0x56);
    w64(m, hdr + 0x38, rgbaq);
    w64(m, hdr + 0x40, sprite_gif);
    w64(m, hdr + 0x48, 0x5252);
    m.w32(this + 0x680, p.wrapping_add(0x10));
    env.call(m, PS2_RENDER_SUBMIT, &[this, hdr, p, 0]);
}

/// `cPS2GraphicsMan::vf78_1e1730` 0x1e1730(out_vec4, this, in_vec4): refresh cached matrices if dirty, project
/// `in_vec4` via `PS2Render_ProjectToScreen`, convert GS screen coords back to pixel coords centered at
/// `(2048 - w/2, 2048 - h/2)` truncated to integers, clamp Z to `0..=0x00ffffff`, write `out_vec4`, and return
/// `out_vec4`.
pub fn ps2_gfx_project_to_pixel(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    out_vec4: u32,
    this: u32,
    in_vec4: u32,
) -> u32 {
    update_cached_matrices(m, env, this);
    ps2_render_project_to_screen(m, out_vec4, this, in_vec4);

    let w_half = u32_to_ps2f(m.r32(this + 0x698) >> 1);
    let px = F(f32::from_bits(m.r32(out_vec4))) - (F(2048.0) - w_half);
    m.w32(out_vec4, ((crate::ps2f::load(px.0) as i32) as f32).to_bits());

    let h_half = u32_to_ps2f(m.r32(this + 0x69c) >> 1);
    let py = F(f32::from_bits(m.r32(out_vec4 + 4))) - (F(2048.0) - h_half);
    m.w32(out_vec4 + 4, ((crate::ps2f::load(py.0) as i32) as f32).to_bits());

    let pz_i = crate::ps2f::load(f32::from_bits(m.r32(out_vec4 + 8))) as i32;
    let cz = if pz_i < 0 { 0 } else { pz_i.min(0x00ff_ffff) };
    m.w32(out_vec4 + 8, (cz as f32).to_bits());

    out_vec4
}

/// `cPS2GraphicsMan::vf76_1e3a98` 0x1e3a98(this, center_ptr, color_ptr, step_in, radius): transform `center_ptr`
/// by current modelview matrix (`vf+0xf8`), cull if `z > 3000.0`, pick LOD stride (`1/2/4` when `step_in <= 0`),
/// lazily populate the 16-entry unit circle at `0x3d0f70`, build a closed billboarded line-strip vertex buffer
/// at `sp_frame+0x60`, and draw via `this` virtual `+0x238`.
#[allow(clippy::too_many_arguments)]
pub fn ps2_gfx_draw_circle(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    center_ptr: u32,
    color_ptr: u32,
    step_in: i32,
    radius: F,
    sp_frame: u32,
) {
    let mv_ptr = call_gfx_vf(m, env, this, 0xf8, &[]);
    let mv = read_m4(m, mv_ptr);
    let center = transform_v4(&mv, read_v4(m, center_ptr));
    if 3000.0f32 < crate::ps2f::load(center[2].0) {
        return;
    }

    let step = if step_in > 0 {
        step_in
    } else if 2000.0f32 < crate::ps2f::load(center[2].0) {
        4
    } else if 750.0f32 < crate::ps2f::load(center[2].0) {
        2
    } else {
        1
    };

    if m.r32(G_CIRCLE_INIT) == 0 {
        const P1: u32 = 0x3f80_0000;
        const N1: u32 = 0xbf80_0000;
        const PA: u32 = 0x3ec2_8f5c;
        const NA: u32 = 0xbec2_8f5c;
        const PB: u32 = 0x3f35_c28f;
        const NB: u32 = 0xbf35_c28f;
        const PC: u32 = 0x3f6b_851f;
        const NC: u32 = 0xbf6b_851f;
        const PTS: [(u32, u32); 16] = [
            (0, P1),
            (PA, PC),
            (PB, PB),
            (PC, PA),
            (P1, 0),
            (PC, NA),
            (PB, NB),
            (PA, NC),
            (0, N1),
            (NA, NC),
            (NB, NB),
            (NC, NA),
            (N1, 0),
            (NC, PA),
            (NB, PB),
            (NA, PC),
        ];
        for (i, &(cx, cy)) in PTS.iter().enumerate() {
            let a = G_CIRCLE_TBL.wrapping_add((i as u32) << 4);
            m.w32(a, cx);
            m.w32(a + 4, cy);
            m.w32(a + 8, 0);
            m.w32(a + 0xc, 0);
        }
        m.w32(G_CIRCLE_INIT, 1);
    }

    call_gfx_vf(m, env, this, 0x1f0, &[0xffff_ffff, 0]);
    call_gfx_vf(m, env, this, 0x1e0, &[0]);
    call_gfx_vf(m, env, this, 0xd8, &[]);
    call_gfx_vf(m, env, this, 0x108, &[]);

    let verts = sp_frame.wrapping_add(0x60);
    let c128 = F(128.0);
    let mut count = 0u32;
    let mut idx = 0i32;
    while idx < 16 {
        let v = verts.wrapping_add(count.wrapping_mul(0x30));
        let ca = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr))) * c128).0) as i32 as u32;
        let cr = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr + 4))) * c128).0) as i32 as u32;
        let cg = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr + 8))) * c128).0) as i32 as u32;
        let cb = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr + 0xc))) * c128).0) as i32 as u32;
        m.w32(v + 0x10, cr);
        m.w32(v + 0x14, cg);
        m.w32(v + 0x18, cb);
        m.w32(v + 0x1c, ca);

        let pt = read_v4(m, G_CIRCLE_TBL.wrapping_add((idx as u32) << 4));
        let pos = [
            center[0] + pt[0] * radius,
            center[1] + pt[1] * radius,
            center[2] + pt[2] * radius,
            center[3] + pt[3] * radius,
        ];
        write_v4(m, v + 0x20, pos);
        count = count.wrapping_add(1);
        idx += step;
    }

    // Closing vertex from entry 0.
    let v = verts.wrapping_add(count.wrapping_mul(0x30));
    let ca = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr))) * c128).0) as i32 as u32;
    let cr = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr + 4))) * c128).0) as i32 as u32;
    let cg = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr + 8))) * c128).0) as i32 as u32;
    let cb = crate::ps2f::load((F(f32::from_bits(m.r32(color_ptr + 0xc))) * c128).0) as i32 as u32;
    m.w32(v + 0x10, cr);
    m.w32(v + 0x14, cg);
    m.w32(v + 0x18, cb);
    m.w32(v + 0x1c, ca);
    let pt0 = read_v4(m, G_CIRCLE_TBL);
    let pos0 = [
        center[0] + pt0[0] * radius,
        center[1] + pt0[1] * radius,
        center[2] + pt0[2] * radius,
        center[3] + pt0[3] * radius,
    ];
    write_v4(m, v + 0x20, pos0);

    call_gfx_vf(m, env, this, 0x238, &[count.wrapping_add(1), verts, 0]);
    call_gfx_vf(m, env, this, 0x1e0, &[0]);
    call_gfx_vf(m, env, this, 0xe0, &[]);
}

/// `cPS2GraphicsMan::vf77_1e8210` 0x1e8210(this, pt_ptr): refresh cached matrices if dirty, transform `pt_ptr`
/// by `this+0x1770`, divide `x`/`y` by `w`, and return the 6-bit frustum clip outcode (`1/2/4/8/0x10/0x20`,
/// XORed with `0x2f` when `1/w < 0`).
pub fn ps2_gfx_clip_point(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, pt_ptr: u32) -> u32 {
    update_cached_matrices(m, env, this);
    let mat = read_m4(m, this + 0x1770);
    let tr = transform_v4(&mat, read_v4(m, pt_ptr));
    let inv_w = F(1.0) / tr[3];
    let sx = tr[0] * inv_w;
    let sy = tr[1] * inv_w;

    let min_x = f32::from_bits(m.r32(this + 0x17b0));
    let max_x = f32::from_bits(m.r32(this + 0x17c0));
    let min_y = f32::from_bits(m.r32(this + 0x17b4));
    let max_y = f32::from_bits(m.r32(this + 0x17c4));
    let near_z = f32::from_bits(m.r32(this + 0x17b8));
    let far_z = f32::from_bits(m.r32(this + 0x17c8));

    let mut code = 0u32;
    if crate::ps2f::load(sx.0) < crate::ps2f::load(min_x) {
        code = 2;
    }
    if crate::ps2f::load(max_x) < crate::ps2f::load(sx.0) {
        code |= 1;
    }
    if crate::ps2f::load(sy.0) < crate::ps2f::load(min_y) {
        code |= 8;
    }
    if crate::ps2f::load(max_y) < crate::ps2f::load(sy.0) {
        code |= 4;
    }
    if crate::ps2f::load(inv_w.0) < 0.0f32 {
        code ^= 0x2f;
    } else {
        let z = crate::ps2f::load(tr[2].0);
        if crate::ps2f::load(near_z) < z {
            code |= 0x20;
        }
        if z < crate::ps2f::load(far_z) {
            code |= 0x10;
        }
    }
    code
}

// ---- Row G7z2: cPS2GraphicsMan::vf28_1e99a8 (SetCameraEuler), vf70_1e3260 (DrawLineStrip) ----

pub const PS2RENDER_CLIP_LINE: u32 = 0x001e_50d8;

fn post_mul_rodrigues(m: &mut Mem, env: &mut dyn RenderEnv, this: u32, ax: F, ay: F, az: F, angle: f32, sin_ptr: u32, cos_ptr: u32) {
    env.call(m, MATH_SIN_COS, &[sin_ptr, cos_ptr, angle.to_bits()]);
    let s = F(f32::from_bits(m.r32(sin_ptr)));
    let c = F(f32::from_bits(m.r32(cos_ptr)));
    let t = F(1.0) - c;
    let tx = t * ax;
    let ty = t * ay;
    let tz = t * az;
    let sx = s * ax;
    let sy = s * ay;
    let sz = s * az;
    let rot = [
        [tx * ax + c, ty * ax - sz, tz * ax + sy, F(0.0)],
        [tx * ay + sz, ty * ay + c, tz * ay - sx, F(0.0)],
        [tx * az - sy, ty * az + sx, tz * az + c, F(0.0)],
        [F(0.0), F(0.0), F(0.0), F(1.0)],
    ];
    let mat_ptr = m.r32(this + 0x3f4);
    let lhs = read_m4(m, mat_ptr);
    write_m4(m, mat_ptr, mul_m4(&lhs, &rot));
}

/// `cPS2GraphicsMan::vf28_1e99a8` 0x1e99a8(this, pos_ptr, rx, ry, rz): load `gIdentityMat4` (`0x346440`) into
/// `*(this+0x3f4)`, swap Y/Z basis axes, post-multiply Rodrigues rotations about X (`-rx`), Z (`-ry`), and Y
/// (`-rz`) via `Math_SinCos`, apply negated camera translation `(-x, -y, -z, w)` into row 3, and clear
/// `*(this+0x17d0)`.
pub fn ps2_gfx_set_camera_euler(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    pos_ptr: u32,
    rx: f32,
    ry: f32,
    rz: f32,
    sp_frame: u32,
) {
    let mat_ptr = m.r32(this + 0x3f4);
    let id = read_m4(m, G_IDENTITY_MAT4);
    write_m4(m, mat_ptr, id);
    let one = 1.0f32.to_bits();
    m.w32(mat_ptr + 0x14, 0);
    m.w32(mat_ptr + 0x24, one);
    m.w32(mat_ptr + 0x18, one);
    m.w32(mat_ptr + 0x28, 0);

    post_mul_rodrigues(
        m,
        env,
        this,
        F(1.0),
        F(0.0),
        F(0.0),
        -rx,
        sp_frame.wrapping_add(0x50),
        sp_frame.wrapping_add(0x54),
    );
    post_mul_rodrigues(
        m,
        env,
        this,
        F(0.0),
        F(0.0),
        F(1.0),
        -ry,
        sp_frame.wrapping_add(0x58),
        sp_frame.wrapping_add(0x5c),
    );
    post_mul_rodrigues(
        m,
        env,
        this,
        F(0.0),
        F(1.0),
        F(0.0),
        -rz,
        sp_frame.wrapping_add(0x60),
        sp_frame.wrapping_add(0x64),
    );

    let p = read_v4(m, pos_ptr);
    let neg_one = F(-1.0);
    let neg_p = [
        p[0] * neg_one,
        p[1] * neg_one,
        p[2] * neg_one,
        F(-(p[3] * neg_one).0),
    ];
    let mat_ptr2 = m.r32(this + 0x3f4);
    let cur = read_m4(m, mat_ptr2);
    write_v4(m, mat_ptr2 + 0x30, transform_v4(&cur, neg_p));
    m.w32(this + 0x17d0, 0);
}

fn copy_bytes(m: &mut Mem, dst: u32, src: u32, len: u32) {
    for i in 0..len {
        let b = m.r8(src.wrapping_add(i));
        m.w8(dst.wrapping_add(i), b);
    }
}

/// `cPS2GraphicsMan::vf70_1e3260` 0x1e3260(this, count, verts_ptr): refresh cached matrices if dirty, transform
/// and clip a `count`-vertex 3D line strip (stride `0x30`) against the frustum via `PS2Render_ClipLine`, emit
/// clipped segments via `StripPacket_Init`/`Begin`/`AddVertex`/`Destroy(2)`.
pub fn ps2_gfx_draw_line_strip(
    m: &mut Mem,
    env: &mut dyn RenderEnv,
    this: u32,
    count: i32,
    verts_ptr: u32,
    sp_frame: u32,
) {
    update_cached_matrices(m, env, this);
    let pkt = sp_frame.wrapping_add(0x10);
    strip_packet_init(m, pkt, this.wrapping_add(0x680));

    let mut prev_code: u32 = 0xffff_ffff;
    let prev_scr_ptr = sp_frame;
    let cur_scr_ptr = sp_frame.wrapping_add(0x20);

    for i in 0..count {
        let v_ptr = verts_ptr.wrapping_add((i as u32).wrapping_mul(0x30));
        let mat = read_m4(m, this + 0x1770);
        let tr = transform_v4(&mat, read_v4(m, v_ptr + 0x20));
        let inv_w = F(1.0) / tr[3];
        let sx = tr[0] * inv_w;
        let sy = tr[1] * inv_w;
        let cur_scr = [sx, sy, tr[2], inv_w];
        write_v4(m, cur_scr_ptr, cur_scr);

        let min_x = f32::from_bits(m.r32(this + 0x17b0));
        let max_x = f32::from_bits(m.r32(this + 0x17c0));
        let min_y = f32::from_bits(m.r32(this + 0x17b4));
        let max_y = f32::from_bits(m.r32(this + 0x17c4));
        let near_z = f32::from_bits(m.r32(this + 0x17b8));
        let far_z = f32::from_bits(m.r32(this + 0x17c8));

        let mut code = 0u32;
        if crate::ps2f::load(sx.0) < crate::ps2f::load(min_x) {
            code = 2;
        }
        if crate::ps2f::load(max_x) < crate::ps2f::load(sx.0) {
            code |= 1;
        }
        if crate::ps2f::load(sy.0) < crate::ps2f::load(min_y) {
            code |= 8;
        }
        if crate::ps2f::load(max_y) < crate::ps2f::load(sy.0) {
            code |= 4;
        }
        if crate::ps2f::load(inv_w.0) < 0.0f32 {
            code ^= 0x2f;
        } else {
            let z = crate::ps2f::load(tr[2].0);
            if crate::ps2f::load(near_z) < z {
                code |= 0x20;
            }
            if z < crate::ps2f::load(far_z) {
                code |= 0x10;
            }
        }

        if code == 0 {
            if prev_code == 0 {
                strip_packet_add_vertex(m, pkt, v_ptr, cur_scr_ptr);
            } else if i == 0 {
                strip_packet_begin(m, pkt, v_ptr, cur_scr_ptr);
            } else {
                let v_buf = sp_frame.wrapping_add(0x80);
                let s_buf = sp_frame.wrapping_add(0x30);
                let c_buf = sp_frame.wrapping_add(0x50);
                copy_bytes(m, v_buf, v_ptr.wrapping_sub(0x30), 0x30);
                copy_bytes(m, v_buf.wrapping_add(0x30), v_ptr, 0x30);
                copy_bytes(m, s_buf, prev_scr_ptr, 0x10);
                copy_bytes(m, s_buf.wrapping_add(0x10), cur_scr_ptr, 0x10);
                m.w32(c_buf, prev_code);
                m.w32(c_buf + 4, code);
                env.call(m, PS2RENDER_CLIP_LINE, &[this, v_buf, s_buf, c_buf]);
                strip_packet_begin(m, pkt, v_buf, s_buf);
                strip_packet_add_vertex(m, pkt, v_ptr, cur_scr_ptr);
            }
        } else if prev_code == 0 {
            let v_buf = sp_frame.wrapping_add(0x30);
            let s_buf = sp_frame.wrapping_add(0x90);
            let c_buf = sp_frame.wrapping_add(0xb0);
            copy_bytes(m, v_buf, v_ptr.wrapping_sub(0x30), 0x30);
            copy_bytes(m, v_buf.wrapping_add(0x30), v_ptr, 0x30);
            copy_bytes(m, s_buf, prev_scr_ptr, 0x10);
            copy_bytes(m, s_buf.wrapping_add(0x10), cur_scr_ptr, 0x10);
            m.w32(c_buf, prev_code);
            m.w32(c_buf + 4, code);
            env.call(m, PS2RENDER_CLIP_LINE, &[this, v_buf, s_buf, c_buf]);
            strip_packet_add_vertex(m, pkt, v_buf.wrapping_add(0x30), s_buf.wrapping_add(0x10));
        } else if (prev_code & code) == 0 {
            let v_buf = sp_frame.wrapping_add(0x30);
            let s_buf = sp_frame.wrapping_add(0x90);
            let c_buf = sp_frame.wrapping_add(0xb0);
            copy_bytes(m, v_buf, v_ptr.wrapping_sub(0x30), 0x30);
            copy_bytes(m, v_buf.wrapping_add(0x30), v_ptr, 0x30);
            copy_bytes(m, s_buf, prev_scr_ptr, 0x10);
            copy_bytes(m, s_buf.wrapping_add(0x10), cur_scr_ptr, 0x10);
            m.w32(c_buf, prev_code);
            m.w32(c_buf + 4, code);
            if env.call(m, PS2RENDER_CLIP_LINE, &[this, v_buf, s_buf, c_buf]) != 0 {
                strip_packet_begin(m, pkt, v_buf, s_buf);
                strip_packet_add_vertex(m, pkt, v_buf.wrapping_add(0x30), s_buf.wrapping_add(0x10));
            }
        }

        prev_code = code;
        copy_bytes(m, prev_scr_ptr, cur_scr_ptr, 0x10);
    }

    strip_packet_destroy(m, env, pkt, 2);
}

// ---- Row G7z3: PS2Render_ClipLine (0x1e50d8) ----

fn clip_lerp_vtx(m: &mut Mem, verts: u32, idx: u32, t: F) {
    let v_out = verts.wrapping_add(idx.wrapping_mul(0x30));
    let u0 = F(f32::from_bits(m.r32(verts)));
    let u1 = F(f32::from_bits(m.r32(verts + 0x30)));
    m.w32(v_out, (u0 + t * (u1 - u0)).0.to_bits());

    let v0 = F(f32::from_bits(m.r32(verts + 4)));
    let v1 = F(f32::from_bits(m.r32(verts + 0x34)));
    m.w32(v_out + 4, (v0 + t * (v1 - v0)).0.to_bits());

    for off in [0x10u32, 0x14, 0x18, 0x1c] {
        let c0 = m.r32(verts + off);
        let c1 = m.r32(verts + 0x30 + off);
        let diff = c1.wrapping_sub(c0);
        let val = u32_to_ps2f(c0) + t * u32_to_ps2f(diff);
        m.w32(v_out + off, (crate::ps2f::load(val.0) as i32) as u32);
    }
}

/// `PS2Render_ClipLine` 0x1e50d8(this, verts, scr, codes): clip a 2-vertex screen-space line segment (`verts[2]`
/// stride `0x30`, `scr[2]` stride `0x10`, `codes[2]` stride `4`) against all 6 frustum planes in order
/// Near (`0x20`), Far (`0x10`), Top (`0x08`), Bottom (`0x04`), Left (`0x02`), Right (`0x01`), updating vertices,
/// screen coords, and outcodes in place; returns 0 on trivial reject, else 1.
pub fn ps2_render_clip_line(m: &mut Mem, this: u32, verts: u32, scr: u32, codes: u32) -> u32 {
    let min_x = F(f32::from_bits(m.r32(this + 0x17b0)));
    let min_y = F(f32::from_bits(m.r32(this + 0x17b4)));
    let max_x = F(f32::from_bits(m.r32(this + 0x17c0)));
    let max_y = F(f32::from_bits(m.r32(this + 0x17c4)));

    let mut c0 = m.r32(codes);
    let mut c1 = m.r32(codes + 4);
    let mut or_c = c0 | c1;

    // 1. Near (0x20) & 2. Far (0x10)
    for &(bit, shift, z_off, w_off) in &[
        (0x20u32, 5u32, 0x17b8u32, 0x17bcu32),
        (0x10u32, 4u32, 0x17c8u32, 0x17ccu32),
    ] {
        if (or_c & bit) != 0 {
            let idx = ((c0 >> shift) ^ 1) & 1;
            let s0 = read_v4(m, scr);
            let s1 = read_v4(m, scr + 0x10);
            let z_clip = F(f32::from_bits(m.r32(this + z_off)));
            let w_clip = F(f32::from_bits(m.r32(this + w_off)));
            let t = (s0[3] - w_clip) / (s0[3] - s1[3]);
            let t_attr = (t * s1[3]) / w_clip;
            let nx = s0[0] - t * (s0[0] - s1[0]);
            let ny = s0[1] - t * (s0[1] - s1[1]);
            write_v4(m, scr + (idx << 4), [nx, ny, z_clip, w_clip]);
            clip_lerp_vtx(m, verts, idx, t_attr);

            let mut nc = 0u32;
            if crate::ps2f::load(nx.0) < crate::ps2f::load(min_x.0) {
                nc = 2;
            }
            if crate::ps2f::load(max_x.0) < crate::ps2f::load(nx.0) {
                nc |= 1;
            }
            if crate::ps2f::load(ny.0) < crate::ps2f::load(min_y.0) {
                nc |= 8;
            }
            if crate::ps2f::load(max_y.0) < crate::ps2f::load(ny.0) {
                nc |= 4;
            }
            m.w32(codes + (idx << 2), nc);
            c0 = m.r32(codes);
            c1 = m.r32(codes + 4);
            if (c0 & c1) != 0 {
                return 0;
            }
            or_c = c0 | c1;
        }
    }

    // 3. Top (0x08) & 4. Bottom (0x04)
    for &(bit, shift, y_clip) in &[(8u32, 3u32, min_y), (4u32, 2u32, max_y)] {
        if (or_c & bit) != 0 {
            let idx = ((c0 >> shift) ^ 1) & 1;
            let s0 = read_v4(m, scr);
            let s1 = read_v4(m, scr + 0x10);
            let t = (s0[1] - y_clip) / (s0[1] - s1[1]);
            let nx = s0[0] - t * (s0[0] - s1[0]);
            let nz = s0[2] - t * (s0[2] - s1[2]);
            let nw = s0[3] - t * (s0[3] - s1[3]);
            write_v4(m, scr + (idx << 4), [nx, y_clip, nz, nw]);
            clip_lerp_vtx(m, verts, idx, t);

            let mut nc = 0u32;
            if crate::ps2f::load(nx.0) < crate::ps2f::load(min_x.0) {
                nc = 2;
            }
            if crate::ps2f::load(max_x.0) < crate::ps2f::load(nx.0) {
                nc |= 1;
            }
            m.w32(codes + (idx << 2), nc);
            c0 = m.r32(codes);
            c1 = m.r32(codes + 4);
            if (c0 & c1) != 0 {
                return 0;
            }
            or_c = c0 | c1;
        }
    }

    // 5. Left (0x02)
    if (or_c & 2) != 0 {
        let idx = ((c0 >> 1) ^ 1) & 1;
        let s0 = read_v4(m, scr);
        let s1 = read_v4(m, scr + 0x10);
        let t = (s0[0] - min_x) / (s0[0] - s1[0]);
        let ny = s0[1] - t * (s0[1] - s1[1]);
        let nz = s0[2] - t * (s0[2] - s1[2]);
        let nw = s0[3] - t * (s0[3] - s1[3]);
        write_v4(m, scr + (idx << 4), [min_x, ny, nz, nw]);
        clip_lerp_vtx(m, verts, idx, t);
        m.w32(codes + (idx << 2), 0);
    }

    // 6. Right (0x01)
    if (or_c & 1) != 0 {
        let idx = (m.r32(codes) ^ 1) & 1;
        let s0 = read_v4(m, scr);
        let s1 = read_v4(m, scr + 0x10);
        let t = (s0[0] - max_x) / (s0[0] - s1[0]);
        let ny = s0[1] - t * (s0[1] - s1[1]);
        let nz = s0[2] - t * (s0[2] - s1[2]);
        let nw = s0[3] - t * (s0[3] - s1[3]);
        write_v4(m, scr + (idx << 4), [max_x, ny, nz, nw]);
        clip_lerp_vtx(m, verts, idx, t);
        m.w32(codes + (idx << 2), 0);
    }

    1
}

// ---- Row G7z4: final 7 render functions (FP save/restore, VIF1/VBLANK/DMA IRQ handlers, RenderThread, CullBox cached) ----

pub const D1_TADR: u32 = 0x1000_9030;

/// `Gfx_SaveFpRegs` 0x1c09d0(dst): save `$f0..$f31` as 32 sign-extended 64-bit words (`mfc1` + `sd`) at `dst`.
pub fn gfx_save_fp_regs(m: &mut Mem, dst: u32, fpr: &[u32; 32]) {
    for (i, &bits) in fpr.iter().enumerate() {
        w64(m, dst.wrapping_add((i as u32) << 3), bits as i32 as i64 as u64);
    }
}

/// `Gfx_RestoreFpRegs` 0x1c0b60(src): restore `$f0..$f31` from the 32 64-bit slots at `src` (`ld` + `mtc1`).
pub fn gfx_restore_fp_regs(m: &Mem, src: u32, fpr: &mut [u32; 32]) {
    for (i, slot) in fpr.iter_mut().enumerate() {
        *slot = m.r32(src.wrapping_add((i as u32) << 3));
    }
}

/// `Gfx_Vif1Interrupt` 0x1c0c70(): save FP regs to `sp_buf`, force-break VIF1 (`VIF1_FBRST = 8`) if
/// `VIF1_STAT & 0x400 != 0`, increment `*(gVif1Irq + 0xc)`, restore FP regs, and return 1.
pub fn gfx_vif1_interrupt(m: &mut Mem, fpr: &mut [u32; 32], sp_buf: u32) -> u32 {
    gfx_save_fp_regs(m, sp_buf, fpr);
    if (m.r32(VIF1_STAT) & 0x400) != 0 {
        m.w32(VIF1_FBRST, 8);
    }
    let cnt = m.r32(G_VIF1_IRQ + 0xc).wrapping_add(1);
    m.w32(G_VIF1_IRQ + 0xc, cnt);
    gfx_restore_fp_regs(m, sp_buf, fpr);
    1
}

/// `cPS2GraphicsMan::vf81_1e1e68` 0x1e1e68(this, min_ptr, max_ptr): frustum-cull an AABB against the cached
/// clip matrix at `this+0x510` via VU0 micro program `0x320` (`cull::box_test`).
pub fn ps2_gfx_cull_box_cached(m: &Mem, this: u32, min_ptr: u32, max_ptr: u32) -> u32 {
    crate::cull::box_test(m, this.wrapping_add(0x510), min_ptr, max_ptr)
}

/// `Gfx_VblankStartHandler` 0x1e3fa8(cause, arg): assert `cause == 2` (else trap), call `Gfx_OnVblankStart(arg)`,
/// and return 1.
pub fn gfx_vblank_start_handler(m: &mut Mem, env: &mut dyn RenderEnv, cause: u32, arg: u32) -> Option<u32> {
    if cause != 2 {
        return None;
    }
    gfx_on_vblank_start(m, env, arg);
    Some(1)
}

/// `Gfx_Vif1DmaHandler` 0x1e4028(ch, arg): assert `ch == 1` (else trap), call `Gfx_OnVif1DmaDone(arg)`, and
/// return 1.
pub fn gfx_vif1_dma_handler(m: &mut Mem, env: &mut dyn RenderEnv, ch: u32, arg: u32) -> Option<u32> {
    if ch != 1 {
        return None;
    }
    gfx_on_vif1_dma_done(m, env, arg);
    Some(1)
}

/// `Gfx_RenderThread` 0x1e4140(this): run one iteration of the render thread loop (`WaitSema(+0x700)`,
/// `WaitSema(+0x704)`, handle state 5 display flip, state 0 buffer kick, or state 2 lens-buffer + callback kick,
/// and `SignalSema(+0x704)`).
pub fn gfx_render_thread_step(m: &mut Mem, env: &mut dyn RenderEnv, this: u32) {
    env.call(m, WAIT_SEMA, &[m.r32(this + 0x700)]);
    env.call(m, WAIT_SEMA, &[m.r32(this + 0x704)]);

    if m.r32(this + 0x6d8) == 5 {
        let cur = m.r32(this + 0x6e4);
        m.w32(this + 0x6dc + (cur << 2), 0);
        m.w32(this + 0x6d8, 0);
        env.call(m, GFX_PROGRAM_DISPLAY, &[this, 1, 0]);
    }

    let mut kicked_main = false;
    if m.r32(this + 0x6d8) == 0 {
        let next = m.r32(this + 0x6e8);
        if m.r32(this + 0x6dc + (next << 2)) == 2 {
            m.w32(this + 0x6e4, next);
            let cur = m.r32(this + 0x6e4);
            m.w32(this + 0x6dc + (cur << 2), 3);
            m.w32(this + 0x6d8, 1);
            env.call(m, FLUSH_CACHE, &[0]);
            m.w32(D1_TADR, m.r32(this + 0x6ec));
            // Hardware clears STR (bit 8) of 0x185 once started.
            m.w32(D1_CHCR, 0x0085);
            kicked_main = true;
        }
    }

    if !kicked_main && m.r32(this + 0x6d8) == 2 {
        let lens = m.r32(this + 0x694);
        w64(m, lens + 8, 0);
        w64(m, lens, 0x7000_0000u64);
        let cb = m.r32(this + 0x1d88);
        if cb != 0 {
            let arg = m.r32(this + 0x1d8c);
            env.call(m, cb, &[arg]);
        }
        m.w32(this + 0x6d8, 3);
        env.call(m, FLUSH_CACHE, &[0]);
        m.w32(D1_TADR, m.r32(this + 0x694));
        m.w32(D1_CHCR, 0x0085);
    }

    env.call(m, SIGNAL_SEMA, &[m.r32(this + 0x704)]);
}
