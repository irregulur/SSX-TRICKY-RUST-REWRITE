//! The rider's air tick on the course as the game runs it (board row E8a4): `AirMotion_Update` 0x108378 itself
//! ([`crate::air_motion::update`], checked bit for bit in the function runner, row E8a3), its callees handed to
//! [`AirGlue`] over the rider. The rider's own fields are in metres and the port's axes; the game's function runs on
//! an [`AirRider`] in cm and z up, copied in before and out after, and synced around every callee that runs the
//! rider's own code (the landing, the wipe-out, the rail capture, the objects).

use super::{control_tick, ground_tick, wrap, Rider, RiderSpeech};
use crate::air_motion::{AirEnv, AirRider, Ray};
use crate::collide::CollisionWorld;
use crate::course_ground::CourseGround;
use crate::ground_motion::CrashRecord;
use crate::orient::{self, Orient};
use crate::probe::{self, cross, dot, scale, sub, Hit};
use crate::rails::Rails;
use crate::surface::SURFACE_TABLE;
use glam::Vec3;

type V4 = [f32; 4];

/// What `AirMotion_Update` calls, run on the rider.
struct AirGlue<'a> {
    s: &'a mut Rider,
    world: &'a CollisionWorld,
    course: &'a CourseGround,
    rails: &'a Rails,
    /// the board's frame before the step (rider+0x4aa0): its forward and up for the bind-pose body
    frame: [V4; 4],
    /// the attitude the rider had when the tick began (written back only when the game's function turned it)
    orient0: Orient,
    /// the landing branch was taken (`0x123f00` called): a crash is a landing's, kind 0
    landing: bool,
    /// the landing was clean (`Landing_ChooseState` ran)
    landed: bool,
    /// the layer-0 clip's type and flag 4 as `Landing_CheckAngles` read them, for `Landing_ChooseState`
    clip: (i64, bool),
    /// why the rider went down (the app's text)
    cause: &'static str,
    /// the collision body `Boarder_InstanceCollisions` left, for the wall ray
    body: Option<crate::collbody::CollBody>,
    /// STANDIN: Megaplex's tube glass steers the rider without crashing (row E9): the crash the wall ray called for
    /// is a glance instead
    tube: bool,
}

impl AirGlue<'_> {
    /// The game's rider into ours (before running the rider's own code).
    fn sync_in(&mut self, r: &AirRider) {
        let s = &mut *self.s;
        s.pos = ground_tick::port_dir(r.pos) * 0.01;
        s.vel = ground_tick::port_dir(r.vel) * 0.01;
        s.normal = ground_tick::port_dir(r.normal);
        s.spin = r.spin;
        s.flip = r.flip;
        s.surface = r.surface.min(19) as u8;
        s.air_surface_ticks = r.surface_ticks;
        s.land_fall = r.fall;
        if r.orient != self.orient0 {
            s.att = Some((r.orient, s.yaw));
            self.orient0 = r.orient;
        }
    }

    /// Ours into the game's (after the rider's own code ran).
    fn sync_out(&mut self, r: &mut AirRider) {
        let s = &*self.s;
        r.pos = ground_tick::to_game(s.pos, 100.0, 1.0);
        r.vel = ground_tick::to_game(s.vel, 100.0, 0.0);
        r.normal = ground_tick::game_dir(s.normal);
        r.spin = s.spin;
        r.flip = s.flip;
        r.orient = attitude(s);
        self.orient0 = r.orient;
    }
}

/// The rider's attitude (rider+0x170): the kept one, or one placed along the yaw.
fn attitude(s: &Rider) -> Orient {
    match s.att {
        Some((o, _)) => o,
        None => orient::placed_attitude(super::placed_heading(s.yaw), None),
    }
}

impl AirEnv for AirGlue<'_> {
    fn predict_tick(&mut self, r: &mut AirRider) {
        let s = &mut *self.s;
        s.predict.tick();
        if s.predict.t_land > 0.0 {
            s.land_time = s.predict.t;
        }
        // +0x57f0; held to the surface table's 20 rows (a word past them would index past it)
        let w = s.predict.word as i32;
        r.slope_kind = if w == -1 { -1 } else { (w as u32).min(19) as i32 };
    }

    fn down_ray(&mut self, _r: &mut AirRider, from: V4, to: V4) -> Ray {
        let (world, s) = (self.world, &mut *self.s);
        let mut q = crate::worldline::WorldLine::new(0.5, from, to, 1);
        let (t, h) = self.course.ray_cast(&mut q, world.showoff, Some(&mut s.last_hit), &|i| world.course_skips(i));
        match h.filter(|_| 0.0 <= t) {
            Some(h) => Ray { frac: t, point: h.pos, normal: h.normal, word: h.surface as u32 },
            None => Ray { frac: -1.0, ..Ray::default() },
        }
    }

    fn probe_ground(&mut self, r: &mut AirRider) -> bool {
        let (world, s) = (self.world, &mut *self.s);
        let plane = sub(r.orient.fwd, scale(r.normal, dot(r.orient.fwd, r.normal)));
        let plane_len = dot(plane, plane).sqrt();
        let plane = if plane_len > 1e-6 { scale(plane, 1.0 / plane_len) } else { r.orient.fwd };
        let side = if dot(s.air_side, s.air_side) > 1e-6 { s.air_side } else { cross(r.normal, plane) };
        let mut pr = probe::Rider {
            pos: r.pos,
            fwd: r.orient.fwd,
            normal: r.normal,
            ground: r.ground,
            plane_fwd: plane,
            side,
            x244: s.lean[0],
            stat60: s.stats.scale,
            height: r.height,
            surface: r.surface,
            surface_ticks: r.surface_ticks as u32,
            ..Default::default()
        };
        let (from, to) = probe::line(&pr);
        let mut q = crate::worldline::WorldLine::new(0.5, from, to, 2);
        let (t, h) = self.course.ray_cast(&mut q, world.showoff, Some(&mut s.last_hit), &|i| world.course_skips(i));
        let hit = h.filter(|_| t >= 0.0).map(|h| Hit { kind: h.kind, point: h.pos, normal: h.normal, surface: h.surface as u32 });
        let found = probe::probe(&mut pr, hit);
        // what `Boarder_ProbeGround` 0x128ae8 writes on the rider, found or not
        r.normal = pr.normal;
        r.ground = pr.ground;
        r.height = pr.height;
        r.surface = pr.surface.min(19);
        r.surface_ticks = pr.surface_ticks as i32;
        s.hit_kind = pr.kind;
        s.air_side = pr.side;
        found
    }

    fn predict_landed(&mut self, r: &mut AirRider) {
        self.landing = true;
        let s = &mut *self.s;
        s.predict.t_land = 0.0;
        s.land_time = 0.0;
        s.grounded = true;
        s.height = r.height * 0.01;
        s.pos = ground_tick::port_dir(r.pos) * 0.01;
    }

    /// `AirMotion_SetFallScale` 0x1049a0: the normal landing's crouch from the speed into the snow
    fn set_fall_scale(&mut self, _r: &mut AirRider, vn: f32) {
        self.s.land_normal_ctl.crouch = (vn * -0.000_450_000_02).clamp(0.25, 1.0);
    }

    /// `cPlayer::vf12` 0x153350 → `Rumble_Add` 0x150be8
    fn virtual_6c(&mut self, _r: &mut AirRider, x: f32) {
        self.s.rumble_add(x);
    }

    fn clip_type_layer1(&mut self, _r: &mut AirRider) -> u32 {
        self.s.anim.as_ref().map_or(0, |a| a.clip_type(1))
    }

    fn blend_out_all(&mut self, _r: &mut AirRider) {
        if let Some(a) = &self.s.anim {
            a.blend_out_all();
        }
    }

    /// `Landing_CheckAngles` 0x12ba78: its early outs (an uber or grab clip short of its safe point, surface 0, 6 or
    /// 10), then `Boarder_SetState`(1) (`SpinControl_Exit` 0x1029d0 folds the spin and flip left into the attitude),
    /// then the angles ([`crate::landing::check_angles`]); an unclean landing returns 0 too.
    fn check_angles(&mut self, r: &mut AirRider) -> Option<(f32, f32)> {
        self.sync_in(r);
        let s = &mut *self.s;
        let clip = if let Some(a) = &s.anim {
            (a.clip_type(0) as i64, a.test_flag(4, 0))
        } else if s.trick_ctl.clip_type != 8 {
            (s.trick_ctl.clip_type as i64, s.trick_ctl.flag(4))
        } else if !s.grab_safe() {
            // STANDIN (without AnimHost): a grab short of its safe point as a clip of type 0xe
            (0xe, false)
        } else {
            (0, false)
        };
        self.clip = clip;
        // the tube's glass counts as snow (row E9)
        let surface = if s.tube_class != u8::MAX && matches!(r.surface, 6 | 10) { 1 } else { r.surface };
        if matches!(clip.0, 0xe..=0x10) && !clip.1 {
            self.cause = "grab";
            return None;
        }
        if matches!(surface, 0 | 6 | 10) {
            self.cause = "surface";
            return None;
        }
        s.fold_spin_into_att();
        let o = attitude(s);
        let st = crate::landing::LandingState {
            clip_type: clip.0,
            clip_flag4: clip.1,
            surface,
            board: o.fwd,
            vel: r.vel,
            up: o.up,
            stability: s.stats.bytes[8],
        };
        let l = crate::landing::check_angles(&st, r.normal);
        if let Some(l) = &l {
            s.air_side = l.side;
        }
        self.sync_out(r);
        match l.filter(|l| l.ok) {
            Some(l) => Some((l.pitch, l.roll)),
            None => {
                self.cause = "landing angle";
                None
            }
        }
    }

    /// `cPlayer::vf11` 0x1532c0: `cBoarder::EmitBrakeSpray` 0x11a798 and `Rumble_Impact` 0x150a80
    fn crash_virtual(&mut self, _r: &mut AirRider, point: V4, vel: V4, normal: V4) {
        if !self.landing && self.s.tube_class != u8::MAX {
            self.tube = true;
            return;
        }
        let s = &mut *self.s;
        s.crash_spray = Some((ground_tick::port_dir(point) * 0.01, ground_tick::port_dir(vel) * 0.01, ground_tick::port_dir(normal)));
        s.rumble_impact(vel, normal);
    }

    /// `Boarder_Wipeout` 0x11d830 (unscored: `Score_Crash` follows)
    fn wipeout(&mut self, r: &mut AirRider, rec: &CrashRecord) {
        if self.tube {
            // the glance: the part into the glass off the velocity
            r.vel = sub(r.vel, scale(rec.normal, rec.along));
            return;
        }
        self.sync_in(r);
        let s = &mut *self.s;
        let n = ground_tick::port_dir(rec.normal);
        if self.landing {
            s.crash_kind = 0;
        } else {
            self.cause = "air wall";
            if s.wall_hit.is_none_or(|w| w.1 < s.vel.length()) {
                s.wall_hit = Some((s.pos, s.vel.length()));
            }
            s.crash_kind = if n.dot(Vec3::new(s.yaw.cos(), 0.0, -s.yaw.sin())) > 0.0 { 2 } else { 3 };
        }
        s.crash_at = Some((ground_tick::port_dir(rec.pos) * 0.01, n));
        s.cause = self.cause;
        s.fall();
        self.sync_out(r);
    }

    fn score_crash(&mut self, _r: &mut AirRider) -> f32 {
        if self.tube {
            return 0.0;
        }
        let (m, calls) = self.s.sc.crash(false);
        self.s.show(&calls);
        m
    }

    fn add_meter(&mut self, _r: &mut AirRider, amount: f32) {
        if !self.tube {
            self.s.add_meter(amount);
        }
    }

    /// `Landing_ChooseState` 0x109308: the landing clip and state, the grab's reset, the alpine board's half turn
    fn choose_state(&mut self, r: &mut AirRider, a1: f32, a2: f32, vn: f32) {
        use std::f32::consts::PI;
        self.sync_in(r);
        self.landed = true;
        let clip_type = self.clip.0;
        let s = &mut *self.s;
        if s.spin_used {
            s.spin_timer = 0.0;
            s.spin_used = false;
        }
        s.release_grab();
        let stance = s.data.goofy as u32;
        let c = crate::landing::choose_state(
            &crate::landing::ChooseState { clip_type, class: s.stats.kind as u32, switch: (s.switch != s.data.goofy) as u32, stance },
            a1,
            a2,
            vn,
        );
        s.set_motion(2);
        if let Some((new_sw, _turn_rad)) = c.turned {
            // the alpine board landing backwards: a half turn about the board's up, the layers turned, switch toggled
            let o = attitude(s);
            let (sn, co) = crate::math::sin_cos(PI * 0.5);
            let mut o2 = o;
            o2.q = orient::quat_multiply([co, sn * o.up[0], sn * o.up[1], sn * o.up[2]], o.q);
            orient::update_orientation(&mut o2);
            s.yaw = wrap(s.yaw + PI);
            s.att = Some((o2, s.yaw));
            // `set_switch` turns the clip layers by π and sets the facing (rider+0x46e0)
            s.set_switch((new_sw != 0) != s.data.goofy);
        }
        // (not alpine: no turn here, `Landing_ChooseState` plays the backward clip; the first ground tick reverts the
        // board, state 4 `ChangeFakieControl_Enter` 0x103eb8, row G20c3f)
        // the app's landing kind (its sounds): STANDIN, the game has none
        let deg25 = 25f32.to_radians();
        s.land_kind = if deg25 < a2.abs() { 3 } else if deg25 < a1.abs() && a1.abs() < PI - deg25 { 1 } else { 0 };
        s.hard_land = if c.state == 0xb { super::wipeout::clip_frames(c.clip as u16, s.stats.kind as u8) / 30.0 } else { 0.0 };
        if let Some(a) = &s.anim {
            a.reset_trick_clips();
            a.play_clip(c.clip, 0, 5, &mut crate::rand::rand_game);
        }
        if c.grab_reset {
            s.rec.crouch = [1.0, 0.0, 1.0];
            s.rec.brake = [0.0; 3];
            s.rec.steer = [0.0; 3];
            s.crouch_v = 1.0;
            s.brake_v = 0.0;
            s.steer = 0.0;
        }
        s.set_control(c.state);
        self.sync_out(r);
    }

    /// `Score_LandTrick` 0x1569b0
    fn land_trick(&mut self, r: &mut AirRider, switch: bool, steep: bool) -> f32 {
        let (share, calls) = self.s.sc.land_trick(0, switch as u32, steep as u32);
        self.s.show(&calls);
        r.tricks = self.s.sc.x88;
        share
    }

    /// `cPlayer::vf15` 0x153608: the replay pin's value (player+0x87c, only while a replay records: the app has no
    /// replays, row E11o); `cBoarder::vf15` 0x122d88 for the others
    fn virtual_84(&mut self, _r: &mut AirRider, _x: f32) {}

    fn start_celebrate(&mut self, _r: &mut AirRider, amount: f32) {
        self.s.start_celebrate(amount);
    }

    fn is_tricky(&mut self, _r: &mut AirRider) -> bool {
        self.s.tricky()
    }

    fn speech_air_time(&mut self, _r: &mut AirRider) {
        self.s.speech.push(RiderSpeech::AirTime);
    }

    fn spawn_landing_puffs(&mut self, _r: &mut AirRider, vn: f32) {
        self.s.land_puffs_vn = Some(vn);
    }

    /// `Sfx_UpdateAir` 0x217d50 (`sndqueue::update_air`): the crowd's cheer and the landing's sound, run by the app's
    /// audio (`racespeech.rs`) with the landing's score, the rider's +0x798 and its surface's sound group
    /// (`Sfx_SurfaceSoundType` 0x20f908, read here as the original reads it at the call)
    fn sfx_update_air(&mut self, r: &mut AirRider, score: f32) {
        let s = &mut *self.s;
        let sound = crate::sfxcalc::surface_sound_type(s.motion, s.rail_word, r.surface as u32);
        s.speech.push(RiderSpeech::AirLanded { score, fall: r.fall, sound });
    }

    /// `cPlayer::vf18` 0x1535b0 → `ReplayPin_End` 0x193448 (replays only); `cBoarder::vf18` 0x122d70 is empty
    fn virtual_9c(&mut self, _r: &mut AirRider) {}

    fn rail_try_capture(&mut self, r: &mut AirRider) {
        self.sync_in(r);
        self.s.try_rail_capture(self.course, self.rails);
        self.sync_out(r);
    }

    fn instance_collisions(&mut self, r: &mut AirRider) {
        self.sync_in(r);
        self.body = Some(ground_tick::air_instance_collisions(self.s, self.world, self.course));
        self.sync_out(r);
    }

    /// `cWorldBoarder`(rider+0x470, 0) through `World_RayCast` 0x25aff8 with the body's mask 0xcf
    fn wall_ray(&mut self, _r: &mut AirRider) -> Ray {
        let s = &*self.s;
        let frame = self.frame;
        let mut body = self.body.take().or_else(|| s.anim.as_ref().and_then(|a| a.pose_snapshot()).map(|p| p.coll_body)).unwrap_or_else(|| {
            let f0 = s.board_frame();
            ground_tick::bind_body_at(f0[3], frame[1], frame[2], s.stats.scale)
        });
        body.x24 = 0xcf;
        let world = self.world;
        let mut q = crate::worldboarder::WorldBoarder::new(&body, 0);
        let (t, h) = self.course.ray_cast(&mut q, world.showoff, None, &|i| world.course_skips(i));
        match h.filter(|_| 0.0 < t) {
            Some(h) => Ray { frac: t, point: h.pos, normal: h.normal, word: h.surface as u32 },
            None => Ray { frac: -1.0, ..Ray::default() },
        }
    }

    /// `Boarder_Translate` 0x1267a0: the collision body moved with the rider
    fn translate(&mut self, _r: &mut AirRider, by: V4) {
        if let Some(a) = &self.s.anim {
            a.translate_coll_body(by);
        }
    }

    fn wall_done(&mut self, _r: &mut AirRider) {
        self.tube = false;
    }
}

impl Rider {
    /// `AirMotion_Update` 0x108378 on the course: the game's own function ([`crate::air_motion::update`]) with the
    /// board's frame before the step (`frame`, rider+0x4aa0) and the pivot bone `bone`.
    pub(super) fn air_motion_course(&mut self, world: &CollisionWorld, course: &CourseGround, rails: &Rails, frame: [V4; 4], bone: [f32; 3], dt: f32) {
        let orient0 = attitude(self);
        let mut r = AirRider {
            timescale: dt * 60.0,
            pos: ground_tick::to_game(self.pos, 100.0, 1.0),
            vel: ground_tick::to_game(self.vel, 100.0, 0.0),
            orient: orient0,
            spin: self.spin,
            flip: self.flip,
            slope_kind: -1,
            surface: self.surface as u32,
            surface_ticks: self.air_surface_ticks,
            frame,
            bone,
            normal: ground_tick::game_dir(self.normal),
            height: self.height * 100.0,
            ground: ground_tick::to_game(self.pos, 100.0, 1.0),
            fall: self.land_fall,
            switch: self.switch as u32,
            stance: self.data.goofy as u32,
            tricks: self.sc.x88,
            x28: self.celebrate_idx,
            stats74: self.level.min(9),
            mask: 0xffff_ffff,
        };
        let mut g = AirGlue { s: self, world, course, rails, frame, orient0, landing: false, landed: false, clip: (0, false), cause: "", body: None, tube: false };
        crate::air_motion::update(&mut r, &SURFACE_TABLE, &mut g);
        g.sync_in(&r);
        let landed = g.landed;
        self.celebrate_idx = r.x28;
        if landed {
            self.multiplier = 1;
            self.from_rail = false;
            self.clear_air();
        }
    }

    /// `Rail_TryCapture` 0x125cb8 (`ground_tick::rail_try_capture`, called from both `AirMotion_Update` 0x108378 at
    /// 0x1089f0 and `GroundMotion_Update` 0x10a0d8, row G1d) on the course's rails; a capture puts the rider on the
    /// matching rail at `cap.point`.
    pub(super) fn try_rail_capture(&mut self, course: &CourseGround, rails: &Rails) {
        if self.crashed > 0.0 || self.rail.is_some() || self.rail_cooldown > 0.0 {
            return;
        }
        let f = self.board_bone_frame();
        let ci = ground_tick::CaptureIn { vel: ground_tick::to_game(self.vel, 100.0, 0.0), board_pos: f[3], frame: [f[0], f[1], f[2]], blend: self.rail_blend };
        let gated = self.capture_gated();
        let anim = self.anim.clone();
        let cap = {
            let rw = course.rails.lock().unwrap_or_else(|e| e.into_inner());
            let mut clip_type = || match &anim {
                Some(a) => a.clip_type(0),
                None => if gated { 0xe } else { 0 },
            };
            let mut clip_flag4 = || match &anim {
                Some(a) => a.test_flag(4, 0),
                None => false,
            };
            ground_tick::rail_try_capture(&rw, &ci, &mut clip_type, &mut clip_flag4)
        };
        let Some(cap) = cap else { return };
        let hit_pos = ground_tick::to_port(cap.point, 0.01);
        let Some((ri, d, _)) = rails.nearest(hit_pos, 1.5).or_else(|| rails.nearest(self.pos, super::RAIL_REACH)) else { return };
        let (rp, tan) = rails.0[ri].at(d);
        self.vel = ground_tick::port_dir(cap.vel) * 0.01;
        let along = self.vel.dot(tan);
        let travel = tan * if along < 0.0 { -1.0 } else { 1.0 };
        let tw = wrap(f32::atan2(-travel.x, -travel.z) - self.facing());
        self.pos = rp;
        self.grounded = false;
        self.rail = Some((ri, d, along));
        self.set_motion(3);
        self.rail_grid = true;
        self.charge = 0.0;
        self.rail_kind = cap.kind;
        self.rail_word = cap.word;
        self.rail_lean = 0.0;
        self.land(Some(self.rail_kind));
        self.set_control(control_tick::RAIL);
        self.rail_twist = tw;
        self.rail_goal = (tw / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
        self.rail_goal0 = self.rail_goal;
        self.rail_committed = self.rail_goal;
        self.rail_held = true;
        self.rail_side_signed = 0.0;
        // the stance word stays as it was: `Rail_TryCapture` 0x125cb8 writes no rider+0x1b4
        self.rail_entry = along.abs();
        self.rail_spun = 0.0;
        self.rail_side = 0.0;
        self.rail_off = 0.0;
        self.rail_time = 0.0;
        self.rail_halves = 0;
    }
}
