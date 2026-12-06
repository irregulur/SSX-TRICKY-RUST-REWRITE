//! 1:1 ports of the final 22 `ported` functions across `tutorial` (9),
//! `animation` (6), `scoring` (4), `wipeout` (2), and `replay` (1)
//! (`0x10ed68..0x236830`, `SLUS_203.26`), checked bit-for-bit against the
//! R5900 runner in `tests/small_sys_x3r_tail.rs` (board row `X3r`).

use crate::libsnd_dsp::SndMem;

#[inline]
fn r8(mem: &dyn SndMem, addr: u32) -> u8 {
    mem.r8(addr)
}
#[inline]
fn w8(mem: &mut dyn SndMem, addr: u32, v: u8) {
    mem.w8(addr, v);
}
#[inline]
fn r16(mem: &dyn SndMem, addr: u32) -> i16 {
    mem.r16(addr) as i16
}
#[inline]
fn r32(mem: &dyn SndMem, addr: u32) -> u32 {
    mem.r32(addr)
}
#[inline]
fn w32(mem: &mut dyn SndMem, addr: u32, v: u32) {
    mem.w32(addr, v);
}
#[inline]
fn r_f32(mem: &dyn SndMem, addr: u32) -> f32 {
    f32::from_bits(r32(mem, addr))
}
#[inline]
fn w_f32(mem: &mut dyn SndMem, addr: u32, v: f32) {
    w32(mem, addr, v.to_bits());
}
#[inline]
fn r_vec4(mem: &dyn SndMem, addr: u32) -> [f32; 4] {
    [
        r_f32(mem, addr),
        r_f32(mem, addr.wrapping_add(4)),
        r_f32(mem, addr.wrapping_add(8)),
        r_f32(mem, addr.wrapping_add(12)),
    ]
}
#[inline]
fn w_vec4(mem: &mut dyn SndMem, addr: u32, v: [f32; 4]) {
    w_f32(mem, addr, v[0]);
    w_f32(mem, addr.wrapping_add(4), v[1]);
    w_f32(mem, addr.wrapping_add(8), v[2]);
    w_f32(mem, addr.wrapping_add(12), v[3]);
}
#[inline]
fn vadd4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
#[inline]
fn vsub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}
#[inline]
fn vdot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    let p0 = a[0] * b[0];
    let p1 = a[1] * b[1];
    let p2 = a[2] * b[2];
    let p3 = a[3] * b[3];
    ((p0 + p1) + 1.0_f32 * p2) + 1.0_f32 * p3
}
#[inline]
fn vcross3_w0(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
        0.0_f32,
    ]
}
#[inline]
fn mul_mat3_col(mem: &dyn SndMem, mat: u32, v: [f32; 4]) -> [f32; 4] {
    let m00 = r_f32(mem, mat);
    let m01 = r_f32(mem, mat.wrapping_add(0x04));
    let m02 = r_f32(mem, mat.wrapping_add(0x08));
    let m10 = r_f32(mem, mat.wrapping_add(0x0c));
    let m11 = r_f32(mem, mat.wrapping_add(0x10));
    let m12 = r_f32(mem, mat.wrapping_add(0x14));
    let m20 = r_f32(mem, mat.wrapping_add(0x18));
    let m21 = r_f32(mem, mat.wrapping_add(0x1c));
    let m22 = r_f32(mem, mat.wrapping_add(0x20));
    [
        (m00 * v[0] + m10 * v[1]) + m20 * v[2],
        (m01 * v[0] + m11 * v[1]) + m21 * v[2],
        (m02 * v[0] + m12 * v[1]) + m22 * v[2],
        v[3],
    ]
}

pub const G_APP: u32 = 0x0033_7c58;
pub const G_BXLIST_MGR: u32 = 0x0033_7c60;
pub const G_AI_PATH_SET: u32 = 0x0033_7fb8;
pub const G_TRICK_DEF_PATH: u32 = 0x0031_e070;
pub const G_TRICK_DEF_LOADED: u32 = 0x0031_e08c;
pub const G_TRICK_DEF_BUF: u32 = 0x0031_e210;

/// Host callbacks for the `X3r` functions that invoke external or virtual callees.
pub trait SmallSysX3rHost {
    fn collide_boarder_sph_tree(
        &mut self,
        _mem: &mut dyn SndMem,
        _roller_sph: u32,
        _boarder_sph: u32,
    ) -> (u32, [f32; 4], [f32; 4]) {
        (0, [0.0; 4], [0.0; 4])
    }
    fn rigid_body_add_impulse(
        &mut self,
        _mem: &mut dyn SndMem,
        _body: u32,
        _r: [f32; 4],
        _impulse: [f32; 4],
    ) {
    }
    fn roller_on_hit(&mut self, _mem: &mut dyn SndMem, _roller: u32, _arg: u32) {}

    fn ea_mem_set(&mut self, mem: &mut dyn SndMem, dst: u32, val: u32, len: u32) {
        for i in 0..len {
            w8(mem, dst.wrapping_add(i), val as u8);
        }
    }
    fn lesson_man_set_state(&mut self, _mem: &mut dyn SndMem, _this: u32, _state: u32) {}
    fn pad_save_state(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _dst: u32) {}
    fn pad_load_state(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _src: &[u8; 32]) {}
    fn pad_restore_state(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _src: u32) {}

    fn bx_list_delete_all(&mut self, _mem: &mut dyn SndMem, _mgr: u32, _list_id: u32) {}
    fn hud_hide_item(&mut self, _mem: &mut dyn SndMem, _hud: u32, _item: u32, _arg2: u32) {}
    fn camera_reset(&mut self, _mem: &mut dyn SndMem, _cam: u32) {}
    fn boarder_render_reset(&mut self, _mem: &mut dyn SndMem, _render: u32) {}
    fn game_reset_world(&mut self, _mem: &mut dyn SndMem, _world: u32) {}
    fn lesson_restart_rider(&mut self, _mem: &mut dyn SndMem, _lesson: u32) {}
    fn camera_cut(&mut self, _mem: &mut dyn SndMem, _cam: u32) {}
    fn camera_force_cut_fade(&mut self, _mem: &mut dyn SndMem) {}

    fn ai_path_set_get_main_path(&mut self, _mem: &mut dyn SndMem, _set: u32) -> u32 {
        0
    }
    fn ai_path_set_get_path(&mut self, _mem: &mut dyn SndMem, _set: u32, _idx: u32) -> u32 {
        0
    }
    fn boarder_set_restart_point(
        &mut self,
        _mem: &mut dyn SndMem,
        _boarder: u32,
        _main_path: u32,
        _path0: u32,
    ) {
    }
    fn boarder_vcall_48(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) {}
    fn boarder_start_lesson_wait(&mut self, _mem: &mut dyn SndMem, _boarder: u32) {}

    fn file_load_into(&mut self, _mem: &mut dyn SndMem, _path: u32, _dst: u32, _len: u32) {}
    fn score_reset(&mut self, _mem: &mut dyn SndMem, _score: u32) {}
    fn score_bank_points(&mut self, _mem: &mut dyn SndMem, _score: u32) {}
    fn game_is_lead_or_focus_rider(
        &mut self,
        _mem: &mut dyn SndMem,
        _game: u32,
        _rider_idx: u32,
    ) -> u32 {
        0
    }

    fn broadphase_move_box(&mut self, _mem: &mut dyn SndMem, _bp: u32, _box_ptr: u32) {}
    fn anim_node_tick_delay(&mut self, _mem: &mut dyn SndMem, _node: u32) {}
    fn anim_object_node_update(&mut self, _mem: &mut dyn SndMem, _node: u32) {}
    fn anim_combo_vcall_e0(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) {}
    fn anim_frame_vcall_10(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _t: f32) {}
    fn anim_frame_mul_matrix(&mut self, _mem: &mut dyn SndMem, _frame: u32, _mat: u32) {}
    fn mesh_anim_apply_frames(&mut self, _mem: &mut dyn SndMem, _node: u32) {}
    fn rand_fx(&mut self, _mem: &mut dyn SndMem) -> u32 {
        0
    }
    fn tex_flip_set_frame(&mut self, _mem: &mut dyn SndMem, _tex_flip: u32, _frame: u32) {}
}

// =========================================================================
// WIPEOUT (2)
// =========================================================================

/// `Ragdoll_HitRoller` 0x10ed68
pub fn ragdoll_hit_roller(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    ragdoll: u32,
    roller: u32,
) {
    let boarder = r32(mem, ragdoll.wrapping_add(0x60));
    let (hit, raw_normal, contact_pt) = host.collide_boarder_sph_tree(
        mem,
        roller.wrapping_add(0x150),
        boarder.wrapping_add(0x470),
    );
    if hit == 0 {
        return;
    }

    let n_sq = vdot4(raw_normal, raw_normal);
    let q = 1.0_f32 / n_sq.sqrt();
    let n = [
        raw_normal[0] * q,
        raw_normal[1] * q,
        raw_normal[2] * q,
        raw_normal[3] * q,
    ];

    let r1 = vsub4(contact_pt, r_vec4(mem, ragdoll.wrapping_add(0xa0)));
    let v1 = vadd4(
        r_vec4(mem, ragdoll.wrapping_add(0xe0)),
        vcross3_w0(r_vec4(mem, ragdoll.wrapping_add(0xf0)), r1),
    );

    let r2 = vsub4(contact_pt, r_vec4(mem, roller.wrapping_add(0x60)));
    let v2 = vadd4(
        r_vec4(mem, roller.wrapping_add(0xa0)),
        vcross3_w0(r_vec4(mem, roller.wrapping_add(0xb0)), r2),
    );

    let v_rel = vsub4(v1, v2);
    let rel_vn = vdot4(v_rel, n);
    if !(rel_vn < 0.0_f32) {
        return;
    }

    let r1 = vsub4(contact_pt, r_vec4(mem, ragdoll.wrapping_add(0xa0)));
    let r2 = vsub4(contact_pt, r_vec4(mem, roller.wrapping_add(0x60)));
    let j_num = rel_vn * f32::from_bits(0xbfc0_0000); // -1.5

    let r1_x_n = vcross3_w0(r1, n);
    let inv_i1_r1xn = mul_mat3_col(mem, ragdoll.wrapping_add(0x7c), r1_x_n);
    let term1 = vdot4(n, vcross3_w0(inv_i1_r1xn, r1));

    let r2_x_n = vcross3_w0(r2, n);
    let inv_i2_r2xn = mul_mat3_col(mem, roller.wrapping_add(0x3c), r2_x_n);
    let term2 = vdot4(n, vcross3_w0(inv_i2_r2xn, r2));

    let inv_m1 = r_f32(mem, ragdoll.wrapping_add(0x78));
    let inv_m2 = r_f32(mem, roller.wrapping_add(0x38));
    let denom = ((inv_m1 + inv_m2) + term1) + term2;
    let imp_mag = j_num / denom;

    let imp1 = [n[0] * imp_mag, n[1] * imp_mag, n[2] * imp_mag, n[3] * imp_mag];
    host.rigid_body_add_impulse(mem, ragdoll.wrapping_add(0x70), r1, imp1);

    let imp2 = [
        imp1[0] * (-1.0_f32),
        imp1[1] * (-1.0_f32),
        imp1[2] * (-1.0_f32),
        imp1[3] * (-1.0_f32),
    ];
    host.rigid_body_add_impulse(mem, roller.wrapping_add(0x30), r2, imp2);
    host.roller_on_hit(mem, roller, 0);
}

/// `CollBody_GetActiveBounds` 0x236830
pub fn coll_body_get_active_bounds(
    mem: &mut dyn SndMem,
    body: u32,
    min_out: u32,
    max_out: u32,
) {
    let pos_big = f32::from_bits(0x5015_02f9);
    let neg_big = f32::from_bits(0xd015_02f9);
    w_vec4(mem, min_out, [pos_big, pos_big, pos_big, 1.0_f32]);
    w_vec4(mem, max_out, [neg_big, neg_big, neg_big, 1.0_f32]);

    let mask = r32(mem, body.wrapping_add(0x24));
    if mask == 0 {
        let rad = r_f32(mem, body.wrapping_add(0x20));
        let rad_vec = [rad, rad, rad, 0.0_f32];
        let center = r_vec4(mem, body.wrapping_add(0x10));
        w_vec4(mem, min_out, vsub4(center, rad_vec));
        w_vec4(mem, max_out, vadd4(center, rad_vec));
        return;
    }

    let count = r32(mem, body.wrapping_add(0x28)) as i32;
    if count <= 0 {
        return;
    }
    let mut cur = body;
    for i in 0..count {
        if (((mask as i32) >> ((i as u32) & 31)) & 1) != 0 {
            let rad = r_f32(mem, cur.wrapping_add(0x40));
            let rad_vec = [rad, rad, rad, 1.0_f32];
            let pos = r_vec4(mem, cur.wrapping_add(0x30));
            let lo = vsub4(pos, rad_vec);
            for k in 0..3u32 {
                let off = k * 4;
                if lo[k as usize] < r_f32(mem, min_out.wrapping_add(off)) {
                    w_f32(mem, min_out.wrapping_add(off), lo[k as usize]);
                }
            }
            let hi = vadd4(pos, rad_vec);
            for k in 0..3u32 {
                let off = k * 4;
                if r_f32(mem, max_out.wrapping_add(off)) < hi[k as usize] {
                    w_f32(mem, max_out.wrapping_add(off), hi[k as usize]);
                }
            }
        }
        cur = cur.wrapping_add(0x20);
    }
}

// =========================================================================
// TUTORIAL (9)
// =========================================================================

/// `LessonMan_Reset` 0x14b5a8
pub fn lesson_man_reset(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    w32(mem, this.wrapping_add(0x14), 0);
    w32(mem, this.wrapping_add(0x4c), 0);
    w32(mem, this.wrapping_add(0x0c), 0);
    w32(mem, this.wrapping_add(0x10), 0);
    w32(mem, this.wrapping_add(0x48), 0);
    w32(mem, this.wrapping_add(0x54), 0);
    w32(mem, this.wrapping_add(0x58), 0);
    w32(mem, this.wrapping_add(0x5c), 0);
    w32(mem, this.wrapping_add(0x60), 0);
    w32(mem, this.wrapping_add(0x64), 0);
    host.ea_mem_set(mem, this.wrapping_add(0x68), 0, 0x1c);
    let mut ptr = this.wrapping_add(0x9c);
    for _ in 0..7 {
        w32(mem, ptr, 1);
        ptr = ptr.wrapping_sub(4);
    }
    host.lesson_man_set_state(mem, this, 1);
}

/// `LessonMan_PreviewLoadPad` 0x14b7c8
pub fn lesson_man_preview_load_pad(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    if r32(mem, this.wrapping_add(0x0c)) != 5 {
        return;
    }
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let riders_mgr = r32(mem, game.wrapping_add(0x1c));
    let rider_slot = r32(mem, riders_mgr.wrapping_add(0x8c));
    let pad = r32(mem, r32(mem, rider_slot.wrapping_add(0x870)));
    let vt = r32(mem, pad.wrapping_add(0x38));
    let adj = r16(mem, vt.wrapping_add(0x38)) as i32 as u32;
    let fn_ptr = r32(mem, vt.wrapping_add(0x3c));
    host.pad_save_state(mem, fn_ptr, pad.wrapping_add(adj), this.wrapping_add(0xbc));

    let rec = r32(mem, this.wrapping_add(0x46c));
    let idx = r32(mem, rec) as i32;
    let base = rec.wrapping_add((idx.wrapping_mul(0x2c)) as u32);
    let mut buf = [0u8; 32];
    for (i, b) in buf.iter_mut().enumerate() {
        *b = r8(mem, base.wrapping_add(0x24 + i as u32));
    }

    let pad2 = r32(mem, r32(mem, rider_slot.wrapping_add(0x870)));
    let vt2 = r32(mem, pad2.wrapping_add(0x38));
    let adj2 = r16(mem, vt2.wrapping_add(0x40)) as i32 as u32;
    let fn_ptr2 = r32(mem, vt2.wrapping_add(0x44));
    host.pad_load_state(mem, fn_ptr2, pad2.wrapping_add(adj2), &buf);
}

/// `LessonMan_AdvanceAndRestorePad` 0x14b8a8
pub fn lesson_man_advance_and_restore_pad(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    let mut state = r32(mem, this.wrapping_add(0x0c));
    if state == 5 {
        let rec = r32(mem, this.wrapping_add(0x46c));
        let cur = r32(mem, rec) as i32;
        let max = r32(mem, rec.wrapping_add(4)) as i32;
        if cur < max {
            w32(mem, rec, cur.wrapping_add(1) as u32);
        }
        let app = r32(mem, G_APP);
        let game = r32(mem, app.wrapping_add(0x730));
        let riders_mgr = r32(mem, game.wrapping_add(0x1c));
        let rider_slot = r32(mem, riders_mgr.wrapping_add(0x8c));
        let pad = r32(mem, r32(mem, rider_slot.wrapping_add(0x870)));
        let vt = r32(mem, pad.wrapping_add(0x38));
        let adj = r16(mem, vt.wrapping_add(0x40)) as i32 as u32;
        let fn_ptr = r32(mem, vt.wrapping_add(0x44));
        host.pad_restore_state(mem, fn_ptr, pad.wrapping_add(adj), this.wrapping_add(0xbc));
        state = r32(mem, this.wrapping_add(0x0c));
    }
    if state == 7 {
        let rec = r32(mem, this.wrapping_add(0x46c));
        let cur = r32(mem, rec) as i32;
        let max = r32(mem, rec.wrapping_add(4)) as i32;
        if cur < max {
            w32(mem, rec, cur.wrapping_add(1) as u32);
        }
    }
}

/// `LessonMan_RestorePad` 0x14b958
pub fn lesson_man_restore_pad(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    if r32(mem, this.wrapping_add(0x0c)) != 5 {
        return;
    }
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let riders_mgr = r32(mem, game.wrapping_add(0x1c));
    let rider_slot = r32(mem, riders_mgr.wrapping_add(0x8c));
    let pad = r32(mem, r32(mem, rider_slot.wrapping_add(0x870)));
    let vt = r32(mem, pad.wrapping_add(0x38));
    let adj = r16(mem, vt.wrapping_add(0x40)) as i32 as u32;
    let fn_ptr = r32(mem, vt.wrapping_add(0x44));
    host.pad_restore_state(mem, fn_ptr, pad.wrapping_add(adj), this.wrapping_add(0xbc));
}

/// `Lesson_SetTrickSeen` 0x14c2a8
pub fn lesson_set_trick_seen(mem: &mut dyn SndMem, this: u32) {
    w32(mem, this.wrapping_add(0x64), 1);
}

/// `Lesson_ResetScene` 0x14d7d0
pub fn lesson_reset_scene(mem: &mut dyn SndMem, host: &mut dyn SmallSysX3rHost) {
    host.bx_list_delete_all(mem, G_BXLIST_MGR, 3);
    host.bx_list_delete_all(mem, G_BXLIST_MGR, 0x0d);
    host.bx_list_delete_all(mem, G_BXLIST_MGR, 4);

    let hud = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x38));
    host.hud_hide_item(mem, hud, 0x0c, 0);

    let cam = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0xa0));
    host.camera_reset(mem, cam);

    let game = r32(mem, r32(mem, G_APP).wrapping_add(0x730));
    let riders_mgr = r32(mem, game.wrapping_add(0x1c));
    let boarder = r32(mem, r32(mem, riders_mgr.wrapping_add(0x8c)));
    let render = r32(mem, boarder.wrapping_add(0x5ae0));
    host.boarder_render_reset(mem, render);

    let world = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x14));
    host.game_reset_world(mem, world);

    let lesson = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x34));
    host.lesson_restart_rider(mem, lesson);

    let cam2 = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0xa0));
    host.camera_cut(mem, cam2);
    host.camera_force_cut_fade(mem);
}

/// `Lesson_RestartRider` 0x14d898
pub fn lesson_restart_rider(mem: &mut dyn SndMem, host: &mut dyn SmallSysX3rHost) {
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let riders_mgr = r32(mem, game.wrapping_add(0x1c));
    let r17 = r32(mem, riders_mgr.wrapping_add(0x8c));

    let main_path = host.ai_path_set_get_main_path(mem, G_AI_PATH_SET);
    let path0 = host.ai_path_set_get_path(mem, G_AI_PATH_SET, 0);

    let boarder = r32(mem, r17);
    host.boarder_set_restart_point(mem, boarder, main_path, path0);

    let boarder2 = r32(mem, r17);
    let vt = r32(mem, boarder2);
    let adj = r16(mem, vt.wrapping_add(0x48)) as i32 as u32;
    let fn_ptr = r32(mem, vt.wrapping_add(0x4c));
    host.boarder_vcall_48(mem, fn_ptr, boarder2.wrapping_add(adj));

    let boarder3 = r32(mem, r17);
    host.boarder_start_lesson_wait(mem, boarder3);
}

/// `Lesson_OnBoarderEvent` 0x14d928
pub fn lesson_on_boarder_event() {}

/// `Lesson_SetAttemptDone` 0x14d930
pub fn lesson_set_attempt_done(mem: &mut dyn SndMem, this: u32) {
    if r32(mem, this.wrapping_add(0x54)) == 0 {
        w32(mem, this.wrapping_add(0x54), 1);
    }
}

// =========================================================================
// SCORING (4)
// =========================================================================

/// `TrickDef_Load` 0x154580
pub fn trick_def_load(mem: &mut dyn SndMem, host: &mut dyn SmallSysX3rHost) {
    host.file_load_into(mem, G_TRICK_DEF_PATH, G_TRICK_DEF_BUF, 0x2760);
    w32(mem, G_TRICK_DEF_LOADED, 1);
}

/// `TrickDef_Unload` 0x1545b8
pub fn trick_def_unload(mem: &mut dyn SndMem) {
    w32(mem, G_TRICK_DEF_LOADED, 0);
}

/// `Score_Init` 0x1553a8
pub fn score_init(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) -> u32 {
    let mut ptr = this.wrapping_add(0x15c);
    for _ in 0..12 {
        w32(mem, ptr, 0);
        ptr = ptr.wrapping_add(0x14);
    }
    w32(mem, this.wrapping_add(0x24c), 0);
    host.score_reset(mem, this);
    host.score_bank_points(mem, this);
    this
}

/// `Score_IsFocusPlayer` 0x157c50
pub fn score_is_focus_player(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) -> u32 {
    let game = r32(mem, r32(mem, G_APP).wrapping_add(0x730));
    let boarder = r32(mem, this.wrapping_add(0x24c));
    let rider_idx = r32(mem, boarder.wrapping_add(0x460));
    if host.game_is_lead_or_focus_rider(mem, game, rider_idx) == 0 {
        return 0;
    }
    let boarder2 = r32(mem, this.wrapping_add(0x24c));
    let v = r32(mem, boarder2.wrapping_add(0x418)) as i32;
    u32::from(v < 0)
}

// =========================================================================
// ANIMATION (6)
// =========================================================================

/// `AnimObjectNode_RefitBox` 0x198fc0
pub fn anim_object_node_refit_box(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    let app = r32(mem, G_APP);
    let obj = r32(mem, this.wrapping_add(0x64));
    let center = r_vec4(mem, obj);
    let half = r_vec4(mem, obj.wrapping_add(0x10));
    w_vec4(mem, obj.wrapping_add(0x20), vsub4(center, half));

    let obj2 = r32(mem, this.wrapping_add(0x64));
    let center2 = r_vec4(mem, obj2);
    let half2 = r_vec4(mem, obj2.wrapping_add(0x10));
    w_vec4(mem, obj2.wrapping_add(0x30), vadd4(center2, half2));

    let bp = r32(mem, r32(mem, app.wrapping_add(0x730)).wrapping_add(0x30));
    let obj3 = r32(mem, this.wrapping_add(0x64));
    host.broadphase_move_box(mem, bp, obj3.wrapping_add(0x40));
}

/// `cAnimComboNode::Update` 0x19a218
pub fn c_anim_combo_node_update(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    let node = this.wrapping_add(0x1c);
    if r8(mem, this.wrapping_add(0x19)) as i8 != 0 {
        host.anim_node_tick_delay(mem, node);
        return;
    }
    if r8(mem, this.wrapping_add(0x18)) as i8 == 0 {
        host.anim_object_node_update(mem, node);
        return;
    }
    host.anim_node_tick_delay(mem, node);
    let t = r_f32(mem, this.wrapping_add(0x0c)) + r_f32(mem, this.wrapping_add(0x08));
    let t_max = r_f32(mem, this.wrapping_add(0x14));
    w_f32(mem, this.wrapping_add(0x0c), t);
    if t_max <= t {
        w_f32(mem, this.wrapping_add(0x0c), t_max);
        if r8(mem, this.wrapping_add(0x1a)) as i8 != 0 {
            w8(mem, this.wrapping_add(0x19), 1);
        }
        w8(mem, this.wrapping_add(0x18), 0);
    }
    let vt = r32(mem, this.wrapping_add(0x54));
    let adj = r16(mem, vt.wrapping_add(0xe0)) as i32 as u32;
    let fn_ptr = r32(mem, vt.wrapping_add(0xe4));
    host.anim_combo_vcall_e0(mem, fn_ptr, node.wrapping_add(adj));
}

/// `AnimComboNode_ApplyFrames` 0x19a478
pub fn anim_combo_node_apply_frames(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    let mut frames = r32(mem, this.wrapping_add(0x7c));
    if frames == 0 {
        return;
    }
    let active = r8(mem, this.wrapping_add(0x18)) as i8 != 0;
    if !active {
        let f1b = r8(mem, this.wrapping_add(0x1b)) as i8 != 0;
        let f19 = r8(mem, this.wrapping_add(0x19)) as i8 != 0;
        if !f1b || !f19 {
            host.mesh_anim_apply_frames(mem, this.wrapping_add(0x1c));
            return;
        }
    }

    let n = r32(mem, this.wrapping_add(0x78)) as i32;
    if n > 0 {
        let mut i = 0i32;
        let mut off = 0u32;
        loop {
            let elem = frames.wrapping_add(off);
            let t = r_f32(mem, this.wrapping_add(0x0c));
            let vt = r32(mem, elem.wrapping_add(0x8c));
            let adj = r16(mem, vt.wrapping_add(0x10)) as i32 as u32;
            let fn_ptr = r32(mem, vt.wrapping_add(0x14));
            host.anim_frame_vcall_10(mem, fn_ptr, elem.wrapping_add(adj), t);
            i += 1;
            off = off.wrapping_add(0xd0);
            if i < r32(mem, this.wrapping_add(0x78)) as i32 {
                frames = r32(mem, this.wrapping_add(0x7c));
            } else {
                break;
            }
        }
    }

    let desc = r32(mem, r32(mem, this.wrapping_add(0x74)).wrapping_add(0xc0));
    let mut count = r32(mem, desc.wrapping_add(4)) as i32;
    if count <= 0 {
        return;
    }
    let mut entry = r32(mem, desc.wrapping_add(8));
    let mut mat_idx = 0u32;
    let mut frame_off = 0u32;
    let mut j = 0i32;
    while j < count {
        if r32(mem, entry.wrapping_add(0x10)) != 0 {
            let f_ptr = r32(mem, this.wrapping_add(0x7c)).wrapping_add(frame_off);
            let m_ptr = r32(mem, this.wrapping_add(0x84)).wrapping_add(mat_idx << 6);
            mat_idx = mat_idx.wrapping_add(1);
            frame_off = frame_off.wrapping_add(0xd0);
            host.anim_frame_mul_matrix(mem, f_ptr, m_ptr);
            count = r32(mem, desc.wrapping_add(4)) as i32;
        }
        j += 1;
        entry = entry.wrapping_add(0x18);
    }
}

/// `cAnimTexFlipNode::Update` 0x19a778
pub fn c_anim_tex_flip_node_update(
    mem: &mut dyn SndMem,
    host: &mut dyn SmallSysX3rHost,
    this: u32,
) {
    let rate = r_f32(mem, this.wrapping_add(0x0c));
    if 0.0_f32 < rate {
        let acc = r_f32(mem, this.wrapping_add(0x08)) + rate;
        w_f32(mem, this.wrapping_add(0x08), acc);
        if 1.0_f32 <= acc {
            w_f32(mem, this.wrapping_add(0x08), acc - 1.0_f32);
            let tex_flip = this.wrapping_add(0x80);
            let mut do_seq = r32(mem, this.wrapping_add(0x14)) == 0;
            if !do_seq {
                let count = r32(mem, tex_flip.wrapping_add(0x0c)) as i32;
                if count < 2 {
                    do_seq = true;
                } else {
                    let span = ((count - 1) as f32) - 0.0_f32;
                    let rnd = host.rand_fx(mem);
                    let u = f32::from_bits((rnd & 0x007f_ffff) | 0x3f80_0000) - 1.0_f32;
                    let val = span * u + 0.0_f32;
                    let mut trunc = (val as i32) as f32;
                    if trunc < val {
                        trunc += 1.0_f32;
                    }
                    w32(mem, this.wrapping_add(0x10), (trunc as i32) as u32);
                }
            }
            if do_seq {
                let next = (r32(mem, this.wrapping_add(0x10)) as i32).wrapping_add(1);
                w32(mem, this.wrapping_add(0x10), next as u32);
                let count = r32(mem, tex_flip.wrapping_add(0x0c)) as i32;
                if next >= count {
                    w32(mem, this.wrapping_add(0x10), 0);
                }
            }
            let frame = r32(mem, this.wrapping_add(0x10));
            host.tex_flip_set_frame(mem, tex_flip, frame);
        }
    }
    host.anim_object_node_update(mem, this.wrapping_add(0x18));
}

/// `AnimCurve_FindSegment` 0x1cb770
pub fn anim_curve_find_segment(
    mem: &mut dyn SndMem,
    curve: u32,
    idx_ptr: u32,
    t: f32,
) -> u32 {
    let next_idx = (r32(mem, idx_ptr) as i32).wrapping_add(1);
    w32(mem, idx_ptr, next_idx as u32);
    let count = r32(mem, curve) as i32;
    let segs = r32(mem, curve.wrapping_add(4));
    if next_idx < count {
        let seg = segs.wrapping_add((next_idx.wrapping_mul(0x18)) as u32);
        let t0 = r_f32(mem, seg.wrapping_add(0x10));
        let in_range = t0 <= t && t < r_f32(mem, seg.wrapping_add(0x14));
        if in_range {
            return seg;
        }
        w32(mem, idx_ptr, 0);
    } else {
        w32(mem, idx_ptr, 0);
    }

    let mut seg = segs;
    if count - 1 <= 0 {
        return seg;
    }
    loop {
        if t < r_f32(mem, seg.wrapping_add(0x14)) {
            return seg;
        }
        let cur = (r32(mem, idx_ptr) as i32).wrapping_add(1);
        w32(mem, idx_ptr, cur as u32);
        let limit = (r32(mem, curve) as i32).wrapping_sub(1);
        seg = seg.wrapping_add(0x18);
        if cur >= limit {
            return seg;
        }
    }
}

/// `cAnimFrame::vf1_1cb300` 0x1cb300
pub fn c_anim_frame_vf1_1cb300(mem: &mut dyn SndMem, this: u32, t: f32) {
    let mut dst = this.wrapping_add(0x4c);
    let mut idx_slot = this.wrapping_add(0x0c);
    let mut idx_ptr = this.wrapping_add(0x08);
    let mut desc = r32(mem, this.wrapping_add(0x48));
    let mut cur_idx = r32(mem, this.wrapping_add(0x08)) as i32;
    let curves_base = r32(mem, desc.wrapping_add(0x20));
    let mut curve = r32(mem, curves_base);
    let mut curve_slot = curves_base.wrapping_add(4);
    let mut bit = 1u32;

    for _ in 0..16 {
        if (r32(mem, desc.wrapping_add(0x18)) & bit) != 0 {
            let segs = r32(mem, curve.wrapping_add(4));
            let mut seg = segs.wrapping_add((cur_idx.wrapping_mul(0x18)) as u32);
            let mut t0 = r_f32(mem, seg.wrapping_add(0x10));
            let in_range = t0 <= t && t < r_f32(mem, seg.wrapping_add(0x14));
            if !in_range {
                seg = anim_curve_find_segment(mem, curve, idx_ptr, t);
                desc = r32(mem, this.wrapping_add(0x48));
                t0 = r_f32(mem, seg.wrapping_add(0x10));
            }
            let eval_t = if t < t0 {
                t0
            } else {
                let t1 = r_f32(mem, seg.wrapping_add(0x14));
                if t1 < t { t1 } else { t }
            };
            let c0 = r_f32(mem, seg);
            let c1 = r_f32(mem, seg.wrapping_add(4));
            let c2 = r_f32(mem, seg.wrapping_add(8));
            let c3 = r_f32(mem, seg.wrapping_add(0x0c));
            let val = (((c0 * eval_t + c1) * eval_t + c2) * eval_t) + c3;
            w_f32(mem, dst, val);

            idx_ptr = idx_slot;
            curve = r32(mem, curve_slot);
            cur_idx = r32(mem, idx_slot) as i32;
            curve_slot = curve_slot.wrapping_add(4);
            idx_slot = idx_slot.wrapping_add(4);
        }
        bit <<= 1;
        dst = dst.wrapping_add(4);
    }
}

// =========================================================================
// REPLAY (1)
// =========================================================================

/// `Replay_IsPlaying` 0x21bfd0
pub fn replay_is_playing(mem: &dyn SndMem) -> u32 {
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let replay = r32(mem, game.wrapping_add(0x40));
    if replay == 0 {
        return 0;
    }
    let state = r32(mem, replay.wrapping_add(0x20)) as i32;
    u32::from(state != 0 && state < 10)
}
