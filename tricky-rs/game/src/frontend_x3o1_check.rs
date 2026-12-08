//! 1:1 port of the first 12 of 19 remaining `ported` `frontend` functions
//! (`0x1aa090..0x243b88`, row X3o1) from `SLUS_203.26`.

use crate::libsnd_dsp::SndMem;
use crate::render_x3_check::RenderX3Env;

pub const GLOBAL_APP_PTR: u32 = 0x0033_7c58;
pub const GLOBAL_SND_MGR: u32 = 0x0034_3050;
pub const GLOBAL_ACTIVE_PAD: u32 = 0x0033_81e0; // 0x340000 - 0x7e20
pub const RO_PAUSE_MAIN_PMF: u32 = 0x0038_e328; // 0x390000 - 0x1cd8
pub const VTABLE_VIEWHISCORES: u32 = 0x0038_f588; // 0x390000 - 0x0a78
pub const RO_TIME_CAP_STR: u32 = 0x003a_4b90;
pub const RO_TIME_FMT_STR: u32 = 0x003a_4ba0;

fn r_f32(mem: &dyn SndMem, addr: u32) -> f32 {
    f32::from_bits(mem.r32(addr))
}

fn w_f32(mem: &mut dyn SndMem, addr: u32, val: f32) {
    mem.w32(addr, val.to_bits());
}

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

/// GCC 2.95 pointer-to-member-function call (`delta: i16, index: i16, pfn_or_voff: u32`).
fn call_pmf(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    pmf_addr: u32,
    extra_args: &[u32],
) {
    let index = mem.r16(pmf_addr.wrapping_add(2)) as i16 as i32;
    if index == 0 {
        return;
    }
    let delta = mem.r16(pmf_addr) as i16 as i32;
    let (fn_ptr, adj) = if index > 0 {
        let voff = mem.r16(pmf_addr.wrapping_add(4)) as i16 as i32 as u32;
        let vptr = mem.r32(this.wrapping_add(voff));
        let entry = vptr.wrapping_add(((index << 3) - 8) as u32);
        let vdelta = mem.r16(entry) as i16 as i32;
        let pfn = mem.r32(entry.wrapping_add(4));
        (pfn, delta.wrapping_add(vdelta))
    } else {
        let pfn = mem.r32(pmf_addr.wrapping_add(4));
        (pfn, delta)
    };
    let mut args = Vec::with_capacity(1 + extra_args.len());
    args.push(this.wrapping_add(adj as u32));
    args.extend_from_slice(extra_args);
    env.call(mem, fn_ptr, &args);
}

/// `Dialog_Set` 0x1aa090
pub fn dialog_set(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    title: u32,
    msg: u32,
    btn1: u32,
    btn3: u32,
    btn2: u32,
) {
    mem.w32(this.wrapping_add(0x328), title);
    mem.w32(this.wrapping_add(0x32c), msg);
    mem.w32(this.wrapping_add(0x330), btn1);
    mem.w32(this.wrapping_add(0x334), btn2);
    mem.w32(this.wrapping_add(0x338), btn3);

    let w_title = if title != 0 {
        let font = mem.r32(this.wrapping_add(4));
        env.call_f(mem, 0x0019_dc78, &[font, title, 0], 1.0f32) as i32
    } else {
        0
    };
    let w_msg = if msg != 0 {
        let font = mem.r32(this.wrapping_add(4));
        env.call_f(mem, 0x0019_dc78, &[font, msg, 0], 1.0f32) as i32
    } else {
        0
    };
    let mut w_btns = if btn1 != 0 {
        let font = mem.r32(this.wrapping_add(4));
        (env.call_f(mem, 0x0019_dc78, &[font, btn1, 0], 1.0f32) as i32).wrapping_add(0x28)
    } else {
        0
    };
    if btn3 != 0 {
        let font = mem.r32(this.wrapping_add(4));
        let w = env.call_f(mem, 0x0019_dc78, &[font, btn3, 0], 1.0f32) as i32;
        w_btns = w_btns.wrapping_add(0x28).wrapping_add(w);
    }
    if btn2 != 0 {
        let font = mem.r32(this.wrapping_add(4));
        let w = env.call_f(mem, 0x0019_dc78, &[font, btn2, 0], 1.0f32) as i32;
        w_btns = w_btns.wrapping_add(0x28).wrapping_add(w);
    }

    let mut max_w = if w_msg < w_title { w_title } else { w_msg };
    if !(w_btns < max_w) {
        max_w = w_btns;
    }
    let width_f = (max_w as f32) + 0.0f32 + 0.0f32;
    w_f32(mem, this.wrapping_add(0x340), 70.0f32);
    w_f32(mem, this.wrapping_add(0x33c), width_f);
    if title != 0 {
        w_f32(mem, this.wrapping_add(0x340), 100.0f32);
    }
    if msg != 0 {
        let h = r_f32(mem, this.wrapping_add(0x340)) + 30.0f32;
        w_f32(mem, this.wrapping_add(0x340), h);
    }
    let cur_w = r_f32(mem, this.wrapping_add(0x33c));
    w_f32(mem, this.wrapping_add(0x344), (cur_w - (w_btns as f32)) * 0.5f32);
}

/// `Dialog_PollButtons` 0x1aac08
pub fn dialog_poll_buttons(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) -> u32 {
    let bits = env.call(mem, 0x001a_8688, &[this, 0xffff_ffff]);
    if mem.r32(this.wrapping_add(0x338)) != 0 && (bits & 0x40) != 0 {
        env.call(mem, 0x001a_8658, &[this]);
        mem.w32(this.wrapping_add(0x328), 0);
        return 3;
    }
    if mem.r32(this.wrapping_add(0x334)) != 0 && (bits & 0x120) != 0 {
        env.call(mem, 0x001a_8658, &[this]);
        mem.w32(this.wrapping_add(0x328), 0);
        return 2;
    }
    if mem.r32(this.wrapping_add(0x330)) != 0 && (bits & 0x800) != 0 {
        env.call(mem, 0x001a_8668, &[this]);
        mem.w32(this.wrapping_add(0x328), 0);
        return 1;
    }
    0
}

/// `cResultsOverlay::Update` 0x1ab148
pub fn cresults_overlay_update(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let base = mem.r32(this);
    env.call(mem, 0x001a_8bd8, &[base]);
    let t = (mem.r32(this.wrapping_add(0x40)) as i32).wrapping_add(1);
    mem.w32(this.wrapping_add(0x3c), 0);
    mem.w32(this.wrapping_add(0x40), t as u32);
    if t < 0x24 {
        mem.w32(this.wrapping_add(0x3c), 1);
    } else if t >= 0x37 {
        mem.w32(this.wrapping_add(0x40), 0);
    }
}

/// `PauseMenu_PushPage` 0x1ac410
pub fn pause_menu_resume(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32, page_idx: i32) {
    let mut sp = mem.r32(this.wrapping_add(0x7e8)) as i32;
    if sp >= 0 {
        let cur_page = mem.r32(this.wrapping_add(0x7e0).wrapping_add((sp as u32).wrapping_mul(4)));
        let idx = mem.r16(cur_page.wrapping_add(0x132)) as i16;
        if idx != 0 {
            call_pmf(mem, env, this, cur_page.wrapping_add(0x130), &[0]);
            sp = mem.r32(this.wrapping_add(0x7e8)) as i32;
        }
    }
    let next_sp = sp.wrapping_add(1);
    mem.w32(this.wrapping_add(0x7e8), next_sp as u32);
    let page_ptr = this
        .wrapping_add(0x438)
        .wrapping_add((page_idx.wrapping_mul(0x138)) as u32);
    mem.w32(
        this.wrapping_add(0x7e0).wrapping_add((next_sp as u32).wrapping_mul(4)),
        page_ptr,
    );
    if next_sp == 0 {
        let snd = mem.r32(GLOBAL_SND_MGR);
        env.call(mem, 0x0021_53f8, &[snd]);
        let snd2 = mem.r32(GLOBAL_SND_MGR);
        env.call(mem, 0x0021_5458, &[snd2]);
    }
    let top_sp = mem.r32(this.wrapping_add(0x7e8)) as u32;
    let top_page = mem.r32(this.wrapping_add(0x7e0).wrapping_add(top_sp.wrapping_mul(4)));
    mem.w32(top_page.wrapping_add(0x14), 0);
    call_pmf(mem, env, this, top_page.wrapping_add(0x128), &[]);
}

/// `PauseMenu_PopLevel` 0x1ac580
pub fn pause_menu_pop_level(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let mut sp = mem.r32(this.wrapping_add(0x7e8)) as i32;
    let cur_page = mem.r32(this.wrapping_add(0x7e0).wrapping_add((sp as u32).wrapping_mul(4)));
    if (mem.r16(cur_page.wrapping_add(0x132)) as i16) != 0 {
        call_pmf(mem, env, this, cur_page.wrapping_add(0x130), &[1]);
        sp = mem.r32(this.wrapping_add(0x7e8)) as i32;
    }
    let next_sp = sp.wrapping_sub(1);
    mem.w32(this.wrapping_add(0x7e8), next_sp as u32);
    if next_sp < 0 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let race_mgr = mem.r32(app.wrapping_add(0x730));
        let overlay = mem.r32(race_mgr.wrapping_add(0x38));
        env.call(mem, 0x001a_7860, &[overlay, 6, 0xffff_ffff]);
        let app2 = mem.r32(GLOBAL_APP_PTR);
        let race_mgr2 = mem.r32(app2.wrapping_add(0x730));
        if mem.r32(race_mgr2.wrapping_add(0x54)) != 1 {
            let snd = mem.r32(GLOBAL_SND_MGR);
            env.call(mem, 0x0021_5488, &[snd]);
        }
    } else {
        let snd = mem.r32(GLOBAL_SND_MGR);
        env.call(mem, 0x0022_5240, &[snd]);
    }
}

/// `PauseMenu_BuildMainPage` 0x1ac678
pub fn pause_menu_build_main_page(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    let page = this.wrapping_add(0x438);
    let loc = |mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, id: u32| -> u32 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let loc_mgr = mem.r32(app.wrapping_add(0x50));
        env.call(mem, 0x002c_5160, &[loc_mgr, id])
    };

    let title = loc(mem, env, 0xe63);
    mem.w32(page.wrapping_add(0x10c), title);

    const ITEMS: [(u32, u32, u32); 5] = [
        (0x454, 1, 0x1db),
        (0x46c, 4, 0x1e0),
        (0x484, 5, 0x1dd),
        (0x49c, 7, 0x1de),
        (0x4b4, 6, 0x1ef),
    ];
    for &(off, id, loc_id) in &ITEMS {
        let s = loc(mem, env, loc_id);
        let item = this.wrapping_add(off);
        mem.w32(item, id);
        mem.w32(item.wrapping_add(8), 0);
        mem.w32(item.wrapping_add(0xc), 0);
        mem.w32(item.wrapping_add(0x10), 0);
        mem.w32(item.wrapping_add(0x14), s);
    }
    mem.w32(page.wrapping_add(0x18), 5);
    for i in 0..16u32 {
        let b = mem.r8(RO_PAUSE_MAIN_PMF.wrapping_add(i));
        mem.w8(this.wrapping_add(0x548 + i), b);
    }
}

/// `cViewHiScoresOverlay::cViewHiScoresOverlay` 0x1b38f0
///
/// `stack_vt` is a 0x98-byte buffer used only when `in_charge == 0`.
pub fn cview_hi_scores_overlay_ctor(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    in_charge: u32,
    stack_vt: u32,
) -> u32 {
    if in_charge != 0 {
        let vb = this.wrapping_add(0x54);
        mem.w32(this, vb);
        env.call(mem, 0x001a_8900, &[vb]);
    }
    env.call(mem, 0x001a_acb0, &[this, 0]);
    let vb = mem.r32(this);
    mem.w32(vb.wrapping_add(0x28), VTABLE_VIEWHISCORES);
    if in_charge == 0 {
        for i in 0..0x98u32 {
            let b = mem.r8(VTABLE_VIEWHISCORES.wrapping_add(i));
            mem.w8(stack_vt.wrapping_add(i), b);
        }
        let delta = this.wrapping_sub(vb.wrapping_sub(0x54));
        for &off in &[0x08u32, 0x68, 0x70, 0x78, 0x80] {
            let v = (mem.r16(VTABLE_VIEWHISCORES.wrapping_add(off)) as u32).wrapping_add(delta);
            mem.w16(stack_vt.wrapping_add(off), v as u16);
        }
        mem.w32(vb.wrapping_add(0x28), stack_vt);
    }
    mem.w32(this.wrapping_add(0x44), 1);
    this
}

/// `cSelectNextEventOverlay::vf1_1d0ec8` 0x1d0ec8
pub fn cselect_next_event_overlay_vf1(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    env.call(mem, 0x001d_1e88, &[this]);
    mem.w32(this.wrapping_add(0x220), 0);
    call_vtable(mem, env, this, 0x428, 0x1b8, &[0]);
    call_vtable(mem, env, this, 0x428, 0x1c0, &[1]);
}

/// `cSelectNextEventOverlay::Draw` 0x1d11b0
pub fn cselect_next_event_overlay_draw(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) {
    if mem.r32(this) == 0 {
        call_vtable(mem, env, this, 0x428, 0x1b8, &[1]);
        return;
    }
    let flags = call_vtable(mem, env, this, 0x428, 0x18, &[]);
    if (flags & 0x80) != 0 || (flags & 0x800) != 0 {
        call_vtable(mem, env, this, 0x428, 0x1a8, &[]);
        call_vtable(mem, env, this, 0x428, 0x1b8, &[1]);
    }
}

/// `RaceMenuOverlay_HandleInput` 0x1efdb0
pub fn race_menu_overlay_handle_input(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    pad_idx: u32,
) {
    if mem.r32(this.wrapping_add(0x438)) != 1 {
        return;
    }
    let active = mem.r32(GLOBAL_ACTIVE_PAD);
    if mem.r32(active.wrapping_add(4)) != 0 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let input_mgr = mem.r32(app.wrapping_add(0x24));
        let dev = env.call(mem, 0x0017_a830, &[input_mgr, pad_idx]);
        if dev != mem.r32(GLOBAL_ACTIVE_PAD) {
            return;
        }
    }
    let dlg = mem.r32(this.wrapping_add(0x42c));
    env.call(mem, 0x001a_8668, &[dlg]);
    env.call(mem, 0x001e_f990, &[this, 2]);
}

/// `cReplayOverlay::vf2_1f0498` 0x1f0498
pub fn creplay_overlay_vf2(mem: &mut dyn SndMem, env: &mut dyn RenderX3Env, this: u32) -> u32 {
    let dlg = mem.r32(this.wrapping_add(0x42c));
    env.call(mem, 0x001a_8688, &[dlg, 0xffff_ffff])
}

/// `FE_FormatRaceTime` 0x243b88
pub fn fe_format_race_time(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    centiseconds: i32,
    out_buf: u32,
) {
    if centiseconds == 0xc350 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let loc_mgr = mem.r32(app.wrapping_add(0x50));
        let s = env.call(mem, 0x002c_5160, &[loc_mgr, 0x15d]);
        env.call(mem, 0x0017_ce38, &[out_buf, s]);
        return;
    }
    if centiseconds < 0 {
        let app = mem.r32(GLOBAL_APP_PTR);
        let loc_mgr = mem.r32(app.wrapping_add(0x50));
        let s = env.call(mem, 0x002c_5160, &[loc_mgr, 0x18c]);
        env.call(mem, 0x0017_ce38, &[out_buf, s]);
        return;
    }
    if centiseconds > 0x0005_7e3f {
        env.call(mem, 0x0017_ccb8, &[out_buf, RO_TIME_CAP_STR]);
        return;
    }
    let total_secs = centiseconds / 100;
    let frac = centiseconds % 100;
    let mins = total_secs / 60;
    let secs = total_secs - mins * 60;
    env.call(
        mem,
        0x0017_ce70,
        &[out_buf, RO_TIME_FMT_STR, mins as u32, secs as u32, frac as u32],
    );
}
