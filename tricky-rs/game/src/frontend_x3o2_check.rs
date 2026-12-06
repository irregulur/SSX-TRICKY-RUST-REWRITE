//! 1:1 port of the final 7 `ported` `frontend` functions (`0x1ace00..0x1ef990`,
//! row X3o2) from `SLUS_203.26`, bringing `frontend` to 100% `checked`.

use crate::libsnd_dsp::SndMem;
use crate::render_x3_check::RenderX3Env;

pub const GLOBAL_CAREER: u32 = 0x0032_b390; // 0x330000 - 0x4c70
pub const GLOBAL_CAM_PREF_P1: u32 = 0x0032_ca38; // 0x330000 - 0x35c8
pub const GLOBAL_CAM_PREF_P2: u32 = 0x0032_ca3c; // 0x330000 - 0x35c4
pub const GLOBAL_APP_PTR: u32 = 0x0033_7c58;
pub const GLOBAL_OVERLAY_SLOTS: u32 = 0x0033_82d8; // 0x340000 - 0x7d28
pub const GLOBAL_OVERLAY_LABELS: u32 = 0x0033_84b0; // 0x340000 - 0x7b50
pub const GLOBAL_MC_BUSY: u32 = 0x0033_efbc; // 0x340000 - 0x1044
pub const GLOBAL_SND_MGR: u32 = 0x0034_3050;

pub const VTABLE_OVERLAYMAN_BASE: u32 = 0x0038_f7e8; // 0x390000 - 0x818
pub const VTABLE_OVERLAYMAN_SUB: u32 = 0x0038_f620; // 0x390000 - 0x9e0
pub const RO_MC_SAVE_FMT: u32 = 0x0039_1ef8;
pub const RO_MC_TITLE_0: u32 = 0x0039_1f08;
pub const RO_MC_TITLE_1: u32 = 0x0039_1f20;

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

fn loc_get(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, id: u32) -> u32 {
    let app = mem.r32(GLOBAL_APP_PTR);
    let loc = mem.r32(app.wrapping_add(0x50));
    env.call(mem, 0x002c_5160, &[loc, id])
}

/// `PauseMenu_UpdateMainPage` 0x1ace00
pub fn pause_menu_update_main_page(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let page = this.wrapping_add(0x438);
    let dlg = mem.r32(this.wrapping_add(0x42c));
    let bits = env.call(mem, 0x001a_8688, &[dlg, 0xffff_ffff]);

    if (bits & 0x120) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8658, &[d]);
        if mem.r32(this.wrapping_add(0x7f0)) != 0 {
            mem.w32(this.wrapping_add(0x7f0), 0);
        } else {
            env.call(mem, 0x001a_c580, &[this]);
        }
        return;
    }

    if mem.r32(this.wrapping_add(0x7f0)) != 0 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let race_mgr = mem.r32(app.wrapping_add(0x730));
        let ov = mem.r32(race_mgr.wrapping_add(0x38));
        let rider_id = mem.r32(ov.wrapping_add(0xc));
        let entry = env.call(mem, 0x0016_3f18, &[GLOBAL_CAREER, rider_id]);
        let chap = env.call(mem, 0x0016_4060, &[entry]);
        let eff_chap = if chap == 6 { 5 } else { chap };

        if (bits & 0x0010_0008) != 0 {
            let min_idx = env.call(mem, 0x0016_4110, &[eff_chap]) as i32;
            let cur = mem.r32(this.wrapping_add(0x7f4)) as i32;
            if min_idx < cur {
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8648, &[d]);
                let cur2 = (mem.r32(this.wrapping_add(0x7f4)) as i32).wrapping_sub(1);
                mem.w32(this.wrapping_add(0x7f4), cur2 as u32);
            }
            return;
        }
        if (bits & 0x0008_0004) != 0 {
            let max_idx = (env.call(mem, 0x0016_4110, &[eff_chap.wrapping_add(1)]) as i32).wrapping_sub(1);
            let cur = mem.r32(this.wrapping_add(0x7f4)) as i32;
            if cur < max_idx {
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8648, &[d]);
                let cur2 = (mem.r32(this.wrapping_add(0x7f4)) as i32).wrapping_add(1);
                mem.w32(this.wrapping_add(0x7f4), cur2 as u32);
            }
        }
        return;
    }

    if (bits & 0x0002_0001) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8648, &[d]);
        let sel = (mem.r32(page.wrapping_add(0x14)) as i32).wrapping_sub(1);
        mem.w32(page.wrapping_add(0x14), sel as u32);
        if sel < 0 {
            let count = (mem.r32(page.wrapping_add(0x18)) as i32).wrapping_sub(1);
            mem.w32(page.wrapping_add(0x14), count as u32);
        }
        return;
    }

    if (bits & 0x0004_0002) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8648, &[d]);
        let sel = (mem.r32(page.wrapping_add(0x14)) as i32).wrapping_add(1);
        let count = mem.r32(page.wrapping_add(0x18)) as i32;
        if sel != count {
            mem.w32(page.wrapping_add(0x14), sel as u32);
        } else {
            mem.w32(page.wrapping_add(0x14), 0);
        }
        return;
    }

    if (bits & 0x800) == 0 {
        return;
    }

    let d = mem.r32(this.wrapping_add(0x42c));
    env.call(mem, 0x001a_8668, &[d]);
    let sel = mem.r32(page.wrapping_add(0x14));
    let item_id = mem.r32(this.wrapping_add(0x454).wrapping_add(sel.wrapping_mul(0x18)));
    match item_id {
        1 => {
            env.call(mem, 0x001a_c580, &[this]);
        }
        4 => {
            mem.w32(this.wrapping_add(0x7ec), 0);
            mem.w32(this.wrapping_add(0x430), 0);
            let s_title = loc_get(mem, env, 0x146);
            let s_yes = loc_get(mem, env, 0x1d6);
            let s_no = loc_get(mem, env, 0x188);
            let dlg2 = mem.r32(this.wrapping_add(0x42c));
            env.call(mem, 0x001a_a090, &[dlg2, s_title, 0, s_yes, 0, s_no]);
        }
        5 => {
            env.call(mem, 0x001a_c410, &[this, 1]);
        }
        6 => {
            mem.w32(this.wrapping_add(0x7f0), 1);
        }
        7 => {
            mem.w32(this.wrapping_add(0x7ec), 1);
            if env.call(mem, 0x0016_1928, &[GLOBAL_CAREER]) != 0 {
                mem.w32(this.wrapping_add(0x430), 1);
                let s_title = loc_get(mem, env, 0x1bc);
                let s_yes = loc_get(mem, env, 0x1d6);
                let s_no = loc_get(mem, env, 0x188);
                let s_cancel = loc_get(mem, env, 0x154);
                let dlg2 = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_a090, &[dlg2, s_title, 0, s_yes, s_no, s_cancel]);
            } else {
                mem.w32(this.wrapping_add(0x430), 0);
                let s_title = loc_get(mem, env, 0x146);
                let s_yes = loc_get(mem, env, 0x1d6);
                let s_no = loc_get(mem, env, 0x188);
                let dlg2 = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_a090, &[dlg2, s_title, 0, s_yes, 0, s_no]);
            }
        }
        _ => {}
    }
}

/// `PauseMenu_UpdateOptionsPage` 0x1add28
pub fn pause_menu_update_options_page(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let page = this.wrapping_add(0x570);
    let d0 = mem.r32(this.wrapping_add(0x42c));
    let pressed = env.call(mem, 0x001a_8688, &[d0, 0xffff_ffff]);
    let d1 = mem.r32(this.wrapping_add(0x42c));
    let repeat = env.call(mem, 0x001a_87a0, &[d1, 0xffff_ffff]);

    if (pressed & 0x20) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8658, &[d]);
        env.call(mem, 0x001a_c580, &[this]);
        return;
    }

    if (pressed & 0x100) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8658, &[d]);
        while (mem.r32(this.wrapping_add(0x7e8)) as i32) >= 0 {
            env.call(mem, 0x001a_c580, &[this]);
        }
        return;
    }

    if (repeat & 0x0018_000c) != 0 {
        let sel = mem.r32(page.wrapping_add(0x14));
        let item = page.wrapping_add(sel.wrapping_mul(0x18).wrapping_add(0x1c));
        let max_v = mem.r32(item.wrapping_add(0xc)) as i32;
        if max_v > 0 {
            let wrap = mem.r32(item.wrapping_add(0x10));
            let is_right = (repeat & 0x0008_0004) != 0;
            let cur = mem.r32(item.wrapping_add(8)) as i32;
            if wrap != 0 {
                if is_right {
                    let nv = if cur < max_v.wrapping_sub(1) { cur.wrapping_add(1) } else { 0 };
                    mem.w32(item.wrapping_add(8), nv as u32);
                } else {
                    let nv = if cur > 0 { cur.wrapping_sub(1) } else { max_v.wrapping_sub(1) };
                    mem.w32(item.wrapping_add(8), nv as u32);
                }
            } else if is_right {
                if cur < max_v {
                    mem.w32(item.wrapping_add(8), cur.wrapping_add(1) as u32);
                }
            } else if cur > 0 {
                mem.w32(item.wrapping_add(8), cur.wrapping_sub(1) as u32);
            }
        }

        let item_id = mem.r32(item);
        let adjust_vol = |mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, ch: u32, off: u32| {
            let snd = mem.r32(GLOBAL_SND_MGR);
            if (repeat & 0x0008_0004) != 0 {
                env.call(mem, 0x0021_1f68, &[snd, ch]);
            } else {
                env.call(mem, 0x0021_1f90, &[snd, ch]);
            }
            let snd2 = mem.r32(GLOBAL_SND_MGR);
            let f = f32::from_bits(env.call(mem, 0x0021_1f20, &[snd2, ch]));
            let steps = (f * 50.0f32) as i32;
            if (mem.r32(item.wrapping_add(8)) as i32) != steps {
                let snd3 = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0021_2e98, &[snd3, ch]);
            }
            mem.w32(item.wrapping_add(8), steps as u32);
            let snd4 = mem.r32(GLOBAL_SND_MGR);
            let f2 = env.call(mem, 0x0021_1f20, &[snd4, ch]);
            mem.w32(GLOBAL_CAREER.wrapping_add(8).wrapping_add(off), f2);
        };

        match item_id {
            8 => {
                let v = (mem.r32(item.wrapping_add(8)) as i32) as f32 / 50.0f32;
                let app = mem.r32(GLOBAL_APP_PTR);
                env.call_f(mem, 0x0017_b980, &[app], v);
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8668, &[d]);
            }
            9 => {
                let app = mem.r32(GLOBAL_APP_PTR);
                let race_mgr = mem.r32(app.wrapping_add(0x730));
                let v = mem.r32(item.wrapping_add(8));
                env.call(mem, 0x0017_f168, &[race_mgr, v]);
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8668, &[d]);
            }
            10 => {
                let app = mem.r32(GLOBAL_APP_PTR);
                let race_mgr = mem.r32(app.wrapping_add(0x730));
                let v = u32::from(mem.r32(item.wrapping_add(8)) != 0);
                env.call(mem, 0x0017_f1a0, &[race_mgr, v]);
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8668, &[d]);
            }
            11 | 12 => {
                let p_idx = u32::from(item_id == 12);
                let cam = env.call(mem, 0x0018_1470, &[p_idx]);
                let dir = u32::from((repeat & 0x0008_0004) == 0);
                env.call(mem, 0x0017_3e70, &[cam, dir]);
                let cam2 = env.call(mem, 0x0018_1470, &[p_idx]);
                call_vtable(mem, env, cam2, 0xeb8, 0x10, &[]);
                let cam3 = env.call(mem, 0x0018_1470, &[p_idx]);
                let mode = env.call(mem, 0x0017_3e08, &[cam3]);
                let cur_id = mem.r32(item);
                mem.w32(item.wrapping_add(8), mode);
                if cur_id == 11 {
                    mem.w32(GLOBAL_CAM_PREF_P1, mode);
                } else if cur_id == 12 {
                    mem.w32(GLOBAL_CAM_PREF_P2, mode);
                }
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8668, &[d]);
            }
            13 => {
                let snd = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0021_3d60, &[snd]);
                let snd2 = mem.r32(GLOBAL_SND_MGR);
                if (repeat & 0x0008_0004) != 0 {
                    env.call(mem, 0x0022_5660, &[snd2]);
                } else {
                    env.call(mem, 0x0022_5618, &[snd2]);
                }
                let snd3 = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0021_5220, &[snd3]);
            }
            14 => adjust_vol(mem, env, 0, 0x1650),
            15 => adjust_vol(mem, env, 1, 0x1654),
            16 => adjust_vol(mem, env, 2, 0x1658),
            19 => adjust_vol(mem, env, 4, 0x1664),
            21 => adjust_vol(mem, env, 3, 0x1660),
            _ => {
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8668, &[d]);
            }
        }
        return;
    }

    if (pressed & 0x0002_0001) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8648, &[d]);
        let sel = (mem.r32(page.wrapping_add(0x14)) as i32).wrapping_sub(1);
        mem.w32(page.wrapping_add(0x14), sel as u32);
        if sel < 0 {
            let count = (mem.r32(page.wrapping_add(0x18)) as i32).wrapping_sub(1);
            mem.w32(page.wrapping_add(0x14), count as u32);
        }
        return;
    }

    if (pressed & 0x0004_0002) != 0 {
        let d = mem.r32(this.wrapping_add(0x42c));
        env.call(mem, 0x001a_8648, &[d]);
        let sel = (mem.r32(page.wrapping_add(0x14)) as i32).wrapping_add(1);
        let count = mem.r32(page.wrapping_add(0x18)) as i32;
        if sel != count {
            mem.w32(page.wrapping_add(0x14), sel as u32);
        } else {
            mem.w32(page.wrapping_add(0x14), 0);
        }
    }
}

/// `OverlayMan_CreateOverlays` 0x1af470
///
/// `stack_vt` is a 0x268-byte scratch buffer (`$sp..$sp+0x268`) used only when `in_charge == 0`.
pub fn overlay_man_create_overlays(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    in_charge: u32,
    stack_vt: u32,
) -> u32 {
    if in_charge != 0 {
        let sub_a = this.wrapping_add(0x88c);
        let sub_b = this.wrapping_add(0x454);
        let vbase = this.wrapping_add(0x10c);
        mem.w32(this, sub_a);
        mem.w32(this.wrapping_add(4), sub_b);
        mem.w32(this.wrapping_add(0x88c), vbase);
        mem.w32(this.wrapping_add(0x880), vbase);
        env.call(mem, 0x001a_8900, &[vbase]);
        let p_b = mem.r32(this.wrapping_add(4));
        env.call(mem, 0x001b_8568, &[p_b, 0]);
        let p_a = mem.r32(this);
        env.call(mem, 0x001a_acb0, &[p_a, 0]);
    }

    let p_b = mem.r32(this.wrapping_add(4));
    let vbase = mem.r32(p_b.wrapping_add(0x42c));
    mem.w32(vbase.wrapping_add(0x28), VTABLE_OVERLAYMAN_BASE);
    mem.w32(p_b.wrapping_add(0x428), VTABLE_OVERLAYMAN_SUB);

    if in_charge == 0 {
        let vt0 = stack_vt;
        let vt1 = stack_vt.wrapping_add(0xa0);
        for i in 0..0x98u32 {
            let b = mem.r8(VTABLE_OVERLAYMAN_BASE.wrapping_add(i));
            mem.w8(vt0.wrapping_add(i), b);
        }
        let d0 = this.wrapping_sub(vbase.wrapping_sub(0x10c));
        for &off in &[0x08u32, 0x20, 0x68, 0x70, 0x78, 0x80, 0x88] {
            let v = (mem.r16(VTABLE_OVERLAYMAN_BASE.wrapping_add(off)) as u32).wrapping_add(d0);
            mem.w16(vt0.wrapping_add(off), v as u16);
        }
        mem.w32(vbase.wrapping_add(0x28), vt0);

        for i in 0..0x1c8u32 {
            let b = mem.r8(VTABLE_OVERLAYMAN_SUB.wrapping_add(i));
            mem.w8(vt1.wrapping_add(i), b);
        }
        let d1 = this.wrapping_sub(p_b.wrapping_sub(0x454));
        for &off in &[0x08u32, 0x20, 0x28, 0x30, 0x38] {
            let v = (mem.r16(VTABLE_OVERLAYMAN_SUB.wrapping_add(off)) as u32).wrapping_add(d1);
            mem.w16(vt1.wrapping_add(off), v as u16);
        }
        mem.w32(p_b.wrapping_add(0x428), vt1);
    }

    let s0 = loc_get(mem, env, 0xe52);
    mem.w32(GLOBAL_OVERLAY_LABELS, s0);
    let s1 = loc_get(mem, env, 0xe55);
    mem.w32(GLOBAL_OVERLAY_LABELS.wrapping_add(4), s1);
    let s2 = loc_get(mem, env, 0xe42);
    mem.w32(GLOBAL_OVERLAY_LABELS.wrapping_add(8), s2);

    for i in 0..4u32 {
        let base = GLOBAL_OVERLAY_SLOTS.wrapping_add(i.wrapping_mul(0x78));
        env.call(mem, 0x002c_c808, &[base, 0, 0x6e]);
        mem.w32(base.wrapping_sub(8), i);
    }

    let p_a = mem.r32(this);
    mem.w32(p_a.wrapping_add(0x44), 1);
    this
}

/// `NextEventOverlay_SaveBeforeExitA` 0x1bbb30
pub fn next_event_overlay_save_before_exit_a(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
) {
    let mut exit_flag = 0u32;
    let dlg0 = mem.r32(this.wrapping_add(0x42c));
    env.call(mem, 0x001a_8bd8, &[dlg0]);

    if mem.r32(this.wrapping_add(0x430)) == 2 {
        env.call(mem, 0x001c_eee0, &[this]);
        if env.call(mem, 0x001d_21a0, &[this]) == 0 {
            return;
        }
        let ok = env.call(mem, 0x001d_21c0, &[this]);
        mem.w32(this.wrapping_add(0x430), 0);
        exit_flag = u32::from(ok != 0);
        env.call(mem, 0x001c_eeb0, &[this]);
    }

    let dlg = mem.r32(this.wrapping_add(0x42c));
    if mem.r32(dlg.wrapping_add(0x328)) != 0 {
        let btn = env.call(mem, 0x001a_ac08, &[dlg, 0xffff_ffff]);
        if btn == 0 {
            return;
        }
        if btn == 2 {
            mem.w32(this.wrapping_add(0x430), 0);
        } else if btn != 1 {
            exit_flag = 1;
        } else if mem.r32(this.wrapping_add(0x430)) != 1 {
            exit_flag = 1;
        } else {
            mem.w32(this.wrapping_add(0x430), 2);
            mem.w32(this.wrapping_add(0x434), 0x1c4);
            env.call(mem, 0x001c_ee68, &[this]);
            env.call(mem, 0x001c_e8b0, &[this, 0x27d4]);
            env.call(mem, 0x001c_e778, &[this, 1]);
            env.call(mem, 0x001d_2140, &[this]);
        }
    } else {
        let bits = env.call(mem, 0x001a_8688, &[dlg, 0xffff_ffff]);
        if (bits & 0x0002_0001) != 0 {
            let d = mem.r32(this.wrapping_add(0x42c));
            env.call(mem, 0x001a_8648, &[d]);
            let sel = (mem.r32(this.wrapping_add(0x558)) as i32).wrapping_sub(1);
            mem.w32(this.wrapping_add(0x558), sel as u32);
            let cnt = mem.r32(this.wrapping_add(0x438)) as i32;
            if sel < 0 {
                mem.w32(this.wrapping_add(0x558), cnt.wrapping_sub(1) as u32);
            }
            if (mem.r32(this.wrapping_add(0x558)) as i32) == cnt.wrapping_sub(2) {
                mem.w32(this.wrapping_add(0x558), cnt.wrapping_sub(3) as u32);
            }
        }
        if (bits & 0x0004_0002) != 0 {
            let d = mem.r32(this.wrapping_add(0x42c));
            env.call(mem, 0x001a_8648, &[d]);
            let sel = (mem.r32(this.wrapping_add(0x558)) as i32).wrapping_add(1);
            let cnt = mem.r32(this.wrapping_add(0x438)) as i32;
            if sel < cnt {
                mem.w32(this.wrapping_add(0x558), sel as u32);
            } else {
                mem.w32(this.wrapping_add(0x558), 0);
            }
            if (mem.r32(this.wrapping_add(0x558)) as i32) == cnt.wrapping_sub(2) {
                mem.w32(this.wrapping_add(0x558), cnt.wrapping_sub(1) as u32);
            }
        }

        let mut check_back = true;
        if (bits & 0x800) != 0 {
            let cnt = mem.r32(this.wrapping_add(0x438)) as i32;
            let sel = mem.r32(this.wrapping_add(0x558)) as i32;
            if sel == cnt.wrapping_sub(1) {
                check_back = false;
                if env.call(mem, 0x0016_1928, &[GLOBAL_CAREER]) != 0 {
                    mem.w32(this.wrapping_add(0x430), 1);
                    let s_t = loc_get(mem, env, 0x1bc);
                    let s_y = loc_get(mem, env, 0x1d6);
                    let s_n = loc_get(mem, env, 0x188);
                    let s_c = loc_get(mem, env, 0x154);
                    let d = mem.r32(this.wrapping_add(0x42c));
                    env.call(mem, 0x001a_a090, &[d, s_t, 0, s_y, s_n, s_c]);
                } else {
                    let s_t = loc_get(mem, env, 0x146);
                    let s_y = loc_get(mem, env, 0x1d6);
                    let s_n = loc_get(mem, env, 0x188);
                    let d = mem.r32(this.wrapping_add(0x42c));
                    env.call(mem, 0x001a_a090, &[d, s_t, 0, s_y, 0, s_n]);
                }
            } else if sel < cnt.wrapping_sub(2) {
                let off = (sel as u32).wrapping_mul(4);
                if mem.r32(this.wrapping_add(0x4b0).wrapping_add(off)) != 0 {
                    check_back = false;
                    let ev = mem.r32(this.wrapping_add(0x440).wrapping_add(off));
                    mem.w32(GLOBAL_CAREER.wrapping_add(0x3814), ev);
                    mem.w32(GLOBAL_CAREER.wrapping_add(0x3260), 4);
                    env.call(mem, 0x0016_1838, &[GLOBAL_CAREER]);
                    let app = mem.r32(GLOBAL_APP_PTR);
                    let rm = mem.r32(app.wrapping_add(0x730));
                    let ov = mem.r32(rm.wrapping_add(0x38));
                    env.call(mem, 0x001a_7860, &[ov, 0x10, 0xffff_ffff]);
                    let app2 = mem.r32(GLOBAL_APP_PTR);
                    let rm2 = mem.r32(app2.wrapping_add(0x730));
                    mem.w32(rm2.wrapping_add(0x54), 1);
                    mem.w32(GLOBAL_CAREER.wrapping_add(0x3708), 1);
                }
            }
        }

        if check_back && (bits & 0x20) != 0 {
            let app = mem.r32(GLOBAL_APP_PTR);
            let rm = mem.r32(app.wrapping_add(0x730));
            let ov = mem.r32(rm.wrapping_add(0x38));
            env.call(mem, 0x001a_7860, &[ov, 0x10, 0xffff_ffff]);
            let next_ov = if mem.r32(this.wrapping_add(0x55c)) != 0 { 1 } else { 0x11 };
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let ov2 = mem.r32(rm2.wrapping_add(0x38));
            env.call(mem, 0x001a_7848, &[ov2, next_ov, 0xffff_ffff]);
        }
    }

    if exit_flag != 0 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let rm = mem.r32(app.wrapping_add(0x730));
        let ov = mem.r32(rm.wrapping_add(0x38));
        env.call(mem, 0x001a_7860, &[ov, 0x10, 0xffff_ffff]);
        env.call(mem, 0x0016_1a98, &[GLOBAL_CAREER]);
        let app2 = mem.r32(GLOBAL_APP_PTR);
        let rm2 = mem.r32(app2.wrapping_add(0x730));
        let race = mem.r32(rm2.wrapping_add(0x1c));
        env.call(mem, 0x0011_3bb0, &[race]);
        mem.w32(GLOBAL_CAREER.wrapping_add(0x3260), 2);
    }
}

/// `NextEventOverlay_SaveBeforeExitB` 0x1bc8a0
pub fn next_event_overlay_save_before_exit_b(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
) {
    let mut exit_flag = 0u32;
    let dlg0 = mem.r32(this.wrapping_add(0x42c));
    env.call(mem, 0x001a_8bd8, &[dlg0]);

    if mem.r32(this.wrapping_add(0x430)) == 2 {
        env.call(mem, 0x001c_eee0, &[this]);
        if env.call(mem, 0x001d_21a0, &[this]) == 0 {
            return;
        }
        let ok = env.call(mem, 0x001d_21c0, &[this]);
        mem.w32(this.wrapping_add(0x430), 0);
        exit_flag = u32::from(ok != 0);
        env.call(mem, 0x001c_eeb0, &[this]);
    }

    let dlg = mem.r32(this.wrapping_add(0x42c));
    if mem.r32(dlg.wrapping_add(0x328)) != 0 {
        let btn = env.call(mem, 0x001a_ac08, &[dlg, 0xffff_ffff]);
        if btn == 0 {
            return;
        }
        if btn == 2 {
            mem.w32(this.wrapping_add(0x430), 0);
        } else if btn != 1 {
            exit_flag = 1;
        } else if mem.r32(this.wrapping_add(0x430)) != 1 {
            exit_flag = 1;
        } else {
            mem.w32(this.wrapping_add(0x430), 2);
            mem.w32(this.wrapping_add(0x434), 0x1c4);
            env.call(mem, 0x001c_ee68, &[this]);
            env.call(mem, 0x001c_e8b0, &[this, 0x27d4]);
            env.call(mem, 0x001c_e778, &[this, 1]);
            env.call(mem, 0x001d_2140, &[this]);
        }
    } else {
        let bits = env.call(mem, 0x001a_8688, &[dlg, 0xffff_ffff]);
        if bits != 0 {
            if (bits & 0x0002_0001) != 0 {
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8648, &[d]);
                let sel = (mem.r32(this.wrapping_add(0x460)) as i32).wrapping_sub(1);
                mem.w32(this.wrapping_add(0x460), if sel < 0 { 4 } else { sel as u32 });
            } else if (bits & 0x0004_0002) != 0 {
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8648, &[d]);
                let sel = (mem.r32(this.wrapping_add(0x460)) as i32).wrapping_add(1);
                mem.w32(this.wrapping_add(0x460), if sel < 5 { sel as u32 } else { 0 });
            } else if (bits & 0x800) != 0 {
                match mem.r32(this.wrapping_add(0x460)) {
                    0 => {
                        let d = mem.r32(this.wrapping_add(0x42c));
                        env.call(mem, 0x001a_8668, &[d]);
                        let mode = mem.r32(GLOBAL_CAREER.wrapping_add(0x2afc));
                        let rider = mem.r32(GLOBAL_CAREER.wrapping_add(0x16b8));
                        mem.w32(
                            GLOBAL_CAREER.wrapping_add(0x3818),
                            if mode == 4 || mode == 5 { 4 } else { 2 },
                        );
                        mem.w32(GLOBAL_CAREER.wrapping_add(0x381c), rider);
                        exit_flag = 1;
                    }
                    1 => {
                        let d = mem.r32(this.wrapping_add(0x42c));
                        env.call(mem, 0x001a_8668, &[d]);
                        let mode = mem.r32(GLOBAL_CAREER.wrapping_add(0x2afc));
                        let next_mode = if mode == 4 || mode == 5 { 5 } else { 3 };
                        mem.w32(GLOBAL_CAREER.wrapping_add(0x3818), next_mode);
                        let v = env.call(mem, 0x0016_4288, &[GLOBAL_CAREER]);
                        mem.w32(GLOBAL_CAREER.wrapping_add(0x381c), v);
                        exit_flag = 1;
                    }
                    2 => {
                        if mem.r32(this.wrapping_add(0x454)) != 0 {
                            let d = mem.r32(this.wrapping_add(0x42c));
                            env.call(mem, 0x001a_8668, &[d]);
                            exit_flag = 1;
                            mem.w32(GLOBAL_CAREER.wrapping_add(0x3818), 7);
                            let v = env.call(mem, 0x0016_4288, &[GLOBAL_CAREER]);
                            mem.w32(GLOBAL_CAREER.wrapping_add(0x381c), v);
                        }
                    }
                    3 => {
                        let d = mem.r32(this.wrapping_add(0x42c));
                        env.call(mem, 0x001a_8668, &[d]);
                        let s_t = loc_get(mem, env, 0x169);
                        let s_y = loc_get(mem, env, 0x1d6);
                        let s_n = loc_get(mem, env, 0x188);
                        let d2 = mem.r32(this.wrapping_add(0x42c));
                        env.call(mem, 0x001a_a090, &[d2, s_t, 0, s_y, 0, s_n]);
                    }
                    4 => {
                        let d = mem.r32(this.wrapping_add(0x42c));
                        env.call(mem, 0x001a_8668, &[d]);
                        if env.call(mem, 0x0016_1928, &[GLOBAL_CAREER]) != 0 {
                            mem.w32(this.wrapping_add(0x430), 1);
                            let s_t = loc_get(mem, env, 0x1bc);
                            let s_y = loc_get(mem, env, 0x1d6);
                            let s_n = loc_get(mem, env, 0x188);
                            let s_c = loc_get(mem, env, 0x154);
                            let d2 = mem.r32(this.wrapping_add(0x42c));
                            env.call(mem, 0x001a_a090, &[d2, s_t, 0, s_y, s_n, s_c]);
                        } else {
                            let s_t = loc_get(mem, env, 0x146);
                            let s_y = loc_get(mem, env, 0x1d6);
                            let s_n = loc_get(mem, env, 0x188);
                            let d2 = mem.r32(this.wrapping_add(0x42c));
                            env.call(mem, 0x001a_a090, &[d2, s_t, 0, s_y, 0, s_n]);
                        }
                    }
                    _ => {}
                }
            } else if (bits & 0x20) != 0 && mem.r32(this.wrapping_add(0x464)) != 0 {
                let d = mem.r32(this.wrapping_add(0x42c));
                env.call(mem, 0x001a_8658, &[d]);
                let app = mem.r32(GLOBAL_APP_PTR);
                let rm = mem.r32(app.wrapping_add(0x730));
                let ov = mem.r32(rm.wrapping_add(0x38));
                env.call(mem, 0x001a_7860, &[ov, 0x11, 0xffff_ffff]);
                let app2 = mem.r32(GLOBAL_APP_PTR);
                let rm2 = mem.r32(app2.wrapping_add(0x730));
                let ov2 = mem.r32(rm2.wrapping_add(0x38));
                env.call(mem, 0x001a_7848, &[ov2, 1, 0xffff_ffff]);
            }
        }
    }

    if exit_flag != 0 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let rm = mem.r32(app.wrapping_add(0x730));
        let ov = mem.r32(rm.wrapping_add(0x38));
        env.call(mem, 0x001a_7860, &[ov, 0x11, 0xffff_ffff]);
        let sel = mem.r32(this.wrapping_add(0x460));
        if sel == 3 {
            env.call(mem, 0x0016_1a98, &[GLOBAL_CAREER]);
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let race = mem.r32(rm2.wrapping_add(0x1c));
            env.call(mem, 0x0011_3bb0, &[race]);
            mem.w32(GLOBAL_CAREER.wrapping_add(0x3260), 0x10);
        } else if sel == 4 {
            env.call(mem, 0x0016_1a98, &[GLOBAL_CAREER]);
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let race = mem.r32(rm2.wrapping_add(0x1c));
            env.call(mem, 0x0011_3bb0, &[race]);
            mem.w32(GLOBAL_CAREER.wrapping_add(0x3260), 2);
        } else {
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let ov2 = mem.r32(rm2.wrapping_add(0x38));
            env.call(mem, 0x001a_7848, &[ov2, 0x10, 0xffff_ffff]);
        }
    }
}

/// `cSelectNextEventOverlay::vf54_1ce9f8` 0x1ce9f8
///
/// `scratch` is a 0x30-byte stack buffer (`$sp..$sp+0x30`) used only in state `15`.
pub fn cselect_next_event_overlay_vf54(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    state: u32,
    scratch: u32,
) {
    const F_ONE: u32 = 0x3f80_0000;
    const F_STEP: u32 = 0x3c88_8f86;

    match state {
        1 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            call_vtable(mem, env, mc, 0, 0x60, &[]);
            mem.w32(GLOBAL_MC_BUSY, 0);
            call_vtable(mem, env, this, 0x428, 0x1c0, &[1]);
        }
        2 => {
            mem.w32(this.wrapping_add(0x44), 0xb4);
            mem.w32(this.wrapping_add(0x4c), F_ONE);
            mem.w32(this.wrapping_add(0x50), F_STEP);
            mem.w32(this.wrapping_add(0x38), 0);
        }
        3 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            mem.w32(this.wrapping_add(0x38), 0);
            let slot = mem.r32(this.wrapping_add(0x21c));
            call_vtable(mem, env, mc, 0, 0x28, &[slot]);
            mem.w32(this.wrapping_add(0x15c), 1);
        }
        6 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            mem.w32(this.wrapping_add(0x44), 0x5a);
            mem.w32(this.wrapping_add(0x4c), F_ONE);
            mem.w32(this.wrapping_add(0x50), F_STEP);
            mem.w32(this.wrapping_add(0x38), 0);
            mem.w32(this.wrapping_add(0xc), 0);
            call_vtable(mem, env, mc, 0, 0x30, &[this.wrapping_add(0x98)]);
        }
        9 | 10 | 23 => {
            mem.w32(this.wrapping_add(0x4c), F_ONE);
            mem.w32(this.wrapping_add(0x50), F_STEP);
        }
        11 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            mem.w32(GLOBAL_MC_BUSY, 1);
            call_vtable(mem, env, mc, 0, 0x40, &[]);
            mem.w32(this.wrapping_add(0x4c), F_ONE);
            mem.w32(this.wrapping_add(0x50), F_STEP);
            mem.w32(this.wrapping_add(0x44), 0x78);
        }
        12 | 20 => {
            mem.w32(GLOBAL_MC_BUSY, 0);
        }
        13 => {
            let slot = mem.r32(this.wrapping_add(0x38));
            mem.w32(GLOBAL_MC_BUSY, 1);
            env.call(mem, 0x001c_e8f8, &[this, slot]);
            mem.w32(this.wrapping_add(0x48), 0);
            mem.w32(this.wrapping_add(0x24), 0);
        }
        14 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            let slot = mem.r32(this.wrapping_add(0x38));
            mem.w32(GLOBAL_MC_BUSY, 1);
            call_vtable(mem, env, mc, 0, 0x50, &[slot]);
        }
        15 => {
            let dst = this.wrapping_add(0x58);
            if mem.r32(this) == 0 {
                env.call(mem, 0x001d_2f60, &[scratch, 0x10]);
                let s0 = scratch.wrapping_add(0x10);
                env.call(mem, 0x001d_2fa0, &[s0, 8]);
                let idx = mem.r32(this.wrapping_add(0x38)).wrapping_add(1);
                env.call(mem, 0x002f_ca28, &[dst, RO_MC_SAVE_FMT, scratch, s0, idx]);
                let mc = mem.r32(this.wrapping_add(0x224));
                call_vtable(mem, env, mc, 0, 0x108, &[RO_MC_TITLE_0, 0]);
            } else {
                env.call(mem, 0x001d_2f60, &[scratch, 0x10]);
                let s0 = scratch.wrapping_add(0x20);
                env.call(mem, 0x001d_2fc8, &[s0, 8]);
                env.call(mem, 0x002f_ca28, &[dst, RO_MC_SAVE_FMT, scratch, s0, 1]);
                let mc = mem.r32(this.wrapping_add(0x224));
                call_vtable(mem, env, mc, 0, 0x108, &[RO_MC_TITLE_1, 0]);
            }
            let mc2 = mem.r32(this.wrapping_add(0x224));
            mem.w32(GLOBAL_MC_BUSY, 1);
            call_vtable(mem, env, mc2, 0, 0xe0, &[dst]);
        }
        17 => {
            let t = if mem.r32(this) == 1 { 0x3c } else { 0x78 };
            mem.w32(this.wrapping_add(0x44), t);
            call_vtable(mem, env, this, 0x428, 0x20, &[]);
        }
        19 => {
            mem.w32(GLOBAL_MC_BUSY, 0);
            mem.w32(this.wrapping_add(0x20), 1);
        }
        24 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            mem.w32(this.wrapping_add(0x44), 0x78);
            let slot = mem.r32(this.wrapping_add(0x38));
            mem.w32(GLOBAL_MC_BUSY, 1);
            call_vtable(mem, env, mc, 0, 0x50, &[slot]);
        }
        29 => {
            let mc = mem.r32(this.wrapping_add(0x224));
            mem.w32(this.wrapping_add(0x44), 0x78);
            mem.w32(this.wrapping_add(0x4c), F_ONE);
            mem.w32(this.wrapping_add(0x50), F_STEP);
            let slot = mem.r32(this.wrapping_add(0x38));
            call_vtable(mem, env, mc, 0, 0x70, &[slot, this.wrapping_add(0xd8)]);
            mem.w32(this.wrapping_add(0x28), 0x83);
            mem.w32(this.wrapping_add(0x48), 0);
            call_vtable(mem, env, this, 0x428, 0x40, &[]);
        }
        30 => {
            mem.w32(this.wrapping_add(0x44), 0x78);
            call_vtable(mem, env, this, 0x428, 0x48, &[]);
        }
        31 => {
            mem.w32(this.wrapping_add(0x44), 0x78);
        }
        33 | 34 => {
            mem.w32(this.wrapping_add(0x44), 0);
        }
        _ => {}
    }

    mem.w32(this.wrapping_add(0x54), state);
}

/// `RaceMenuOverlay_SetState` 0x1ef990
pub fn race_menu_overlay_set_state(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    mut state: u32,
) {
    let mut call_174c30 = false;
    match state {
        0 => {
            let dlg = mem.r32(this.wrapping_add(0x42c));
            mem.w32(dlg.wrapping_add(0x14), 1);
            mem.w32(dlg.wrapping_add(0x10), 0);
            let app = mem.r32(GLOBAL_APP_PTR);
            let rm = mem.r32(app.wrapping_add(0x730));
            let ov = mem.r32(rm.wrapping_add(0x38));
            let rep = env.call(mem, 0x001a_7c40, &[ov]);
            mem.w32(rep.wrapping_add(0x498), 1);
            env.call(mem, 0x001d_2140, &[this]);
            call_174c30 = true;
        }
        1 => {
            let dlg = mem.r32(this.wrapping_add(0x42c));
            mem.w32(this.wrapping_add(8), 1);
            mem.w32(dlg.wrapping_add(0x14), 0);
            mem.w32(dlg.wrapping_add(0x10), 0);
            let rider_idx = mem.r32(this.wrapping_add(0x448));
            env.call(mem, 0x0017_85c0, &[1, rider_idx]);

            let app = mem.r32(GLOBAL_APP_PTR);
            let rm = mem.r32(app.wrapping_add(0x730));
            let cam = mem.r32(rm.wrapping_add(0xa0));
            env.call(mem, 0x0017_5eb8, &[cam, 1]);

            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let rep_mgr = mem.r32(rm2.wrapping_add(0x40));
            if mem.r32(rep_mgr.wrapping_add(0x4c)) != 0 {
                if mem.r32(GLOBAL_CAREER.wrapping_add(0x16bc)) == 0 {
                    env.call(mem, 0x0019_0c70, &[rep_mgr, 0]);
                }
                let app3 = mem.r32(GLOBAL_APP_PTR);
                let rm3 = mem.r32(app3.wrapping_add(0x730));
                let rep_mgr2 = mem.r32(rm3.wrapping_add(0x40));
                env.call(mem, 0x0019_0c28, &[rep_mgr2]);
            } else {
                env.call(mem, 0x0019_0c28, &[rep_mgr]);
                let app3 = mem.r32(GLOBAL_APP_PTR);
                let rm3 = mem.r32(app3.wrapping_add(0x730));
                let rep_mgr2 = mem.r32(rm3.wrapping_add(0x40));
                env.call(mem, 0x0019_1b60, &[rep_mgr2, 0]);
            }

            let app4 = mem.r32(GLOBAL_APP_PTR);
            let rm4 = mem.r32(app4.wrapping_add(0x730));
            let race = mem.r32(rm4.wrapping_add(0x1c));
            let r_idx = mem.r32(this.wrapping_add(0x448));
            let bdr_wrap = mem.r32(race.wrapping_add(0x8c).wrapping_add(r_idx.wrapping_mul(4)));
            let bdr = mem.r32(bdr_wrap);
            let cfg = mem.r32(bdr.wrapping_add(0x464));
            let ch_id = mem.r8(cfg.wrapping_add(0x65)) as i8 as i32 as u32;
            let slot = env.call(mem, 0x0016_6550, &[GLOBAL_CAREER, ch_id]);

            let app5 = mem.r32(GLOBAL_APP_PTR);
            let rm5 = mem.r32(app5.wrapping_add(0x730));
            let cam2 = mem.r32(rm5.wrapping_add(0xa0).wrapping_add(slot.wrapping_shl(7)));
            let named = env.call(mem, 0x0017_4008, &[cam2]);

            let app6 = mem.r32(GLOBAL_APP_PTR);
            let rm6 = mem.r32(app6.wrapping_add(0x730));
            let cam3 = mem.r32(rm6.wrapping_add(0xa0));
            env.call(mem, 0x0017_3c50, &[cam3, named]);

            let app7 = mem.r32(GLOBAL_APP_PTR);
            let rm7 = mem.r32(app7.wrapping_add(0x730));
            let rep_mgr3 = mem.r32(rm7.wrapping_add(0x40));
            if mem.r32(rep_mgr3.wrapping_add(0x50)) == 0 {
                env.call(mem, 0x0018_1d60, &[]);
            }
            let app8 = mem.r32(GLOBAL_APP_PTR);
            let rm8 = mem.r32(app8.wrapping_add(0x730));
            let ov = mem.r32(rm8.wrapping_add(0x38));
            env.call(mem, 0x001a_7848, &[ov, 5, 0xffff_ffff]);

            let snd1 = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0022_9fa0, &[snd1, 2]);
            let snd2 = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0022_9fa0, &[snd2, 0]);
            let snd3 = mem.r32(GLOBAL_SND_MGR);
            call_vtable(mem, env, snd3, 4, 0x30, &[]);
            let snd4 = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0021_5288, &[snd4]);
            let snd5 = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0021_53f8, &[snd5]);
            call_174c30 = true;
        }
        2 => {
            let dlg = mem.r32(this.wrapping_add(0x42c));
            mem.w32(dlg.wrapping_add(0x14), 1);
            mem.w32(dlg.wrapping_add(0x10), 0);
            let app = mem.r32(GLOBAL_APP_PTR);
            let rm = mem.r32(app.wrapping_add(0x730));
            let ov = mem.r32(rm.wrapping_add(0x38));
            let rep = env.call(mem, 0x001a_7c40, &[ov]);
            mem.w32(rep.wrapping_add(0x498), 0);
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let ov2 = mem.r32(rm2.wrapping_add(0x38));
            let rep2 = env.call(mem, 0x001a_7c40, &[ov2]);
            mem.w32(this.wrapping_add(0x43c), 1);
            mem.w32(rep2.wrapping_add(0x49c), 1);
            let snd = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0021_53f8, &[snd]);
            call_174c30 = true;
        }
        3 => {
            let dlg = mem.r32(this.wrapping_add(0x42c));
            state = 1;
            mem.w32(dlg.wrapping_add(0x14), 0);
            mem.w32(dlg.wrapping_add(0x10), 0);
            let app = mem.r32(GLOBAL_APP_PTR);
            let rm = mem.r32(app.wrapping_add(0x730));
            let ov = mem.r32(rm.wrapping_add(0x38));
            let rep = env.call(mem, 0x001a_7c40, &[ov]);
            mem.w32(rep.wrapping_add(0x49c), 0);
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let ov2 = mem.r32(rm2.wrapping_add(0x38));
            let rep2 = env.call(mem, 0x001a_7c40, &[ov2]);
            mem.w32(rep2.wrapping_add(0x498), 0);
            let snd = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0021_5488, &[snd]);
            call_174c30 = true;
        }
        4 => {
            let s0 = loc_get(mem, env, 0x161);
            let s1 = loc_get(mem, env, 0x146);
            let s2 = loc_get(mem, env, 0x1d6);
            let s3 = loc_get(mem, env, 0x188);
            let dlg = mem.r32(this.wrapping_add(0x42c));
            env.call(mem, 0x001a_a090, &[dlg, s0, s1, s2, 0, s3]);
        }
        5 => {
            let dlg = mem.r32(this.wrapping_add(0x42c));
            mem.w32(dlg.wrapping_add(0x14), 1);
            mem.w32(dlg.wrapping_add(0x10), 0);
            let app = mem.r32(GLOBAL_APP_PTR);
            let rm = mem.r32(app.wrapping_add(0x730));
            let rep_mgr = mem.r32(rm.wrapping_add(0x40));
            if mem.r32(rep_mgr.wrapping_add(0x4c)) == 0 {
                env.call(mem, 0x0019_1be0, &[]);
            }
            let app2 = mem.r32(GLOBAL_APP_PTR);
            let rm2 = mem.r32(app2.wrapping_add(0x730));
            let ov = mem.r32(rm2.wrapping_add(0x38));
            env.call(mem, 0x001a_7860, &[ov, 9, 0xffff_ffff]);
            let app3 = mem.r32(GLOBAL_APP_PTR);
            let rm3 = mem.r32(app3.wrapping_add(0x730));
            let ov2 = mem.r32(rm3.wrapping_add(0x38));
            env.call(mem, 0x001a_7860, &[ov2, 5, 0xffff_ffff]);

            let next_ov = mem.r32(this.wrapping_add(0x440));
            if next_ov != 0xffff_ffff {
                let app4 = mem.r32(GLOBAL_APP_PTR);
                let rm4 = mem.r32(app4.wrapping_add(0x730));
                let ov3 = mem.r32(rm4.wrapping_add(0x38));
                env.call(mem, 0x001a_7848, &[ov3, next_ov, 0xffff_ffff]);
                let snd1 = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0022_9fa0, &[snd1, 2]);
                let snd2 = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0022_9fa0, &[snd2, 0]);
                let snd3 = mem.r32(GLOBAL_SND_MGR);
                call_vtable(mem, env, snd3, 4, 0x30, &[]);
                let snd4 = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0021_5488, &[snd4]);
                let snd5 = mem.r32(GLOBAL_SND_MGR);
                env.call(mem, 0x0022_5280, &[snd5]);
            } else {
                let app4 = mem.r32(GLOBAL_APP_PTR);
                let rm4 = mem.r32(app4.wrapping_add(0x730));
                mem.w32(rm4.wrapping_add(0x54), 1);
            }
            call_174c30 = true;
        }
        _ => {}
    }

    if call_174c30 {
        env.call(mem, 0x0017_4c30, &[]);
    }
    mem.w32(this.wrapping_add(0x438), state);
}
