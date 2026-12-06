//! 1:1 ports of all 12 remaining `ported` `game` functions
//! (`0x115dc0..0x259028`, `SLUS_203.26`), checked bit-for-bit against the
//! R5900 runner in `tests/game_x3s_tail.rs` (board row `X3s`).

use crate::libsnd_dsp::SndMem;

pub const G_APP: u32 = 0x0033_7c58;
pub const G_MENU_MANAGER: u32 = 0x0033_7e08;
pub const G_EFFECTS_SSH_PATH: u32 = 0x0039_1860;
pub const G_EFFECTS_TEX_TABLE: u32 = 0x0033_edf0;
pub const G_APP_VU0_CHAIN: u32 = 0x0031_cac0;
pub const G_GAME_VU0_CHAIN: u32 = 0x0031_d1d0;
pub const D0_CHCR: u32 = 0x1000_8000;
pub const D0_QWC: u32 = 0x1000_8020;
pub const D0_TADR: u32 = 0x1000_8030;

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
fn vslot(mem: &dyn SndMem, obj: u32, vt_off: u32, slot: u32) -> (u32, u32) {
    let vt = r32(mem, obj.wrapping_add(vt_off));
    let adj = r16(mem, vt.wrapping_add(slot)) as i32 as u32;
    let fn_ptr = r32(mem, vt.wrapping_add(slot.wrapping_add(4)));
    (fn_ptr, obj.wrapping_add(adj))
}

/// Host callbacks for the `X3s` `game` functions.
pub trait GameX3sHost {
    fn ai_world_clear_slots(&mut self, _mem: &mut dyn SndMem, _world: u32) {}
    fn world_reset_instances(&mut self, _mem: &mut dyn SndMem, _world: u32) {}

    fn gfx_get_width(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) -> u32 {
        640
    }
    fn gfx_get_height(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) -> u32 {
        480
    }
    fn gfx_vcall_1f8(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _a1: u32, _a2: u32) {}
    fn gfx_vcall_a0(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _vp: u32) {}
    fn gfx_vcall_a8(
        &mut self,
        _mem: &mut dyn SndMem,
        _fn_ptr: u32,
        _this: u32,
        _f12: f32,
        _f13: f32,
        _f14: f32,
    ) {
    }
    fn gfx_vcall_f0(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _mat: u32) {}
    fn gfx_vcall_1e0(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _arg: u32) {}
    fn gfx_vcall_1d8(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) -> u32 {
        0
    }
    fn gfx_vcall_1d0(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32, _val: u32) {}
    fn gfx_vcall_2c8(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) {}
    fn gfx_vcall_98(
        &mut self,
        _mem: &mut dyn SndMem,
        _fn_ptr: u32,
        _this: u32,
        _x: f32,
        _y: f32,
        _w: f32,
        _h: f32,
    ) {
    }
    fn gfx_vcall_b0(
        &mut self,
        _mem: &mut dyn SndMem,
        _fn_ptr: u32,
        _this: u32,
        _x0: f32,
        _y0: f32,
        _x1: f32,
        _y1: f32,
        _z0: f32,
        _z1: f32,
    ) {
    }
    fn gfx_vcall_80(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) {}
    fn gfx_vcall_150(
        &mut self,
        _mem: &mut dyn SndMem,
        _fn_ptr: u32,
        _this: u32,
        _shape: u32,
        _name: u32,
        _flags: u32,
    ) -> u32 {
        0
    }

    fn game_draw_lists(&mut self, _mem: &mut dyn SndMem, _game: u32) {}
    fn overlay_man_is_any_active(&mut self, _mem: &mut dyn SndMem, _hud: u32) -> u32 {
        0
    }
    fn render_set_fade(&mut self, _mem: &mut dyn SndMem, _gfx: u32, _fade: f32) {}
    fn menu_manager_is_active(&mut self, _mem: &mut dyn SndMem, _mgr: u32) -> u32 {
        0
    }
    fn menu_manager_draw(&mut self, _mem: &mut dyn SndMem, _mgr: u32) {}
    fn overlay_vcall_18(&mut self, _mem: &mut dyn SndMem, _fn_ptr: u32, _this: u32) {}

    fn vsync_callback(&mut self, _mem: &mut dyn SndMem, _cb: u32, _arg0: u32) {}
    fn file_load_alloc(&mut self, _mem: &mut dyn SndMem, _path: u32, _align: u32) -> u32 {
        0
    }
    fn shape_find_by_name(&mut self, _mem: &mut dyn SndMem, _shp: u32, _name: u32) -> u32 {
        0
    }
    fn ea_mem_free(&mut self, _mem: &mut dyn SndMem, _ptr: u32) {}

    fn screen_anim_track_delete(&mut self, _mem: &mut dyn SndMem, _track: u32, _flags: u32) {}
    fn mem_delete(&mut self, _mem: &mut dyn SndMem, _ptr: u32) {}

    fn flush_cache(&mut self, _mem: &mut dyn SndMem, _mode: u32) {}
}

/// `Game_ResetWorld` 0x115dc0
pub fn game_reset_world(mem: &mut dyn SndMem, host: &mut dyn GameX3sHost, world: u32) {
    host.ai_world_clear_slots(mem, world);
    host.world_reset_instances(mem, world);
}

/// `Game_LayoutViewports` 0x180350
pub fn game_layout_viewports(mem: &mut dyn SndMem, host: &mut dyn GameX3sHost, this: u32) {
    let gfx1 = r32(mem, r32(mem, G_APP).wrapping_add(0x724));
    let (fn_w, this_w) = vslot(mem, gfx1, 0x10, 0x58);
    let w = host.gfx_get_width(mem, fn_w, this_w) as i32;

    let gfx2 = r32(mem, r32(mem, G_APP).wrapping_add(0x724));
    let (fn_h, this_h) = vslot(mem, gfx2, 0x10, 0x60);
    let h = host.gfx_get_height(mem, fn_h, this_h) as i32;

    match r32(mem, this.wrapping_add(0x298)) {
        1 => {
            w32(mem, this.wrapping_add(0x90), 0);
            w32(mem, this.wrapping_add(0x94), 0);
            w32(mem, this.wrapping_add(0x98), w as u32);
            w32(mem, this.wrapping_add(0x9c), h as u32);
        }
        2 => {
            if r32(mem, this.wrapping_add(0x29c)) != 0 {
                let half_w = w / 2;
                w32(mem, this.wrapping_add(0x90), 0);
                w32(mem, this.wrapping_add(0x94), 0);
                w32(mem, this.wrapping_add(0x98), half_w.wrapping_sub(2) as u32);
                w32(mem, this.wrapping_add(0x9c), h as u32);

                w32(mem, this.wrapping_add(0x110), half_w.wrapping_add(2) as u32);
                w32(mem, this.wrapping_add(0x114), 0);
                w32(mem, this.wrapping_add(0x118), half_w.wrapping_sub(2) as u32);
                w32(mem, this.wrapping_add(0x11c), h as u32);
            } else {
                let half_h = h / 2;
                w32(mem, this.wrapping_add(0x90), 0);
                w32(mem, this.wrapping_add(0x94), 0);
                w32(mem, this.wrapping_add(0x98), w as u32);
                w32(mem, this.wrapping_add(0x9c), half_h.wrapping_sub(2) as u32);

                w32(mem, this.wrapping_add(0x110), 0);
                w32(mem, this.wrapping_add(0x114), half_h.wrapping_add(2) as u32);
                w32(mem, this.wrapping_add(0x118), w as u32);
                w32(mem, this.wrapping_add(0x11c), half_h.wrapping_sub(2) as u32);
            }
        }
        _ => {}
    }
}

/// `App_VSyncIntcHandler` 0x182170
pub fn app_vsync_intc_handler(
    mem: &mut dyn SndMem,
    host: &mut dyn GameX3sHost,
    arg0: u32,
    cb: u32,
) -> u32 {
    host.vsync_callback(mem, cb, arg0);
    1
}

/// `Game_DrawFrame` 0x1c72e8
pub fn game_draw_frame(mem: &mut dyn SndMem, host: &mut dyn GameX3sHost, this: u32) {
    let app = r32(mem, G_APP);
    let gfx = r32(mem, app.wrapping_add(0x724));
    if r_f32(mem, this.wrapping_add(0x70)) < 0.0_f32 {
        w_f32(mem, this.wrapping_add(0x70), 0.0_f32);
    }
    let tick = r32(mem, app.wrapping_add(0x10));
    let prev = r32(mem, this.wrapping_add(0x6c));
    w32(mem, this.wrapping_add(0x6c), tick);
    let dt = tick.wrapping_sub(prev) as i32;
    if dt > 0 {
        let fps = 60.0_f32 / (dt as f32);
        let cur = r_f32(mem, this.wrapping_add(0x70));
        let next = cur * f32::from_bits(0x3f55_5555) + fps * f32::from_bits(0x3e2a_aaab);
        w_f32(mem, this.wrapping_add(0x70), next);
    }

    let mut far = f32::from_bits(0x46ea_6000); // 30000.0
    let app2 = r32(mem, G_APP);
    let replay = r32(mem, r32(mem, app2.wrapping_add(0x730)).wrapping_add(0x40));
    let in_replay = if replay != 0 {
        let st = r32(mem, replay.wrapping_add(0x20)) as i32;
        st != 0 && st < 10
    } else {
        false
    };
    if in_replay {
        let c = r_f32(mem, r32(mem, this.wrapping_add(0x2c)).wrapping_add(0x60));
        if !(c < far) {
            far = c;
        }
    } else {
        let app3 = r32(mem, G_APP);
        let game = r32(mem, app3.wrapping_add(0x730));
        let mode = r32(mem, r32(mem, game.wrapping_add(0x1c)).wrapping_add(0x1c));
        let cfg = r32(mem, this.wrapping_add(0x2c));
        if mode == 1 {
            let c = r_f32(mem, cfg.wrapping_add(0x60));
            if !(c < far) {
                far = c;
            }
        } else if cfg != 0 {
            if (r32(mem, this.wrapping_add(0x298)) as i32) < 2 {
                far = r_f32(mem, cfg.wrapping_add(0x60));
            } else {
                far = r_f32(mem, cfg.wrapping_add(0x64));
            }
        }
    }

    let (fn_1f8, this_1f8) = vslot(mem, gfx, 0x10, 0x1f8);
    host.gfx_vcall_1f8(mem, fn_1f8, this_1f8, 0, 0);

    let mut n_vp = r32(mem, this.wrapping_add(0x298)) as i32;
    w32(mem, gfx.wrapping_add(0x640), u32::from(n_vp < 2));

    let mut max_fade = 0.0_f32;
    let mut i = 0i32;
    while i < n_vp {
        w32(mem, this.wrapping_add(0x290), i as u32);
        let (fn_a0, this_a0) = vslot(mem, gfx, 0x10, 0xa0);
        let vp_ptr = this.wrapping_add(((i as u32) << 7).wrapping_add(0x90));
        host.gfx_vcall_a0(mem, fn_a0, this_a0, vp_ptr);

        let cur_i = r32(mem, this.wrapping_add(0x290));
        let vp2 = this.wrapping_add((cur_i << 7).wrapping_add(0x90));
        let (fn_a8, this_a8) = vslot(mem, gfx, 0x10, 0xa8);
        let f12 = r_f32(mem, vp2.wrapping_add(0x70));
        let f13 = r_f32(mem, vp2.wrapping_add(0x74));
        host.gfx_vcall_a8(mem, fn_a8, this_a8, f12, f13, far);

        let (fn_f0, this_f0) = vslot(mem, gfx, 0x10, 0xf0);
        let cur_i = r32(mem, this.wrapping_add(0x290));
        let cam_mat = this.wrapping_add((cur_i << 7).wrapping_add(0xc0));
        host.gfx_vcall_f0(mem, fn_f0, this_f0, cam_mat);

        let (fn_1e0, this_1e0) = vslot(mem, gfx, 0x10, 0x1e0);
        host.gfx_vcall_1e0(mem, fn_1e0, this_1e0, 0);

        let (fn_1d8, this_1d8) = vslot(mem, gfx, 0x10, 0x1d8);
        let saved = host.gfx_vcall_1d8(mem, fn_1d8, this_1d8);

        let (fn_1d0, this_1d0) = vslot(mem, gfx, 0x10, 0x1d0);
        host.gfx_vcall_1d0(mem, fn_1d0, this_1d0, 3);

        host.game_draw_lists(mem, this);

        let (fn_1d0b, this_1d0b) = vslot(mem, gfx, 0x10, 0x1d0);
        host.gfx_vcall_1d0(mem, fn_1d0b, this_1d0b, saved);

        let (fn_1d8b, this_1d8b) = vslot(mem, gfx, 0x10, 0x1d8);
        let saved2 = host.gfx_vcall_1d8(mem, fn_1d8b, this_1d8b);

        let (fn_1d0c, this_1d0c) = vslot(mem, gfx, 0x10, 0x1d0);
        host.gfx_vcall_1d0(mem, fn_1d0c, this_1d0c, 2);

        let (fn_f0b, this_f0b) = vslot(mem, gfx, 0x10, 0xf0);
        let cur_i = r32(mem, this.wrapping_add(0x290));
        let cam_mat2 = this.wrapping_add((cur_i << 7).wrapping_add(0xc0));
        host.gfx_vcall_f0(mem, fn_f0b, this_f0b, cam_mat2);

        let (fn_2c8, this_2c8) = vslot(mem, gfx, 0x10, 0x2c8);
        host.gfx_vcall_2c8(mem, fn_2c8, this_2c8);

        let (fn_1d0d, this_1d0d) = vslot(mem, gfx, 0x10, 0x1d0);
        host.gfx_vcall_1d0(mem, fn_1d0d, this_1d0d, saved2);

        let cur_i = r32(mem, this.wrapping_add(0x290));
        let fade = r_f32(mem, this.wrapping_add((cur_i << 7).wrapping_add(0x108)));
        if max_fade < fade {
            max_fade = fade;
        }
        i += 1;
        n_vp = r32(mem, this.wrapping_add(0x298)) as i32;
    }

    let hud = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x38));
    if host.overlay_man_is_any_active(mem, hud) != 0 {
        host.render_set_fade(mem, gfx, 0.0_f32);
    } else {
        let clamped = if max_fade < 0.0_f32 {
            0.0_f32
        } else if 1.0_f32 < max_fade {
            1.0_f32
        } else {
            max_fade
        };
        host.render_set_fade(mem, gfx, clamped);
    }

    let vt_2d = r32(mem, gfx.wrapping_add(0x10));
    let this_98 = gfx.wrapping_add(r16(mem, vt_2d.wrapping_add(0x98)) as i32 as u32);
    let slot_98 = vt_2d.wrapping_add(0x98);
    let (fn_w, this_w) = vslot(mem, gfx, 0x10, 0x58);
    let w_f = u32_to_f32_ee(host.gfx_get_width(mem, fn_w, this_w));

    let (fn_h, this_h) = vslot(mem, gfx, 0x10, 0x60);
    let h_f = u32_to_f32_ee(host.gfx_get_height(mem, fn_h, this_h));

    let fn_98 = r32(mem, slot_98.wrapping_add(4));
    host.gfx_vcall_98(mem, fn_98, this_98, 0.0, 0.0, w_f, h_f);

    let (fn_b0, this_b0) = vslot(mem, gfx, 0x10, 0xb0);
    host.gfx_vcall_b0(mem, fn_b0, this_b0, 0.0, 0.0, 640.0, 480.0, 0.0, 1000.0);

    if host.menu_manager_is_active(mem, G_MENU_MANAGER) != 0 {
        host.menu_manager_draw(mem, G_MENU_MANAGER);
    }

    let overlay = r32(mem, this.wrapping_add(0x34));
    if overlay != 0 {
        let (fn_ov, this_ov) = vslot(mem, overlay, 8, 0x18);
        host.overlay_vcall_18(mem, fn_ov, this_ov);
    }

    let (fn_80, this_80) = vslot(mem, gfx, 0x10, 0x80);
    host.gfx_vcall_80(mem, fn_80, this_80);
    w32(mem, gfx.wrapping_add(0x640), 1);
}

#[inline]
fn u32_to_f32_ee(v: u32) -> f32 {
    if (v as i32) >= 0 {
        (v as i32) as f32
    } else {
        let half = ((v >> 1) | (v & 1)) as i32 as f32;
        half + half
    }
}

/// `EffectsLoader_LoadTextures` 0x1caef8
pub fn effects_loader_load_textures(
    mem: &mut dyn SndMem,
    host: &mut dyn GameX3sHost,
    out: u32,
) -> u32 {
    let shp = host.file_load_alloc(mem, G_EFFECTS_SSH_PATH, 0x10);
    let mut dst = out;
    let mut entry = G_EFFECTS_TEX_TABLE;
    for _ in 0..38 {
        let found = host.shape_find_by_name(mem, shp, entry);
        if found == 0 {
            w32(mem, dst, 0);
        } else {
            let flags = r32(mem, entry.wrapping_add(8));
            let gfx = r32(mem, r32(mem, G_APP).wrapping_add(0x724));
            let (fn_150, this_150) = vslot(mem, gfx, 0x10, 0x150);
            let tex = host.gfx_vcall_150(mem, fn_150, this_150, found, entry, flags);
            w32(mem, dst, tex);
        }
        dst = dst.wrapping_add(4);
        entry = entry.wrapping_add(0x0c);
    }
    host.ea_mem_free(mem, shp);
    out
}

/// `ScreenAnim_Delete` 0x1f1128
pub fn screen_anim_delete(
    mem: &mut dyn SndMem,
    host: &mut dyn GameX3sHost,
    this: u32,
    flags: u32,
) {
    let start = this.wrapping_add(0x14);
    if start != 0 {
        let mut cur = this.wrapping_add(0x294);
        if start != cur {
            cur = cur.wrapping_sub(0x20);
            loop {
                host.screen_anim_track_delete(mem, cur, 0);
                if start == cur {
                    break;
                }
                cur = cur.wrapping_sub(0x20);
            }
        }
    }
    if (flags & 1) != 0 {
        host.mem_delete(mem, this);
    }
}

/// `LoadScreen_AddStatBar` 0x1f11c0
#[allow(clippy::too_many_arguments)]
pub fn load_screen_add_stat_bar(
    mem: &mut dyn SndMem,
    this: u32,
    a1: u32,
    a2: u32,
    a3: i32,
    a4: u32,
    a5: u32,
    a6: u32,
) -> u32 {
    let f0 = a3 as f32;
    w32(mem, this.wrapping_add(0x0c), 0);
    let idx = r32(mem, this.wrapping_add(8));
    let slot = this.wrapping_add(idx << 5);
    w32(mem, slot.wrapping_add(0x14), a1);
    w32(mem, slot.wrapping_add(0x18), a2);
    w32(mem, slot.wrapping_add(0x2c), a5);
    w32(mem, slot.wrapping_add(0x20), a6);
    w_f32(mem, slot.wrapping_add(0x24), f0);
    w32(mem, slot.wrapping_add(0x30), a4);
    let cur_max = r32(mem, this.wrapping_add(0x10)) as i32;
    let val = r32(mem, slot.wrapping_add(0x18)) as i32;
    if cur_max < val {
        w32(mem, this.wrapping_add(0x10), val as u32);
    }
    let next = idx.wrapping_add(1);
    w32(mem, this.wrapping_add(8), next);
    next
}

/// `App_SendVu0InitChain` 0x2575b8
pub fn app_send_vu0_init_chain(mem: &mut dyn SndMem, host: &mut dyn GameX3sHost) {
    while (r32(mem, D0_CHCR) & 0x100) != 0 {}
    w32(mem, D0_TADR, G_APP_VU0_CHAIN);
    w32(mem, D0_QWC, 0);
    w32(mem, D0_CHCR, 0x104);
    while (r32(mem, D0_CHCR) & 0x100) != 0 {}
    host.flush_cache(mem, 0);
}

/// `Game_SendVu0InitChain` 0x257630
pub fn game_send_vu0_init_chain(mem: &mut dyn SndMem, host: &mut dyn GameX3sHost) {
    while (r32(mem, D0_CHCR) & 0x100) != 0 {}
    w32(mem, D0_TADR, G_GAME_VU0_CHAIN);
    w32(mem, D0_QWC, 0);
    w32(mem, D0_CHCR, 0x104);
    while (r32(mem, D0_CHCR) & 0x100) != 0 {}
    host.flush_cache(mem, 0);
}

/// `Game_EmptyHook` 0x259028
pub fn game_empty_hook() {}

/// `LoadScreen_InitSpriteTable` 0x1f7f28
pub fn load_screen_init_sprite_table(mem: &mut dyn SndMem, this: u32) {
    for &(off, val) in LOAD_SCREEN_SPRITE_TABLE {
        w32(mem, this.wrapping_add(off), val);
    }
}

/// `Game_InitVenueTable` 0x257dc0
pub fn game_init_venue_table(mem: &mut dyn SndMem, this: u32) {
    for &(off, val) in GAME_VENUE_TABLE {
        w32(mem, this.wrapping_add(off), val);
    }
}

// LOAD_SCREEN_SPRITE_TABLE: 197 words
const LOAD_SCREEN_SPRITE_TABLE: &[(u32, u32)] = &[
    (0x0008, 0xffffffff), (0x000c, 0x43320000), (0x0010, 0x42e40000), (0x0014, 0x3b000000),
    (0x0018, 0x3b000000), (0x001c, 0x3f318000), (0x0020, 0x3ee30000), (0x0024, 0xffffffff),
    (0x0028, 0x431f0000), (0x002c, 0x427c0000), (0x0030, 0x3f418000), (0x0034, 0x3e850000),
    (0x0038, 0x3f608000), (0x003c, 0x3f7f8000), (0x0040, 0xffffffff), (0x0044, 0x42040000),
    (0x0048, 0x41f80000), (0x004c, 0x3cb00000), (0x0050, 0x3f5c8000), (0x0054, 0x3f7c8000),
    (0x0058, 0x3e0e0000), (0x005c, 0xffffffff), (0x0060, 0x42820000), (0x0064, 0x42d60000),
    (0x0068, 0x3f158000), (0x006c, 0x3b000000), (0x0070, 0x3e810000), (0x0074, 0x3f7f8000),
    (0x0078, 0xffffffff), (0x007c, 0x41980000), (0x0080, 0x41a00000), (0x0084, 0x3f1a8000),
    (0x0088, 0x3ef50000), (0x008c, 0x3f0c8000), (0x0090, 0x3f2d8000), (0x0094, 0xffffffff),
    (0x0098, 0x41b80000), (0x009c, 0x41c80000), (0x00a0, 0x3f198000), (0x00a4, 0x3e9b0000),
    (0x00a8, 0x3ec70000), (0x00ac, 0x3f318000), (0x00b0, 0xffffffff), (0x00b4, 0x421c0000),
    (0x00b8, 0x41d80000), (0x00bc, 0x3f218000), (0x00c0, 0x3cd00000), (0x00c4, 0x3e320000),
    (0x00c8, 0x3f3b8000), (0x00cc, 0xffffffff), (0x00d0, 0x41f80000), (0x00d4, 0x41e00000),
    (0x00d8, 0x3f1e8000), (0x00dc, 0x3e620000), (0x00e0, 0x3ead0000), (0x00e4, 0x3f398000),
    (0x00e8, 0xffffffff), (0x00ec, 0x42240000), (0x00f0, 0x41e00000), (0x00f4, 0x3f218000),
    (0x00f8, 0x3ec50000), (0x00fc, 0x3f0a8000), (0x0100, 0x3f3c8000), (0x0104, 0xffffffff),
    (0x0108, 0x42300000), (0x010c, 0x41c80000), (0x0110, 0x3f228000), (0x0114, 0x3f1a8000),
    (0x0118, 0x3f458000), (0x011c, 0x3f3a8000), (0x0120, 0xffffffff), (0x0124, 0x42040000),
    (0x0128, 0x42340000), (0x012c, 0x3f198000), (0x0130, 0x3f518000), (0x0134, 0x3f718000),
    (0x0138, 0x3f458000), (0x013c, 0xffffffff), (0x0140, 0x41d00000), (0x0144, 0x421c0000),
    (0x0148, 0x3f408000), (0x014c, 0x3d380000), (0x0150, 0x3e120000), (0x0154, 0x3f668000),
    (0x0158, 0xffffffff), (0x015c, 0x421c0000), (0x0160, 0x42400000), (0x0164, 0x3f428000),
    (0x0168, 0x3e5a0000), (0x016c, 0x3eb90000), (0x0170, 0x3f718000), (0x0174, 0xffffffff),
    (0x0178, 0x42200000), (0x017c, 0x42480000), (0x0180, 0x3f438000), (0x0184, 0x3ed50000),
    (0x0188, 0x3f118000), (0x018c, 0x3f748000), (0x0190, 0xffffffff), (0x0194, 0x423c0000),
    (0x0198, 0x42440000), (0x019c, 0x3f4b8000), (0x01a0, 0x3f188000), (0x01a4, 0x3f468000),
    (0x01a8, 0x3f7b8000), (0x01ac, 0xffffffff), (0x01b0, 0x42080000), (0x01b4, 0x42300000),
    (0x01b8, 0x3f4d8000), (0x01bc, 0x3f518000), (0x01c0, 0x3f728000), (0x01c4, 0x3f788000),
    (0x01c8, 0xffffffff), (0x01cc, 0x43800000), (0x01d0, 0x431a0000), (0x01d4, 0x3c200000),
    (0x01d8, 0x3bc00000), (0x01dc, 0x3f804000), (0x01e0, 0x3f1b8000), (0x01e4, 0xffffffff),
    (0x01e8, 0x41100000), (0x01ec, 0x41300000), (0x01f0, 0x3f188000), (0x01f4, 0x3f6f8000),
    (0x01f8, 0x3f778000), (0x01fc, 0x3f228000), (0x0200, 0xffffffff), (0x0204, 0x3f800000),
    (0x0208, 0x41300000), (0x020c, 0x3f188000), (0x0210, 0x3f788000), (0x0214, 0x3f788000),
    (0x0218, 0x3f228000), (0x021c, 0xffffffff), (0x0220, 0x40e00000), (0x0224, 0x41300000),
    (0x0228, 0x3f188000), (0x022c, 0x3f798000), (0x0230, 0x3f7f8000), (0x0234, 0x3f228000),
    (0x0238, 0xffffffff), (0x023c, 0x43800000), (0x0240, 0x433a0000), (0x0244, 0x3b000000),
    (0x0248, 0x3b000000), (0x024c, 0x3f7f8000), (0x0250, 0x3f398000), (0x0254, 0xffffffff),
    (0x0258, 0x42180000), (0x025c, 0x42400000), (0x0260, 0x3f088000), (0x0264, 0x3f138000),
    (0x0268, 0x3f388000), (0x026c, 0x3f378000), (0x0270, 0xffffffff), (0x0274, 0x42400000),
    (0x0278, 0x42180000), (0x027c, 0x3f0e8000), (0x0280, 0x3f398000), (0x0284, 0x3f688000),
    (0x0288, 0x3f338000), (0x028c, 0xffffffff), (0x0290, 0x41c00000), (0x0294, 0x41c00000),
    (0x0298, 0x3ee50000), (0x029c, 0x3f618000), (0x02a0, 0x3f788000), (0x02a4, 0x3f098000),
    (0x02a8, 0xffffffff), (0x02ac, 0x41c00000), (0x02b0, 0x41c00000), (0x02b4, 0x3ee50000),
    (0x02b8, 0x3f468000), (0x02bc, 0x3f5d8000), (0x02c0, 0x3f098000), (0x02c4, 0xffffffff),
    (0x02c8, 0x41100000), (0x02cc, 0x41300000), (0x02d0, 0x3f188000), (0x02d4, 0x3f778000),
    (0x02d8, 0x3f6f8000), (0x02dc, 0x3f228000), (0x02e0, 0xffffffff), (0x02e4, 0x3f800000),
    (0x02e8, 0x41300000), (0x02ec, 0x3f188000), (0x02f0, 0x3f788000), (0x02f4, 0x3f788000),
    (0x02f8, 0x3f228000), (0x02fc, 0xffffffff), (0x0300, 0x40e00000), (0x0304, 0x41300000),
    (0x0308, 0x3f188000), (0x030c, 0x3f7f8000), (0x0310, 0x3f798000), (0x0314, 0x3f228000),
    (0x1610, 0x00000000),
];
// GAME_VENUE_TABLE: 481 words
const GAME_VENUE_TABLE: &[(u32, u32)] = &[
    (0x0000, 0x00000000), (0x0004, 0x000000f8), (0x0008, 0x0000007d), (0x000c, 0x00000017),
    (0x0010, 0x3ebd70a4), (0x0014, 0x461c4000), (0x0018, 0x000000f8), (0x001c, 0x00000067),
    (0x0020, 0x0000001c), (0x0024, 0x3ee66666), (0x0028, 0x43190000), (0x002c, 0x00000000),
    (0x0030, 0x4700e800), (0x0034, 0x3fde978d), (0x0038, 0x3f918937), (0x003c, 0x3e1a9fbe),
    (0x0040, 0x3e978d50), (0x0044, 0x3f066666), (0x0048, 0x00000034), (0x004c, 0x00000073),
    (0x0050, 0x000000c3), (0x0054, 0x00000000), (0x0058, 0x41200000), (0x005c, 0x461c4000),
    (0x0060, 0x46ea6000), (0x0064, 0x469c4000), (0x0068, 0x00000001), (0x006c, 0x46d7654c),
    (0x0070, 0x00000003), (0x0074, 0x4684d000), (0x0078, 0x00000002), (0x007c, 0x00000000),
    (0x0080, 0x3ed07608), (0x0084, 0x00000000), (0x0088, 0x00000000), (0x008c, 0x00000000),
    (0x0090, 0x3ffed917), (0x0094, 0x00000000), (0x0098, 0x00000038), (0x009c, 0x00000030),
    (0x00a0, 0x000000ff), (0x00a4, 0x3e136203), (0x00a8, 0x4632c192), (0x00ac, 0x00000041),
    (0x00b0, 0x0000004e), (0x00b4, 0x000000fe), (0x00b8, 0x3eef0548), (0x00bc, 0x427ddd00),
    (0x00c0, 0x41504269), (0x00c4, 0x471cc69e), (0x00c8, 0x40409f62), (0x00cc, 0x3f113675),
    (0x00d0, 0x3d3c5f49), (0x00d4, 0x3e84c032), (0x00d8, 0x3f519d45), (0x00dc, 0x00000007),
    (0x00e0, 0x00000000), (0x00e4, 0x00000026), (0x00e8, 0x3f800000), (0x00ec, 0x41203331),
    (0x00f0, 0x469c4000), (0x00f4, 0x46e29245), (0x00f8, 0x468cac2a), (0x00fc, 0x00000001),
    (0x0100, 0x46cb20db), (0x0104, 0x00000003), (0x0108, 0x466a6e31), (0x010c, 0x00000003),
    (0x0110, 0x00000000), (0x0114, 0x3edb4757), (0x0118, 0x00000000), (0x011c, 0x00000000),
    (0x0120, 0x3eb096bc), (0x0124, 0x3fda3786), (0x0128, 0x00000001), (0x012c, 0x000000eb),
    (0x0130, 0x00000061), (0x0134, 0x000000ff), (0x0138, 0x3e2f0a14), (0x013c, 0x4553edeb),
    (0x0140, 0x00000074), (0x0144, 0x00000053), (0x0148, 0x000000ff), (0x014c, 0x3ebbad7a),
    (0x0150, 0x42c88585), (0x0154, 0x4101f701), (0x0158, 0x46d3e337), (0x015c, 0x3fde978d),
    (0x0160, 0x3f918937), (0x0164, 0x3e1a9fbe), (0x0168, 0x3e978d50), (0x016c, 0x3f066666),
    (0x0170, 0x00000030), (0x0174, 0x00000026), (0x0178, 0x00000082), (0x017c, 0x00000000),
    (0x0180, 0x41200000), (0x0184, 0x461c4000), (0x0188, 0x46ea6000), (0x018c, 0x469c461c),
    (0x0190, 0x00000001), (0x0194, 0x46d2f276), (0x0198, 0x00000003), (0x019c, 0x4684d000),
    (0x01a0, 0x00000003), (0x01a4, 0x00000000), (0x01a8, 0x3f800000), (0x01ac, 0x3ec46738),
    (0x01b0, 0x3e753f7d), (0x01b4, 0x3ec3fe5d), (0x01b8, 0x3ffed917), (0x01bc, 0x00000001),
    (0x01c0, 0x000000f8), (0x01c4, 0x0000007d), (0x01c8, 0x00000017), (0x01cc, 0x3f349864),
    (0x01d0, 0x460cf957), (0x01d4, 0x00000099), (0x01d8, 0x0000006e), (0x01dc, 0x0000000a),
    (0x01e0, 0x3f38aa38), (0x01e4, 0x41c89dcb), (0x01e8, 0x401f3093), (0x01ec, 0x46f50688),
    (0x01f0, 0x3fde978d), (0x01f4, 0x3f918937), (0x01f8, 0x3e1a9fbe), (0x01fc, 0x3e978d50),
    (0x0200, 0x3f066666), (0x0204, 0x0000002f), (0x0208, 0x00000027), (0x020c, 0x0000007e),
    (0x0210, 0x00000000), (0x0214, 0x41200000), (0x0218, 0x461c4000), (0x021c, 0x46cb5d26),
    (0x0220, 0x468cf645), (0x0224, 0x00000001), (0x0228, 0x46b3cb53), (0x022c, 0x00000003),
    (0x0230, 0x466b3a62), (0x0234, 0x00000003), (0x0238, 0x00000000), (0x023c, 0x3f800000),
    (0x0240, 0x3eebc6a8), (0x0244, 0x3ea432ca), (0x0248, 0x3e8ecbfb), (0x024c, 0x3ffed917),
    (0x0250, 0x00000000), (0x0254, 0x00000031), (0x0258, 0x00000038), (0x025c, 0x0000006a),
    (0x0260, 0x3ebd70a4), (0x0264, 0x461c4000), (0x0268, 0x000000f8), (0x026c, 0x00000067),
    (0x0270, 0x0000001c), (0x0274, 0x3ee66666), (0x0278, 0x43190000), (0x027c, 0x00000000),
    (0x0280, 0x4700e800), (0x0284, 0x3ff11da2), (0x0288, 0x3ecf1168), (0x028c, 0x3c545db0),
    (0x0290, 0x3e5a86e3), (0x0294, 0x3ea3f7aa), (0x0298, 0x00000031), (0x029c, 0x00000038),
    (0x02a0, 0x0000006a), (0x02a4, 0x3e80067d), (0x02a8, 0x41200000), (0x02ac, 0x461c4000),
    (0x02b0, 0x46deb4d0), (0x02b4, 0x4684e828), (0x02b8, 0x00000001), (0x02bc, 0x46bf8d66),
    (0x02c0, 0x00000003), (0x02c4, 0x4633baa9), (0x02c8, 0x00000003), (0x02cc, 0x00000001),
    (0x02d0, 0x3f800000), (0x02d4, 0x3e8c63f1), (0x02d8, 0x3eb0ff97), (0x02dc, 0x3ec3fe5d),
    (0x02e0, 0x3ffed917), (0x02e4, 0x00000001), (0x02e8, 0x000000ff), (0x02ec, 0x00000000),
    (0x02f0, 0x00000000), (0x02f4, 0x3e6f384f), (0x02f8, 0x45d29d39), (0x02fc, 0x0000008c),
    (0x0300, 0x0000009b), (0x0304, 0x000000aa), (0x0308, 0x3ee9afb6), (0x030c, 0x42a77ffb),
    (0x0310, 0x414a1ee2), (0x0314, 0x46f7cbc8), (0x0318, 0x3fde978d), (0x031c, 0x3f923b8b),
    (0x0320, 0x3e3da608), (0x0324, 0x3e05b675), (0x0328, 0x3edab85c), (0x032c, 0x00000003),
    (0x0330, 0x00000008), (0x0334, 0x000000bc), (0x0338, 0x00000000), (0x033c, 0x41200000),
    (0x0340, 0x461c4000), (0x0344, 0x46883b86), (0x0348, 0x466a6257), (0x034c, 0x00000001),
    (0x0350, 0x4663396b), (0x0354, 0x00000003), (0x0358, 0x463b8133), (0x035c, 0x00000003),
    (0x0360, 0x00000000), (0x0364, 0x3f2c25a8), (0x0368, 0x3e0068dc), (0x036c, 0x3e5fa440),
    (0x0370, 0x3e943958), (0x0374, 0x3ffed917), (0x0378, 0x00000001), (0x037c, 0x00000082),
    (0x0380, 0x0000009b), (0x0384, 0x00000017), (0x0388, 0x3ebd70a4), (0x038c, 0x461c4000),
    (0x0390, 0x000000e1), (0x0394, 0x0000006e), (0x0398, 0x0000001c), (0x039c, 0x3f0d1ad5),
    (0x03a0, 0x42dc5336), (0x03a4, 0x3d3851ec), (0x03a8, 0x46b4fe23), (0x03ac, 0x3fde978d),
    (0x03b0, 0x3f918937), (0x03b4, 0x3e1a9fbe), (0x03b8, 0x3e978d50), (0x03bc, 0x3f066666),
    (0x03c0, 0x00000000), (0x03c4, 0x00000000), (0x03c8, 0x00000000), (0x03cc, 0x00000000),
    (0x03d0, 0x41200000), (0x03d4, 0x461c4000), (0x03d8, 0x47418c85), (0x03dc, 0x469c43ad),
    (0x03e0, 0x00000001), (0x03e4, 0x472c3639), (0x03e8, 0x00000003), (0x03ec, 0x4684d000),
    (0x03f0, 0x00000003), (0x03f4, 0x00000001), (0x03f8, 0x3f800000), (0x03fc, 0x3e538ef3),
    (0x0400, 0x3e526e98), (0x0404, 0x3eb295ea), (0x0408, 0x3ffed917), (0x040c, 0x00000000),
    (0x0410, 0x000000c1), (0x0414, 0x0000007b), (0x0418, 0x00000017), (0x041c, 0x3f78ceaa),
    (0x0420, 0x46cdb5be), (0x0424, 0x00000062), (0x0428, 0x00000067), (0x042c, 0x00000033),
    (0x0430, 0x3fb511c9), (0x0434, 0x00000000), (0x0438, 0x42ad1cf4), (0x043c, 0x471d0531),
    (0x0440, 0x3fde978d), (0x0444, 0x3f918937), (0x0448, 0x3e1a9fbe), (0x044c, 0x3e978d50),
    (0x0450, 0x3f066666), (0x0454, 0x00000036), (0x0458, 0x00000077), (0x045c, 0x000000c4),
    (0x0460, 0x00000000), (0x0464, 0x41200000), (0x0468, 0x461c4000), (0x046c, 0x471c4000),
    (0x0470, 0x46a414e8), (0x0474, 0x00000001), (0x0478, 0x470cd641), (0x047c, 0x00000003),
    (0x0480, 0x468d6223), (0x0484, 0x00000003), (0x0488, 0x00000000), (0x048c, 0x3f800000),
    (0x0490, 0x3efe9e1b), (0x0494, 0x3ed39c0f), (0x0498, 0x3ec96bba), (0x049c, 0x3ffed917),
    (0x04a0, 0x00000000), (0x04a4, 0x00000000), (0x04a8, 0x0000000d), (0x04ac, 0x00000035),
    (0x04b0, 0x3ebd70a4), (0x04b4, 0x4672693f), (0x04b8, 0x00000015), (0x04bc, 0x00000021),
    (0x04c0, 0x0000003b), (0x04c4, 0x3eae1720), (0x04c8, 0x4386b955), (0x04cc, 0x00000000),
    (0x04d0, 0x4643c168), (0x04d4, 0x3fde978d), (0x04d8, 0x3f918937), (0x04dc, 0x3e1a9fbe),
    (0x04e0, 0x3e978d50), (0x04e4, 0x3f066666), (0x04e8, 0x00000006), (0x04ec, 0x00000016),
    (0x04f0, 0x00000062), (0x04f4, 0x00000000), (0x04f8, 0x41200000), (0x04fc, 0x461c4000),
    (0x0500, 0x46ea6000), (0x0504, 0x469c4bbd), (0x0508, 0x00000001), (0x050c, 0x46d327e7),
    (0x0510, 0x00000003), (0x0514, 0x4684d000), (0x0518, 0x00000003), (0x051c, 0x00000000),
    (0x0520, 0x00000000), (0x0524, 0x3f800000), (0x0528, 0x3f800000), (0x052c, 0x3f800000),
    (0x0530, 0x3ffed917), (0x0534, 0x00000000), (0x0538, 0x000000f8), (0x053c, 0x0000007d),
    (0x0540, 0x00000017), (0x0544, 0x3ebd70a4), (0x0548, 0x461c4000), (0x054c, 0x000000f8),
    (0x0550, 0x00000067), (0x0554, 0x0000001c), (0x0558, 0x3ee66666), (0x055c, 0x43190000),
    (0x0560, 0x00000000), (0x0564, 0x4700e800), (0x0568, 0x3fde978d), (0x056c, 0x3f918937),
    (0x0570, 0x3e1a9fbe), (0x0574, 0x3e978d50), (0x0578, 0x3f066666), (0x057c, 0x00000000),
    (0x0580, 0x00000000), (0x0584, 0x00000000), (0x0588, 0x00000000), (0x058c, 0x41200000),
    (0x0590, 0x461c4000), (0x0594, 0x46ea6000), (0x0598, 0x469c4000), (0x059c, 0x00000001),
    (0x05a0, 0x46dac000), (0x05a4, 0x00000003), (0x05a8, 0x4684d000), (0x05ac, 0x00000002),
    (0x05b0, 0x00000000), (0x05b4, 0x00000000), (0x05b8, 0x3f800000), (0x05bc, 0x3f800000),
    (0x05c0, 0x3f800000), (0x05c4, 0x3ffed917), (0x05c8, 0x00000000), (0x05cc, 0x000000f8),
    (0x05d0, 0x0000007d), (0x05d4, 0x00000017), (0x05d8, 0x3ebd70a4), (0x05dc, 0x461c4000),
    (0x05e0, 0x000000f8), (0x05e4, 0x00000067), (0x05e8, 0x0000001c), (0x05ec, 0x3ee66666),
    (0x05f0, 0x43190000), (0x05f4, 0x00000000), (0x05f8, 0x4700e800), (0x05fc, 0x3fde978d),
    (0x0600, 0x3f918937), (0x0604, 0x3e1a9fbe), (0x0608, 0x3e978d50), (0x060c, 0x3f066666),
    (0x0610, 0x00000000), (0x0614, 0x00000000), (0x0618, 0x00000010), (0x061c, 0x00000000),
    (0x0620, 0x41200000), (0x0624, 0x461c4000), (0x0628, 0x471c4000), (0x062c, 0x46ea6000),
    (0x0630, 0x00000001), (0x0634, 0x471089f5), (0x0638, 0x00000003), (0x063c, 0x46d2c508),
    (0x0640, 0x00000003), (0x0644, 0x00000000), (0x0648, 0x3f800000), (0x064c, 0x3e346dc6),
    (0x0650, 0x3ea12d77), (0x0654, 0x3eba36e3), (0x0658, 0x3ffed917), (0x065c, 0x00000000),
    (0x0660, 0x00000000), (0x0664, 0x0000000d), (0x0668, 0x00000035), (0x066c, 0x3ebd70a4),
    (0x0670, 0x4672693f), (0x0674, 0x00000015), (0x0678, 0x00000021), (0x067c, 0x0000003b),
    (0x0680, 0x3eae1720), (0x0684, 0x4386b955), (0x0688, 0x00000000), (0x068c, 0x4643c168),
    (0x0690, 0x3fde978d), (0x0694, 0x3f918937), (0x0698, 0x3e1a9fbe), (0x069c, 0x3e978d50),
    (0x06a0, 0x3f066666), (0x06a4, 0x000000a5), (0x06a8, 0x000000c9), (0x06ac, 0x000000ec),
    (0x06b0, 0x00000000), (0x06b4, 0x41200000), (0x06b8, 0x461c4000), (0x06bc, 0x46ea6000),
    (0x06c0, 0x469c4bbd), (0x06c4, 0x00000001), (0x06c8, 0x46d327e7), (0x06cc, 0x00000003),
    (0x06d0, 0x4684d000), (0x06d4, 0x00000003), (0x06d8, 0x00000000), (0x06dc, 0x3f50f9c8),
    (0x06e0, 0x3ed43958), (0x06e4, 0x3ec49ba6), (0x06e8, 0x3eadd2f2), (0x06ec, 0x3ffed917),
    (0x06f0, 0x00000000), (0x06f4, 0x000000f8), (0x06f8, 0x0000007d), (0x06fc, 0x00000017),
    (0x0700, 0x3ebd70a4), (0x0704, 0x461c4000), (0x0708, 0x000000f8), (0x070c, 0x00000067),
    (0x0710, 0x0000001c), (0x0714, 0x3ee66666), (0x0718, 0x43190000), (0x071c, 0x00000000),
    (0x0720, 0x4700e800), (0x0724, 0x3fde978d), (0x0728, 0x3f918937), (0x072c, 0x3e1a9fbe),
    (0x0730, 0x3e978d50), (0x0734, 0x3f066666), (0x0738, 0x00000000), (0x073c, 0x00000000),
    (0x0740, 0x00000000), (0x0744, 0x00000000), (0x0748, 0x41200000), (0x074c, 0x461c4000),
    (0x0750, 0x46ea6000), (0x0754, 0x469c4000), (0x0758, 0x00000001), (0x075c, 0x46dac000),
    (0x0760, 0x00000003), (0x0764, 0x4684d000), (0x0768, 0x00000002), (0x076c, 0x00000000),
    (0x0770, 0x00000000), (0x0774, 0x3f800000), (0x0778, 0x3f800000), (0x077c, 0x3f800000),
    (0x0780, 0x3ffed917),
];
