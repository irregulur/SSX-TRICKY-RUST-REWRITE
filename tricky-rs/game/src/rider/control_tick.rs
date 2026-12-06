//! The ground, landing, air, rail and wipe-out control states as the game runs them (board rows G1i1, G1i2a, G1i2b):
//! - Ground & landing (`rider+0x428`): cruise 3 (`CruiseControl_Update` 0x102fc8), prewind 0xe (`PrewindState_Update`
//!   0x1050e8), jump 10 (`JumpControl_Update` 0x1046b0), normal landing 0xc (`LandNormalControl_Update` 0x104e68) and
//!   hard landing 0xb (`LandHardControl_Update` 0x104800).
//! - Air: natural air 0xd (`NaturalAirControl_Update` 0x1000e0) and spin 0x10 (`SpinState_Update` 0x100908 +
//!   `SpinState_UpdateTrickClips` 0x1272e8).
//! - Rail: rail slide 0xf (`RailSlideControl_Enter` 0x106dc8 / `RailSlideControl_Update` 0x1073e0 /
//!   `RailSlideControl_Exit` 0x1075f0), handing off to prewind 0xe and jump 10 for rail hops.
//! - Wipe-out & get-up: 0x13 (`WipeOutControl`, inline reset check in `Boarder_UpdateControl` 0x11c9a0) and 0x14
//!   (`GetUpState_Update` 0x108198).
//! Each runs on the pad word `cPlayer::GetControls` 0x151250 packs for it, after the tick's motion (`cBoarder::vf7`
//! 0x117198's order). They set targets; the now/rate/target records (brake +0x1fc, crouch +0x208, steer +0x214, the
//! wind-ups +0x220 and +0x22c) move toward them before the next tick's motion, by their rate × 1/60.

use super::{ground_tick, uber_grab, Input, Rider, RiderSpeech, RIDERS};
use crate::boarder::{self, Fields, Prewind, PrewindCall, SteerState};
use crate::control::{self, ControlEnv};
use crate::controls::{get_controls, ControlsIn, Mapper};
use crate::finish;
use crate::ps2f::F;
use crate::rail_control::{self, RailCall, RailControl, RailRider};

/// The game's 1/60 s (0x3c888889): what the records move by their rate each tick (`cBoarder::vf7`)
#[cfg(test)]
const DT: f32 = f32::from_bits(0x3c88_8889);

/// A now / rate / target record
pub type Rec = [f32; 3];

/// The records the ground and air states set (the steer in the game's sign: the port's is the other way)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Records {
    /// +0x1fc brake, +0x208 crouch, +0x214 steer, +0x220 the spin wind-up, +0x22c the flip wind-up
    pub brake: Rec,
    pub crouch: Rec,
    pub steer: Rec,
    pub spin: Rec,
    pub flip: Rec,
}

/// The control states (rider+0x428)
pub const SCRIPTED: u32 = 1;
/// knocked off balance (`cBumpControl`, `BumpControl_Update` 0x1041b0): entered by `Boarder_Stumble` 0x124dd0
pub const BUMP: u32 = 2;
pub const CRUISE: u32 = 3;
/// the revert (`cChangeFakieControl`): the ground tick turns the board round when it slides backward
pub const CHANGE_FAKIE: u32 = 4;
/// riding on after the revert (`cFakieCruiseControl`, its update inline in `Boarder_UpdateControl` 0x11c9a0)
pub const FAKIE_CRUISE: u32 = 5;
/// the start gate after the launch: `cGate2BaseControl` (`Gate2BaseControl_Update` 0x105dc0)
pub const GATE2BASE: u32 = 7;
/// in the start gate through the countdown: `cGateAnticipateControl` (`GateAnticipateControl_Update` 0x105f58)
pub const GATE_ANTICIPATE: u32 = 8;
/// pushing out of the start gate after GO: `cGateLaunchControl` (`GateLaunchControl_Update` 0x1062b0)
pub const GATE_LAUNCH: u32 = 9;
/// the start with no gate (`Boarder_SetStartState` 0x11a7d0 with a zero flag): `cSitAndWaitControl`
/// (`SitAndWaitControl_Update` 0x105bc0), sitting until the race's state 4
pub const SIT_AND_WAIT: u32 = 0x11;
/// getting up from sitting at the start: `cGetupFromSitControl` (`GetupFromSitControl_Update` 0x105c60)
pub const GETUP_FROM_SIT: u32 = 0x12;
pub const JUMP: u32 = 10;
pub const LAND_HARD: u32 = 0xb;
pub const LAND_NORMAL: u32 = 0xc;
pub const NATURAL_AIR: u32 = 0xd;
pub const PREWIND: u32 = 0xe;
pub const RAIL: u32 = 0xf;
pub const SPIN: u32 = 0x10;
pub const WIPEOUT: u32 = 0x13;
pub const GET_UP: u32 = 0x14;
pub const RESET: u32 = 0x16;

/// Hosted trick-clip controller for `SpinState_UpdateTrickClips` 0x1272e8 and `AnimClip_Advance` 0x15a030 marker
/// flags (`+0x74` past, `+0x75` crossed this tick) on `TRICK_SLOTS[ch][board]` (0x333098).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrickClips {
    /// `rider+0x1e4`: active trick slot (`0x1a` = none)
    pub trick_id: u32,
    /// `rider+0x1e8`: stage (`0` grab, `1` tweak, `3` wait-rise, `4` uber)
    pub stage: u32,
    /// `rider+0x1ec`: ticks held at marker 2
    pub hold_ticks: u32,
    /// current layer-0 trick clip id (`0x300` = none)
    pub clip: u32,
    /// current layer-0 clip category (`0xe` grab, `0xf` tweak, `0x10` uber, `8` none)
    pub clip_type: u32,
    /// index `0..15` into `TRICK_SLOTS[ch][board]` / `RiderData::rows`
    pub row: Option<usize>,
    /// current frame (30 fps)
    pub frame: f32,
    /// controller clip speed (`0.78212035 + tricks * 0.8057834 / 255.0` for grab/tweak, `1.0` for uber)
    pub speed: f32,
    /// hold frame (`m2`) while grab/tweak is held; `None` once `AnimCtl_StopClipsInCategory` releases it or for uber
    pub stop: Option<f32>,
    /// markers `[m1, m2, m3, m4]` from the `.afl` clip header (`+0xc..+0x14`, `0xffff` = unused; `AnimClip_Advance` 0x15a030)
    pub markers: [u16; 4],
    /// clip length in frames
    pub len: f32,
    /// `+0x74`: bit `k-1` set while frame is past marker `k` (`AnimCtl_TestClipFlag` 0x15ffb8)
    pub past: u8,
    /// `+0x75`: bit `k-1` set when marker `k` was crossed this tick (`AnimCtl_TestClipBit` 0x160008)
    pub crossed: u8,
    /// whether the active uber has crossed marker 1 and incremented `ubers_done`
    pub uber_scored: bool,
}

impl Default for TrickClips {
    fn default() -> Self {
        Self {
            trick_id: 0x1a,
            stage: 0,
            hold_ticks: 0,
            clip: 0x300,
            clip_type: 8,
            row: None,
            frame: 0.0,
            speed: 1.0,
            stop: None,
            markers: [tricky_data::afl::MARKER_UNUSED; 4],
            len: 0.0,
            past: 0,
            crossed: 0,
            uber_scored: false,
        }
    }
}

impl TrickClips {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// `AnimCtl_TestClipFlag` 0x15ffb8(flag, 0)
    pub fn flag(&self, n: u32) -> bool {
        self.clip != 0x300 && (self.past as u32 >> (n.wrapping_sub(1) & 31)) & 1 != 0
    }

    /// `AnimCtl_TestClipBit` 0x160008(flag, 0)
    pub fn bit(&self, n: u32) -> bool {
        self.clip != 0x300 && (self.crossed as u32 >> (n.wrapping_sub(1) & 31)) & 1 != 0
    }

    /// `Landing_CheckAngles` 0x12ba78 / `Rail_TryCapture` 0x125cb8 clip gate: types `0xe..=0x10` without flag 4.
    pub fn is_unsafe(&self) -> bool {
        matches!(self.clip_type, 0xe..=0x10) && !self.flag(4)
    }

    /// `AnimClip_Advance` 0x15a030 on the active trick clip (`dt` in seconds).
    pub fn advance(&mut self, dt: f32) {
        self.past = 0;
        self.crossed = 0;
        if self.clip == 0x300 {
            return;
        }
        let step = dt * self.speed * 30.0;
        let old = self.frame;
        let new = old + step;
        let lo = old.min(new);
        let hi = old.max(new);
        for (k, &mk) in self.markers.iter().enumerate() {
            if mk == tricky_data::afl::MARKER_UNUSED {
                continue;
            }
            let f = mk as f32;
            if f < hi {
                self.past |= 1 << k;
                if lo <= f {
                    self.crossed |= 1 << k;
                }
            }
        }
        let mut at = new;
        if let Some(stop) = self.stop {
            if stop < at {
                at = stop;
            }
        }
        let last = (self.len - 1.0).max(0.0);
        if last < at {
            if self.stop.is_none() && last <= old {
                self.clip = 0x300;
                self.clip_type = 8;
                self.row = None;
                self.frame = 0.0;
                self.past = 0;
                self.crossed = 0;
                self.uber_scored = false;
                return;
            }
            at = last;
        }
        self.frame = at;
    }

    /// `AnimCtl_GetClipDuration` 0x15fec8: `len / (speed * 30.0)`
    fn clip_duration(&self) -> f32 {
        if self.clip == 0x300 || self.speed <= 0.0 {
            0.0
        } else {
            self.len / (self.speed * 30.0)
        }
    }

    /// Begin a grab (`0xe`), tweak (`0xf`), or uber (`0x10`) clip on layer 0.
    pub(super) fn begin(&mut self, clip: u32, clip_type: u32, row: usize, speed: f32, markers: [u16; 4], len: f32, hold_m2: bool) {
        self.clip = clip;
        self.clip_type = clip_type;
        self.row = Some(row);
        self.frame = 0.0;
        self.speed = speed;
        self.stop = if hold_m2 && markers[1] != tricky_data::afl::MARKER_UNUSED {
            Some(markers[1] as f32)
        } else {
            None
        };
        self.markers = markers;
        self.len = len;
        self.past = 0;
        self.crossed = 0;
        self.uber_scored = false;
    }
}

/// The game's calls the states make, on the port's rider fields
struct Env<'a> {
    /// the meter (+0x1c) and the boost level (+0x130)
    meter: &'a mut f32,
    boost_level: &'a mut f32,
    tricky: bool,
    speech: &'a mut Vec<RiderSpeech>,
    /// layer-0 clip id answered to `LandHardControl_Update` 0x104800 (`0x1ff` when done, else `0x23e`) without AnimHost
    clip_id: i32,
    /// live animation controller when attached (row G5d2)
    anim: Option<&'a crate::animhost::RiderAnim>,
    /// `Boarder_SetState`'s new state, `Jump_ApplyImpulse` asked
    state: Option<u32>,
    jumped: bool,
    /// `Boarder_RequestReset` asked, with the state's store of +0x304
    reset: Option<u32>,
    /// the race's state (gApp+0x730 → +0x1c → +0x1c; 4 racing), from [`Rider::race_state`]
    race_state: i32,
    /// `Boarder_SetMotion`'s new motion
    motion: Option<u32>,
    /// `Boarder_RotateAboutAxis` 0x128a60's angles about the board's up, in order
    turn: f32,
    /// the rider's fields the gestures read and write
    gest: Gesture,
}

/// What the gestures (`Boarder_PlayCelebrate`, `_PlayDisappointed`, `_UpdateLeanAnim`, `_PlayTakeoffClip`,
/// `CruiseControl_RandomFlourish`) read and write of the rider besides the state's fields
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Gesture {
    /// the tick now and the celebration / disappointment ticks (+0x2c, +0x30, −1 none) with the celebration's amount
    tick: i32,
    celebrate: i32,
    celebrate_amt: f32,
    disappointed: i32,
    /// the stance word rider+0x1b4 and the rail kind rider+0x1dc (the take-off clip's row)
    stance: u32,
    row: u32,
    /// the race around the rider (the look back and the taunt)
    seat: super::RaceSeat,
    /// the speech they ask for
    celebrated: Option<f32>,
    disappointed_line: bool,
    taunted: Option<u32>,
}

/// The brake, crouch and steer of a state's rider as `finish`'s helpers take them
fn fin(r: &control::Rider, boost_level: f32) -> finish::Rider {
    finish::Rider {
        brake: r.brake,
        brake_rate: r.brake_rate,
        brake_target: r.brake_target,
        crouch: r.crouch,
        crouch_rate: r.crouch_rate,
        crouch_target: r.crouch_target,
        steer: r.steer,
        steer_rate: r.steer_rate,
        steer_target: r.steer_target,
        boost_level,
        control: r.control,
        class: r.class,
        surface: r.surface,
        vel: r.vel,
        ..Default::default()
    }
}

fn unfin(f: &finish::Rider, r: &mut control::Rider) {
    (r.brake, r.brake_rate, r.brake_target) = (f.brake, f.brake_rate, f.brake_target);
    (r.crouch, r.crouch_rate, r.crouch_target) = (f.crouch, f.crouch_rate, f.crouch_target);
    (r.steer, r.steer_rate, r.steer_target) = (f.steer, f.steer_rate, f.steer_target);
}

impl ControlEnv for Env<'_> {
    fn clip(&mut self, layer: u32) -> i32 {
        match self.anim {
            Some(a) => a.clip(layer) as i32,
            None => self.clip_id,
        }
    }
    fn clip_type(&mut self, layer: u32) -> i32 {
        match self.anim {
            Some(a) => a.clip_type(layer) as i32,
            None => 0,
        }
    }
    fn clip_at_end(&mut self, layer: u32) -> bool {
        match self.anim {
            Some(a) => a.at_end(layer),
            None => true,
        }
    }
    fn layer_phase(&mut self, layer: u32) -> f32 {
        match self.anim {
            Some(a) => a.layer_phase(layer),
            None => 0.0,
        }
    }
    fn play_clip(&mut self, _r: &mut control::Rider, clip: i32) {
        if let Some(a) = self.anim {
            if clip >= 0 {
                a.play_clip(clip as u32, 0, 5, &mut crate::rand::rand_game);
            }
        }
    }
    fn set_state(&mut self, _r: &mut control::Rider, s: u32) {
        self.state = Some(s);
    }
    fn set_motion(&mut self, _r: &mut control::Rider, m: u32) {
        self.motion = Some(m);
    }
    /// `Boarder_SetSteerTarget` 0x126948
    fn set_steer_target(&mut self, r: &mut control::Rider, v: f32) {
        let s = SteerState { boost_level: *self.boost_level, class: r.class, vel: r.vel, steer: r.steer, surface: r.surface };
        (r.steer_target, r.steer_rate) = boarder::set_steer_target(v, &s);
    }
    /// `Boarder_SetCrouchTarget` 0x126c00
    fn set_crouch_target(&mut self, r: &mut control::Rider, v: f32) {
        let mut f = Fields { x1fc: r.brake, crouch: r.crouch, crouch_rate: r.crouch_rate, crouch_target: r.crouch_target, ..Default::default() };
        boarder::set_crouch_target(v, &mut f);
        (r.crouch_rate, r.crouch_target) = (f.crouch_rate, f.crouch_target);
    }
    /// `Boarder_SetBrakeCrouchInput` 0x126b38
    fn set_brake_crouch_input(&mut self, r: &mut control::Rider, brake: f32, crouch: f32) {
        let mut f = fin(r, *self.boost_level);
        finish::set_brake_crouch_input(brake, crouch, &mut f);
        unfin(&f, r);
    }
    /// `Boarder_SetBrakeTarget` 0x126c78
    fn set_brake_target(&mut self, r: &mut control::Rider, v: f32) {
        let mut f = fin(r, *self.boost_level);
        finish::set_brake_target(v, &mut f);
        unfin(&f, r);
    }
    /// `Boarder_UpdateBoost` 0x11d038 on the meter and the boost level (the flame's fields, +0x250.., not kept: the
    /// flame is not drawn from them yet)
    fn update_boost(&mut self, _r: &mut control::Rider, a: u32, b: u32) {
        let mut f = Fields { meter: *self.meter, boost_level: *self.boost_level, ..Default::default() };
        // the boost sounds play: the app has no replay (row E1b2g7d3b4e), as the game's test with no replay object
        for c in boarder::update_boost(a != 0, b != 0, true, self.tricky, &mut f) {
            if c == boarder::Call::BoostEmpty {
                self.speech.push(RiderSpeech::BoostEmpty);
            }
        }
        (*self.meter, *self.boost_level) = (f.meter, f.boost_level);
    }
    /// `Boarder_UpdateLeanAnim` 0x127918
    fn update_lean_anim(&mut self, _r: &mut control::Rider, a: f32, b: f32) {
        if let Some(an) = self.anim {
            an.update_lean_anim(a, b, self.gest.stance, &mut crate::rand::rand_game);
        }
    }
    /// `Boarder_RotateAboutAxis` 0x128a60 about the board's up: the port turns its heading after the update
    /// ([`Rider::turn_about_up`])
    fn rotate_about_axis(&mut self, _r: &mut control::Rider, angle: f32) {
        self.turn += angle;
    }
    /// `Boarder_RequestReset` 0x118f10 (the reset button, or off the course): the rider resets after the state's
    /// update ([`Rider::request_reset`]), with the +0x304 the state stored
    fn request_reset(&mut self, r: &mut control::Rider) {
        self.reset = Some(r.reset_flag);
    }
    fn jump_impulse(&mut self, _r: &mut control::Rider, _min: f32) {
        self.jumped = true;
    }
    /// `Takeoff_SetSpinRates` 0x126e30 enters the spin state (its rates are set at the take-off, `Rider::spin_enter_game`)
    fn takeoff_spin_rates(&mut self, _r: &mut control::Rider) {
        self.state = Some(SPIN);
    }
    /// `Boarder_PlayCelebrate` 0x128150: a celebration started (+0x2c) with layer 1 playing a clip of type 8: within
    /// 360 ticks clip 0x214 under the mask of the pivot part's layers +3, +6, +10, +12, +4, +9, +11, +5, +7, +8, +2 and
    /// `Speech_Celebrate` 0x235298(the amount +0x34); then none (−1)
    fn play_celebrate(&mut self, _r: &mut control::Rider) {
        let g = &mut self.gest;
        if g.celebrate < 0 {
            return;
        }
        let Some(a) = self.anim else { return };
        if a.clip_type(1) != 8 {
            return;
        }
        if g.tick.wrapping_sub(g.celebrate) < 0x168 {
            a.play_clip_masked(0x214, &[3, 6, 10, 12, 4, 9, 11, 5, 7, 8, 2], &mut crate::rand::rand_game);
            g.celebrated = Some(g.celebrate_amt);
        }
        g.celebrate = -1;
    }
    /// `Boarder_PlayDisappointed` 0x127e80: a disappointment started (+0x30), layer 1 playing a clip of type 8 and
    /// layer 0 0x1ff or 0x2ef: within 360 ticks clip 0x215 under the same mask as the celebration; then, unless in the
    /// finish state (6), `Speech_Disappointed` 0x235468; then none (−1)
    fn play_disappointed(&mut self, r: &mut control::Rider) {
        let g = &mut self.gest;
        if g.disappointed < 0 {
            return;
        }
        let Some(a) = self.anim else { return };
        if a.clip_type(1) != 8 || !matches!(a.clip(0), 0x1ff | 0x2ef) {
            return;
        }
        if g.tick.wrapping_sub(g.disappointed) < 0x168 {
            a.play_clip_masked(0x215, &[3, 6, 10, 12, 4, 9, 11, 5, 7, 8, 2], &mut crate::rand::rand_game);
        }
        if r.control != 6 {
            g.disappointed_line = true;
        }
        g.disappointed = -1;
    }
    /// `Boarder_PlayWindUpMasked` 0x127d08
    fn play_wind_up(&mut self, _r: &mut control::Rider) {
        if let Some(a) = self.anim {
            a.play_wind_up_masked(&mut crate::rand::rand_game);
        }
    }
    /// `Boarder_PlayTakeoffClip` 0x127298 (row rider+0x1dc)
    fn play_takeoff(&mut self, _r: &mut control::Rider) {
        if let Some(a) = self.anim {
            a.play_takeoff_clip(self.gest.row, &mut crate::rand::rand_game);
        }
    }
    /// `Ride_AITauntCheck` 0x103660 (`taunt::ai_taunt`, checked): layer 1 riding (type 8), the race's place (+0x460)
    /// and pair records (+0x40 + 0x20 × k), the grudge (+0x118, +0x120, +0x124), the heading (+0x1b0) and the
    /// stance word (+0x1b4); the mask and clip on the animation, `Speech_OnAITaunt` asked
    fn ai_taunt_check(&mut self, r: &mut control::Rider, timer: &mut f32) {
        let seat = self.gest.seat;
        let a = self.anim;
        let n = seat.riders.min(seat.pairs.len());
        let tr = crate::taunt::TauntRider {
            riding: a.is_some_and(|a| a.clip_type(1) == 8),
            me: seat.me,
            passed: seat.grudge.on != 0,
            rival: seat.grudge.target as usize,
            stage: seat.grudge.level,
            pairs: seat.pairs[..n].to_vec(),
            heading: r.heading,
            switch: r.stance != 0,
            layer: a.and_then(|a| a.pivot_layer()),
            count: n,
        };
        let mut calls = Vec::new();
        crate::taunt::ai_taunt(timer, &tr, &mut crate::rand::rand_game, &mut calls);
        for c in calls {
            match c {
                crate::taunt::GestureCall::Taunt(k) => self.gest.taunted = Some(k as u32),
                crate::taunt::GestureCall::Mask(m) => {
                    if let Some(a) = a {
                        a.set_bone_mask(m);
                    }
                }
                crate::taunt::GestureCall::Clip(clip) => {
                    if let Some(a) = a {
                        a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                    }
                }
                crate::taunt::GestureCall::MaskOff => {
                    if let Some(a) = a {
                        a.set_bone_mask(0xffff_ffff);
                    }
                }
            }
        }
    }
    /// `CruiseControl_RandomFlourish` 0x103b88 (`taunt::flourish`, checked): the lean (+0x214, +0x218: the steer
    /// record's now and rate), the crouch (+0x208), layer 1 riding (type 8)
    fn random_flourish(&mut self, r: &mut control::Rider) {
        let Some(a) = self.anim else { return };
        let fr = crate::taunt::FlourishRider { riding: a.clip_type(1) == 8, lean: r.steer, lean_rate: r.steer_rate, crouch: r.crouch, layer: a.pivot_layer() };
        let mut calls = Vec::new();
        crate::taunt::flourish(&fr, &mut crate::rand::rand_game, &mut calls);
        for c in calls {
            match c {
                crate::taunt::GestureCall::Mask(m) => a.set_bone_mask(m),
                crate::taunt::GestureCall::Clip(clip) => {
                    a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                }
                crate::taunt::GestureCall::MaskOff => a.set_bone_mask(0xffff_ffff),
                crate::taunt::GestureCall::Taunt(_) => {}
            }
        }
    }
    // STANDIN: the rider's virtual +0x7c(1) (not ported)
    fn stop(&mut self, _r: &mut control::Rider) {}
    /// the race's riders (gApp+0x730 → +0x1c → +0x88), from [`Rider::seat`]
    fn race_riders(&mut self) -> i32 {
        self.gest.seat.riders as i32
    }
    fn race_state(&mut self) -> i32 {
        self.race_state
    }
    /// `CamScript_Start` 0x175de0 on the rider's camera ("RaceStarted2" from `SitAndWaitControl_Update` 0x105bc0):
    /// the game passes 0 as its third argument (0x105c14), and with 0 the call returns at once (0x175df4 `beqz a2`).
    /// Nothing to do (row E11n).
    fn cam_start(&mut self, _index: i32, _script: &str) {}
    fn run_control(&mut self, _r: &mut control::Rider, _control: u32) {}
}

impl Rider {
    /// The records' "now" from the port's values (a tick of the port's own code may have changed them)
    pub(super) fn records_from_port(&mut self) {
        self.rec.brake[0] = self.brake_v;
        self.rec.crouch[0] = self.crouch_v;
        self.rec.steer[0] = -self.steer;
        self.rec.spin[0] = self.wind;
        self.rec.flip[0] = self.wind_flip;
    }

    /// The port's values from the records
    pub(super) fn port_from_records(&mut self) {
        self.brake_v = self.rec.brake[0];
        self.crouch_v = self.rec.crouch[0];
        self.steer = -self.rec.steer[0];
        self.wind = self.rec.spin[0];
        self.wind_flip = self.rec.flip[0];
    }

    /// `cBoarder::vf7` 0x117198 before the motion, on the snow: each record moves its rate × 1/60 toward its target
    /// (`boarder_tick::ease`). Runtime ticks run this inside `boarder_tick::boarder_tick` (`rider/vf7.rs`).
    #[cfg(test)]
    pub(super) fn ease_records(&mut self) {
        self.records_from_port();
        for r in [&mut self.rec.brake, &mut self.rec.crouch, &mut self.rec.steer, &mut self.rec.spin, &mut self.rec.flip] {
            r[0] = crate::boarder_tick::ease(r[0], r[2], r[1] * DT);
        }
        self.port_from_records();
    }

    /// `Boarder_SetState` 0x11f608 for the ground, landing, air, rail and wipe-out states, with their enters/exits:
    /// - `RailSlideControl_Exit` 0x1075f0 (when leaving 0xf): clears boost (`Boarder_UpdateBoost(0, 0)`) and finishes
    ///   any queued quarter-turn clip (`RailSlideControl_PlayQueuedClip` 0x107628).
    /// - `BumpControl_Enter` 0x104190, `CruiseControl_Enter` 0x102fb0, `PrewindControl_Enter` 0x105070,
    ///   `NaturalAirControl_Enter` 0x1000b8, `RailSlideControl_Enter` 0x106dc8 and the snow states' exits: through
    ///   `states::run_routine` ([`Rider::run_state_routine`], rows G20c3h & G20c3j).
    /// - `SpinControl_Enter` 0x100598: enters `spin_enter_game` if no spin state is active yet.
    /// - `WipeOutControl_Enter` 0x108110: no record mutation.
    pub fn set_control(&mut self, s: u32) {
        if s == self.ctl {
            return;
        }
        let old = self.ctl;
        self.ground_exit(s);
        if self.ctl == SPIN {
            // `SpinControl_Exit` 0x1029d0: fold remaining spin/flip into `att` and keep pivot bone put.
            self.fold_spin_into_att();
        }
        if self.ctl == RAIL {
            // `RailSlideControl_Exit` 0x1075f0
            self.boost_lvl = 0.0;
            self.boosting = false;
            // then its tail call `RailSlideControl_PlayQueuedClip` 0x107628 (0x10761c): the queued clip played, the
            // rail kind and stance it leaves (nothing with none queued; `Boarder_OnClipQueued` 0x106dc0 is empty)
            if self.rail_ctl.queued != 0 {
                let mut rr = self.rail_rider();
                let mut calls = Vec::new();
                rail_control::play_queued_clip(&mut self.rail_ctl, &mut rr, &mut calls);
                self.from_rail_rider(&rr);
                for c in calls {
                    if let (RailCall::PlayClip(clip), Some(a)) = (c, &self.anim) {
                        a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                    }
                }
            }
            self.rail_turn_t = 0.0;
        }
        if self.ctl == GET_UP {
            // `WipeOutRecoverControl_Exit` 0x108280: `Boarder_StartDisappointed`(1)
            self.start_disappointed();
        }
        if self.ctl == GATE_ANTICIPATE {
            // `GateAnticipateControl_Exit` 0x106140: the launch speed (rider+0x1c8) from the last rock
            let mut g = self.gate_rider();
            crate::gate::anticipate_exit(&self.gate_rock_st, &mut g);
            self.from_gate_rider(&g);
        }
        self.ctl = s;
        match s {
            GATE_ANTICIPATE => crate::gate::anticipate_enter(&mut self.gate_rock_st),
            GATE_LAUNCH => {
                let mut g = self.gate_rider();
                crate::gate::launch_enter(&mut g);
                self.from_gate_rider(&g);
            }
            LAND_NORMAL => self.land_normal_enter(),
            // `Gate2BaseControl_Enter` 0x105d80: for a player's rider (+0x38 ≥ 0) `CamScript_Start` 0x175de0 on its
            // camera with "RaceStarted" (0x360630) and 0 (0x105da0), which returns at once: nothing to do (row E11n)
            GATE2BASE => {}
            // `BumpControl_Enter` 0x104190, `CruiseControl_Enter` 0x102fb0, `PrewindControl_Enter` 0x105070 through
            // `states::run_routine` (checked)
            BUMP | CRUISE | PREWIND => self.run_state_routine(s, true, old),
            // `NaturalAirControl_Enter` 0x1000b8 (the brake record's rate 4, target 0; the state's +8 the steer)
            NATURAL_AIR => {
                self.records_from_port();
                self.run_state_routine(s, true, old);
                self.spin_st = None;
            }
            RAIL => {
                self.records_from_port();
                self.rail_ctl = RailControl::default();
                self.rail_turn_t = 0.0;
                self.run_state_routine(s, true, old);
            }
            SPIN => {
                if self.spin_st.is_none() {
                    self.spin_enter_game();
                }
            }
            _ => {}
        }
    }

    /// `Boarder_ExitControlState` 0x11c840 for the snow's states (bump 2, cruise 3, change fakie 4, fakie cruise 5,
    /// land hard 0xb, land normal 0xc, prewind 0xe), `new` the state being entered. The rider's virtual +0x9c
    /// (`cBoarder::vf18` 0x122d70) the land states' exits call is empty.
    fn ground_exit(&mut self, new: u32) {
        if matches!(self.ctl, BUMP | CRUISE | CHANGE_FAKIE | FAKIE_CRUISE | LAND_HARD | LAND_NORMAL | PREWIND) {
            self.run_state_routine(self.ctl, false, new);
        }
    }

    /// State `s`'s exit (`enter` false; `a1` the state being entered) or enter (`a1` the state left) routine
    /// (`states::control_exit` / `control_enter`) through `states::run_routine` (checked) on the rider's fields it
    /// touches: the brake and crouch records (+0x1fc..+0x210), the steer record's rate and target (+0x218, +0x21c), the
    /// side lean record (+0x268..+0x270, `vf7.eases[4]`), the rail kind (+0x1dc) and the state's object; and its
    /// calls: the boost off (`Boarder_UpdateBoost`(0, 0)), `AnimCtl_BlendOutAll`, `AnimCtl_PlayClip`. For the states
    /// whose routines touch nothing else (2, 3, 4 and 5's exits, 0xb, 0xc's exit, 0xd's enter, 0xe).
    fn run_state_routine(&mut self, s: u32, enter: bool, a1: u32) {
        let f = if enter { crate::states::control_enter(s) } else { crate::states::control_exit(s) };
        let Some(f) = f else { return };
        let [b, c, st] = [self.rec.brake, self.rec.crouch, self.rec.steer];
        let stance = self.stance();
        let (x46d4, x46e0) = match &self.anim {
            Some(a) => (a.stance(), a.facing()),
            None => (stance, crate::gate::stance_facing(stance)),
        };
        let orient = match self.att {
            Some((o, _)) => o,
            None => crate::orient::placed_attitude(super::placed_heading(self.yaw), None),
        };
        let mut sr = crate::states::StateRider {
            orient,
            stance,
            x1f4: self.vf7.eases[0][1],
            x1f8: self.vf7.eases[0][2],
            x1fc: [b[0], b[1], b[2], c[0], c[1], c[2]],
            steer: st[0],
            x218: st[1],
            x21c: st[2],
            x268: self.vf7.eases[4],
            x27c: self.vf7.x27c,
            x280: self.vf7.x280,
            x46d4,
            x46e0,
            kind: self.rail_kind,
            class: self.stats.kind as u32,
            state: self.ctl,
            stats40: self.data.goofy as u32,
            ..Default::default()
        };
        let mut o = match s {
            BUMP => crate::states::StateObj { w8: self.bump.turn.to_bits(), wc: self.bump.done.to_bits(), w10: 0 },
            CRUISE => crate::states::StateObj { w8: self.cruise.look.to_bits(), wc: self.cruise.taunt.to_bits(), w10: self.cruise.braking },
            LAND_NORMAL => crate::states::StateObj { w8: self.land_normal_ctl.crouch.to_bits(), ..Default::default() },
            NATURAL_AIR => crate::states::StateObj { w8: self.natural_air_ctl.steer.to_bits(), ..Default::default() },
            PREWIND => crate::states::StateObj { w8: self.prewind_started, ..Default::default() },
            _ => crate::states::StateObj::default(),
        };
        let calls = crate::states::run_routine(f.addr, &mut sr, &mut o, a1).unwrap_or_default();
        self.vf7.eases[0][1..].copy_from_slice(&[sr.x1f4, sr.x1f8]);
        self.rec.brake = [sr.x1fc[0], sr.x1fc[1], sr.x1fc[2]];
        self.rec.crouch = [sr.x1fc[3], sr.x1fc[4], sr.x1fc[5]];
        self.rec.steer[1..].copy_from_slice(&[sr.x218, sr.x21c]);
        self.vf7.eases[4] = sr.x268;
        self.vf7.x27c = sr.x27c;
        self.vf7.x280 = sr.x280;
        self.rail_kind = sr.kind;
        if s == RAIL && enter {
            self.switch = (sr.stance != 0) != self.data.goofy;
            self.att = Some((sr.orient, self.yaw));
            if let Some(a) = &self.anim {
                a.set_stance(sr.x46d4);
                a.set_facing(sr.x46e0);
            }
        }
        match s {
            BUMP => self.bump = control::Bump { turn: f32::from_bits(o.w8), done: f32::from_bits(o.wc) },
            CRUISE => self.cruise = control::Cruise { look: f32::from_bits(o.w8), taunt: f32::from_bits(o.wc), braking: o.w10 },
            LAND_NORMAL => self.land_normal_ctl.crouch = f32::from_bits(o.w8),
            NATURAL_AIR => self.natural_air_ctl.steer = f32::from_bits(o.w8),
            PREWIND => self.prewind_started = o.w8,
            _ => {}
        }
        use crate::states::RoutineCall as C;
        for c in calls {
            match c {
                C::BoostOff => {
                    let mut fl = Fields { meter: self.boost, boost_level: self.boost_lvl, ..Default::default() };
                    boarder::update_boost(false, false, true, self.tricky(), &mut fl);
                    (self.boost, self.boost_lvl) = (fl.meter, fl.boost_level);
                    self.boosting = false;
                }
                C::ScoreSpinZero => self.sc.update_spin(0),
                C::BrakeTargetZero => {
                    let mut fl = fin(&self.control_rider(), self.boost_lvl);
                    finish::set_brake_target(0.0, &mut fl);
                    self.rec.brake = [fl.brake, fl.brake_rate, fl.brake_target];
                    self.brake_v = fl.brake;
                }
                C::BlendOutAll => {
                    if let Some(a) = &self.anim {
                        a.blend_out_all();
                    }
                }
                C::TurnAllLayers => {
                    if let Some(a) = &self.anim {
                        a.turn_all_layers(f32::from_bits(0x4049_0fdb));
                    }
                }
                C::TurnAllLayersBy(bits) => {
                    if let Some(a) = &self.anim {
                        a.turn_all_layers(f32::from_bits(bits));
                    }
                }
                C::PlayClip(clip) => {
                    if let Some(a) = &self.anim {
                        a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                    }
                }
                // `cBoarder::vf18` 0x122d70 and `Boarder_OnClipQueued` 0x106dc0 are empty
                C::Virtual9c | C::OnClipQueued => {}
                _ => {}
            }
        }
    }

    /// The rail's rider: the stance word rider+0x1b4 and the animation controller's stance and facing (+0x46d4,
    /// +0x46e0) as they are
    fn rail_rider(&self) -> RailRider {
        let stance = self.stance();
        let (x46d4, x46e0) = match &self.anim {
            Some(a) => (a.stance(), a.facing()),
            None => (stance, crate::gate::stance_facing(stance)),
        };
        RailRider {
            kind: self.rail_kind,
            stance,
            x46d4,
            x46e0,
            crouch: self.rec.crouch[0],
            class: self.stats.kind as u32,
            stats40: self.data.goofy as u32,
        }
    }

    /// What the rail wrote back: the rail kind, the stance word (the rail's routines write it and the controller's
    /// stance and facing themselves, turning no layers: those turns are their `TurnLayers` calls)
    fn from_rail_rider(&mut self, rr: &RailRider) {
        self.rail_kind = rr.kind;
        self.switch = (rr.stance != 0) != self.data.goofy;
        if let Some(a) = &self.anim {
            a.set_stance(rr.x46d4);
            a.set_facing(rr.x46e0);
        }
    }

    /// The state's rider: the records, the velocity and the board's forward in the game's cm and axes
    fn control_rider(&self) -> control::Rider {
        let [b, c, s, sp, fl] = [self.rec.brake, self.rec.crouch, self.rec.steer, self.rec.spin, self.rec.flip];
        control::Rider {
            vel: ground_tick::to_game(self.vel, 100.0, 0.0),
            board: ground_tick::to_game(self.forward(), 1.0, 0.0),
            // the air's crouch-out record +0x1f0..+0x1f8 (`vf7.eases[0]`)
            x1f0: self.vf7.eases[0][0],
            x1f4: self.vf7.eases[0][1],
            x1f8: self.vf7.eases[0][2],
            brake: b[0],
            brake_rate: b[1],
            brake_target: b[2],
            crouch: c[0],
            crouch_rate: c[1],
            crouch_target: c[2],
            steer: s[0],
            steer_rate: s[1],
            steer_target: s[2],
            x220: sp[0],
            x224: sp[1],
            x228: sp[2],
            x22c: fl[0],
            x230: fl[1],
            x234: fl[2],
            // the side lean record +0x268..+0x270 (the lean +0x244 is `Rider::lean`)
            lean: self.vf7.eases[4][0],
            lean_rate: self.vf7.eases[4][1],
            lean_target: self.vf7.eases[4][2],
            air: self.air_time,
            surface: if self.rail.is_some() {
                if self.rail_word != 0 { self.rail_word } else { self.surface.max(1) as u32 }
            } else {
                self.surface as u32
            },
            // STANDIN (row G1i2): the finish (+0x418) as not yet crossed; the app's own finish takes the rider over
            finish: -1,
            class: self.stats.kind as u32,
            control: self.ctl,
            trick: -1,
            filter: u32::MAX,
            goofy: self.data.goofy,
            stance: self.stance(),
            // the race's place, the heading (+0x1b0) and the pair records (+0x40 + 0x20 × k: distance, bearing)
            slot: self.seat.me as i32,
            heading: ground_tick::game_yaw(self.yaw),
            dist: std::array::from_fn(|k| self.seat.pairs[k][0]),
            bearing: std::array::from_fn(|k| self.seat.pairs[k][1]),
            x46d4: self.anim.as_ref().map_or(self.stance(), |a| a.stance()),
            facing: self.anim.as_ref().map_or(0.0, |a| a.facing()),
            ..Default::default()
        }
    }

    fn from_control_rider(&mut self, r: &control::Rider) {
        self.rec.brake = [r.brake, r.brake_rate, r.brake_target];
        self.rec.crouch = [r.crouch, r.crouch_rate, r.crouch_target];
        self.rec.steer = [r.steer, r.steer_rate, r.steer_target];
        self.rec.spin = [r.x220, r.x224, r.x228];
        self.rec.flip = [r.x22c, r.x230, r.x234];
        self.vf7.eases[4] = [r.lean, r.lean_rate, r.lean_target];
        self.vf7.eases[0] = [r.x1f0, r.x1f4, r.x1f8];
    }

    /// `NaturalAirControl_Update` 0x1000e0 (state `0xd`): settles brake/steer/lean/windups and handles air crouch &
    /// reset button (`pad & 2`), transitioning to `SPIN` (`0x10`) once settled.
    pub(super) fn natural_air_control(&mut self, input: &Input) {
        self.read_pad(input);
        let map = self.button_map();
        let mut trick = 0x1a;
        let mut slope = false;
        let pad = get_controls(
            ControlsIn { state: NATURAL_AIR, paused: false },
            &mut Mapper { map: &map, pad: &self.pad_dev },
            &mut trick,
            &mut || 0,
            &mut slope,
        );
        let tricky = self.tricky();
        let (mut meter, mut level) = (self.boost, self.boost_lvl);
        let mut speech = std::mem::take(&mut self.speech);
        let anim = self.anim.clone();
        let mut env = Env { meter: &mut meter, boost_level: &mut level, tricky, speech: &mut speech, clip_id: 0, anim: anim.as_ref(), state: None, jumped: false, reset: None, race_state: 0, motion: None, turn: 0.0, gest: self.gesture() };
        let mut cr = self.control_rider();
        let mut na = self.natural_air_ctl;
        na.update(&mut env, pad, &mut cr);
        self.natural_air_ctl = na;
        let state = env.state;
        if env.reset.is_some() {
            // `NaturalAirControl_Update` does not write +0x304 before `Boarder_RequestReset`
            self.reset_req = Some(None);
        }
        self.speech = speech;
        self.from_control_rider(&cr);
        (self.boost, self.boost_lvl) = (meter, level);
        self.port_from_records();
        if let Some(s) = state {
            self.set_control(s);
        }
    }

    /// `SpinState_UpdateTrickClips` 0x1272e8 hosted on `Rider::trick_ctl` (`TRICK_SLOTS[ch][board]`, 0x333098).
    /// Runs every tick `SpinState_Update` 0x100908 emits `SpinCall::TrickClips(held, trick)`: starts any of the
    /// rider's 15 grab combos, scores grab holds (`Score_StartGrab` 0x155ee8), promotes to tweak (`stage = 1`) or
    /// uber (`stage = 4`, when `uber_ready()` and the row has an uber clip `!= 0x300`), scores releases / ubers
    /// (`Scoring_OnTrickEvent`), and syncs the port's animation fields (`grab`, `grab_hold`, `grab_out`, `uber`, ...).
    pub(super) fn trick_clips_step(&mut self, held: u32, trick: u32) -> u32 {
        let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0);
        let board = (self.stats.kind as usize).min(2);
        let rows = &tricky_data::trick_slots::TRICK_SLOTS[ch][board];
        let was_active = self.trick_ctl.clip_type != 8;
        let mut tc = self.trick_ctl;

        if tc.stage == 3 {
            if !(0.0 < self.vel.y * 100.0) {
                self.trick_ctl = tc;
                self.sync_trick_port();
                return 0;
            }
            tc.stage = 0;
        }
        let speed = (F(self.stats.bytes[12] as f32) * F(f32::from_bits(0x3f4e_47d2)) * F(f32::from_bits(0x3b80_8081))
            + F(f32::from_bits(0x3f48_390a)))
            .0;

        let ret = 'step: {
            if tc.trick_id == 0x1a {
                if trick != 0x1a {
                    let t = tc.clip_type;
                    let go = if t == 0xe || t == 0xf {
                        tc.flag(3) || !tc.flag(1)
                    } else if t == 0x10 {
                        tc.flag(3)
                    } else {
                        true
                    };
                    if go {
                        if let Some(i) = rows.iter().position(|r| r[0] as u32 == trick) {
                            let clip = rows[i][1] as u32;
                            let cm = self.clip_markers_for(clip);
                            tc.begin(clip, 0xe, i, speed, cm.markers, cm.frames as f32, true);
                        }
                        tc.trick_id = trick;
                        tc.hold_ticks = 0;
                        tc.stage = 0;
                        break 'step 1;
                    }
                }
            } else {
                if tc.flag(2) {
                    if tc.hold_ticks == 0 && tc.clip != 0x300 {
                        self.sc.start_grab(tc.clip);
                        if let Some(i) = tc.row {
                            self.grab_done[i] = true;
                        }
                    }
                    tc.hold_ticks = tc.hold_ticks.wrapping_add(1);
                }
                if tc.stage == 4 && tc.clip_type == 0x10 && !tc.flag(3) {
                    if tc.bit(1) {
                        let d = tc.clip_duration();
                        self.sc.end_grab(d, tc.clip);
                        if !tc.uber_scored {
                            tc.uber_scored = true;
                            self.ubers_done = self.ubers_done.saturating_add(1);
                        }
                    }
                    break 'step 1;
                }
                let same = tc.trick_id == trick;
                let end = if held == (tc.stage != 0) as u32 {
                    if same {
                        break 'step 1;
                    }
                    true
                } else {
                    !(same && tc.stage == 0)
                };
                if end {
                    let t = tc.clip_type;
                    if t == 0xf {
                        tc.stop = None;
                    } else if t == 0xe {
                        if !tc.flag(2) {
                            if !tc.flag(1) {
                                tc.clip = 0x300;
                                tc.clip_type = 8;
                                tc.row = None;
                                tc.frame = 0.0;
                                tc.past = 0;
                                tc.crossed = 0;
                            } else if tc.clip != 0x300 {
                                self.sc.start_grab(tc.clip);
                                if let Some(i) = tc.row {
                                    self.grab_done[i] = true;
                                }
                            }
                        }
                        tc.stop = None;
                    }
                    tc.stage = 0;
                    tc.hold_ticks = 0;
                    tc.trick_id = 0x1a;
                } else if tc.clip_type == 0xe && tc.flag(2) {
                    if let Some(i) = rows.iter().position(|r| r[1] as u32 == tc.clip) {
                        let uber = rows[i][3] as u32;
                        if 0.0 < self.uber_timer && uber != 0x300 {
                            let row = &self.data.rows[i];
                            let sig = crate::trickdata::signature_grab(self.data.name) == Some(row.grab);
                            if let Some(uid) = self.ubers.iter().position(|u| {
                                (!row.uber_clip.is_empty() && uber_grab(&u.0) == uber_grab(row.uber_clip) && !u.0.contains("UT_SIG"))
                                    || (sig && u.0.contains("UT_SIG"))
                            }) {
                                self.uber_id = uid;
                            }
                            let cm = self.clip_markers_for(uber);
                            let len = (cm.frames as f32).max(4.0);
                            tc.begin(uber, 0x10, i, 1.0, cm.markers, len, false);
                            if let Some(rate) = crate::score::grab_rate(uber) {
                                self.sc.grab_rate = rate;
                            }
                            tc.stage = 4;
                        } else {
                            let tweak = rows[i][2] as u32;
                            let cm = self.clip_markers_for(tweak);
                            tc.begin(tweak, 0xf, i, speed, cm.markers, cm.frames as f32, true);
                            // start tweak at hold frame so release plays smoothly from peak
                            if let Some(m2) = cm.marker(2) {
                                tc.frame = m2;
                            }
                            if let Some(rate) = crate::score::grab_rate(tweak) {
                                self.sc.grab_rate = rate;
                            }
                            self.grab_tweaked[i] = true;
                            tc.stage = 1;
                        }
                    }
                }
            }
            let t = tc.clip_type;
            if t == 0xe || t == 0xf {
                if tc.bit(2) {
                    self.sc.end_grab(0.0, tc.clip);
                }
                break 'step 1;
            }
            if t != 0x10 {
                break 'step 0;
            }
            if tc.bit(1) {
                let d = tc.clip_duration();
                self.sc.end_grab(d, tc.clip);
                if !tc.uber_scored {
                    tc.uber_scored = true;
                    self.ubers_done = self.ubers_done.saturating_add(1);
                }
            }
            1
        };

        self.trick_ctl = tc;
        if was_active || tc.clip_type != 8 {
            self.sync_trick_port();
        }
        ret
    }

    /// Mirror `Rider::trick_ctl` into the port's animation fields (`grab`, `grab_hold`, `grab_out`, `uber`, ...).
    pub(super) fn sync_trick_port(&mut self) {
        let tc = self.trick_ctl;
        match tc.clip_type {
            0xe | 0xf => {
                let idx = tc.row.map_or(0, |i| (i + 1) as u8);
                self.uber = 0.0;
                self.grab_tw = tc.clip_type == 0xf;
                if tc.trick_id != 0x1a {
                    self.grab = idx;
                    self.grab_hold = tc.frame;
                    self.grab_out = None;
                    self.grab_scored = tc.hold_ticks > 0;
                } else {
                    self.grab = 0;
                    self.grab_hold = 0.0;
                    self.grab_out = (idx != 0).then_some((idx, tc.frame));
                    self.grab_scored = false;
                }
            }
            0x10 => {
                self.grab = 0;
                self.grab_hold = 0.0;
                self.grab_out = None;
                self.grab_tw = false;
                self.grab_scored = false;
                self.uber = tc.frame.max(0.01);
            }
            _ => {
                self.grab = 0;
                self.grab_hold = 0.0;
                self.grab_out = None;
                self.grab_tw = false;
                self.grab_scored = false;
                self.uber = 0.0;
            }
        }
    }

    /// After the snow's motion, `cBoarder::vf7`'s control part: the pad word for the state (`cPlayer::GetControls`
    /// on the rider's button map, [`Rider::button_map`]) and the state's update (`Cruise` 3, `Prewind` 0xe, `Jump` 10,
    /// `LandNormal` 0xc, `LandHard` 0xb). A rider back on the snow in another state is put in cruise (prewind with the
    /// jump button held). Returns true when the rider jumped (`JumpControl_Update`'s `Jump_ApplyImpulse`, motion 1,
    /// `Takeoff_SetSpinRates`).
    pub(super) fn ground_control(&mut self, input: &Input) -> bool {
        if !matches!(self.ctl, BUMP | CRUISE | PREWIND | JUMP | LAND_NORMAL | LAND_HARD | CHANGE_FAKIE | FAKIE_CRUISE) {
            self.set_control(if input.jump { PREWIND } else { CRUISE });
        }
        self.read_pad(input);
        let map = self.button_map();
        let mut trick = 0x1a;
        let mut slope = false;
        let mut pad = get_controls(ControlsIn { state: self.ctl, paused: false }, &mut Mapper { map: &map, pad: &self.pad_dev }, &mut trick, &mut || 0, &mut slope);
        // STANDIN: the app's steer and wind-up as the word's six-bit sticks, past the pad's dead zone (0.38): the
        // computer riders and the autopilot steer by fractions (`cComputer::GetControls` 0x1384b8 writes its word
        // directly too); keys give the same as the pad (cruise/landing: steer at bit 5; prewind: turn at 17, spin
        // and flip wind-ups at 5 and 11)
        let six = |a: f32| ((a.clamp(-1.0, 1.0) * 31.0) as i32 as u32) & 0x3f;
        let put = |w: &mut u32, shift: u32, v: u32| *w = *w & !(0x3f << shift) | v << shift;
        // (a player on the host's pad: the word is the game's own, `GetControls` on the bound map; the keys reach it
        // as the pad, `padhost::pack_record`)
        match self.ctl {
            _ if self.pad_from_host => {}
            BUMP | CRUISE | LAND_NORMAL | LAND_HARD | CHANGE_FAKIE | FAKIE_CRUISE => {
                put(&mut pad, 5, six(-input.steer));
                if let Some(c) = input.crouch {
                    put(&mut pad, 11, six(c));
                }
                if let Some(b) = input.brake_amt {
                    put(&mut pad, 17, six(b));
                }
            }
            PREWIND => {
                put(&mut pad, 17, six(-input.steer));
                put(&mut pad, 5, six(input.wind.unwrap_or(input.steer)));
                put(&mut pad, 11, six(-input.flip));
            }
            _ => {}
        }
        let tricky = self.tricky();
        let (mut meter, mut level) = (self.boost, self.boost_lvl);
        let mut speech = std::mem::take(&mut self.speech);
        // (no animation attached: the revert's clips over at once)
        let clip_id = if (self.ctl == LAND_HARD && self.hard_land <= 0.0) || matches!(self.ctl, CHANGE_FAKIE | FAKIE_CRUISE) { 0x1ff } else { 0x23e };
        let anim = self.anim.clone();
        let mut env = Env { meter: &mut meter, boost_level: &mut level, tricky, speech: &mut speech, clip_id, anim: anim.as_ref(), state: None, jumped: false, reset: None, race_state: 0, motion: None, turn: 0.0, gest: self.gesture() };
        let mut cr = self.control_rider();
        match self.ctl {
            CRUISE => {
                let mut c = self.cruise;
                c.update(&mut env, pad, &mut cr);
                self.cruise = c;
            }
            // `BumpControl_Update` 0x1041b0: turned by the stumble's lean while its clip (type 1) plays
            BUMP => {
                let mut b = self.bump;
                b.update(&mut env, pad, &mut cr);
                self.bump = b;
            }
            JUMP => control::jump(&mut env, pad, &mut cr),
            LAND_HARD => control::land_hard(&mut env, pad, &mut cr),
            CHANGE_FAKIE => control::change_fakie(&mut env, pad, &mut cr),
            FAKIE_CRUISE => control::fakie_cruise(&mut env, pad, &mut cr),
            LAND_NORMAL => {
                let mut ln = self.land_normal_ctl;
                ln.update(&mut env, pad, &mut cr);
                self.land_normal_ctl = ln;
            }
            _ => {}
        }
        let (state, jumped, turn, gest) = (env.state, env.jumped, env.turn, env.gest);
        if let Some(f) = env.reset {
            self.reset_req = Some(Some(f));
        }
        self.speech = speech;
        self.from_gesture(&gest);
        if self.ctl == FAKIE_CRUISE {
            // the fakie cruise's own writes: the slide-out's slowing (+0x150) and the stance it flips (+0x1b4, the
            // animation's +0x46d4 and facing +0x46e0)
            self.vel = ground_tick::to_port(cr.vel, 0.01);
            let switch = (cr.stance != 0) != self.data.goofy;
            if switch != self.switch {
                self.switch = switch;
                if let Some(a) = &self.anim {
                    a.set_stance(cr.x46d4);
                    a.set_facing(cr.facing);
                }
            }
        }
        if turn != 0.0 {
            self.turn_about_up(turn);
        }
        if self.ctl == PREWIND {
            let mut p = Prewind {
                f: Fields { meter, boost_level: level, x1fc: cr.brake, crouch: cr.crouch, crouch_rate: cr.crouch_rate, crouch_target: cr.crouch_target, ..Default::default() },
                started: self.prewind_started,
                kind: if self.rail.is_some() { self.rail_kind } else { 0 },
                x418: -1,
                spin: self.rec.spin,
                flip: self.rec.flip,
                x1c8: self.jump_c,
                vel: cr.vel,
                board: cr.board,
                steer: cr.steer,
                steer_rate: cr.steer_rate,
                steer_target: cr.steer_target,
                surface: cr.surface,
                // `PrewindState_Update` reads the stance word itself (0x10548c)
                switch: self.stance(),
                class: cr.class,
                x304: 0,
                // (only "more than five" is read: `Boarder_IsTricky`)
                ubers: if tricky { 6 } else { 0 },
                windup_stat: self.stats.bytes[crate::stats::WINDUP],
            };
            let calls = boarder::prewind_update(pad, true, &mut p);
            (meter, level) = (p.f.meter, p.f.boost_level);
            (cr.crouch, cr.crouch_rate, cr.crouch_target) = (p.f.crouch, p.f.crouch_rate, p.f.crouch_target);
            (cr.steer, cr.steer_rate, cr.steer_target) = (p.steer, p.steer_rate, p.steer_target);
            self.from_control_rider(&cr);
            (self.rec.spin, self.rec.flip, self.jump_c, self.prewind_started) = (p.spin, p.flip, p.x1c8, p.started);
            for c in calls {
                match c {
                    PrewindCall::State(s) => self.set_control(s),
                    PrewindCall::Boost(boarder::Call::BoostEmpty) => self.speech.push(RiderSpeech::BoostEmpty),
                    // `Boarder_RequestReset` after `PrewindState_Update`'s store of +0x304 (0x105580)
                    PrewindCall::Reset => self.reset_req = Some(Some(p.x304)),
                    PrewindCall::Clip(clip) => {
                        if let Some(a) = &self.anim {
                            a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                        }
                    }
                    _ => {}
                }
            }
        } else {
            self.from_control_rider(&cr);
        }
        (self.boost, self.boost_lvl) = (meter, level);
        if let Some(s) = state {
            if jumped && s == SPIN {
                // Defer `SpinControl_Enter` (`spin_enter_game`) until the caller finishes `take_off()` and
                // `air_enter()` so `Takeoff_SetSpinRates` 0x126e30 sees the fresh wind-ups, landing slope, and
                // pre-launch layer-0 clip (and runs once, not twice).
                self.ground_exit(s);
                self.ctl = s;
            } else {
                self.set_control(s);
            }
        }
        self.port_from_records();
        // (the port's crouch kept for the jump: the app's prewind pose reads it)
        self.charge = if self.ctl == PREWIND { self.crouch_v } else { 0.0 };
        if jumped {
            // `Takeoff_SetSpinRates` clears the wind-ups once their rates are taken (`Rider::take_off` keeps them)
            self.rec.spin = [0.0; 3];
            self.rec.flip = [0.0; 3];
        }
        jumped
    }

    /// After the rail's motion (`RailSlideMotion_Update` 0x10b0d0), `cBoarder::vf7`'s control part on a rail:
    /// `RailSlideControl_Update` 0x1073e0 (state `0xf`), handing off to `PrewindState_Update` 0x1050e8 (`0xe`) and
    /// `JumpControl_Update` 0x1046b0 (`10`) once the jump button is pressed. Returns true when `JumpControl_Update`
    /// fires the rail hop (`Jump_ApplyImpulse`, motion 1, `Takeoff_SetSpinRates`).
    pub(super) fn rail_control(&mut self, input: &Input, dt: f32) -> bool {
        if matches!(self.ctl, PREWIND | JUMP) {
            return self.ground_control(input);
        }
        if self.ctl != RAIL {
            self.set_control(RAIL);
        }
        self.read_pad(input);
        let map = self.button_map();
        let mut trick = 0x1a;
        let mut slope = false;
        let mut pad = get_controls(
            ControlsIn { state: RAIL, paused: false },
            &mut Mapper { map: &map, pad: &self.pad_dev },
            &mut trick,
            &mut || 0,
            &mut slope,
        );
        // STANDIN (riders without the host's pad): the app's input into state 0xf's six-bit sticks (`axis(4)` steer at bit 5, `axis(7)`
        // quarter-turn at bit 17 when boost + steer is held past 0.5, matching `BTNMAP0.DAT`'s d-pad `RailSpin`).
        let six = |a: f32| ((a.clamp(-1.0, 1.0) * 31.0) as i32 as u32) & 0x3f;
        let put = |w: &mut u32, shift: u32, v: u32| *w = *w & !(0x3f << shift) | v << shift;
        // (a player on the host's pad: the word is `GetControls`' own, as in `ground_control`)
        if !self.pad_from_host {
            put(&mut pad, 5, six(-input.steer));
            put(&mut pad, 17, if input.boost && input.steer.abs() > 0.5 { six(-input.steer) } else { 0 });
        }

        if self.rail_ctl.queued != 0 {
            self.rail_turn_t = (self.rail_turn_t - dt).max(0.0);
        }
        let mut rc = self.rail_ctl;
        let mut rr = self.rail_rider();
        let turn_done = match &self.anim {
            Some(a) => a.at_end(0),
            None => self.rail_turn_t <= 0.0,
        };
        let calls = rail_control::update(&mut rc, &mut rr, pad, &mut || turn_done);
        self.rail_ctl = rc;
        self.from_rail_rider(&rr);
        let mut next_state = None;
        for c in calls {
            match c {
                RailCall::Boost(b) => {
                    let mut f = Fields { meter: self.boost, boost_level: self.boost_lvl, ..Default::default() };
                    // `RailSlideControl_Update` 0x1073e0 calls `Boarder_UpdateBoost(rider, (pad >> 4) & 1, 0)`
                    let _ = boarder::update_boost(b != 0, false, true, self.tricky(), &mut f);
                    (self.boost, self.boost_lvl) = (f.meter, f.boost_level);
                }
                RailCall::SteerTarget(bits) => {
                    let (t, rate) = boarder::set_steer_target_unscaled(f32::from_bits(bits), self.rec.steer[0]);
                    self.rec.steer[1] = rate;
                    self.rec.steer[2] = t;
                }
                RailCall::CrouchTarget(bits) => {
                    let mut f = Fields { x1fc: self.rec.brake[0], crouch: self.rec.crouch[0], crouch_rate: self.rec.crouch[1], crouch_target: self.rec.crouch[2], ..Default::default() };
                    boarder::set_crouch_target(f32::from_bits(bits), &mut f);
                    (self.rec.crouch[1], self.rec.crouch[2]) = (f.crouch_rate, f.crouch_target);
                }
                RailCall::Prewind => next_state = Some(PREWIND),
                RailCall::TurnLayers(bits) => {
                    let angle = f32::from_bits(bits);
                    self.rail_goal += angle;
                    if let Some(a) = &self.anim {
                        a.turn_all_layers(angle);
                    }
                    self.rail_turn_t = 28.0 / 60.0;
                }
                RailCall::ScoreSpin(deg) => self.sc.update_spin(deg),
                // `RailSlideControl_Update` does not write +0x304 before `Boarder_RequestReset`
                RailCall::Reset => self.reset_req = Some(None),
                RailCall::Anim15ef48 => {
                    if let Some(a) = &self.anim {
                        a.set_stance(0);
                        a.set_all_layers_stance(0);
                    }
                }
                RailCall::PlayClip(clip) => {
                    if let Some(a) = &self.anim {
                        a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                    }
                }
                RailCall::ClipAtEnd | RailCall::OnClipQueued => {}
            }
        }
        self.port_from_records();
        self.charge = 0.0;
        if let Some(s) = next_state {
            self.set_control(s);
        }
        false
    }

    /// The control state the ground tick's `Boarder_SetState` 0x11f608 left (`GroundMotion_Update` 0x10a0d8 reverts a
    /// board sliding backward: 4). The game-side rider already ran `ChangeFakieControl_Enter` 0x103eb8's turn, stance,
    /// steer and lean (`ground_tick::set_state`, read back by the tick), and the tick turned the animation's layers
    /// ([`Rider::anim_switch`]); here the rest of it: the lean record's rate 2 and target 0 (+0x26c, +0x270) and the
    /// clip, 0x200 (alpine: 0x1ff back in the natural stance). Any other state through [`Rider::set_control`].
    pub(super) fn ctl_from_ground(&mut self, s: u32) {
        if s != CHANGE_FAKIE {
            self.set_control(s);
            return;
        }
        // the old state's exit (cruise: the boost off; fakie cruise, land hard: the records), then the enter's
        // parts the game-side rider does not keep
        self.ground_exit(CHANGE_FAKIE);
        self.ctl = CHANGE_FAKIE;
        // the side lean record's rate 2 and target 0 (+0x26c, +0x270)
        self.vf7.eases[4][1] = 2.0;
        self.vf7.eases[4][2] = 0.0;
        let clip = if self.stats.kind != 2 || self.stance() != self.data.goofy as u32 { 0x200 } else { 0x1ff };
        if let Some(a) = &self.anim {
            a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
        }
    }

    /// `Boarder_RotateAboutAxis` 0x128a60 about the board's up (the fakie cruise's half turn): the heading, and the
    /// game's attitude when the port keeps it
    pub(super) fn turn_about_up(&mut self, angle: f32) {
        self.yaw = crate::rider::wrap(self.yaw + angle);
        if let Some((mut o, _)) = self.att {
            let up = o.up;
            crate::orient::rotate_about_axis(&mut o, angle, up);
            self.att = Some((o, self.yaw));
        }
    }

    /// `LandNormalControl_Enter` 0x1049f8 (checked: `states::run_routine`): landing crouched past a quarter (the
    /// state's +8, `land_normal_ctl.crouch`), the arms clip on its layer under the mask of the pivot part's layers
    /// +3, +6, +10, +12, +4, +9, +11, +5, +7, +8, +1, +2: straight (0x20c) when the board points within 30° of the
    /// travel flattened onto its up, else to the side the travel goes (0x20d, 0x20e; mirrored riding switch)
    fn land_normal_enter(&mut self) {
        if self.land_normal_ctl.crouch <= 0.25 {
            return;
        }
        let Some(a) = self.anim.clone() else { return };
        use crate::jump::{dot, normalize, scale, sub};
        let o = match &self.att {
            Some((o, _)) => *o,
            None => crate::orient::placed_attitude(crate::rider::placed_heading(self.yaw), None),
        };
        let v = normalize(ground_tick::to_game(self.vel, 100.0, 0.0));
        let h = normalize(sub(v, scale(o.up, dot(v, o.up))));
        let clip = if dot(o.fwd, h).abs() <= 0.866 {
            let mut side = dot(o.side, h);
            if self.stance() != 0 {
                side = -side;
            }
            if side <= 0.0 { 0x20e } else { 0x20d }
        } else {
            0x20c
        };
        a.play_clip_masked(clip, &[3, 6, 10, 12, 4, 9, 11, 5, 7, 8, 1, 2], &mut crate::rand::rand_game);
    }

    /// The rider's fields the gestures take ([`Gesture`])
    fn gesture(&self) -> Gesture {
        Gesture {
            tick: self.anim_tick,
            celebrate: self.celebrate,
            celebrate_amt: self.celebrate_amt,
            disappointed: self.disappointed,
            stance: self.stance(),
            row: if self.rail.is_some() { self.rail_kind } else { 0 },
            seat: self.seat,
            celebrated: None,
            disappointed_line: false,
            taunted: None,
        }
    }

    /// The gestures' fields back, and the speech they asked for (`Speech_Celebrate` 0x235298,
    /// `Speech_Disappointed` 0x235468)
    fn from_gesture(&mut self, g: &Gesture) {
        (self.celebrate, self.disappointed) = (g.celebrate, g.disappointed);
        if let Some(amount) = g.celebrated {
            self.speech.push(RiderSpeech::Celebrate(amount));
        }
        if g.disappointed_line {
            self.speech.push(RiderSpeech::Disappointed);
        }
        if let Some(at) = g.taunted {
            self.speech.push(RiderSpeech::AiTaunt { at });
        }
    }

    /// The gate's fields as `crate::gate` takes them: the lean record rider+0x238..+0x240, the body offset +0x1c0, the
    /// launch speed +0x1c8 (cm/s), the velocity and the board's forward in the game's cm and axes, the motion and the
    /// start stat (stats+0x15)
    pub(super) fn gate_rider(&self) -> crate::gate::Rider {
        crate::gate::Rider {
            lean: self.gate_p,
            lean_rate: self.gate_rate,
            lean_target: self.gate_target,
            timer: self.body_off,
            launch: self.jump_c,
            vel: ground_tick::to_game(self.vel, 100.0, 0.0),
            board: ground_tick::to_game(self.forward(), 1.0, 0.0),
            motion: self.motion,
            start_stat: self.stats.bytes[crate::stats::START],
        }
    }

    /// The gate's fields back (the velocity is the caller's: only the launch's push writes it)
    pub(super) fn from_gate_rider(&mut self, g: &crate::gate::Rider) {
        (self.gate_p, self.gate_rate, self.gate_target) = (g.lean, g.lean_rate, g.lean_target);
        self.body_off = g.timer;
        self.jump_c = g.launch;
    }

    /// `AnimCtl_GetMarkerPhase` 0x15fde0(n, layer 0) on the rider's clip: the gate clip's marker the lean aims for
    /// (n = 1, `GateAnticipateControl_Update`) and the launch clip's push (n = 2, `GateLaunchControl_Update`).
    /// STANDIN: with no animation attached, the port's own phases for them ([`Rider::gate_markers`])
    fn gate_marker(&self, n: u32) -> f32 {
        match &self.anim {
            Some(a) => a.marker_phase(n, 0, &mut crate::rand::rand_game),
            None => {
                let m = self.gate_markers();
                if n == 1 { m.0 } else { m.1 }
            }
        }
    }

    /// `Boarder_UpdateControl` 0x11c9a0 for the start gate's states, on the pad word `cPlayer::GetControls` 0x151250
    /// packs for them: 8 `GateAnticipateControl_Update` 0x105f58 (the lean rocks with the stick), 9
    /// `GateLaunchControl_Update` 0x1062b0 (the push out, then the riding clip 0x1fd and state 7) and 7
    /// `Gate2BaseControl_Update` 0x105dc0 (boost, steer; off down the course, motion 2 and state 3, once 0x1fd is over).
    /// Checked: `tests/gate.rs` (8, 9 and their enters and exits), `tests/reset.rs` (7).
    pub fn gate_control(&mut self, input: &Input) {
        self.read_pad(input);
        let map = self.button_map();
        let (mut trick, mut slope) = (0x1a, false);
        let mut pad = get_controls(ControlsIn { state: self.ctl, paused: false }, &mut Mapper { map: &map, pad: &self.pad_dev }, &mut trick, &mut || 0, &mut slope);
        // STANDIN (riders without the host's pad: the computer riders, the autopilot, tests): the app's input as the
        // word's six-bit sticks (as `ground_control`): in the gate up leans forward and down back (the stick's field at
        // bit 0), after it the steer (bit 5)
        let six = |a: f32| ((a.clamp(-1.0, 1.0) * 31.0) as i32 as u32) & 0x3f;
        let put = |w: &mut u32, shift: u32, v: u32| *w = *w & !(0x3f << shift) | v << shift;
        let scale = self.stats.scale;
        match self.ctl {
            GATE_ANTICIPATE => {
                if !self.pad_from_host {
                    put(&mut pad, 0, six(input.tuck as i32 as f32 - input.brake as i32 as f32));
                }
                let marker = self.gate_marker(1);
                let mut g = self.gate_rider();
                let mut rock = self.gate_rock_st;
                crate::gate::anticipate_update(pad, marker, crate::gate::gate_body_offset(scale), &mut rock, &mut g);
                self.gate_rock_st = rock;
                self.from_gate_rider(&g);
            }
            GATE_LAUNCH => {
                let marker = self.gate_marker(2);
                let mut g = self.gate_rider();
                let c = crate::gate::launch_update(marker, crate::gate::gate_body_offset(scale), &mut g);
                self.from_gate_rider(&g);
                if c.pushed {
                    // `Boarder_SetMotion`(2) (0x1063f4): off along the board at the launch speed × the start stat
                    self.vel = ground_tick::to_port(g.vel, 0.01);
                    self.set_motion(2);
                    // STANDIN: the app's message for a fast start (the game shows none here)
                    if self.jump_c > 600.0 {
                        self.last_trick = "SLINGSHOT START".into();
                        self.trick_timer = 1.5;
                    }
                }
                if c.ride {
                    // (0x106420..0x106458) motion 2 unless already, the riding clip 0x1fd, state 7
                    if self.motion != 2 {
                        self.set_motion(2);
                    }
                    if let Some(a) = &self.anim {
                        a.play_clip(0x1fd, 0, 5, &mut crate::rand::rand_game);
                    }
                    self.set_control(GATE2BASE);
                }
            }
            GATE2BASE => {
                if !self.pad_from_host {
                    put(&mut pad, 5, six(-input.steer));
                }
                // (no animation attached: no clip 0x1fd playing, so off at once)
                let clip = self.anim.as_ref().map_or(-1, |a| a.clip(0) as i32);
                let calls = crate::reset::gate2_base_control(pad, self.grounded, clip);
                let tricky = self.tricky();
                let (mut meter, mut level) = (self.boost, self.boost_lvl);
                let mut speech = std::mem::take(&mut self.speech);
                let anim = self.anim.clone();
                let mut env = Env { meter: &mut meter, boost_level: &mut level, tricky, speech: &mut speech, clip_id: clip, anim: anim.as_ref(), state: None, jumped: false, reset: None, race_state: 0, motion: None, turn: 0.0, gest: self.gesture() };
                let mut cr = self.control_rider();
                let mut ride = false;
                let mut reset = None;
                for c in calls {
                    match c {
                        crate::reset::GateCall::Boost(a, b) => env.update_boost(&mut cr, a as u32, b as u32),
                        crate::reset::GateCall::SteerTarget(v) => env.set_steer_target(&mut cr, v),
                        crate::reset::GateCall::Lean(a, b) => env.update_lean_anim(&mut cr, a, b),
                        crate::reset::GateCall::Ride => ride = true,
                        crate::reset::GateCall::Reset(f) => reset = Some(f),
                    }
                }
                self.speech = speech;
                self.from_control_rider(&cr);
                (self.boost, self.boost_lvl) = (meter, level);
                self.port_from_records();
                if let Some(f) = reset {
                    // `Boarder_RequestReset` after the store of +0x304
                    self.reset_req = Some(Some(f));
                } else if ride {
                    self.set_motion(2);
                    self.set_control(CRUISE);
                }
            }
            _ => {}
        }
    }

    /// `Boarder_UpdateControl` 0x11c9a0 for the start with no gate: 0x11 `SitAndWaitControl_Update` 0x105bc0 (at the
    /// race's state 4 the get-up clip 0x1fe, motion 6, state 0x12) and 0x12 `GetupFromSitControl_Update` 0x105c60
    /// (held still until the clip ends, then clip 0x221, state 3, motion 2 and a push of 416.67 cm/s along the board;
    /// the brake and crouch cleared). Checked: `tests/control_misc.rs`. Motion 6 is `Rider::sit_getup_motion`.
    pub fn sit_control(&mut self) {
        let tricky = self.tricky();
        let (mut meter, mut level) = (self.boost, self.boost_lvl);
        let mut speech = std::mem::take(&mut self.speech);
        let anim = self.anim.clone();
        // (no animation attached: no get-up clip playing, so up at once)
        let mut env = Env { meter: &mut meter, boost_level: &mut level, tricky, speech: &mut speech, clip_id: 0, anim: anim.as_ref(), state: None, jumped: false, reset: None, race_state: self.race_state, motion: None, turn: 0.0, gest: self.gesture() };
        let mut cr = self.control_rider();
        if self.ctl == SIT_AND_WAIT {
            control::sit_and_wait(&mut env, &mut cr);
        } else {
            control::getup_from_sit(&mut env, &mut cr);
            self.vel = ground_tick::to_port(cr.vel, 0.01);
        }
        let (state, motion) = (env.state, env.motion);
        self.speech = speech;
        self.from_control_rider(&cr);
        (self.boost, self.boost_lvl) = (meter, level);
        self.port_from_records();
        match motion {
            Some(2) => {
                self.set_motion(2);
                self.sit_getup = None;
            }
            Some(m) => self.set_motion(m),
            None => {}
        }
        if let Some(s) = state {
            self.set_control(s);
        }
    }

    /// After the wipe-out or get-up motion (`WipeoutMotion_Update` 0x10c2f0 / `GetUpMotion_Update` 0x1102c8),
    /// `cBoarder::vf7`'s control part: state `0x13` (`WipeOutControl`, inline reset check in `Boarder_UpdateControl`
    /// 0x11c9a0) or `0x14` (`GetUpState_Update` 0x108198).
    pub(super) fn wipeout_control(&mut self, input: &Input) {
        if !matches!(self.ctl, WIPEOUT | GET_UP) {
            self.set_control(WIPEOUT);
        }
        self.read_pad(input);
        let map = self.button_map();
        let mut trick = 0x1a;
        let mut slope = false;
        let pad = get_controls(
            ControlsIn { state: self.ctl, paused: false },
            &mut Mapper { map: &map, pad: &self.pad_dev },
            &mut trick,
            &mut || 0,
            &mut slope,
        );
        let tricky = self.tricky();
        let (mut meter, mut level) = (self.boost, self.boost_lvl);
        let mut speech = std::mem::take(&mut self.speech);
        let clip_id = self.wipe.as_ref().map_or(0x1ff, |w| w.clip as i32);
        let anim = self.anim.clone();
        let mut env = Env { meter: &mut meter, boost_level: &mut level, tricky, speech: &mut speech, clip_id, anim: anim.as_ref(), state: None, jumped: false, reset: None, race_state: 0, motion: None, turn: 0.0, gest: self.gesture() };
        let mut cr = self.control_rider();
        if self.ctl == GET_UP {
            control::get_up_state(&mut env, pad, &mut cr);
        } else {
            control::update_control(&mut env, pad, &mut cr);
        }
        let state = env.state;
        if let Some(f) = env.reset {
            self.reset_req = Some(Some(f));
        }
        self.speech = speech;
        if let Some(s) = state {
            self.set_control(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// The enters through `states::run_routine` (G20c3h): what each touches and what it leaves alone
    #[test]
    fn control_enters_write_the_games_records() {
        let k = f32::from_bits(0x40d5_5555);
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = true;
        r.set_control(SCRIPTED);
        // `CruiseControl_Enter` 0x102fb0: the state's +8, +0xc, +0x10 and the rail kind +0x1dc cleared
        r.rail_kind = 3;
        r.cruise = control::Cruise { look: 1.5, taunt: 2.0, braking: 1 };
        r.set_control(CRUISE);
        assert_eq!(r.rail_kind, 0);
        assert_eq!(r.cruise, control::Cruise::default());
        // `BumpControl_Enter` 0x104190: the side lean record +0x268 (rate 2, target 0); the lean +0x244 untouched
        r.lean = [0.3, 66.0, 0.4];
        r.vf7.eases[4] = [0.2, 9.0, 0.7];
        r.set_control(BUMP);
        assert_eq!(r.vf7.eases[4], [0.2, 2.0, 0.0]);
        assert_eq!(r.lean, [0.3, 66.0, 0.4]);
        // `PrewindControl_Enter` 0x105070: steer +0x218/+0x21c, side lean, brake to 0 at 6.6666665/s, +8 cleared
        r.set_control(CRUISE);
        r.rec.steer = [0.5, 1.0, 0.5];
        r.rec.brake = [0.25, 1.0, 1.0];
        r.rec.crouch = [0.75, 3.0, 1.0];
        r.vf7.eases[4] = [0.2, 9.0, 0.7];
        r.prewind_started = 1;
        r.set_control(PREWIND);
        assert_eq!(r.rec.steer, [0.5, k, 0.0]);
        assert_eq!(r.rec.brake, [0.25, k, 0.0]);
        assert_eq!(r.rec.crouch, [0.75, 3.0, 1.0]);
        assert_eq!(r.vf7.eases[4], [0.2, k, 0.0]);
        assert_eq!(r.prewind_started, 0);
        // `PrewindControl_Exit` then `NaturalAirControl_Enter` 0x1000b8: brake rate 4, target 0, +8 the steer
        r.grounded = false;
        r.motion = 1;
        r.set_control(NATURAL_AIR);
        assert_eq!(r.rec.brake[1..], [4.0, 0.0]);
        assert_eq!(r.natural_air_ctl.steer, r.rec.steer[0]);
        // the air's crouch-out record +0x1f0 is kept through the states' updates
        r.vf7.eases[0] = [0.5, 1.0, 0.5];
        // at rest (every record settled, no crouch): the crouch-out 1 − crouch on +0x1f0 and +0x1f8, +0x1f4 0
        r.rec = Default::default();
        r.vf7.eases[4] = [0.0; 3];
        r.port_from_records();
        r.natural_air_control(&Input::default());
        let c = r.rec.crouch[0];
        assert_eq!(r.vf7.eases[0], [1.0 - c, 0.0, 1.0 - c], "NaturalAirControl_Update at rest writes +0x1f0..+0x1f8");
    }

    #[test]
    fn natural_air_settles_enters_spin_and_handles_reset() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = false;
        r.motion = 1;
        r.steer = -0.5;
        r.rec.steer = [0.5, 0.0, 0.5];
        r.set_control(NATURAL_AIR);
        assert_eq!(r.ctl, NATURAL_AIR);
        assert_eq!(r.natural_air_ctl.steer, 0.5);
        assert!(r.spin_st.is_none());

        // Ease steer/brake back to 0 and tick NaturalAirControl_Update until it transitions into SPIN (0x10).
        let idle = Input::default();
        for _ in 0..30 {
            r.ease_records();
            if r.ctl == NATURAL_AIR {
                r.natural_air_control(&idle);
            }
        }
        assert_eq!(r.ctl, SPIN, "NaturalAir should settle into SPIN (0x10)");
        assert!(r.spin_st.is_some(), "entering SPIN should initialize spin_st");

        // Reset button in NaturalAir sets reset_req = Some(None) (no +0x304 write).
        r.set_control(NATURAL_AIR);
        r.reset_req = None;
        r.natural_air_control(&Input { reset: true, ..Default::default() });
        assert_eq!(r.reset_req, Some(None));
    }

    #[test]
    fn trick_clips_runs_grab_tweak_uber_and_release_scoring() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = false;
        r.motion = 1;
        r.set_control(SPIN);
        r.begin_chain(0, false);

        // Hold grab combo 0 (L2 -> bit 4 in Input::grab) -> enters grab clip (0xe), reaches marker 2 (m2=20 for
        // Eddie's bxT_STALEFISH at speed ~0.87 -> ~47 ticks at 60 Hz), scores grab.
        let grab_in = Input { grab: 4, ..Default::default() };
        for _ in 0..55 {
            r.spin_tick(&grab_in, 1.0 / 60.0);
            r.sc.tick(1000.0);
        }
        assert_eq!(r.trick_ctl.clip_type, 0xe);
        assert!(r.trick_ctl.flag(2), "grab should reach hold marker 2");
        assert!(r.trick_ctl.hold_ticks > 0);
        assert!(r.grab != 0 && r.grab_scored);
        assert!(!r.grab_safe(), "held grab must not be safe to land");

        // Press tweak while holding grab (no uber window) -> promotes to tweak (0xf, stage 1).
        let tweak_in = Input { grab: 4, tweak: true, ..Default::default() };
        r.spin_tick(&tweak_in, 1.0 / 60.0);
        assert_eq!(r.trick_ctl.clip_type, 0xf);
        assert_eq!(r.trick_ctl.stage, 1);
        assert!(r.grab_tw);

        // Release both -> stops tweak, scores TRICK_EVENT, plays out past marker 4 -> grab_safe() becomes true.
        let idle = Input::default();
        for _ in 0..40 {
            r.spin_tick(&idle, 1.0 / 60.0);
        }
        assert_eq!(r.trick_ctl.trick_id, 0x1a);
        assert!(r.grab_safe(), "released grab/tweak past marker 4 must be safe to land");
        assert_ne!(r.sc.grabs[0], 0, "grab/tweak release must record in score.grabs");

        // With uber window open, holding grab combo 0 + tweak promotes to uber (0x10, stage 4) and plays through.
        r.uber_timer = 15.0;
        r.ubers_done = 0;
        for _ in 0..55 {
            r.spin_tick(&grab_in, 1.0 / 60.0);
        }
        r.spin_tick(&tweak_in, 1.0 / 60.0);
        assert_eq!(r.trick_ctl.clip_type, 0x10);
        assert_eq!(r.trick_ctl.stage, 4);
        assert!(!r.grab_safe(), "in-progress uber must not be safe to land");
        // Release buttons: uber still plays all the way through, increments ubers_done, and becomes safe.
        for _ in 0..130 {
            r.spin_tick(&idle, 1.0 / 60.0);
        }
        assert_eq!(r.ubers_done, 1, "completed uber must score and increment ubers_done");
        assert!(r.grab_safe(), "completed uber must be safe to land");
    }

    #[test]
    fn start_gate_states_rock_launch_and_ride_off() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = true;
        r.vel = Vec3::ZERO;
        r.set_motion(4);
        r.set_start_state(true);
        assert_eq!(r.ctl, GATE_ANTICIPATE);
        // leaning forward to the gate clip's first marker, then rocking back: the rock's highs and lows are kept
        for _ in 0..30 {
            r.gate_control(&Input { tuck: true, ..Default::default() });
        }
        assert_eq!(r.gate_p, r.gate_markers().0);
        assert!(r.in_gate() && r.vel == Vec3::ZERO);
        for _ in 0..3 {
            r.gate_control(&Input { brake: true, ..Default::default() });
        }
        assert!(r.gate_rock_st.high > r.gate_rock_st.low && r.gate_p < r.gate_markers().0);
        // GO: `GateAnticipateControl_Exit` sets the launch speed (above the 555.56 cm/s floor for a rock back),
        // `GateLaunchControl_Enter` leans to 1
        r.launch_from_gate();
        assert_eq!(r.ctl, GATE_LAUNCH);
        assert!(r.jump_c > 555.555_5, "launch speed {}", r.jump_c);
        assert_eq!(r.gate_target, 1.0);
        let mut ticks = 0;
        while r.in_gate() && ticks < 600 {
            r.gate_control(&Input::default());
            ticks += 1;
        }
        // pushed off at the second marker: motion 2 at the launch speed × the start stat along the board
        assert_eq!(r.motion, 2);
        let push = crate::gate::k(r.stats.bytes[crate::stats::START]) * r.jump_c * 0.01;
        assert!((r.vel.length() - push).abs() < 1e-3, "{} vs {push}", r.vel.length());
        while r.ctl == GATE_LAUNCH && ticks < 600 {
            r.gate_control(&Input::default());
            ticks += 1;
        }
        // full lean: state 7; with no clip 0x1fd playing (no animation attached) off down the course at once
        assert_eq!(r.ctl, GATE2BASE);
        assert_eq!(r.gate_p, 1.0);
        r.gate_control(&Input::default());
        assert_eq!(r.ctl, CRUISE);
    }

    #[test]
    fn sit_start_waits_for_the_race_then_gets_up_and_pushes_off() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = true;
        r.vel = Vec3::ZERO;
        r.set_motion(4);
        r.set_start_state(false);
        assert_eq!(r.ctl, SIT_AND_WAIT);
        // the countdown (the race's state not 4): sitting, held still
        for _ in 0..30 {
            r.sit_control();
        }
        assert_eq!((r.ctl, r.motion), (SIT_AND_WAIT, 4));
        assert!(r.held_at_start() && r.vel == Vec3::ZERO);
        // GO: up from sitting (state 0x12)
        r.race_state = 4;
        r.sit_control();
        assert_eq!((r.ctl, r.motion), (GETUP_FROM_SIT, 6));
        assert!(r.held_at_start());
        // with no get-up clip playing (no animation attached) off at once: cruise on the ground at 416.67 cm/s along
        // the board, the brake and crouch cleared
        r.rec.crouch = [0.5, 1.0, 1.0];
        r.sit_control();
        assert_eq!((r.ctl, r.motion), (CRUISE, 2));
        assert!(!r.held_at_start());
        assert!((r.vel.length() - 4.166_666_5).abs() < 1e-4, "{}", r.vel.length());
        assert!(r.vel.dot(r.forward()) > 0.0);
        assert_eq!(r.rec.crouch, [0.0; 3]);
    }

    #[test]
    fn landing_normal_and_hard_control_states_transition_to_cruise_or_prewind() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = true;
        r.motion = 2;

        // LandNormal (0xc): eases crouch up to land_normal_ctl.crouch then switches to CRUISE (3).
        r.land_normal_ctl.crouch = 0.5;
        r.rec.crouch = [0.0, 0.0, 0.0];
        r.crouch_v = 0.0;
        r.set_control(LAND_NORMAL);
        assert_eq!(r.ctl, LAND_NORMAL);
        for _ in 0..15 {
            r.ease_records();
            r.ground_control(&Input::default());
        }
        assert_eq!(r.ctl, CRUISE, "LandNormal should transition to CRUISE once crouched");

        // LandHard (0xb): holds 0xb while hard_land > 0, transitions to PREWIND (0xe) when clip ends with jump held.
        r.hard_land = 0.5;
        r.set_control(LAND_HARD);
        r.ground_control(&Input { jump: true, ..Default::default() });
        assert_eq!(r.ctl, LAND_HARD, "LandHard must hold while clip plays");
        r.hard_land = 0.0;
        r.ground_control(&Input { jump: true, ..Default::default() });
        assert_eq!(r.ctl, PREWIND, "LandHard should transition to PREWIND when jump is held at clip end");
    }

    #[test]
    fn rail_control_boosts_quarter_turns_prewinds_hops_and_resets() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.rail = Some((0, 0.0, 10.0));
        r.rail_kind = 1;
        r.vel = Vec3::new(0.0, 0.0, -10.0);
        r.boost = 0.8;
        r.set_control(RAIL);
        assert_eq!(r.ctl, RAIL);

        // Boosting on a rail sets boost_lvl > 0 and drains meter (`Boarder_UpdateBoost(1, 0)`).
        let b0 = r.boost;
        assert!(!r.rail_control(&Input { boost: true, ..Default::default() }, 1.0 / 60.0));
        assert!(r.boost_lvl > 0.0 && r.boost < b0, "rail boost should set boost_lvl and drain meter");

        // Boost + right steer triggers a quarter turn (`RailSlideControl_CommitQuarterTurn`): queues clip, rotates
        // rail_goal by +pi/2, and scores +90 deg; after 28 ticks `play_queued_clip` updates rail_kind 1 -> 4.
        let g0 = r.rail_goal;
        r.rail_control(&Input { boost: true, steer: 1.0, ..Default::default() }, 1.0 / 60.0);
        assert_eq!(r.rail_ctl.queued, 1);
        assert_eq!(r.rail_ctl.spin, 90);
        assert!((r.rail_goal - (g0 + std::f32::consts::FRAC_PI_2)).abs() < 1e-4);
        for _ in 0..30 {
            r.rail_control(&Input::default(), 1.0 / 60.0);
        }
        assert_eq!(r.rail_ctl.queued, 0);
        assert_eq!(r.rail_kind, 4, "quarter turn right from kind 1 should settle into kind 4");

        // Pressing jump enters PREWIND (0xe), holding winds up, releasing enters JUMP (10) and hops into SPIN (0x10).
        r.rail_control(&Input { jump: true, ..Default::default() }, 1.0 / 60.0);
        assert_eq!(r.ctl, PREWIND, "jump press on rail should enter PREWIND");
        for _ in 0..20 {
            r.ease_records();
            assert!(!r.rail_control(&Input { jump: true, steer: 1.0, ..Default::default() }, 1.0 / 60.0));
        }
        assert!(r.crouch_v > 0.5 && r.wind > 0.3);
        let mut hopped = false;
        for _ in 0..20 {
            r.ease_records();
            if r.rail_control(&Input::default(), 1.0 / 60.0) {
                hopped = true;
                break;
            }
        }
        assert!(hopped, "releasing jump on rail should hop via Prewind -> Jump");
        assert_eq!(r.ctl, SPIN);

        // Reset button on a rail sets reset_req = Some(None) (no +0x304 store).
        r.set_control(RAIL);
        r.reset_req = None;
        r.rail_control(&Input { reset: true, ..Default::default() }, 1.0 / 60.0);
        assert_eq!(r.reset_req, Some(None));
    }

    #[test]
    fn wipeout_and_getup_control_handle_reset_button_and_out_of_bounds() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.surface = 1;
        r.set_control(WIPEOUT);
        r.reset_req = None;

        // No reset when on-course and reset button not pressed.
        r.wipeout_control(&Input::default());
        assert_eq!(r.reset_req, None);

        // Reset button in WIPEOUT (0x13) sets reset_req = Some(Some(0)) (+0x304 = 0, charges meter).
        r.wipeout_control(&Input { reset: true, ..Default::default() });
        assert_eq!(r.reset_req, Some(Some(0)));

        // Out-of-bounds (surface 0) in WIPEOUT sets reset_req = Some(Some(1)) (+0x304 = 1, free reset).
        r.reset_req = None;
        r.surface = 0;
        r.wipeout_control(&Input::default());
        assert_eq!(r.reset_req, Some(Some(1)));

        // GET_UP (0x14): reset button sets Some(Some(0)); settled clip (0x1ff when wipe is None) transitions to CRUISE.
        r.set_control(GET_UP);
        r.surface = 1;
        r.reset_req = None;
        r.wipeout_control(&Input { reset: true, ..Default::default() });
        assert_eq!(r.reset_req, Some(Some(0)));
        assert_eq!(r.ctl, CRUISE, "GetUpState_Update with clip 0x1ff should transition to CRUISE");
    }

    /// Row G20c3j: `RailSlideControl_Enter` 0x106dc8 through `states::run_routine` turns the board
    /// (±π/2 across for rail kinds 4 and 3, π to switch for kind 2), updates stance, negates quadrant
    /// blend (`vf7.x27c`/`x280`), sets crouch-out ease rate 3.3333333 / target 0, and swaps 1 <-> 2
    /// for alpine goofy riders.
    #[test]
    fn rail_slide_enter_turns_board_and_sets_stance() {
        let half_pi = std::f32::consts::FRAC_PI_2;
        let pi = std::f32::consts::PI;

        // Kind 4 (+π/2 across): turns board yaw by +π/2 and sets stance 0 (regular)
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        let base_yaw = crate::orient::placed_attitude(crate::rider::placed_heading(0.0), None).yaw;
        r.rail_kind = 4;
        r.switch = !r.data.goofy; // start with stance == 1
        r.vf7.x27c = 0.25;
        r.vf7.x280 = -0.5;
        r.set_control(RAIL);
        assert_eq!(r.vf7.eases[0][1..], [f32::from_bits(0x4055_5555), 0.0]);
        assert_eq!(r.stance(), 0, "kind 4 should set stance 0");
        assert_eq!((r.vf7.x27c, r.vf7.x280), (-0.25, 0.5), "stance flip negates quadrant blend");
        let y4 = r.att.expect("att set on rail enter").0.yaw;
        // stance 1 -> 0 flips by π, then kind 4 rotates +π/2 across => net +3π/2 (≡ -π/2)
        assert!((crate::rider::wrap(y4 - (base_yaw + pi + half_pi))).abs() < 1e-4, "kind 4 yaw: {y4} vs {}", base_yaw + pi + half_pi);

        // Kind 3 (-π/2 across) starting in stance 0: turns board yaw by -π/2
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.rail_kind = 3;
        r.switch = r.data.goofy; // start with stance == 0
        r.set_control(RAIL);
        let y3 = r.att.expect("att set on rail enter").0.yaw;
        assert!((crate::rider::wrap(y3 - (base_yaw - half_pi))).abs() < 1e-4, "kind 3 yaw: {y3} vs {}", base_yaw - half_pi);

        // Kind 2 (switch 50/50): switches stance 0 -> 1 and turns board by π
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.rail_kind = 2;
        r.switch = r.data.goofy; // start with stance == 0
        r.set_control(RAIL);
        assert_eq!(r.stance(), 1, "kind 2 should set stance 1");
        let y2 = r.att.expect("att set on rail enter").0.yaw;
        assert!((crate::rider::wrap(y2 - (base_yaw + pi))).abs() < 1e-4, "kind 2 yaw: {y2} vs {}", base_yaw + pi);

        // Alpine goofy (stats.kind == 2, data.goofy == true): kind 1 swaps to 2 and keeps stance 1
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.stats.kind = 2;
        r.data = crate::trickdata::RIDERS.iter().find(|d| d.goofy).expect("a goofy rider");
        r.rail_kind = 1;
        r.switch = false; // stance == 1 (natural goofy)
        r.set_control(RAIL);
        assert_eq!(r.rail_kind, 2, "alpine goofy swaps rail_kind 1 -> 2");
        assert_eq!(r.stance(), 0, "alpine goofy flips stance 1 -> 0 on swapped kind 2 (x46d4 stays 1)");
    }

    #[test]
    fn spin_enter_defers_until_takeoff_uses_fresh_windup_and_clears_steer_lean() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = true;
        r.motion = 2;
        r.switch = r.data.goofy; // stance == 0 (regular)
        r.takeoff_wind = (0.9, -0.9); // stale wind-up from a previous jump
        r.vf7.x274 = 0.7;
        r.vf7.x278 = -0.6;
        r.vf7.eases[4] = [0.5, 1.0, 0.5];
        r.rec.steer = [0.4, 2.0, 0.4];

        // Enter PREWIND and wind up a forward flip (+flip) with zero spin
        r.ground_control(&Input { jump: true, ..Default::default() });
        assert_eq!(r.ctl, PREWIND);
        for _ in 0..25 {
            r.ease_records();
            assert!(!r.ground_control(&Input { jump: true, flip: 1.0, ..Default::default() }));
        }
        assert!(r.wind_flip.abs() > 0.3, "prewind should build flip wind-up: {}", r.wind_flip);

        // Release jump -> JumpControl fires; ground_control defers spin_enter_game until take_off() runs
        let mut jumped = false;
        for _ in 0..20 {
            r.ease_records();
            if r.ground_control(&Input::default()) {
                jumped = true;
                break;
            }
        }
        assert!(jumped);
        assert_eq!(r.ctl, SPIN);
        assert!(r.spin_st.is_none(), "spin_enter_game must wait until after take_off()/air_enter()");

        // Now run take_off() + spin_enter_game() and check fresh wind-up & SpinControl_Enter clears
        r.take_off();
        r.spin_enter_game();
        let st = r.spin_st.expect("spin_st created on spin_enter_game");
        assert!(st.w_spin.abs() < 1e-3, "stale spin wind-up must not leak into w_spin: {}", st.w_spin);
        assert!(st.w_flip.abs() > 1.0, "fresh flip wind-up must drive w_flip: {}", st.w_flip);
        assert_eq!(r.vf7.x274, 0.0);
        assert_eq!(r.vf7.x278, 0.0);
        assert_eq!(r.rec.steer[1], 4.0);
        assert_eq!(r.rec.steer[2], 0.0);
        assert_eq!(r.vf7.eases[4], [0.0; 3]);
    }

    #[test]
    fn spin_tick_persists_late_windup_and_caps_flip_at_120_degrees() {
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.grounded = false;
        r.motion = 1;
        r.ctl = SPIN;
        r.land_time = 5.0;
        r.air_time = 0.0;
        r.spin_st = Some(crate::spin::SpinObj { mode: 2, ..Default::default() });
        // Simulate host pad holding Left Stick Up (`ly = 0` -> AirTilt axis 11 = +1.0 -> late_windup)
        let mut dev = crate::controls::PadDevice::default();
        dev.read(0, Some([128, 0, 128, 128]));
        r.set_host_pad(dev, None);

        for _ in 0..120 {
            r.spin_tick(&Input::default(), 1.0 / 60.0);
        }
        assert!(
            r.vf7.x278.abs() > 0.95 && r.vf7.x278.abs() <= 1.0001,
            "late wind-up x278 must persist and saturate at ±1.0: {}",
            r.vf7.x278
        );
        assert!(
            r.flip.abs() < 2.2,
            "late wind-up flip must cap at ~120 deg (2.094 rad), not run away: {}",
            r.flip
        );
    }
}
