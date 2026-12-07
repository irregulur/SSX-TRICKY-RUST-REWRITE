//! 1:1 ports of all 8 remaining `ported` `hud` functions (`0x14eee8..0x1fccc8`)
//! and all 3 remaining `ported` `lib-eamem` functions (`0x2ced00..0x2cf648`,
//! `SLUS_203.26`), checked bit-for-bit against the R5900 runner in
//! `tests/hud_eamem_x3t_tail.rs` (board row `X3t`).

use crate::libsnd_dsp::SndMem;

pub const G_APP: u32 = 0x0033_7c58;
pub const G_DRAWER: u32 = 0x0033_7fe8;
pub const G_CAREER: u32 = 0x0032_b390;

pub const G_POLL_LAST_TICK: u32 = 0x003b_ba44;
pub const G_MAIN_MUTEX: u32 = 0x003b_ba48;
pub const G_SYS_TICK: u32 = 0x003b_ba90;
pub const G_TIMER_RATE: u32 = 0x003b_ba9c;
pub const G_TIMER_INTC_ID: u32 = 0x003b_bab4;
pub const G_TIMER_COMP: u32 = 0x003b_bab8;
pub const G_MAIN_THREAD_ID: u32 = 0x003b_bb30;
pub const G_POLL_TASKS: u32 = 0x0040_3a00;

pub const T1_COUNT: u32 = 0x1000_0800;
pub const T1_MODE: u32 = 0x1000_0810;
pub const T1_COMP: u32 = 0x1000_0820;

pub const TIMER_INTC_HANDLER: u32 = 0x002c_f9f0;
pub const TIMER_EXIT_HANDLER: u32 = 0x002c_f798;

pub const STR_FONT_TEMP: u32 = 0x0038_c9f0;
pub const STR_FONT_PAL_TEMP: u32 = 0x0038_ca00;
pub const STR_FONT: u32 = 0x0038_ca10;
pub const STR_EMPTY: u32 = 0x0038_e220;
pub const STR_FMT_PLUS: u32 = 0x0038_e2c0;
pub const STR_FMT_MINUS: u32 = 0x0038_e2c8;
pub const STR_CAT_EQ: u32 = 0x0038_e2d0;
pub const STR_FMT_PCT: u32 = 0x0038_e2d8;
pub const STR_CAT_PCT: u32 = 0x0038_e2e0;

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
fn w16(mem: &mut dyn SndMem, addr: u32, v: u16) {
    mem.w16(addr, v);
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
fn vslot(mem: &dyn SndMem, obj: u32, vt_off: u32, slot: u32) -> (u32, u32) {
    let vt = r32(mem, obj.wrapping_add(vt_off));
    let adj = r16(mem, vt.wrapping_add(slot)) as i32 as u32;
    let fn_ptr = r32(mem, vt.wrapping_add(slot.wrapping_add(4)));
    (fn_ptr, obj.wrapping_add(adj))
}

/// Host callbacks for the `X3t` `lib-eamem` and `hud` functions.
pub trait HudEamemHost {
    fn call_poll_task(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _arg: u32, _delta: u32) -> u32 {
        0
    }
    fn get_thread_id(&mut self) -> u32 {
        0
    }
    fn change_thread_priority(&mut self, _tid: u32, _prio: u32) {}
    fn rec_mutex_create(&mut self) -> u32 {
        0
    }
    fn add_intc_handler(&mut self, _cause: u32, _handler: u32, _next: u32) -> u32 {
        0
    }
    fn enable_intc(&mut self, _cause: u32) {}
    fn sys_add_exit_handler(&mut self, _handler: u32) {}

    fn file_load_alloc(&mut self, _path: u32, _flags: u32) -> u32 {
        0
    }
    fn font_parse_glyphs(&mut self, _font: u32, _buf: u32, _adv: u32, _y_add: u32) {}
    fn mem_free(&mut self, _ptr: u32) {}
    fn eamem_alloc(&mut self, _name: u32, _size: u32, _flags: u32) -> u32 {
        0
    }
    fn eamem_set(&mut self, _mem: &mut dyn SndMem, _dst: u32, _val: u32, _len: u32) {}

    fn rend_upload_font_tex(
        &mut self,
        _fn_ptr: u32,
        _this: u32,
        _pix: u32,
        _name: u32,
        _w: u32,
        _h: u32,
        _a5: u32,
        _a6: u32,
        _a7: u32,
        _pal: u32,
        _sp8: u32,
    ) -> u32 {
        0
    }
    fn rend_vf_u32(&mut self, _fn_ptr: u32, _this: u32, _a1: u32) {}
    fn rend_vf_u32_u32(&mut self, _fn_ptr: u32, _this: u32, _a1: u32, _a2: u32) {}
    fn rend_vf_get_u32(&mut self, _fn_ptr: u32, _this: u32) -> u32 {
        0
    }
    fn rend_draw_string(
        &mut self,
        _fn_ptr: u32,
        _this: u32,
        _font: u32,
        _text: u32,
        _drawer: u32,
        _f: [u32; 7],
    ) {}

    fn draw_filled_rect(&mut self, _drawer: u32, _x: u32, _y: u32, _w: u32, _h: u32) {}
    fn career_count_profiles(&mut self, _career: u32) -> u32 {
        0
    }
    fn sprintf_f64(&mut self, _fmt: u32, _val_bits: u64) {}
    fn strcat(&mut self, _src: u32) {}
    fn font_print_ascii_shadowed_right(&mut self, _font: u32, _scale: u32, _x: u32, _y: u32) {}
    fn font_printf_shadowed(&mut self, _font: u32, _scale: u32, _x: u32, _y: u32) {}
    fn loc_get_string(&mut self, _loc: u32, _id: u32) -> u32 {
        0
    }
    fn font_print_shadowed_centered(&mut self, _font: u32, _s: u32, _scale: u32, _x: u32, _y: u32) {}
    fn hud_draw_sprite(
        &mut self,
        _hud: u32,
        _idx: u32,
        _flags: u32,
        _x: u32,
        _y: u32,
        _sx: u32,
        _sy: u32,
    ) {}

    fn submit_gradient_quad(
        &mut self,
        _rotated: bool,
        _drawer: u32,
        _c0: [u32; 4],
        _c1: [u32; 4],
        _c2: [u32; 4],
        _c3: [u32; 4],
        _geom_uv: [u32; 8],
    ) {}
}

// =========================================================================
// lib-eamem (3 functions)
// =========================================================================

/// `Sys_RunPollTasks` 0x2ced00
pub fn sys_run_poll_tasks(mem: &mut dyn SndMem, host: &mut dyn HudEamemHost, arg: u32) -> u32 {
    if r32(mem, G_POLL_LAST_TICK) == r32(mem, G_SYS_TICK) {
        return 0;
    }
    let tick = r32(mem, G_SYS_TICK);
    w32(mem, G_POLL_LAST_TICK, tick);
    let mut ret = 0u32;
    for i in 0..16u32 {
        let base = G_POLL_TASKS + (i << 4);
        let func = r32(mem, base);
        if func == 0 {
            continue;
        }
        let now = r32(mem, G_SYS_TICK) as i32;
        let next = r32(mem, base + 8) as i32;
        if now < next {
            continue;
        }
        if r32(mem, base + 0xc) != 0 {
            continue;
        }
        w32(mem, base + 0xc, 1);
        let delta = r32(mem, G_SYS_TICK).wrapping_sub(r32(mem, base + 8));
        let r = host.call_poll_task(mem, func, arg, delta);
        ret |= r;
        let new_next = r32(mem, G_SYS_TICK).wrapping_add(r32(mem, base + 4));
        w32(mem, base + 8, new_next);
        w32(mem, base + 0xc, 0);
    }
    ret
}

/// `Sys_InitMainThread` 0x2ceec0
pub fn sys_init_main_thread(mem: &mut dyn SndMem, host: &mut dyn HudEamemHost) {
    let tid = host.get_thread_id();
    w32(mem, G_MAIN_THREAD_ID, tid);
    host.change_thread_priority(tid, 0x64);
    let mtx = host.rec_mutex_create();
    w32(mem, G_MAIN_MUTEX, mtx);
}

/// `Timer_Init` 0x2cf648
pub fn timer_init(mem: &mut dyn SndMem, host: &mut dyn HudEamemHost, hz_arg: i32) -> u32 {
    if r32(mem, G_TIMER_INTC_ID) == 0 {
        let hz = if hz_arg == 0 { 100 } else { hz_arg };
        let (base, mode_clk): (i32, u32) = if hz < 0xc4 {
            (0x0008_ca00, 2)
        } else if hz < 0xc4e {
            (0x008c_a000, 1)
        } else {
            (0x08ca_0000, 0)
        };
        let comp = base.wrapping_add(hz / 2) / hz;
        w16(mem, G_TIMER_COMP, comp as u16);
        let actual = base / (comp as u16 as i32);
        w32(mem, G_TIMER_RATE, actual as u32);
        w32(mem, T1_COUNT, 0);
        let comp_u16 = mem.r16(G_TIMER_COMP) as u32;
        w32(mem, T1_COMP, comp_u16);
        w32(mem, T1_MODE, mode_clk | 0x180);
        let id = host.add_intc_handler(0xa, TIMER_INTC_HANDLER, 0);
        w32(mem, G_TIMER_INTC_ID, id);
        host.enable_intc(0xa);
        host.sys_add_exit_handler(TIMER_EXIT_HANDLER);
    }
    r32(mem, G_TIMER_RATE)
}

// =========================================================================
// hud (8 functions)
// =========================================================================

/// `Font_SetColorV` 0x14eee8 (tail-calls `Vec4_Set` 0x14f5f0)
pub fn font_set_color_v(mem: &mut dyn SndMem, dst: u32, src: u32) {
    let f15 = r32(mem, src + 0xc);
    let f12 = r32(mem, src);
    let f13 = r32(mem, src + 4);
    let f14 = r32(mem, src + 8);
    w32(mem, dst + 0xc, f15);
    w32(mem, dst, f12);
    w32(mem, dst + 4, f13);
    w32(mem, dst + 8, f14);
}

/// `Font_ParseSfn` 0x19c858
pub fn font_parse_sfn(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    font: u32,
    path: u32,
    alloc_flag: u32,
) {
    w32(mem, font, alloc_flag);
    let flags = if alloc_flag != 0 { 0 } else { 0x10 };
    let buf = host.file_load_alloc(path, flags);
    host.font_parse_glyphs(font, buf, 0, 0);
    if buf != 0 {
        host.mem_free(buf);
    }
    w32(mem, font + 0x1c, 0x3f80_0000);
    w32(mem, font + 0x18, 0x3f80_0000);
}

/// `Font_BuildTexture` 0x19cca8
pub fn font_build_texture(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    font: u32,
    shp: u32,
) {
    let mut dim = 1i32;
    let h = r16(mem, shp + 6) as i32;
    loop {
        dim <<= 1;
        if h < dim {
            break;
        }
    }
    let w = r16(mem, shp + 4) as i32;
    let tex_dim = if w < dim { dim } else { w };
    let pix_size = tex_dim.wrapping_mul(tex_dim) as u32;
    w32(mem, font + 0x30, tex_dim as u32);
    w32(mem, font + 0x34, tex_dim as u32);

    let flags0 = if r32(mem, font) != 0 { 0 } else { 0x10 };
    let pix = host.eamem_alloc(STR_FONT_TEMP, pix_size, flags0);
    if pix != 0 {
        host.eamem_set(mem, pix, 0xdead_c0ed, pix_size);
    }

    let flags1 = if r32(mem, font) != 0 { 0 } else { 0x10 };
    let pal = host.eamem_alloc(STR_FONT_PAL_TEMP, 0x400, flags1);
    if pal != 0 {
        host.eamem_set(mem, pal, 0xdead_c0ed, 0x400);
    }

    let full_sz = r32(mem, font + 0x30).wrapping_mul(r32(mem, font + 0x34));
    host.eamem_set(mem, pix, 0, full_sz);
    // Original game clears `pix` again (0x400 bytes) instead of `pal`.
    host.eamem_set(mem, pix, 0, 0x400);

    let mut src = shp.wrapping_add(0x10);
    let mut dst = pix;
    if r16(mem, shp + 6) > 0 {
        let mut row = 0i32;
        loop {
            let w_cur = r16(mem, shp + 4) as i32;
            let half_w = w_cur / 2;
            row += 1;
            if half_w > 0 {
                let mut col = 0i32;
                loop {
                    let b = r8(mem, src);
                    w8(mem, dst, b & 0xf);
                    dst = dst.wrapping_add(1);
                    let b2 = r8(mem, src);
                    src = src.wrapping_add(1);
                    w8(mem, dst, b2 >> 4);
                    dst = dst.wrapping_add(1);
                    col += 1;
                    let hw2 = (r16(mem, shp + 4) as i32) / 2;
                    if col >= hw2 {
                        break;
                    }
                }
            }
            let w_end = r16(mem, shp + 4) as i32;
            let stride_pad = r32(mem, font + 0x30).wrapping_sub(w_end as u32);
            dst = dst.wrapping_add(stride_pad);
            let h_end = r16(mem, shp + 6) as i32;
            if row >= h_end {
                break;
            }
        }
    }

    for i in 0..16i32 {
        let p = pal.wrapping_add((i as u32) * 4);
        w8(mem, p, 0x80);
        w8(mem, p + 1, 0x80);
        w8(mem, p + 2, 0x80);
        w8(mem, p + 3, ((i << 7) / 15) as u8);
    }

    let app = r32(mem, G_APP);
    let rend = r32(mem, app + 0x724);
    let (fn_ptr, this) = vslot(mem, rend, 0x10, 0x158);
    let tex_w = r32(mem, font + 0x30);
    let tex_h = r32(mem, font + 0x34);
    let tex_id = host.rend_upload_font_tex(
        fn_ptr, this, pix, STR_FONT, tex_w, tex_h, 0, 4, 1, pal, 0,
    );
    w32(mem, font + 0x38, tex_id);

    if pix != 0 {
        host.mem_free(pix);
    }
    if pal != 0 {
        host.mem_free(pal);
    }
}

fn font_draw_string_common(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    font: u32,
    text: u32,
    x: f32,
    y: f32,
    scale: f32,
    draw_slot: u32,
) {
    let app = r32(mem, G_APP);
    let rend = r32(mem, app + 0x724);
    let sx = scale * r_f32(mem, font + 0x18);
    let sy = scale * r_f32(mem, font + 0x1c);

    let (fn0, this0) = vslot(mem, rend, 0x10, 0x1e0);
    host.rend_vf_u32(fn0, this0, 3);

    let (fn1, this1) = vslot(mem, rend, 0x10, 0x1f8);
    host.rend_vf_u32_u32(fn1, this1, 1, 0);

    let (fn2, this2) = vslot(mem, rend, 0x10, 0x1f0);
    host.rend_vf_u32_u32(fn2, this2, r32(mem, font + 0x38), 0);

    let ox = (r32(mem, font + 0x10) as i32 as f32) * sx;
    let oy = (r32(mem, font + 0x14) as i32 as f32) * sy;
    let px = (x + ox) + r_f32(mem, font + 0x20);
    let py = (y + oy) + r_f32(mem, font + 0x24);
    let inv_w = 1.0f32 / (r32(mem, font + 0x30) as i32 as f32);
    let inv_h = 1.0f32 / (r32(mem, font + 0x34) as i32 as f32);
    let z = r32(mem, G_DRAWER + 0x10);

    let (fn3, this3) = vslot(mem, rend, 0x10, draw_slot);
    host.rend_draw_string(
        fn3,
        this3,
        font,
        text,
        G_DRAWER,
        [
            px.to_bits(),
            py.to_bits(),
            sx.to_bits(),
            sy.to_bits(),
            inv_w.to_bits(),
            inv_h.to_bits(),
            z,
        ],
    );
}

/// `Font_DrawStringRaw` 0x19cf70
pub fn font_draw_string_raw(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    font: u32,
    text: u32,
    x: f32,
    y: f32,
    scale: f32,
) {
    font_draw_string_common(mem, host, font, text, x, y, scale, 0x248);
}

/// `Font_DrawStringA` 0x19d0c0
pub fn font_draw_string_a(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    font: u32,
    text: u32,
    x: f32,
    y: f32,
    scale: f32,
) {
    font_draw_string_common(mem, host, font, text, x, y, scale, 0x250);
}

#[inline]
fn set_drawer_color(mem: &mut dyn SndMem, c: [u32; 4]) {
    w32(mem, G_DRAWER + 0xc, c[3]);
    w32(mem, G_DRAWER, c[0]);
    w32(mem, G_DRAWER + 4, c[1]);
    w32(mem, G_DRAWER + 8, c[2]);
}

/// `HUD_DrawScoreDelta` 0x1a91c8
pub fn hud_draw_score_delta(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    hud: u32,
    x: f32,
    y: f32,
    old_val: f32,
    new_val: f32,
    arrow_offset: f32,
) {
    const ONE: u32 = 0x3f80_0000;
    const F0_1: u32 = 0x3dcc_cccd;
    const F0_7: u32 = 0x3f33_3333;
    const F0_8: u32 = 0x3f4c_cccd;
    const F0_65: u32 = 0x3f26_6666;
    const F0_6: u32 = 0x3f19_999a;
    const F70: f32 = 70.0;
    const F13: f32 = 13.0;
    const F100: f32 = 100.0;

    let delta = new_val - old_val;
    let bg_col = [ONE, 0, 0, F0_8];
    let pos_col = [ONE, F0_7, F0_1, F0_1];
    let neg_col = [ONE, F0_1, F0_7, F0_1];

    let rend0 = r32(mem, r32(mem, G_APP) + 0x724);
    let (fn_get_z, this_get_z) = vslot(mem, rend0, 0x10, 0x1d8);
    let prev_z = host.rend_vf_get_u32(fn_get_z, this_get_z);

    let rend1 = r32(mem, r32(mem, G_APP) + 0x724);
    let (fn_tex, this_tex) = vslot(mem, rend1, 0x10, 0x1f0);
    host.rend_vf_u32_u32(fn_tex, this_tex, u32::MAX, 0);

    set_drawer_color(mem, [ONE, 0, 0, 0]);
    let rend2 = r32(mem, r32(mem, G_APP) + 0x724);
    let (fn_z1, this_z1) = vslot(mem, rend2, 0x10, 0x1d0);
    host.rend_vf_u32(fn_z1, this_z1, 0x10);
    host.draw_filled_rect(G_DRAWER, x.to_bits(), y.to_bits(), F70.to_bits(), F13.to_bits());

    set_drawer_color(mem, bg_col);
    let base_w = if 0.0f32 <= delta {
        (old_val * F70) / F100
    } else {
        (new_val * F70) / F100
    };
    let rend3 = r32(mem, r32(mem, G_APP) + 0x724);
    let (fn_z2, this_z2) = vslot(mem, rend3, 0x10, 0x1d0);
    host.rend_vf_u32(fn_z2, this_z2, 0x11);
    host.draw_filled_rect(G_DRAWER, x.to_bits(), y.to_bits(), base_w.to_bits(), F13.to_bits());

    if 0.0f32 <= delta {
        set_drawer_color(mem, pos_col);
    } else {
        set_drawer_color(mem, neg_col);
    }
    let delta_w = (delta * F70) / F100;
    host.draw_filled_rect(
        G_DRAWER,
        (x + base_w).to_bits(),
        y.to_bits(),
        delta_w.to_bits(),
        F13.to_bits(),
    );

    if host.career_count_profiles(G_CAREER) == 1 {
        set_drawer_color(mem, [ONE, ONE, ONE, ONE]);
        let fmt = if 0.0f32 < delta {
            STR_FMT_PLUS
        } else if delta < 0.0f32 {
            STR_FMT_MINUS
        } else {
            STR_EMPTY
        };
        host.sprintf_f64(fmt, (delta as f64).to_bits());
        host.strcat(STR_CAT_EQ);
        let font = r32(mem, hud + 4);
        host.font_print_ascii_shadowed_right(
            font,
            F0_65,
            ((x + F70) + 80.0f32).to_bits(),
            y.to_bits(),
        );
    }

    set_drawer_color(mem, [ONE, ONE, ONE, ONE]);
    host.sprintf_f64(STR_FMT_PCT, (new_val as f64).to_bits());
    host.strcat(STR_CAT_PCT);
    let dx = if host.career_count_profiles(G_CAREER) == 1 {
        85.0f32
    } else {
        7.0f32
    };
    let font = r32(mem, hud + 4);
    host.font_printf_shadowed(font, F0_65, ((x + F70) + dx).to_bits(), y.to_bits());

    let loc_id: u32 = if new_val <= 20.0f32 {
        set_drawer_color(mem, [ONE, F0_1, ONE, F0_1]);
        4
    } else if new_val <= 60.0f32 {
        set_drawer_color(mem, [ONE, ONE, ONE, ONE]);
        0xddf
    } else if new_val <= 80.0f32 {
        set_drawer_color(mem, [ONE, ONE, 0x3ef1_26e9, 0x3d1f_be77]);
        0xddf
    } else {
        set_drawer_color(mem, [ONE, 0x3f66_6666, F0_1, F0_1]);
        8
    };
    let loc_obj = r32(mem, r32(mem, G_APP) + 0x50);
    let label = host.loc_get_string(loc_obj, loc_id);
    let font2 = r32(mem, hud + 4);
    host.font_print_shadowed_centered(
        font2,
        label,
        F0_65,
        (x + 35.0f32).to_bits(),
        (y - F13).to_bits(),
    );

    if host.career_count_profiles(G_CAREER) == 1 {
        if delta < 0.0f32 {
            set_drawer_color(mem, [ONE, 0, ONE, 0]);
            host.hud_draw_sprite(
                hud,
                0x2b,
                0,
                ((x - 20.0f32) - arrow_offset).to_bits(),
                y.to_bits(),
                F0_6,
                F0_6,
            );
        } else if 0.0f32 < delta {
            set_drawer_color(mem, [ONE, ONE, 0, 0]);
            host.hud_draw_sprite(
                hud,
                0x2c,
                0,
                (((x + F70) + 6.0f32) + arrow_offset).to_bits(),
                y.to_bits(),
                F0_6,
                F0_6,
            );
        }
    }

    let rend4 = r32(mem, r32(mem, G_APP) + 0x724);
    let (fn_zr, this_zr) = vslot(mem, rend4, 0x10, 0x1d0);
    host.rend_vf_u32(fn_zr, this_zr, prev_z);
}

/// Exact 132 rect records written by `SpriteSet_InitFrontEndRects` 0x1f1580.
#[rustfmt::skip]
pub const FRONT_END_RECTS: &[(u32, [u32; 7])] = &[
    (0x005c, [0xffffffff, 0x41c00000, 0x41e80000, 0x3f0c8000, 0x3f2a8000, 0x3f418000, 0x3f288000]),
    (0x0078, [0xffffffff, 0x41c00000, 0x41e80000, 0x3f0c8000, 0x3f418000, 0x3f2a8000, 0x3f288000]),
    (0x0094, [0xffffffff, 0x43800000, 0x42200000, 0x3e420000, 0x3b000000, 0x3f7f8000, 0x3eaf0000]),
    (0x00b0, [0xffffffff, 0x43800000, 0x42200000, 0x3e420000, 0x3f7f8000, 0x3b000000, 0x3eaf0000]),
    (0x00cc, [0xffffffff, 0x43800000, 0x42200000, 0x3eaf0000, 0x3b000000, 0x3f7f8000, 0x3e420000]),
    (0x00e8, [0xffffffff, 0x43800000, 0x42200000, 0x3eaf0000, 0x3f7f8000, 0x3b000000, 0x3e420000]),
    (0x0104, [0xffffffff, 0x43800000, 0x41100000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3d080000]),
    (0x0120, [0xffffffff, 0x43800000, 0x41100000, 0x3b000000, 0x3f7f8000, 0x3b000000, 0x3d080000]),
    (0x013c, [0xffffffff, 0x43800000, 0x41100000, 0x3d080000, 0x3b000000, 0x3f7f8000, 0x3b000000]),
    (0x0158, [0xffffffff, 0x43800000, 0x41100000, 0x3d080000, 0x3f7f8000, 0x3b000000, 0x3b000000]),
    (0x0174, [0xffffffff, 0x43800000, 0x421c0000, 0x3d180000, 0x3b000000, 0x3f7f8000, 0x3e3e0000]),
    (0x0190, [0xffffffff, 0x43800000, 0x421c0000, 0x3d180000, 0x3f7f8000, 0x3b000000, 0x3e3e0000]),
    (0x01ac, [0xffffffff, 0x43800000, 0x421c0000, 0x3e3e0000, 0x3b000000, 0x3f7f8000, 0x3d180000]),
    (0x01c8, [0xffffffff, 0x43800000, 0x421c0000, 0x3e3e0000, 0x3f7f8000, 0x3b000000, 0x3d180000]),
    (0x01e4, [0xffffffff, 0x43800000, 0x42280000, 0x3eb30000, 0x3b000000, 0x3f7f8000, 0x3f028000]),
    (0x0200, [0xffffffff, 0x43800000, 0x42280000, 0x3eb30000, 0x3f7f8000, 0x3b000000, 0x3f028000]),
    (0x021c, [0xffffffff, 0x43800000, 0x42280000, 0x3f028000, 0x3b000000, 0x3f7f8000, 0x3eb30000]),
    (0x0238, [0xffffffff, 0x43800000, 0x42280000, 0x3f028000, 0x3f7f8000, 0x3b000000, 0x3eb30000]),
    (0x0254, [0xffffffff, 0x43800000, 0x42040000, 0x3f5f8000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0270, [0xffffffff, 0x43800000, 0x42040000, 0x3f5f8000, 0x3f7f8000, 0x3b000000, 0x3f7f8000]),
    (0x028c, [0xffffffff, 0x43800000, 0x42040000, 0x3f7f8000, 0x3b000000, 0x3f7f8000, 0x3f5f8000]),
    (0x02a8, [0xffffffff, 0x43800000, 0x42040000, 0x3f7f8000, 0x3f7f8000, 0x3b000000, 0x3f5f8000]),
    (0x02c4, [0xffffffff, 0x435c0000, 0x41b00000, 0x3f488000, 0x3b000000, 0x3f5b8000, 0x3f5d8000]),
    (0x02e0, [0xffffffff, 0x435c0000, 0x41b00000, 0x3f328000, 0x3b000000, 0x3f5b8000, 0x3f478000]),
    (0x02fc, [0xffffffff, 0x41980000, 0x41600000, 0x3f428000, 0x3f6d8000, 0x3f7f8000, 0x3f4f8000]),
    (0x0318, [0xffffffff, 0x41980000, 0x41600000, 0x3f508000, 0x3f6d8000, 0x3f7f8000, 0x3f5d8000]),
    (0x0334, [0xffffffff, 0x41100000, 0x41300000, 0x3f188000, 0x3f6f8000, 0x3f778000, 0x3f228000]),
    (0x0350, [0xffffffff, 0x40e00000, 0x41300000, 0x3f188000, 0x3f798000, 0x3f7f8000, 0x3f228000]),
    (0x036c, [0xffffffff, 0x3f800000, 0x41300000, 0x3f188000, 0x3f788000, 0x3f788000, 0x3f228000]),
    (0x0388, [0xffffffff, 0x41e80000, 0x42200000, 0x3f0a8000, 0x3f0b8000, 0x3f278000, 0x3f318000]),
    (0x03a4, [0xffffffff, 0x40400000, 0x42200000, 0x3f0a8000, 0x3f088000, 0x3f0a8000, 0x3f318000]),
    (0x03c0, [0xffffffff, 0x41600000, 0x41500000, 0x3f0c8000, 0x3f478000, 0x3f548000, 0x3f188000]),
    (0x03dc, [0xffffffff, 0x41600000, 0x41500000, 0x3f0c8000, 0x3f548000, 0x3f478000, 0x3f188000]),
    (0x03f8, [0xffffffff, 0x41600000, 0x41500000, 0x3f188000, 0x3f478000, 0x3f548000, 0x3f0c8000]),
    (0x0414, [0xffffffff, 0x41600000, 0x41500000, 0x3f188000, 0x3f548000, 0x3f478000, 0x3f0c8000]),
    (0x0430, [0xffffffff, 0x42400000, 0x42180000, 0x3f128000, 0x3f3d8000, 0x3f6c8000, 0x3f378000]),
    (0x044c, [0xffffffff, 0x42180000, 0x42400000, 0x3f088000, 0x3f178000, 0x3f3c8000, 0x3f378000]),
    (0x0468, [0xffffffff, 0x41500000, 0x41f00000, 0x3f238000, 0x3f738000, 0x3f7f8000, 0x3f408000]),
    (0x0484, [0xffffffff, 0x43060000, 0x41600000, 0x3f248000, 0x3b000000, 0x3f058000, 0x3f318000]),
    (0x04a0, [0xffffffff, 0x41c80000, 0x41a00000, 0x3f0c8000, 0x3dec0000, 0x3e560000, 0x3f1f8000]),
    (0x04bc, [0xffffffff, 0x42c20000, 0x42040000, 0x3b000000, 0x3f108000, 0x3f708000, 0x3e020000]),
    (0x04d8, [0xffffffff, 0x40c00000, 0x41b80000, 0x3f0b8000, 0x3d940000, 0x3dbc0000, 0x3f218000]),
    (0x04f4, [0xffffffff, 0x41900000, 0x41900000, 0x3f0e8000, 0x3f6e8000, 0x3f7f8000, 0x3f1f8000]),
    (0x0510, [0xffffffff, 0x42860000, 0x42480000, 0x3f038000, 0x3ea90000, 0x3f168000, 0x3f348000]),
    (0x052c, [0xffffffff, 0x43800000, 0x43800000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0548, [0xffffffff, 0x42fc0000, 0x429c0000, 0x3c200000, 0x3c600000, 0x3f008000, 0x3e9f0000]),
    (0x0564, [0xffffffff, 0x42a80000, 0x42900000, 0x3f388000, 0x3b000000, 0x3ea70000, 0x3f7f8000]),
    (0x0580, [0xffffffff, 0x42a80000, 0x42900000, 0x3f388000, 0x3eab0000, 0x3f288000, 0x3f7f8000]),
    (0x059c, [0xffffffff, 0x42a80000, 0x42900000, 0x3f388000, 0x3f2a8000, 0x3f7d8000, 0x3f7f8000]),
    (0x05b8, [0xffffffff, 0x42a80000, 0x42900000, 0x3ee10000, 0x3b000000, 0x3ea70000, 0x3f378000]),
    (0x05d4, [0xffffffff, 0x41880000, 0x41a00000, 0x3f248000, 0x3f6d8000, 0x3f7d8000, 0x3f378000]),
    (0x05f0, [0xffffffff, 0x41d80000, 0x41d80000, 0x3ed70000, 0x3f658000, 0x3f7f8000, 0x3f058000]),
    (0x060c, [0xffffffff, 0x42000000, 0x41f00000, 0x3e8d0000, 0x3f558000, 0x3f748000, 0x3ec70000]),
    (0x0628, [0xffffffff, 0x42200000, 0x41f00000, 0x3ecb0000, 0x3ea90000, 0x3ef70000, 0x3f028000]),
    (0x0644, [0xffffffff, 0x42200000, 0x41f00000, 0x3ecb0000, 0x3f248000, 0x3f4b8000, 0x3f028000]),
    (0x0660, [0xffffffff, 0x42200000, 0x41f00000, 0x3ecb0000, 0x3ef90000, 0x3f238000, 0x3f028000]),
    (0x067c, [0xffffffff, 0x40e00000, 0x41300000, 0x3ef70000, 0x3f5e8000, 0x3f648000, 0x3f058000]),
    (0x0698, [0xffffffff, 0x42820000, 0x42580000, 0x3e320000, 0x3f0f8000, 0x3f4f8000, 0x3ec30000]),
    (0x06b4, [0xffffffff, 0x43800000, 0x43310000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f308000]),
    (0x06d0, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x06ec, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3f7f8000, 0x3b000000, 0x3f7f8000]),
    (0x0708, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0724, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0740, [0xffffffff, 0x437f0000, 0x437f0000, 0x3f7f8000, 0x3b000000, 0x3f7f8000, 0x3b000000]),
    (0x075c, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0778, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3f7f8000, 0x3b000000, 0x3f7f8000]),
    (0x0794, [0xffffffff, 0x437f0000, 0x437f0000, 0x3f7f8000, 0x3b000000, 0x3f7f8000, 0x3b000000]),
    (0x07b0, [0xffffffff, 0x437f0000, 0x437f0000, 0x3f7f8000, 0x3f7f8000, 0x3b000000, 0x3b000000]),
    (0x07cc, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x07e8, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0804, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0820, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x083c, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0858, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0874, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0890, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x08ac, [0xffffffff, 0x41a00000, 0x41a00000, 0x3f4f8000, 0x3c600000, 0x3db40000, 0x3f628000]),
    (0x08c8, [0xffffffff, 0x41a00000, 0x41a00000, 0x3f4f8000, 0x3e7e0000, 0x3ea50000, 0x3f628000]),
    (0x08e4, [0xffffffff, 0x41a00000, 0x41a00000, 0x3f4f8000, 0x3e2e0000, 0x3e7a0000, 0x3f628000]),
    (0x0900, [0xffffffff, 0x41a00000, 0x41a00000, 0x3f4f8000, 0x3dbc0000, 0x3e2a0000, 0x3f628000]),
    (0x091c, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0938, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3f7f8000, 0x3b000000, 0x3f7f8000]),
    (0x0954, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0970, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x098c, [0xffffffff, 0x437f0000, 0x437f0000, 0x3f7f8000, 0x3b000000, 0x3f7f8000, 0x3b000000]),
    (0x09a8, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x09c4, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x09e0, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x09fc, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0a18, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0a34, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0a50, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0a6c, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0a88, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0aa4, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0ac0, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0adc, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0af8, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0b14, [0xffffffff, 0x437f0000, 0x437f0000, 0x3f7f8000, 0x3b000000, 0x3f7f8000, 0x3b000000]),
    (0x0b30, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3f7f8000, 0x3b000000, 0x3f7f8000]),
    (0x0b4c, [0xffffffff, 0x437f0000, 0x437f0000, 0x3b000000, 0x3b000000, 0x3f7f8000, 0x3f7f8000]),
    (0x0b68, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0b84, [0xffffffff, 0x43000000, 0x42e60000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f650000]),
    (0x0ba0, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0bbc, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0bd8, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0bf4, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0c10, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0c2c, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0c48, [0xffffffff, 0x43000000, 0x42e20000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f610000]),
    (0x0c64, [0xffffffff, 0x43000000, 0x43000000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f7f0000]),
    (0x0c80, [0xffffffff, 0x43000000, 0x42f80000, 0x3d100000, 0x3b800000, 0x3f7f0000, 0x3f7f0000]),
    (0x0c9c, [0xffffffff, 0x43000000, 0x42fe0000, 0x3c400000, 0x3b800000, 0x3f7f0000, 0x3f7f0000]),
    (0x0cb8, [0xffffffff, 0x43000000, 0x42fe0000, 0x3c400000, 0x3b800000, 0x3f7f0000, 0x3f7f0000]),
    (0x0cd4, [0xffffffff, 0x42f00000, 0x42f80000, 0x3d100000, 0x3d880000, 0x3f7f0000, 0x3f7f0000]),
    (0x0cf0, [0xffffffff, 0x42f60000, 0x42fa0000, 0x3ce00000, 0x3d300000, 0x3f7f0000, 0x3f7f0000]),
    (0x0d0c, [0xffffffff, 0x43000000, 0x43000000, 0x3b800000, 0x3b800000, 0x3f7f0000, 0x3f7f0000]),
    (0x0d28, [0xffffffff, 0x43000000, 0x42f80000, 0x3d100000, 0x3b800000, 0x3f7f0000, 0x3f7f0000]),
    (0x0d44, [0xffffffff, 0x43010000, 0x43000000, 0x3c400000, 0x3b800000, 0x3f808000, 0x3f808000]),
    (0x0d60, [0xffffffff, 0x42f60000, 0x42fc0000, 0x3ca00000, 0x3d300000, 0x3f7f0000, 0x3f7f0000]),
    (0x0d7c, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0d98, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0db4, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0dd0, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0dec, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0e08, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0e24, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0e40, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0e5c, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0e78, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0e94, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
    (0x0eb0, [0xffffffff, 0x43000000, 0x43000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000]),
];

/// `SpriteSet_InitFrontEndRects` 0x1f1580
pub fn sprite_set_init_front_end_rects(mem: &mut dyn SndMem, set: u32) {
    for &(off, words) in FRONT_END_RECTS {
        for (i, &w) in words.iter().enumerate() {
            w32(mem, set + off + 4 * i as u32, w);
        }
    }
    w32(mem, set + 0x1610, set.wrapping_add(0xd98));
}

#[inline]
fn lerp_col(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let bt = [b[0] * t, b[1] * t, b[2] * t, b[3] * t];
    let u = 1.0f32 - t;
    let au = [a[0] * u, a[1] * u, a[2] * u, a[3] * u];
    [bt[0] + au[0], bt[1] + au[1], bt[2] + au[2], bt[3] + au[3]]
}

#[inline]
fn col_bits(c: [f32; 4]) -> [u32; 4] {
    [c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()]
}

#[inline]
fn read_col(mem: &dyn SndMem, addr: u32) -> [f32; 4] {
    [
        r_f32(mem, addr),
        r_f32(mem, addr + 4),
        r_f32(mem, addr + 8),
        r_f32(mem, addr + 12),
    ]
}

/// `Sprite_DrawTiledGradient` 0x1fccc8
#[allow(clippy::too_many_arguments)]
pub fn sprite_draw_tiled_gradient(
    mem: &mut dyn SndMem,
    host: &mut dyn HudEamemHost,
    sprite: u32,
    flags: u32,
    c00_ptr: u32,
    c10_ptr: u32,
    c01_ptr: u32,
    c11_ptr: u32,
    mut x: f32,
    mut y: f32,
    w: f32,
    h: f32,
    tiles_x: f32,
    tiles_y: f32,
) {
    let rend = r32(mem, r32(mem, G_APP) + 0x724);
    let (fn_tex, this_tex) = vslot(mem, rend, 0x10, 0x1f0);
    host.rend_vf_u32_u32(fn_tex, this_tex, r32(mem, sprite), 0);

    let mut c00 = read_col(mem, c00_ptr);
    let mut c10 = read_col(mem, c10_ptr);
    let mut c01 = read_col(mem, c01_ptr);
    let mut c11 = read_col(mem, c11_ptr);

    let mut v0 = r_f32(mem, sprite + 0xc);
    let mut u0 = r_f32(mem, sprite + 0x10);
    let mut u1 = r_f32(mem, sprite + 0x14);
    let mut v1 = r_f32(mem, sprite + 0x18);

    if tiles_x <= 0.0 || tiles_y <= 0.0 {
        return;
    }

    let tile_w = w / tiles_x;
    let tile_h = h / tiles_y;

    if (flags & 1) != 0 {
        core::mem::swap(&mut u0, &mut u1);
        core::mem::swap(&mut c00, &mut c10);
        core::mem::swap(&mut c01, &mut c11);
    }
    if (flags & 2) != 0 {
        core::mem::swap(&mut v0, &mut v1);
        core::mem::swap(&mut c00, &mut c01);
        core::mem::swap(&mut c10, &mut c11);
    }
    let rot = (flags & 0x10) != 0;
    if rot {
        let tmp = c00;
        c00 = c10;
        c10 = c11;
        c11 = c01;
        c01 = tmp;
    }
    if (flags & 4) != 0 {
        y -= h;
    }
    if (flags & 8) != 0 {
        x -= w;
    }
    if (flags & 0x20) != 0 {
        x -= w * 0.5;
    }
    if (flags & 0x40) != 0 {
        y -= h * 0.5;
    }

    let ny = tiles_y as i32;
    let nx = tiles_x as i32;
    let nx_f = nx as f32;
    let mut cur_y = y;

    let ny_f: f32 = if ny != 0 {
        let mut row_top_l = c00;
        let mut row_top_r = c10;
        let mut row_bot_l = [0.0f32; 4];
        let mut row_bot_r = [0.0f32; 4];

        if ny > 0 {
            for r in 0..ny {
                let r1 = r + 1;
                if r1 == ny {
                    row_bot_l = c01;
                    row_bot_r = c11;
                } else {
                    let t = (r1 as f32) / tiles_y;
                    row_bot_l = lerp_col(c00, c01, t);
                    row_bot_r = lerp_col(c10, c11, t);
                }

                let mut cur_x = x;
                let mut col_tl = row_top_l;
                let mut col_bl = row_bot_l;
                let next_y = cur_y + tile_h;

                if nx > 0 {
                    for c in 0..nx {
                        let c1 = c + 1;
                        let (col_tr, col_br) = if c1 == nx {
                            (row_top_r, row_bot_r)
                        } else {
                            let t = (c1 as f32) / tiles_x;
                            (
                                lerp_col(row_top_l, row_top_r, t),
                                lerp_col(row_bot_l, row_bot_r, t),
                            )
                        };
                        let geom_uv = [
                            cur_x.to_bits(),
                            cur_y.to_bits(),
                            tile_w.to_bits(),
                            tile_h.to_bits(),
                            v0.to_bits(),
                            u0.to_bits(),
                            u1.to_bits(),
                            v1.to_bits(),
                        ];
                        if rot {
                            host.submit_gradient_quad(
                                true,
                                G_DRAWER,
                                col_bits(col_bl),
                                col_bits(col_tl),
                                col_bits(col_br),
                                col_bits(col_tr),
                                geom_uv,
                            );
                        } else {
                            host.submit_gradient_quad(
                                false,
                                G_DRAWER,
                                col_bits(col_tl),
                                col_bits(col_tr),
                                col_bits(col_bl),
                                col_bits(col_br),
                                geom_uv,
                            );
                        }
                        cur_x += tile_w;
                        col_tl = col_tr;
                        col_bl = col_br;
                    }
                }

                if nx_f != tiles_x {
                    let rem_fx = tiles_x - nx_f;
                    let rem_w = (x + w) - cur_x;
                    if rot {
                        let v1_rem = v0 + (v1 - v0) * rem_fx;
                        host.submit_gradient_quad(
                            true,
                            G_DRAWER,
                            col_bits(col_bl),
                            col_bits(col_tl),
                            col_bits(row_bot_r),
                            col_bits(row_top_r),
                            [
                                cur_x.to_bits(),
                                cur_y.to_bits(),
                                rem_w.to_bits(),
                                tile_h.to_bits(),
                                v0.to_bits(),
                                u0.to_bits(),
                                u1.to_bits(),
                                v1_rem.to_bits(),
                            ],
                        );
                    } else {
                        let u1_rem = u0 + (u1 - u0) * rem_fx;
                        host.submit_gradient_quad(
                            false,
                            G_DRAWER,
                            col_bits(col_tl),
                            col_bits(row_top_r),
                            col_bits(col_bl),
                            col_bits(row_bot_r),
                            [
                                cur_x.to_bits(),
                                cur_y.to_bits(),
                                rem_w.to_bits(),
                                tile_h.to_bits(),
                                v0.to_bits(),
                                u0.to_bits(),
                                u1_rem.to_bits(),
                                v1.to_bits(),
                            ],
                        );
                    }
                }

                row_top_l = row_bot_l;
                row_top_r = row_bot_r;
                cur_y = next_y;
            }
        }
        c00 = row_bot_l;
        c10 = row_bot_r;
        ny as f32
    } else {
        0.0f32
    };

    if ny_f == tiles_y {
        return;
    }

    let rem_fy = tiles_y - ny_f;
    let rem_h = (y + h) - cur_y;
    let mut cur_x = x;
    let mut col_tl = c00;
    let mut col_bl = c01;

    if rot {
        let u0_rem = u0 + (u1 - u0) * (1.0f32 - rem_fy);
        if nx > 0 {
            for c in 0..nx {
                let c1 = c + 1;
                let (col_tr, col_br) = if c1 == nx {
                    (c10, c11)
                } else {
                    let t = (c1 as f32) / tiles_x;
                    (lerp_col(c00, c10, t), lerp_col(c01, c11, t))
                };
                host.submit_gradient_quad(
                    true,
                    G_DRAWER,
                    col_bits(col_bl),
                    col_bits(col_tl),
                    col_bits(col_br),
                    col_bits(col_tr),
                    [
                        cur_x.to_bits(),
                        cur_y.to_bits(),
                        tile_w.to_bits(),
                        rem_h.to_bits(),
                        v0.to_bits(),
                        u0_rem.to_bits(),
                        u1.to_bits(),
                        v1.to_bits(),
                    ],
                );
                cur_x += tile_w;
                col_tl = col_tr;
                col_bl = col_br;
            }
        }
        if nx_f != tiles_x {
            let rem_fx = tiles_x - nx_f;
            let rem_w = (x + w) - cur_x;
            let v1_rem = v0 + (v1 - v0) * rem_fx;
            host.submit_gradient_quad(
                true,
                G_DRAWER,
                col_bits(col_bl),
                col_bits(col_tl),
                col_bits(c11),
                col_bits(c10),
                [
                    cur_x.to_bits(),
                    cur_y.to_bits(),
                    rem_w.to_bits(),
                    rem_h.to_bits(),
                    v0.to_bits(),
                    u0_rem.to_bits(),
                    u1.to_bits(),
                    v1_rem.to_bits(),
                ],
            );
        }
    } else {
        let v1_rem = v0 + (v1 - v0) * rem_fy;
        if nx > 0 {
            for c in 0..nx {
                let c1 = c + 1;
                let (col_tr, col_br) = if c1 == nx {
                    (c10, c11)
                } else {
                    let t = (c1 as f32) / tiles_x;
                    (lerp_col(c00, c10, t), lerp_col(c01, c11, t))
                };
                host.submit_gradient_quad(
                    false,
                    G_DRAWER,
                    col_bits(col_tl),
                    col_bits(col_tr),
                    col_bits(col_bl),
                    col_bits(col_br),
                    [
                        cur_x.to_bits(),
                        cur_y.to_bits(),
                        tile_w.to_bits(),
                        rem_h.to_bits(),
                        v0.to_bits(),
                        u0.to_bits(),
                        u1.to_bits(),
                        v1_rem.to_bits(),
                    ],
                );
                cur_x += tile_w;
                col_tl = col_tr;
                col_bl = col_br;
            }
        }
        if nx_f != tiles_x {
            let rem_fx = tiles_x - nx_f;
            let rem_w = (x + w) - cur_x;
            let u1_rem = u0 + (u1 - u0) * rem_fx;
            host.submit_gradient_quad(
                false,
                G_DRAWER,
                col_bits(col_tl),
                col_bits(c10),
                col_bits(col_bl),
                col_bits(c11),
                [
                    cur_x.to_bits(),
                    cur_y.to_bits(),
                    rem_w.to_bits(),
                    rem_h.to_bits(),
                    v0.to_bits(),
                    u0.to_bits(),
                    u1_rem.to_bits(),
                    v1_rem.to_bits(),
                ],
            );
        }
    }
}
